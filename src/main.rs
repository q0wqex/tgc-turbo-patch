mod asar;
mod patcher;
mod platform;

use asar::AsarArchive;
use patcher::PatchOptions;
use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::path::PathBuf;

fn print_help() {
    println!("tgc-turbo-patch v0.1.1 — Performance patch for Tortuga Game Club");
    println!();
    println!("USAGE:");
    println!("  tgc-turbo-patch [OPTIONS]");
    println!();
    println!("OPTIONS:");
    println!("  --asar <PATH>    Custom path to Tortuga Game Club app.asar");
    println!("  --keep-dpi       Do not force device-scale-factor=1");
    println!("  --keep-wmode     Keep wmode=\"transparent\" instead of wmode=\"direct\"");
    println!("  --restore        Restore original app.asar from app.asar.bak and revert tweaks");
    println!("  --clear-cache    Remove SwfFastCache folder");
    println!("  -h, --help       Show this help");
}

fn main() {
    let args: Vec<String> = env::args().collect();
    let mut asar_arg: Option<PathBuf> = None;
    let mut restore = false;
    let mut clear_cache = false;
    let mut keep_dpi = false;
    let mut keep_wmode = false;

    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--restore" => restore = true,
            "--clear-cache" => clear_cache = true,
            "--keep-dpi" => keep_dpi = true,
            "--keep-wmode" => keep_wmode = true,
            "--asar" => {
                if let Some(p) = args.get(i + 1) {
                    asar_arg = Some(PathBuf::from(p));
                    i += 1;
                }
            }
            "-h" | "--help" => {
                print_help();
                return;
            }
            _ => {}
        }
        i += 1;
    }

    if clear_cache {
        if let Some(cdir) = platform::cache_dir() {
            if cdir.exists() {
                match fs::remove_dir_all(&cdir) {
                    Ok(_) => println!("[OK] Cleared cache: {}", cdir.display()),
                    Err(e) => eprintln!("[ERR] Failed to clear cache: {e}"),
                }
            } else {
                println!("[INFO] Cache folder does not exist: {}", cdir.display());
            }
        }
        if !restore {
            return;
        }
    }

    let asar_path = match asar_arg.or_else(platform::default_asar_path) {
        Some(p) if p.is_file() => p,
        Some(p) => {
            eprintln!("[ERR] app.asar not found: {}", p.display());
            std::process::exit(1);
        }
        None => {
            eprintln!("[ERR] Could not locate Tortuga Game Club app.asar. Pass --asar <PATH>.");
            std::process::exit(1);
        }
    };

    let bak_path = asar_path.with_extension("asar.bak");

    if restore {
        if !bak_path.is_file() {
            eprintln!("[ERR] Backup not found: {}", bak_path.display());
            std::process::exit(1);
        }
        if let Err(e) = fs::copy(&bak_path, &asar_path) {
            eprintln!("[ERR] Failed to restore app.asar: {e}");
            std::process::exit(1);
        }
        println!(
            "[OK] Restored {} from {}",
            asar_path.display(),
            bak_path.display()
        );
        platform::restore_mms_cfg();
        platform::restore_windows_gpu_pref();
        println!("Done! Tortuga Game Club is back to original.");
        return;
    }

    println!("=== tgc-turbo-patch v0.1.1 ===");
    println!("Target: {}", asar_path.display());

    // Always preserve unmodified original in app.asar.bak.
    if !bak_path.is_file() {
        if let Err(e) = fs::copy(&asar_path, &bak_path) {
            eprintln!("[ERR] Failed to create backup {}: {e}", bak_path.display());
            std::process::exit(1);
        }
        println!("[OK] Backup created: {}", bak_path.display());
    } else {
        println!(
            "[INFO] Re-applying patch cleanly from backup: {}",
            bak_path.display()
        );
    }

    let mut archive = match AsarArchive::open(&bak_path) {
        Ok(a) => a,
        Err(e) => {
            eprintln!("[ERR] {e}");
            std::process::exit(1);
        }
    };

    let opts = PatchOptions {
        keep_dpi,
        keep_wmode,
    };

    let mut overrides: BTreeMap<String, Vec<u8>> = BTreeMap::new();

    // Patch main.js
    let main_bytes = match archive.read_file("main.js") {
        Ok(b) => b,
        Err(e) => {
            eprintln!("[ERR] {e}");
            std::process::exit(1);
        }
    };
    let main_src = String::from_utf8_lossy(&main_bytes);
    let patched_main = match patcher::patch_main_js(&main_src, &opts) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("[ERR] {e}");
            std::process::exit(1);
        }
    };
    overrides.insert("main.js".to_string(), patched_main.into_bytes());
    println!(
        "[OK] Patched main.js (SwfFastCache + HTTPS keepAlive + GPU flags{})",
        if keep_dpi { "" } else { " + scale=1" }
    );

    // Patch renderer bundles (wmode: direct)
    let bundles =
        archive.find_files_matching(|p| p.starts_with("dist/main-es") && p.ends_with(".js"));
    let mut wmode_hits = 0usize;
    for bundle_path in bundles {
        if let Ok(b) = archive.read_file(&bundle_path) {
            let src = String::from_utf8_lossy(&b);
            let (patched, n) = patcher::patch_renderer_bundle(&src, &opts);
            if n > 0 {
                overrides.insert(bundle_path.clone(), patched.into_bytes());
                wmode_hits += n;
                println!("[OK] Patched {bundle_path} (wmode -> direct x{n})");
            }
        }
    }
    if !keep_wmode && wmode_hits == 0 {
        println!("[INFO] No wmode:\"transparent\" occurrences found in dist/main-es*.js");
    }

    if let Err(e) = archive.repack_with_overrides(&overrides, &asar_path) {
        eprintln!("[ERR] Failed to write patched app.asar: {e}");
        std::process::exit(1);
    }
    println!("[OK] Wrote patched {}", asar_path.display());

    platform::apply_mms_cfg();
    platform::apply_windows_gpu_pref();

    println!();
    println!("Done! Launch Tortuga Game Club normally.");
    println!("To undo at any time: tgc-turbo-patch --restore");
}
