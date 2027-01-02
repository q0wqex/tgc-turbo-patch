use crate::asar::AsarArchive;
use crate::options::PatchOptions;
use crate::{patcher, platform};
use std::collections::BTreeSet;
use std::path::Path;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StepPhase {
    Asar,
    System,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StepOutcome {
    Applied(Vec<String>),
    Skipped(&'static str),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StepReport {
    pub id: &'static str,
    pub phase: StepPhase,
    pub outcome: StepOutcome,
}

pub struct PatchContext<'a> {
    pub asar_path: &'a Path,
    pub archive: Option<&'a mut AsarArchive>,
    pub opts: &'a PatchOptions,
    pub recorded_args: &'a [String],
    pub make_shortcut: bool,
    pub overrides: Vec<(String, Vec<u8>)>,
    pub pruned: BTreeSet<String>,
}

pub trait PatchStep: Sync {
    fn id(&self) -> &'static str;
    #[allow(dead_code)]
    fn description(&self) -> &'static str;
    fn phase(&self) -> StepPhase;
    fn is_applicable(&self, _ctx: &PatchContext) -> bool {
        true
    }
    fn run(&self, ctx: &mut PatchContext) -> Result<StepOutcome, String>;
}

pub fn run_phase(
    steps: &[&dyn PatchStep],
    phase: StepPhase,
    ctx: &mut PatchContext,
    log: &mut dyn FnMut(&str),
) -> Result<Vec<StepReport>, String> {
    let mut reports = Vec::new();
    for step in steps {
        if step.phase() != phase {
            continue;
        }
        let id = step.id();
        if ctx.opts.dev_skip(id) {
            reports.push(StepReport {
                id,
                phase,
                outcome: StepOutcome::Skipped("dev-skip"),
            });
            continue;
        }
        if !step.is_applicable(ctx) {
            reports.push(StepReport {
                id,
                phase,
                outcome: StepOutcome::Skipped("not-applicable"),
            });
            continue;
        }
        let outcome = step.run(ctx)?;
        if let StepOutcome::Applied(ref lines) = outcome {
            for line in lines {
                log(line);
            }
        }
        reports.push(StepReport { id, phase, outcome });
    }
    Ok(reports)
}

// ============================================================================
// ASAR Phase Steps
// ============================================================================

struct MainJsStep;

impl PatchStep for MainJsStep {
    fn id(&self) -> &'static str {
        "main-js"
    }
    fn description(&self) -> &'static str {
        "Patch main.js (GPU flags, Cache v2, auto-priority)"
    }
    fn phase(&self) -> StepPhase {
        StepPhase::Asar
    }
    fn run(&self, ctx: &mut PatchContext) -> Result<StepOutcome, String> {
        let archive = ctx
            .archive
            .as_deref_mut()
            .ok_or_else(|| "ASAR archive is not open for main-js step".to_string())?;
        let main_bytes = archive.read_file("main.js")?;
        let main_src = String::from_utf8_lossy(&main_bytes);
        let mut patched_main = patcher::patch_main_js(&main_src, ctx.opts)?;
        patched_main.push_str(&patcher::args_marker(ctx.recorded_args));
        ctx.overrides
            .push(("main.js".to_string(), patched_main.into_bytes()));
        let msg = format!(
            "[OK] Patched main.js (Cache v2 [swf/abz/zip/avatars/SWR/ETag]{}{}{}{}{}{} + {})",
            if ctx.opts.no_http2 { " + h1" } else { " + h2" },
            if ctx.opts.no_auto_priority || cfg!(target_os = "macos") {
                ""
            } else {
                " + auto-prio"
            },
            if ctx.opts.keep_dpi || cfg!(target_os = "macos") {
                ""
            } else {
                " + scale=1"
            },
            if ctx.opts.no_lite_drones {
                ""
            } else {
                " + lite-drones"
            },
            if ctx.opts.no_fix_swf_timers {
                ""
            } else {
                " + fix-swf-timers"
            },
            if !ctx.opts.mute_notifs.is_empty() {
                format!(" + mute-notifs({})", ctx.opts.mute_notifs.len())
            } else {
                String::new()
            },
            if cfg!(target_os = "macos") {
                "Chromium85 macOS-safe flags"
            } else {
                "Chromium85 GPU flags"
            }
        );
        Ok(StepOutcome::Applied(vec![msg]))
    }
}

struct IpcControllerStep;

