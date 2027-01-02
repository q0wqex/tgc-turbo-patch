use crate::options::{PatchOptions, ALL_NOTIF_CATS, INFO_ONLY_NOTIF_CATS};
use crate::pipeline::{self, StatusReport};
use crate::{platform, updater, VERSION};
use std::path::PathBuf;

pub struct CliRequest {
    pub asar_arg: Option<PathBuf>,
    pub restore: bool,
    pub clear_cache: bool,
    pub show_status: bool,
    pub make_shortcut: bool,
    pub check_update: bool,
    pub do_update: bool,
    pub show_help: bool,
    pub patch_flag_seen: bool,
    pub opts: PatchOptions,
}

pub fn print_help() {
    println!("tgc-patch v{VERSION} — Optimizations & fixes for Tortuga Game Club");
    println!();
    println!("USAGE:");
    println!("  tgc-patch [OPTIONS]");
    println!();
    println!("By default, --cli (-cli) applies ALL recommended optimizations.");
    println!("Pass --no-<feature> (or -no-<feature>) to exclude specific ones.");
    println!();
    println!("MODES:");
    println!("  --tui, --gui           Open interactive terminal interface (default with no args)");
    println!("  --cli, -cli            Apply recommended patch in terminal");
    println!("  --status               Show current patch status and cache stats");
    println!("  --restore              Restore original app.asar from app.asar.bak and revert tweaks");
    println!("  --clear-cache          Remove SwfFastCache folder");
    println!("  --shortcut             Create a direct Avataria desktop shortcut (app=1)");
    println!("  --check-update         Check GitHub Releases for a newer version");
    println!("  --update               Download and install the latest version from GitHub");
    println!("  --asar <PATH>          Custom path to Tortuga Game Club app.asar");
    println!("  -h, --help             Show this help");
    println!();
    println!("DISABLE OPTIONS (all enabled by default):");
    println!("  --no-slim              Do not strip unused dev node_modules & ES5 bundles");
    println!("  --no-close-tgc         Do not automatically close running Tortuga Game Club");
    println!("  --no-http2             Use HTTP/1.1 keep-alive instead of HTTP/2 multiplexing");
    println!("  --no-auto-priority     Disable automatic Flash / GPU process priority boost");
    println!("  --no-gc-tuning         Do not write Flash GCOption lines to mms.cfg (stock GC)");
    println!("  Developer (TUI: press ` or ё to open the Dev tab):");
    println!("  --dev-skip=ID1,ID2     Skip patch stages (mms,gpu-pref,gpu-switches,cache-v2,ipc,updater-js,bigbrother,");
    println!("                         http-service,logger,index-html,renderer-log,renderer-selfprofile,renderer-friends,");
    println!("                         breakpad-logging,gpu-raster,gpu-occlusion,swf-disk-cache,abc-mem-caches,");
    println!("                         abc-world-gc,abc-world-lag,abc-no-water-ripple)");
    println!("  --dev-strip-layer-blend Strip PlaceObject3 blendMode=layer in /swf/ (experimental)");
    println!("  --dev-wmode-opaque     Use wmode=opaque instead of transparent (experimental)");
    println!("  --dev-mms-drop=K1,K2   Omit these mms.cfg keys (e.g. CacheSizeBindings,CacheSizeMetadata,AS3OSR)");
    println!("  --dev-mms-set=K=V      Add/override an mms.cfg line (repeatable), e.g. GCOption=-memlimit=1500");
    println!("  --no-hide-launcher     Keep launcher window visible during gameplay");
    println!("  --no-quiet-updater     Keep 6-minute background auto-updater polling");
    println!("  --no-dpi               Do not force device-scale-factor=1");
    println!("  --no-vk-friends-token  Do not add separate VK friends token fix");
    println!("  --no-lite-drones       Keep full VipDrone.swf animations (disable lite drones)");
    println!("  --no-fix-swf-timers    Disable SWF setTimeout leak, fork-bomb & avatar cache (100->6) fixes");
    println!();
    println!("OPTIONAL (disabled by default):");
    println!("  --hide-info-notifs     Alias: hide info-only notification categories");
    println!("  --mute-notifs <LIST>   Comma-separated categories to mute (login,request_sent,invite_result,");
    println!("                         friend_help,gifts,shop,fortune_jackpot,events_created,vip,clan,");
    println!("                         social_status,mail_gifts,activities,fun_pranks,pets,rent,craft,");
    println!("                         fireworks,events_info,moderation,snowballs,rate_limit,misc)");
    println!("  --editable-transfer    Allow typing numbers directly in resource transfer fields");
    println!("  --bridge               Enable local bridge for external tools (tgc-clicker) via tgc-bridge.json");
    println!();
    println!("LEGACY ALIASES:");
    println!("  --slim, --close-tgc, --vk-friends-token, --keep-dpi, --keep-wmode,");
    println!("  --no-wmode (no-op, transparent is default), --keep-launcher, --keep-updater");
}

