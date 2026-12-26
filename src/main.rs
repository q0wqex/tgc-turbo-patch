mod asar;
mod gui;
mod patcher;
mod platform;

use asar::AsarArchive;
use patcher::PatchOptions;
use std::collections::{BTreeMap, BTreeSet};
use std::env;
use std::fs;
use std::io::{self, BufRead, Write};
use std::path::{Path, PathBuf};

const VERSION: &str = "0.3.0";

fn print_help() {
    println!("tgc-turbo-patch v{VERSION} — Performance patch for Tortuga Game Club");
    println!();
    println!("USAGE:");
    println!("  tgc-turbo-patch [OPTIONS]");
    println!();
    println!("OPTIONS:");
    println!("  --asar <PATH>        Custom path to Tortuga Game Club app.asar");
    println!(
        "  --slim               Strip unused dev node_modules & legacy ES5 bundles from app.asar"
    );
    println!("  --keep-dpi           Do not force device-scale-factor=1");
    println!("  --keep-wmode         Keep wmode=\"transparent\" instead of wmode=\"direct\"");
    println!("  --keep-launcher      Keep launcher window visible during gameplay");
    println!("  --keep-updater       Keep 6-minute auto-updater polling");
    println!("  --no-http2           Use HTTP/1.1 keep-alive instead of HTTP/2 multiplexing");
    println!("  --no-auto-priority   Disable automatic Pepper Plugin / GPU process priority boost");
    println!("  --shortcut           Create a direct Avataria desktop shortcut (app=1)");
    println!("  --close-tgc          Automatically close a running Tortuga Game Club before patching/restoring");
    println!(
        "  --gui                Open the graphical interface (default when run without arguments)"
    );
    println!("  --cli                Run the default patch in the terminal (no GUI)");
    println!("  --status             Show current patch status and cache stats");
    println!(
        "  --restore            Restore original app.asar from app.asar.bak and revert tweaks"
    );
    println!("  --clear-cache        Remove SwfFastCache folder");
    println!("  -h, --help           Show this help");
}

fn dir_stats(dir: &Path) -> (usize, u64) {
    let mut files = 0usize;
    let mut bytes = 0u64;
    let Ok(entries) = fs::read_dir(dir) else {
        return (0, 0);
    };
    for ent in entries.flatten() {
        let p = ent.path();
        if p.is_dir() {
            let (f, b) = dir_stats(&p);
            files += f;
            bytes += b;
        } else if p.is_file() {
            files += 1;
            bytes += ent.metadata().map(|m| m.len()).unwrap_or(0);
        }
    }
    (files, bytes)
}

fn read_tgc_version(archive: &mut AsarArchive) -> String {
    if let Ok(Some(bytes)) = archive.read_file_if_exists("package.json") {
        if let Ok(val) = serde_json::from_slice::<serde_json::Value>(&bytes) {
            if let Some(v) = val.get("version").and_then(|v| v.as_str()) {
                return v.to_string();
            }
        }
    }
    "unknown".to_string()
}

fn print_status(asar_path: &Path) {
    let bak_path = asar_path.with_extension("asar.bak");
    println!("=== tgc-turbo-patch v{VERSION} — Status ===");
    println!("app.asar: {}", asar_path.display());
    if let Ok(size) = fs::metadata(asar_path).map(|m| m.len()) {
        println!("ASAR size: {:.2} MB", size as f64 / 1024.0 / 1024.0);
    }

    match AsarArchive::open(asar_path) {
        Ok(mut ar) => {
            let ver = read_tgc_version(&mut ar);
            let main_js = ar
                .read_file("main.js")
                .map(|b| String::from_utf8_lossy(&b).into_owned())
                .unwrap_or_default();
            let patched = patcher::is_patched_main_js(&main_js);
            println!("TGC version: {ver}");
            println!(
                "Patch state: {}",
                if patched {
                    "PATCHED"
                } else {
                    "ORIGINAL / UNPATCHED"
                }
            );
            if patched {
                let h2 = main_js.contains("TURBO_USE_HTTP2 = true");
                let prio = main_js.contains("TURBO_AUTO_PRIO = true");
                let dpi = main_js.contains("force-device-scale-factor");
                println!("  HTTP/2: {h2} | Auto-priority: {prio} | Scale=1: {dpi}");
            }
        }
        Err(e) => println!("Could not inspect app.asar: {e}"),
    }

    println!(
        "Backup: {}",
        if bak_path.is_file() {
            let sz = fs::metadata(&bak_path).map(|m| m.len()).unwrap_or(0);
            format!(
                "{} ({:.2} MB)",
                bak_path.display(),
                sz as f64 / 1024.0 / 1024.0
            )
        } else {
            "none".to_string()
        }
    );

    if let Some(mms) = platform::mms_cfg_path() {
        println!(
            "mms.cfg: {}",
            if mms.is_file() {
                mms.display().to_string()
            } else {
                "not present".to_string()
            }
        );
    }

    if let Some(cdir) = platform::cache_dir() {
        if cdir.is_dir() {
            let (f, b) = dir_stats(&cdir);
            println!(
                "SwfFastCache: {} ({f} files, {:.2} MB)",
                cdir.display(),
                b as f64 / 1024.0 / 1024.0
            );
        } else {
            println!("SwfFastCache: not created yet");
        }
    }
}