impl PatchStep for IpcControllerStep {
    fn id(&self) -> &'static str {
        "ipc"
    }
    fn description(&self) -> &'static str {
        "Patch js/ipc/IpcController.js"
    }
    fn phase(&self) -> StepPhase {
        StepPhase::Asar
    }
    fn run(&self, ctx: &mut PatchContext) -> Result<StepOutcome, String> {
        let archive = ctx
            .archive
            .as_deref_mut()
            .ok_or_else(|| "ASAR archive is not open for ipc step".to_string())?;
        if let Some(bytes) = archive.read_file_if_exists("js/ipc/IpcController.js")? {
            let src = String::from_utf8_lossy(&bytes);
            let (patched, n) = patcher::patch_ipc_controller(&src, ctx.opts);
            if n > 0 {
                ctx.overrides
                    .push(("js/ipc/IpcController.js".to_string(), patched.into_bytes()));
                let msg = format!(
                    "[OK] Patched js/ipc/IpcController.js (game bgThrottling=false, skip game FCM, quiet IPC logs{})",
                    if ctx.opts.keep_launcher {
                        ""
                    } else {
                        ", auto-hide launcher"
                    }
                );
                return Ok(StepOutcome::Applied(vec![msg]));
            }
        }
        Ok(StepOutcome::Skipped("no-changes"))
    }
}

struct UpdateHandlerStep;

impl PatchStep for UpdateHandlerStep {
    fn id(&self) -> &'static str {
        "updater-js"
    }
    fn description(&self) -> &'static str {
        "Patch js/system/updateHandler.js"
    }
    fn phase(&self) -> StepPhase {
        StepPhase::Asar
    }
    fn is_applicable(&self, ctx: &PatchContext) -> bool {
        !ctx.opts.keep_updater
    }
    fn run(&self, ctx: &mut PatchContext) -> Result<StepOutcome, String> {
        let archive = ctx
            .archive
            .as_deref_mut()
            .ok_or_else(|| "ASAR archive is not open for updater-js step".to_string())?;
        if let Some(bytes) = archive.read_file_if_exists("js/system/updateHandler.js")? {
            let src = String::from_utf8_lossy(&bytes);
            let (patched, changed) = patcher::patch_update_handler(&src, ctx.opts);
            if changed {
                ctx.overrides.push((
                    "js/system/updateHandler.js".to_string(),
                    patched.into_bytes(),
                ));
                return Ok(StepOutcome::Applied(vec![
                    "[OK] Patched js/system/updateHandler.js (disabled 6-min update polling)"
                        .to_string(),
                ]));
            }
        }
        Ok(StepOutcome::Skipped("no-changes"))
    }
}

struct BigBrotherStep;

impl PatchStep for BigBrotherStep {
    fn id(&self) -> &'static str {
        "bigbrother"
    }
    fn description(&self) -> &'static str {
        "Patch js/bigBrother/BigBrotherController.js"
    }
    fn phase(&self) -> StepPhase {
        StepPhase::Asar
    }
    fn run(&self, ctx: &mut PatchContext) -> Result<StepOutcome, String> {
        let archive = ctx
            .archive
            .as_deref_mut()
            .ok_or_else(|| "ASAR archive is not open for bigbrother step".to_string())?;
        if let Some(bytes) = archive.read_file_if_exists("js/bigBrother/BigBrotherController.js")? {
            let src = String::from_utf8_lossy(&bytes);
            let (patched, changed) = patcher::patch_big_brother(&src, ctx.opts);
            if changed {
                ctx.overrides.push((
                    "js/bigBrother/BigBrotherController.js".to_string(),
                    patched.into_bytes(),
                ));
                return Ok(StepOutcome::Applied(vec![
                    "[OK] Patched js/bigBrother/BigBrotherController.js (disabled dead 192.168.3.21 telemetry)"
                        .to_string(),
                ]));
            }
        }
        Ok(StepOutcome::Skipped("no-changes"))
    }
}

struct HttpServiceStep;