/// CLI options of this run that describe the applied patch set (stored in main.js).
pub fn recorded_args(args: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    let mut it = args.iter().skip(1);
    while let Some(a) = it.next() {
        match a.as_str() {
            "--asar" | "-asar" => {
                it.next();
            }
            "--cli" | "-cli" | "--tui" | "-tui" | "--gui" | "-gui" | "--shortcut" | "-shortcut" => {}
            _ => out.push(a.clone()),
        }
    }
    out
}

pub fn parse_args(args: &[String]) -> CliRequest {
    let mut req = CliRequest {
        asar_arg: None,
        restore: false,
        clear_cache: false,
        show_status: false,
        make_shortcut: false,
        check_update: false,
        do_update: false,
        show_help: false,
        patch_flag_seen: false,
        opts: PatchOptions::default(),
    };

    let mut i = 1;
    while i < args.len() {
        let raw = args[i].as_str();
        let norm = raw
            .strip_prefix("--")
            .or_else(|| raw.strip_prefix('-'))
            .unwrap_or(raw);
        match norm {
            "restore" => req.restore = true,
            "clear-cache" => req.clear_cache = true,
            "status" => req.show_status = true,
            "shortcut" => req.make_shortcut = true,
            "check-update" => req.check_update = true,
            "update" => req.do_update = true,
            "cli" => req.patch_flag_seen = true,
            "tui" | "gui" => {}
            // Opt-out flags (both `--no-*` and `-no-*`, plus legacy `--keep-*` aliases)
            "no-slim" => {
                req.opts.slim = false;
                req.patch_flag_seen = true;
            }
            "no-close-tgc" => req.opts.close_tgc = false,
            "no-dpi" | "keep-dpi" => {
                req.opts.keep_dpi = true;
                req.patch_flag_seen = true;
            }
            "no-wmode" | "keep-wmode" => {
                // No-op: wmode="transparent" is now always preserved (wmode="direct" leaks GPU memory).
                req.patch_flag_seen = true;
            }
            "no-hide-launcher" | "keep-launcher" => {
                req.opts.keep_launcher = true;
                req.patch_flag_seen = true;
            }
            "no-quiet-updater" | "keep-updater" => {
                req.opts.keep_updater = true;
                req.patch_flag_seen = true;
            }
            "no-http2" => {
                req.opts.no_http2 = true;
                req.patch_flag_seen = true;
            }
            "no-gc-tuning" => {
                req.opts.no_gc_tuning = true;
                req.patch_flag_seen = true;
            }
            "no-auto-priority" => {
                req.opts.no_auto_priority = true;
                req.patch_flag_seen = true;
            }
            "no-vk-friends-token" => {
                req.opts.vk_friends_token = false;
                req.patch_flag_seen = true;
            }
            "no-lite-drones" => {
                req.opts.no_lite_drones = true;
                req.patch_flag_seen = true;
            }
            "no-fix-swf-timers" => {
                req.opts.no_fix_swf_timers = true;
                req.patch_flag_seen = true;
            }
            "hide-info-notifs" => {
                for cat in INFO_ONLY_NOTIF_CATS {
                    req.opts.mute_notifs.insert((*cat).to_string());
                }
                req.patch_flag_seen = true;
            }
            "no-hide-info-notifs" => {
                req.opts.mute_notifs.clear();
                req.patch_flag_seen = true;
            }
            s if s.starts_with("dev-skip=") => {
                req.opts.dev_skip.extend(
                    s["dev-skip=".len()..]
                        .split(',')
                        .map(|x| x.trim().to_string())
                        .filter(|x| !x.is_empty()),
                );
                req.patch_flag_seen = true;
            }
            s if s.starts_with("dev-mms-drop=") => {
                req.opts.dev_mms_drop.extend(
                    s["dev-mms-drop=".len()..]
                        .split(',')
                        .map(|x| x.trim().to_string())
                        .filter(|x| !x.is_empty()),
                );
                req.patch_flag_seen = true;
            }
            s if s.starts_with("dev-mms-set=") => {
                let v = s["dev-mms-set=".len()..].trim();
                if v.contains('=') {
                    req.opts.dev_mms_set.push(v.to_string());
                }
                req.patch_flag_seen = true;
            }
            s if s.starts_with("mute-notifs=") => {
                req.opts.mute_notifs.clear();
                for part in s["mute-notifs=".len()..].split(',') {
                    let c = part.trim();
                    if ALL_NOTIF_CATS.contains(&c) {
                        req.opts.mute_notifs.insert(c.to_string());
                    } else if !c.is_empty() {
                        eprintln!("[WARN] Unknown notification category ignored: {c}");
                    }
                }
                req.patch_flag_seen = true;
            }
            "mute-notifs" => {
                req.opts.mute_notifs.clear();
                if let Some(val) = args.get(i + 1) {
                    for part in val.split(',') {
                        let c = part.trim();
                        if ALL_NOTIF_CATS.contains(&c) {
                            req.opts.mute_notifs.insert(c.to_string());
                        } else if !c.is_empty() {
                            eprintln!("[WARN] Unknown notification category ignored: {c}");
                        }
                    }
                    i += 1;
                }
                req.patch_flag_seen = true;
            }
            "editable-transfer" => {
                req.opts.editable_transfer = true;
                req.patch_flag_seen = true;
            }
            "no-editable-transfer" => {
                req.opts.editable_transfer = false;
                req.patch_flag_seen = true;
            }
            "bridge" => {
                req.opts.bridge = true;
                req.patch_flag_seen = true;
            }
            "no-bridge" => {
                req.opts.bridge = false;
                req.patch_flag_seen = true;
            }
            "dev-strip-layer-blend" => {
                req.opts.dev_strip_layer_blend = true;
                req.patch_flag_seen = true;
            }
            "no-dev-strip-layer-blend" => {
                req.opts.dev_strip_layer_blend = false;
                req.patch_flag_seen = true;
            }
            "dev-wmode-opaque" => {
                req.opts.dev_wmode_opaque = true;
                req.patch_flag_seen = true;
            }
            "no-dev-wmode-opaque" => {
                req.opts.dev_wmode_opaque = false;
                req.patch_flag_seen = true;
            }
            // Legacy opt-in aliases (kept for backwards compatibility)
            "slim" => {
                req.opts.slim = true;
                req.patch_flag_seen = true;
            }
            "close-tgc" => req.opts.close_tgc = true,
            "vk-friends-token" => {
                req.opts.vk_friends_token = true;
                req.patch_flag_seen = true;
            }
            "asar" => {
                if let Some(p) = args.get(i + 1) {
                    req.asar_arg = Some(PathBuf::from(p));
                    i += 1;
                }
            }
            "h" | "help" => {
                req.show_help = true;
            }
            _ => {
                eprintln!("[WARN] Unknown flag ignored: {raw}");
            }
        }
        i += 1;
    }

    req
}