fn pause_if_double_clicked(no_args: bool) {
    if no_args && platform::should_pause_on_exit() {
        print!("\nPress Enter to exit...");
        let _ = io::stdout().flush();
        let mut line = String::new();
        let _ = io::stdin().lock().read_line(&mut line);
    }
}

fn run() -> Result<(), String> {
    let args: Vec<String> = env::args().collect();
    let no_args = args.len() == 1;

    let mut asar_arg: Option<PathBuf> = None;
    let mut restore = false;
    let mut clear_cache = false;
    let mut show_status = false;
    let mut make_shortcut = false;
    let mut keep_dpi = false;
    let mut keep_wmode = false;
    let mut keep_launcher = false;
    let mut keep_updater = false;
    let mut no_http2 = false;
    let mut no_auto_priority = false;
    let mut slim = false;
    let mut close_tgc = false;
    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--restore" => restore = true,
            "--clear-cache" => clear_cache = true,
            "--status" => show_status = true,
            "--shortcut" => make_shortcut = true,
            "--keep-dpi" => keep_dpi = true,
            "--keep-wmode" => keep_wmode = true,
            "--keep-launcher" => keep_launcher = true,
            "--keep-updater" => keep_updater = true,
            "--no-http2" => no_http2 = true,
            "--no-auto-priority" => no_auto_priority = true,
            "--slim" => slim = true,
            "--close-tgc" => close_tgc = true,
            "--gui" | "--cli" => {}
            "--asar" => {
                if let Some(p) = args.get(i + 1) {
                    asar_arg = Some(PathBuf::from(p));
                    i += 1;
                }
            }
            "-h" | "--help" => {
                print_help();
                return Ok(());
            }
            other => {
                eprintln!("[WARN] Unknown flag ignored: {other}");
            }
        }
        i += 1;
    }

    if clear_cache {
        if let Some(cdir) = platform::cache_dir() {
            if cdir.exists() {
                fs::remove_dir_all(&cdir).map_err(|e| format!("Failed to clear cache: {e}"))?;
                println!("[OK] Cleared cache: {}", cdir.display());
            } else {
                println!("[INFO] Cache folder does not exist: {}", cdir.display());
            }
        }
        if !restore && !show_status && !make_shortcut {
            return Ok(());
        }
    }

    let asar_path = match asar_arg.or_else(platform::default_asar_path) {
        Some(p) if p.is_file() => p,
        Some(p) => return Err(format!("app.asar not found: {}", p.display())),
        None => {
            return Err(
                "Could not locate Tortuga Game Club app.asar. Pass --asar <PATH>.".to_string(),
            )
        }
    };

    if show_status {
        print_status(&asar_path);
        return Ok(());
    }

    if make_shortcut && !restore {
        // Allow `--shortcut` standalone without re-patching unless another option is passed.
        let standalone = !slim
            && !keep_dpi
            && !keep_wmode
            && !keep_launcher
            && !keep_updater
            && !no_http2
            && !no_auto_priority
            && !clear_cache;
        if standalone {
            let p = platform::create_direct_shortcut(&asar_path)?;
            println!("[OK] Created direct shortcut: {}", p.display());
            return Ok(());
        }
    }

    let bak_path = asar_path.with_extension("asar.bak");

    if close_tgc {
        platform::close_tgc(&asar_path);
    }

    if restore {
        if !bak_path.is_file() {
            return Err(format!("Backup not found: {}", bak_path.display()));
        }
        AsarArchive::check_writable(&asar_path)?;
        fs::copy(&bak_path, &asar_path).map_err(|e| format!("Failed to restore app.asar: {e}"))?;
        println!(
            "[OK] Restored {} from {}",
            asar_path.display(),
            bak_path.display()
        );
        platform::restore_mms_cfg();
        platform::restore_windows_gpu_pref(&asar_path);
        platform::resign_macos_bundle(&asar_path);
        println!("Done! Tortuga Game Club is back to original.");
        return Ok(());
    }

    println!("=== tgc-turbo-patch v{VERSION} ===");
    println!("Target: {}", asar_path.display());

    // Pre-flight check: make sure Tortuga Game Club isn't locking app.asar before copying.
    AsarArchive::check_writable(&asar_path)?;

    // Anti-downgrade backup check: if current app.asar is unpatched (e.g. after a TGC update),
    // refresh app.asar.bak from the current app.asar instead of rolling back to an older version!
    let current_is_unpatched = match AsarArchive::open(&asar_path) {
        Ok(mut cur_ar) => match cur_ar.read_file("main.js") {
            Ok(b) => !patcher::is_patched_main_js(&String::from_utf8_lossy(&b)),
            Err(_) => false,
        },
        Err(_) => false,
    };

    if !bak_path.is_file() {
        fs::copy(&asar_path, &bak_path)
            .map_err(|e| format!("Failed to create backup {}: {e}", bak_path.display()))?;
        println!("[OK] Backup created: {}", bak_path.display());
    } else if current_is_unpatched {
        let mut cur_ar = AsarArchive::open(&asar_path)?;
        let cur_ver = read_tgc_version(&mut cur_ar);
        fs::copy(&asar_path, &bak_path)
            .map_err(|e| format!("Failed to refresh backup {}: {e}", bak_path.display()))?;
        println!(
            "[INFO] Detected updated/unpatched app.asar (v{cur_ver}) — refreshed app.asar.bak"
        );
    } else {
        println!(
            "[INFO] Re-applying patch cleanly from backup: {}",
            bak_path.display()
        );
    }

    let orig_size = fs::metadata(&bak_path).map(|m| m.len()).unwrap_or(0);
    let mut archive = AsarArchive::open(&bak_path)?;
    let tgc_ver = read_tgc_version(&mut archive);
    println!("[INFO] Tortuga Game Club version: {tgc_ver}");

    let opts = PatchOptions {
        keep_dpi,
        keep_wmode,
        keep_launcher,
        keep_updater,
        no_http2,
        no_auto_priority,
    };

    let mut overrides: BTreeMap<String, Vec<u8>> = BTreeMap::new();

    // 1) Patch main.js
    let main_bytes = archive.read_file("main.js")?;
    let main_src = String::from_utf8_lossy(&main_bytes);
    let patched_main = patcher::patch_main_js(&main_src, &opts)?;
    overrides.insert("main.js".to_string(), patched_main.into_bytes());
    println!(
        "[OK] Patched main.js (Cache v2 [swf/abz/zip/avatars/SWR/ETag]{}{}{} + Chromium85 GPU flags)",
        if no_http2 { " + h1" } else { " + h2" },
        if no_auto_priority { "" } else { " + auto-prio" },
        if keep_dpi { "" } else { " + scale=1" }
    );

    // 2) Patch js/ipc/IpcController.js
    if let Some(bytes) = archive.read_file_if_exists("js/ipc/IpcController.js")? {
        let src = String::from_utf8_lossy(&bytes);
        let (patched, n) = patcher::patch_ipc_controller(&src, &opts);
        if n > 0 {
            overrides.insert("js/ipc/IpcController.js".to_string(), patched.into_bytes());
            println!(
                "[OK] Patched js/ipc/IpcController.js (game bgThrottling=false, skip game FCM, quiet IPC logs{})",
                if keep_launcher {
                    ""
                } else {
                    ", auto-hide launcher"
                }
            );
        }
    }

    // 3) Patch js/system/updateHandler.js
    if let Some(bytes) = archive.read_file_if_exists("js/system/updateHandler.js")? {
        let src = String::from_utf8_lossy(&bytes);
        let (patched, changed) = patcher::patch_update_handler(&src, &opts);
        if changed {
            overrides.insert(
                "js/system/updateHandler.js".to_string(),
                patched.into_bytes(),
            );
            println!("[OK] Patched js/system/updateHandler.js (disabled 6-min update polling)");
        }
    }

    // 4) Patch js/bigBrother/BigBrotherController.js
    if let Some(bytes) = archive.read_file_if_exists("js/bigBrother/BigBrotherController.js")? {
        let src = String::from_utf8_lossy(&bytes);
        let (patched, changed) = patcher::patch_big_brother(&src);
        if changed {
            overrides.insert(
                "js/bigBrother/BigBrotherController.js".to_string(),
                patched.into_bytes(),
            );
            println!(
                "[OK] Patched js/bigBrother/BigBrotherController.js (disabled dead 192.168.3.21 telemetry)"
            );
        }
    }

    // 5) Patch js/net/HttpService.js
    if let Some(bytes) = archive.read_file_if_exists("js/net/HttpService.js")? {
        let src = String::from_utf8_lossy(&bytes);
        let (patched, changed) = patcher::patch_http_service(&src);
        if changed {
            overrides.insert("js/net/HttpService.js".to_string(), patched.into_bytes());
            println!("[OK] Patched js/net/HttpService.js (keepAlive + O(N) Buffer.concat)");
        }
    }

    // 6) Patch js/Logger.js (token redaction)
    if let Some(bytes) = archive.read_file_if_exists("js/Logger.js")? {
        let src = String::from_utf8_lossy(&bytes);
        let (patched, changed) = patcher::patch_logger(&src);
        if changed {
            overrides.insert("js/Logger.js".to_string(), patched.into_bytes());
            println!("[OK] Patched js/Logger.js (redact live tokens in system.log)");
        }
    }

    // 7) Compute optional --slim pruning list
    let pruned: BTreeSet<String> = if slim {
        let p = archive.compute_slim_prune_list();
        if let Some(bytes) = archive.read_file_if_exists("dist/index.html")? {
            let src = String::from_utf8_lossy(&bytes);
            let (patched, n) = patcher::patch_index_html_slim(&src);
            if n > 0 {
                overrides.insert("dist/index.html".to_string(), patched.into_bytes());
                println!("[OK] Patched dist/index.html (removed {n} ES5 nomodule script tags)");
            }
        }
        p
    } else {
        BTreeSet::new()
    };

    // 8) Patch renderer bundles (wmode: direct, mute TGC.log, self-profile & friends cache)
    let bundles = archive.find_files_matching(|p| {
        p.starts_with("dist/main-es") && p.ends_with(".js") && !pruned.contains(p)
    });
    for bundle_path in bundles {
        if let Ok(b) = archive.read_file(&bundle_path) {
            let src = String::from_utf8_lossy(&b);
            let (patched, st) = patcher::patch_renderer_bundle(&src, &opts);
            if st.wmode_hits > 0 || st.log_muted || st.self_profile_cached || st.friends_cached {
                overrides.insert(bundle_path.clone(), patched.into_bytes());
                let mut tags = Vec::new();
                if st.wmode_hits > 0 {
                    tags.push(format!("wmode->direct x{}", st.wmode_hits));
                }
                if st.log_muted {
                    tags.push("mute TGC.log".to_string());
                }
                if st.self_profile_cached {
                    tags.push("self-profile local".to_string());
                }
                if st.friends_cached {
                    tags.push("friends 2m cache".to_string());
                }
                println!("[OK] Patched {bundle_path} ({})", tags.join(", "));
            }
        }
    }

    let stats = archive.repack_with_overrides_and_prune(&overrides, &pruned, &asar_path)?;
    println!(
        "[OK] Wrote {} ({:.2} MB -> {:.2} MB | {} files kept, {} pruned | header {:.2} MB)",
        asar_path.display(),
        orig_size as f64 / 1024.0 / 1024.0,
        stats.bytes_written as f64 / 1024.0 / 1024.0,
        stats.files_kept,
        stats.files_pruned,
        stats.header_json_bytes as f64 / 1024.0 / 1024.0
    );

    platform::apply_mms_cfg();
    platform::apply_windows_gpu_pref(&asar_path);
    platform::resign_macos_bundle(&asar_path);

    if make_shortcut {
        let p = platform::create_direct_shortcut(&asar_path)?;
        println!("[OK] Created direct shortcut: {}", p.display());
    }

    println!();
    println!("Done! Launch Tortuga Game Club normally.");
    println!("Tips: --status (inspect), --slim (shrink app.asar), --shortcut (skip launcher), --restore (undo)");
    let _ = no_args;
    Ok(())
}

#[cfg(windows)]
fn hide_console() {
    extern "system" {
        fn FreeConsole() -> i32;
    }
    unsafe {
        FreeConsole();
    }
}

#[cfg(not(windows))]
fn hide_console() {}

fn gui_available() -> bool {
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        env::var_os("DISPLAY").is_some() || env::var_os("WAYLAND_DISPLAY").is_some()
    }
    #[cfg(not(all(unix, not(target_os = "macos"))))]
    {
        true
    }
}

fn main() {
    let want_gui =
        env::args().skip(1).any(|a| a == "--gui") || (env::args().len() == 1 && gui_available());
    if want_gui {
        hide_console();
        if let Err(e) = gui::run() {
            eprintln!("[ERR] {e}");
            std::process::exit(1);
        }
        return;
    }
    let no_args = env::args().len() == 1;
    let code = match run() {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("[ERR] {e}");
            1
        }
    };
    pause_if_double_clicked(no_args);
    if code != 0 {
        std::process::exit(code);
    }
}