impl PatchStep for HttpServiceStep {
    fn id(&self) -> &'static str {
        "http-service"
    }
    fn description(&self) -> &'static str {
        "Patch js/net/HttpService.js"
    }
    fn phase(&self) -> StepPhase {
        StepPhase::Asar
    }
    fn run(&self, ctx: &mut PatchContext) -> Result<StepOutcome, String> {
        let archive = ctx
            .archive
            .as_deref_mut()
            .ok_or_else(|| "ASAR archive is not open for http-service step".to_string())?;
        if let Some(bytes) = archive.read_file_if_exists("js/net/HttpService.js")? {
            let src = String::from_utf8_lossy(&bytes);
            let (patched, changed) = patcher::patch_http_service(&src, ctx.opts);
            if changed {
                ctx.overrides
                    .push(("js/net/HttpService.js".to_string(), patched.into_bytes()));
                return Ok(StepOutcome::Applied(vec![
                    "[OK] Patched js/net/HttpService.js (O(N) Buffer.concat + resp error handling)"
                        .to_string(),
                ]));
            }
        }
        Ok(StepOutcome::Skipped("no-changes"))
    }
}

struct LoggerStep;

impl PatchStep for LoggerStep {
    fn id(&self) -> &'static str {
        "logger"
    }
    fn description(&self) -> &'static str {
        "Patch js/Logger.js (redact live tokens)"
    }
    fn phase(&self) -> StepPhase {
        StepPhase::Asar
    }
    fn run(&self, ctx: &mut PatchContext) -> Result<StepOutcome, String> {
        let archive = ctx
            .archive
            .as_deref_mut()
            .ok_or_else(|| "ASAR archive is not open for logger step".to_string())?;
        if let Some(bytes) = archive.read_file_if_exists("js/Logger.js")? {
            let src = String::from_utf8_lossy(&bytes);
            let (patched, changed) = patcher::patch_logger(&src, ctx.opts);
            if changed {
                ctx.overrides
                    .push(("js/Logger.js".to_string(), patched.into_bytes()));
                return Ok(StepOutcome::Applied(vec![
                    "[OK] Patched js/Logger.js (redact live tokens in system.log)".to_string(),
                ]));
            }
        }
        Ok(StepOutcome::Skipped("no-changes"))
    }
}

struct SlimPruneStep;

impl PatchStep for SlimPruneStep {
    fn id(&self) -> &'static str {
        "slim-prune"
    }
    fn description(&self) -> &'static str {
        "Compute unused dev/ES5 ASAR prune list"
    }
    fn phase(&self) -> StepPhase {
        StepPhase::Asar
    }
    fn is_applicable(&self, ctx: &PatchContext) -> bool {
        ctx.opts.slim
    }
    fn run(&self, ctx: &mut PatchContext) -> Result<StepOutcome, String> {
        let archive = ctx
            .archive
            .as_deref_mut()
            .ok_or_else(|| "ASAR archive is not open for slim-prune step".to_string())?;
        ctx.pruned = archive.compute_slim_prune_list();
        Ok(StepOutcome::Applied(Vec::new()))
    }
}

struct IndexHtmlSlimStep;

impl PatchStep for IndexHtmlSlimStep {
    fn id(&self) -> &'static str {
        "index-html"
    }
    fn description(&self) -> &'static str {
        "Remove ES5 nomodule script tags from dist/index.html"
    }
    fn phase(&self) -> StepPhase {
        StepPhase::Asar
    }
    fn is_applicable(&self, ctx: &PatchContext) -> bool {
        ctx.opts.slim
    }
    fn run(&self, ctx: &mut PatchContext) -> Result<StepOutcome, String> {
        let archive = ctx
            .archive
            .as_deref_mut()
            .ok_or_else(|| "ASAR archive is not open for index-html step".to_string())?;
        if let Some(bytes) = archive.read_file_if_exists("dist/index.html")? {
            let src = String::from_utf8_lossy(&bytes);
            let (patched, n) = patcher::patch_index_html_slim(&src, ctx.opts);
            if n > 0 {
                ctx.overrides
                    .push(("dist/index.html".to_string(), patched.into_bytes()));
                return Ok(StepOutcome::Applied(vec![format!(
                    "[OK] Patched dist/index.html (removed {n} ES5 nomodule script tags)"
                )]));
            }
        }
        Ok(StepOutcome::Skipped("no-changes"))
    }
}

struct RendererBundlesStep;