pub fn print_status(report: &StatusReport) {
    pipeline::emit_status(report, &mut pipeline::stdout_log);
}

pub fn run(args: &[String]) -> Result<(), String> {
    let req = parse_args(args);
    if req.show_help {
        print_help();
        return Ok(());
    }

    if req.check_update {
        match updater::check_for_update()? {
            Some(info) => {
                println!(
                    "[UPDATE] Available: v{} (current: v{}). Run --update to install.",
                    info.version, VERSION
                );
            }
            None => {
                println!("[OK] Already up to date: v{VERSION}");
            }
        }
        return Ok(());
    }

    if req.do_update {
        match updater::perform_update(&mut pipeline::stdout_log)? {
            Some(_) => {}
            None => {
                println!("[OK] Already up to date: v{VERSION}");
            }
        }
        return Ok(());
    }

    if req.clear_cache {
        pipeline::clear_cache(&mut pipeline::stdout_log)?;
        if !req.restore && !req.show_status && !req.make_shortcut && !req.patch_flag_seen {
            return Ok(());
        }
    }

    let asar_path = pipeline::resolve_asar_path(req.asar_arg.as_deref())?;

    if req.show_status {
        let report = pipeline::inspect_status(&asar_path);
        print_status(&report);
        return Ok(());
    }

    if req.make_shortcut && !req.restore && !req.patch_flag_seen && !req.clear_cache {
        let p = platform::create_direct_shortcut(&asar_path)?;
        println!("[OK] Created direct shortcut: {}", p.display());
        return Ok(());
    }

    if req.restore {
        return pipeline::restore_backup(&asar_path, req.opts.close_tgc, &mut pipeline::stdout_log);
    }

    let rec = recorded_args(args);
    pipeline::apply_patch(
        &asar_path,
        &req.opts,
        &rec,
        req.make_shortcut,
        &mut pipeline::stdout_log,
    )
    .map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(items: &[&str]) -> Vec<String> {
        items.iter().map(|x| (*x).to_string()).collect()
    }

    #[test]
    fn parse_defaults_and_opt_outs() {
        let def = parse_args(&s(&["tgc-patch", "--cli"]));
        assert!(def.patch_flag_seen);
        assert!(def.opts.slim);
        assert!(def.opts.close_tgc);
        assert!(!def.opts.no_http2);

        let opt_out = parse_args(&s(&[
            "tgc-patch",
            "--no-slim",
            "-no-http2",
            "--keep-launcher",
            "--no-close-tgc",
            "--editable-transfer",
            "--asar",
            "C:\\foo\\app.asar",
        ]));
        assert!(!opt_out.opts.slim);
        assert!(opt_out.opts.no_http2);
        assert!(opt_out.opts.keep_launcher);
        assert!(!opt_out.opts.close_tgc);
        assert!(opt_out.opts.editable_transfer);
        assert_eq!(opt_out.asar_arg, Some(PathBuf::from("C:\\foo\\app.asar")));
    }

    #[test]
    fn parse_notif_and_dev_flags() {
        let r = parse_args(&s(&[
            "tgc-patch",
            "--hide-info-notifs",
            "--dev-skip=ipc,mms",
            "--dev-mms-drop=AS3OSR",
            "--dev-mms-set=GCOption=-memlimit=1500",
        ]));
        assert_eq!(r.opts.mute_notifs.len(), INFO_ONLY_NOTIF_CATS.len());
        assert_eq!(r.opts.dev_skip, vec!["ipc", "mms"]);
        assert_eq!(r.opts.dev_mms_drop, vec!["AS3OSR"]);
        assert_eq!(r.opts.dev_mms_set, vec!["GCOption=-memlimit=1500"]);

        let r2 = parse_args(&s(&[
            "tgc-patch",
            "--mute-notifs=login,unknown_cat,shop",
            "--no-hide-info-notifs",
        ]));
        assert!(r2.opts.mute_notifs.is_empty());

        let r3 = parse_args(&s(&[
            "tgc-patch",
            "--mute-notifs",
            "login,rate_limit",
            "--dev-strip-layer-blend",
            "--dev-wmode-opaque",
        ]));
        assert!(r3.opts.mute_notifs.contains("login"));
        assert!(r3.opts.mute_notifs.contains("rate_limit"));
        assert_eq!(r3.opts.mute_notifs.len(), 2);
        assert!(r3.opts.dev_strip_layer_blend);
        assert!(r3.opts.dev_wmode_opaque);

        let r4 = parse_args(&s(&[
            "tgc-patch",
            "--dev-strip-layer-blend",
            "--no-dev-strip-layer-blend",
            "--dev-wmode-opaque",
            "--no-dev-wmode-opaque",
        ]));
        assert!(!r4.opts.dev_strip_layer_blend);
        assert!(!r4.opts.dev_wmode_opaque);
    }

    #[test]
    fn recorded_args_strips_mode_and_asar_flags() {
        let rec = recorded_args(&s(&[
            "tgc-patch",
            "--cli",
            "--no-slim",
            "--asar",
            "path/to/app.asar",
            "--shortcut",
            "--editable-transfer",
            "--bridge",
        ]));
        assert_eq!(rec, vec!["--no-slim", "--editable-transfer", "--bridge"]);
    }

    #[test]
    fn parse_bridge_flags() {
        let on = parse_args(&s(&["tgc-patch", "--cli", "--bridge"]));
        assert!(on.patch_flag_seen);
        assert!(on.opts.bridge);

        let off = parse_args(&s(&["tgc-patch", "--cli", "--bridge", "--no-bridge"]));
        assert!(off.patch_flag_seen);
        assert!(!off.opts.bridge);
    }
}