impl PatchStep for RendererBundlesStep {
    fn id(&self) -> &'static str {
        "renderer"
    }
    fn description(&self) -> &'static str {
        "Patch renderer bundles (mute TGC.log, profile/friends cache, VK dual-token)"
    }
    fn phase(&self) -> StepPhase {
        StepPhase::Asar
    }
    fn run(&self, ctx: &mut PatchContext) -> Result<StepOutcome, String> {
        let archive = ctx
            .archive
            .as_deref_mut()
            .ok_or_else(|| "ASAR archive is not open for renderer step".to_string())?;
        let pruned = &ctx.pruned;
        let bundles = archive.find_files_matching(|p| {
            p.starts_with("dist/main-es") && p.ends_with(".js") && !pruned.contains(p)
        });
        let mut lines = Vec::new();
        for bundle_path in bundles {
            if let Ok(b) = archive.read_file(&bundle_path) {
                let src = String::from_utf8_lossy(&b);
                let (patched, st) = patcher::patch_renderer_bundle(&src, ctx.opts);
                if st.log_muted
                    || st.self_profile_cached
                    || st.friends_cached
                    || st.vk_friends_token
                    || st.wmode_opaque
                {
                    ctx.overrides
                        .push((bundle_path.clone(), patched.into_bytes()));
                    let mut tags = Vec::new();
                    if st.log_muted {
                        tags.push("mute TGC.log".to_string());
                    }
                    if st.self_profile_cached {
                        tags.push("self-profile local".to_string());
                    }
                    if st.friends_cached {
                        tags.push("friends 2m cache".to_string());
                    }
                    if st.vk_friends_token {
                        tags.push("vk dual-token friends".to_string());
                    }
                    if st.wmode_opaque {
                        tags.push("wmode=opaque".to_string());
                    }
                    lines.push(format!("[OK] Patched {bundle_path} ({})", tags.join(", ")));
                }
            }
        }
        if lines.is_empty() {
            Ok(StepOutcome::Skipped("no-changes"))
        } else {
            Ok(StepOutcome::Applied(lines))
        }
    }
}

// ============================================================================
// System Phase Steps
// ============================================================================

struct MmsCfgStep;

impl PatchStep for MmsCfgStep {
    fn id(&self) -> &'static str {
        "mms"
    }
    fn description(&self) -> &'static str {
        "Update Pepper Flash mms.cfg"
    }
    fn phase(&self) -> StepPhase {
        StepPhase::System
    }
    fn run(&self, ctx: &mut PatchContext) -> Result<StepOutcome, String> {
        let mut lines = Vec::new();
        platform::apply_mms_cfg(
            !ctx.opts.no_gc_tuning,
            &ctx.opts.dev_mms_drop,
            &ctx.opts.dev_mms_set,
            &mut |s| lines.push(s.to_string()),
        );
        if lines.is_empty() {
            Ok(StepOutcome::Skipped("no-changes"))
        } else {
            Ok(StepOutcome::Applied(lines))
        }
    }
}

struct WindowsGpuPrefStep;

impl PatchStep for WindowsGpuPrefStep {
    fn id(&self) -> &'static str {
        "gpu-pref"
    }
    fn description(&self) -> &'static str {
        "Set Windows DirectX High Performance GPU preference"
    }
    fn phase(&self) -> StepPhase {
        StepPhase::System
    }
    fn is_applicable(&self, _ctx: &PatchContext) -> bool {
        cfg!(target_os = "windows")
    }
    fn run(&self, ctx: &mut PatchContext) -> Result<StepOutcome, String> {
        let mut lines = Vec::new();
        platform::apply_windows_gpu_pref(ctx.asar_path, &mut |s| lines.push(s.to_string()));
        if lines.is_empty() {
            Ok(StepOutcome::Skipped("no-changes"))
        } else {
            Ok(StepOutcome::Applied(lines))
        }
    }
}

struct MacosResignStep;

impl PatchStep for MacosResignStep {
    fn id(&self) -> &'static str {
        "macos-resign"
    }
    fn description(&self) -> &'static str {
        "Ad-hoc re-sign macOS .app bundle"
    }
    fn phase(&self) -> StepPhase {
        StepPhase::System
    }
    fn is_applicable(&self, _ctx: &PatchContext) -> bool {
        cfg!(target_os = "macos")
    }
    fn run(&self, ctx: &mut PatchContext) -> Result<StepOutcome, String> {
        let mut lines = Vec::new();
        platform::resign_macos_bundle(ctx.asar_path, &mut |s| lines.push(s.to_string()));
        if lines.is_empty() {
            Ok(StepOutcome::Skipped("no-changes"))
        } else {
            Ok(StepOutcome::Applied(lines))
        }
    }
}

struct ShortcutStep;

impl PatchStep for ShortcutStep {
    fn id(&self) -> &'static str {
        "shortcut"
    }
    fn description(&self) -> &'static str {
        "Create direct Avataria shortcut"
    }
    fn phase(&self) -> StepPhase {
        StepPhase::System
    }
    fn is_applicable(&self, ctx: &PatchContext) -> bool {
        ctx.make_shortcut
    }
    fn run(&self, ctx: &mut PatchContext) -> Result<StepOutcome, String> {
        let p = platform::create_direct_shortcut(ctx.asar_path)?;
        Ok(StepOutcome::Applied(vec![format!(
            "[OK] Created direct shortcut: {}",
            p.display()
        )]))
    }
}

pub static ALL_STEPS: &[&dyn PatchStep] = &[
    &MainJsStep,
    &IpcControllerStep,
    &UpdateHandlerStep,
    &BigBrotherStep,
    &HttpServiceStep,
    &LoggerStep,
    &SlimPruneStep,
    &IndexHtmlSlimStep,
    &RendererBundlesStep,
    &MmsCfgStep,
    &WindowsGpuPrefStep,
    &MacosResignStep,
    &ShortcutStep,
];

#[cfg(test)]
mod tests {
    use super::*;

    struct MockStep {
        id: &'static str,
        phase: StepPhase,
        applicable: bool,
        lines: &'static [&'static str],
    }

    impl PatchStep for MockStep {
        fn id(&self) -> &'static str {
            self.id
        }
        fn description(&self) -> &'static str {
            self.id
        }
        fn phase(&self) -> StepPhase {
            self.phase
        }
        fn is_applicable(&self, _ctx: &PatchContext) -> bool {
            self.applicable
        }
        fn run(&self, _ctx: &mut PatchContext) -> Result<StepOutcome, String> {
            Ok(StepOutcome::Applied(
                self.lines.iter().map(|s| (*s).to_string()).collect(),
            ))
        }
    }

    #[test]
    fn all_steps_have_unique_ids_and_valid_order() {
        let mut seen = BTreeSet::new();
        let mut has_asar = false;
        let mut has_system = false;
        let mut slim_idx = None;
        let mut renderer_idx = None;
        for (i, step) in ALL_STEPS.iter().enumerate() {
            assert!(!step.id().is_empty());
            assert!(
                !step.description().is_empty(),
                "step {} missing description",
                step.id()
            );
            assert!(
                seen.insert(step.id()),
                "duplicate step id: {}",
                step.id()
            );
            match step.phase() {
                StepPhase::Asar => has_asar = true,
                StepPhase::System => has_system = true,
            }
            if step.id() == "slim-prune" {
                slim_idx = Some(i);
            }
            if step.id() == "renderer" {
                renderer_idx = Some(i);
            }
        }
        assert!(has_asar && has_system);
        assert!(slim_idx.unwrap() < renderer_idx.unwrap());
    }

    #[test]
    fn run_phase_handles_skip_inapplicable_and_logging() {
        static S1: MockStep = MockStep {
            id: "skip-me",
            phase: StepPhase::System,
            applicable: true,
            lines: &["should not log"],
        };
        static S2: MockStep = MockStep {
            id: "not-app",
            phase: StepPhase::System,
            applicable: false,
            lines: &["should not log"],
        };
        static S3: MockStep = MockStep {
            id: "apply-me",
            phase: StepPhase::System,
            applicable: true,
            lines: &["[OK] applied mock"],
        };
        static S4: MockStep = MockStep {
            id: "other-phase",
            phase: StepPhase::Asar,
            applicable: true,
            lines: &["wrong phase"],
        };
        let steps: &[&dyn PatchStep] = &[&S1, &S2, &S3, &S4];
        let mut opts = PatchOptions::default();
        opts.dev_skip.push("skip-me".to_string());
        let mut ctx = PatchContext {
            asar_path: Path::new("app.asar"),
            archive: None,
            opts: &opts,
            recorded_args: &[],
            make_shortcut: false,
            overrides: Vec::new(),
            pruned: BTreeSet::new(),
        };
        let mut logged = Vec::new();
        let reports =
            run_phase(steps, StepPhase::System, &mut ctx, &mut |l| {
                logged.push(l.to_string())
            })
            .expect("run_phase");
        assert_eq!(reports.len(), 3);
        assert_eq!(reports[0].outcome, StepOutcome::Skipped("dev-skip"));
        assert_eq!(reports[1].outcome, StepOutcome::Skipped("not-applicable"));
        assert_eq!(
            reports[2].outcome,
            StepOutcome::Applied(vec!["[OK] applied mock".to_string()])
        );
        assert_eq!(logged, vec!["[OK] applied mock"]);
    }
}
