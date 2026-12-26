use std::env;
use std::fs;
use std::path::{Path, PathBuf};

const MMS_MARKER: &str = "# tgc-turbo-patch";

/// Verified settings present in Adobe Pepper Flash 32.0.0.169 (`pepflashplayer.dll`) parser table:
/// - `AutoUpdateDisable=1`: skip update checks
/// - `AssetCacheSize=0`: disable redundant Flash AssetCache (SwfFastCache handles caching)
/// - `CacheSizeBindings=0`: unlimited TraitsBindings QCache (`0` -> `0xFFFFFFFF` in `QCache::resize`, default 32)
/// - `CacheSizeMetadata=0`: unlimited Metadata QCache (`0` -> `0xFFFFFFFF` in `QCache::resize`, default 1)
/// - `GCOption=-load=2.5,25,2.0,100,1.75,300,1.5`: relax MMgc load multiplier on large heaps (default drops to 1.125x >300MB)
/// - `GCOption=-loadCeiling=1.25`: allow 1.25x headroom above table factor (default 1.15)
/// - `GCOption=-gcwork=0.10`: react earlier when GC CPU share rises (default 0.25)
/// - `FullFramerateWhenInvisible=1`: keep ENTER_FRAME/socket alive on Alt-Tab
/// - `ScriptStuckTimeout=60`: avoid Error #1502 on heavy rooms/GC pauses (default 15s)
/// - `TimerJitterMicroseconds=0` / `EventJitterMicroseconds=0`: disable 100us Spectre jitter
/// - `AS3Hardening=0`: remove JIT constant-blinding overhead
/// - `AS3OSR=4`: engage on-stack-replacement JIT sooner on hot UI loops
const MMS_CFG_CONTENT: &str = "\
# tgc-turbo-patch v0.3.0\r\n\
AutoUpdateDisable=1\r\n\
AssetCacheSize=0\r\n\
CacheSizeBindings=0\r\n\
CacheSizeMetadata=0\r\n\
GCOption=-load=2.5,25,2.0,100,1.75,300,1.5\r\n\
GCOption=-loadCeiling=1.25\r\n\
GCOption=-gcwork=0.10\r\n\
FullFramerateWhenInvisible=1\r\n\
ScriptStuckTimeout=60\r\n\
TimerJitterMicroseconds=0\r\n\
EventJitterMicroseconds=0\r\n\
AS3Hardening=0\r\n\
AS3OSR=4\r\n";

pub fn default_asar_path() -> Option<PathBuf> {
    #[cfg(target_os = "windows")]
    {
        if let Ok(local) = env::var("LOCALAPPDATA") {
            let p = PathBuf::from(local)
                .join("Programs")
                .join("Tortuga Game Club")
                .join("resources")
                .join("app.asar");
            if p.is_file() {
                return Some(p);
            }
        }
        for env_key in ["ProgramFiles", "ProgramFiles(x86)"] {
            if let Ok(base) = env::var(env_key) {
                let p = PathBuf::from(base)
                    .join("Tortuga Game Club")
                    .join("resources")
                    .join("app.asar");
                if p.is_file() {
                    return Some(p);
                }
            }
        }
    }
    #[cfg(target_os = "macos")]
    {
        let p = PathBuf::from("/Applications/Tortuga Game Club.app/Contents/Resources/app.asar");
        if p.is_file() {
            return Some(p);
        }
        if let Ok(home) = env::var("HOME") {
            let p = PathBuf::from(home)
                .join("Applications/Tortuga Game Club.app/Contents/Resources/app.asar");
            if p.is_file() {
                return Some(p);
            }
        }
    }
    #[cfg(target_os = "linux")]
    {
        for base in [
            "/opt/Tortuga Game Club",
            "/usr/lib/tortuga-game-club",
            "/opt/tortuga-game-club",
        ] {
            let p = PathBuf::from(base).join("resources").join("app.asar");
            if p.is_file() {
                return Some(p);
            }
        }
    }
    None
}

pub fn executable_for_asar(asar_path: &Path) -> Option<PathBuf> {
    // <install>/resources/app.asar -> <install>/<exe>
    let resources_dir = asar_path.parent()?;
    let install_dir = resources_dir.parent()?;

    #[cfg(target_os = "windows")]
    {
        let exe = install_dir.join("Tortuga Game Club.exe");
        if exe.is_file() {
            return Some(exe);
        }
    }
    #[cfg(target_os = "macos")]
    {
        let exe = install_dir.join("MacOS").join("Tortuga Game Club");
        if exe.is_file() {
            return Some(exe);
        }
    }
    #[cfg(target_os = "linux")]
    {
        for name in ["tortuga-game-club", "Tortuga Game Club"] {
            let exe = install_dir.join(name);
            if exe.is_file() {
                return Some(exe);
            }
        }
    }
    None
}

pub fn user_data_dir() -> Option<PathBuf> {
    #[cfg(target_os = "windows")]
    {
        env::var("APPDATA")
            .ok()
            .map(|a| PathBuf::from(a).join("Tortuga Game Club"))
    }
    #[cfg(target_os = "macos")]
    {
        env::var("HOME").ok().map(|h| {
            PathBuf::from(h)
                .join("Library")
                .join("Application Support")
                .join("Tortuga Game Club")
        })
    }
    #[cfg(target_os = "linux")]
    {
        env::var("XDG_CONFIG_HOME")
            .ok()
            .map(PathBuf::from)
            .or_else(|| {
                env::var("HOME")
                    .ok()
                    .map(|h| PathBuf::from(h).join(".config"))
            })
            .map(|b| b.join("Tortuga Game Club"))
    }
}

pub fn mms_cfg_path() -> Option<PathBuf> {
    user_data_dir().map(|d| {
        d.join("Pepper Data")
            .join("Shockwave Flash")
            .join("System")
            .join("mms.cfg")
    })
}

pub fn cache_dir() -> Option<PathBuf> {
    user_data_dir().map(|d| d.join("SwfFastCache"))
}

pub fn apply_mms_cfg() {
    let Some(path) = mms_cfg_path() else {
        return;
    };
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let bak = path.with_extension("cfg.bak");
    if path.is_file() && !bak.is_file() {
        if let Ok(existing) = fs::read_to_string(&path) {
            if !existing.contains(MMS_MARKER) {
                let _ = fs::copy(&path, &bak);
                println!("[OK] Backed up existing mms.cfg -> {}", bak.display());
            }
        }
    }
    if fs::write(&path, MMS_CFG_CONTENT).is_ok() {
        println!(
            "[OK] mms.cfg updated (AVM2 CacheSizeBindings=0, Metadata=0, MMgc tuned, Jitter=0, AS3Hardening=0, AS3OSR=4, Timeout=60)"
        );
    }
}

pub fn restore_mms_cfg() {
    let Some(path) = mms_cfg_path() else {
        return;
    };
    let bak = path.with_extension("cfg.bak");
    if bak.is_file() {
        if fs::rename(&bak, &path).is_ok() {
            println!("[OK] Restored original mms.cfg from {}", bak.display());
        }
    } else if path.is_file() {
        let _ = fs::remove_file(&path);
        println!("[OK] Removed mms.cfg: {}", path.display());
    }
}

#[cfg(target_os = "windows")]
pub fn apply_windows_gpu_pref(asar_path: &Path) {
    use std::process::Command;
    let Some(exe) = executable_for_asar(asar_path) else {
        return;
    };
    let status = Command::new("reg")
        .args([
            "add",
            r"HKCU\Software\Microsoft\DirectX\UserGpuPreferences",
            "/v",
            &exe.to_string_lossy(),
            "/t",
            "REG_SZ",
            "/d",
            "GpuPreference=2;",
            "/f",
        ])
        .status();
    if status.map(|s| s.success()).unwrap_or(false) {
        println!("[OK] Windows DirectX High Performance GPU preference set.");
    }
}

#[cfg(not(target_os = "windows"))]
pub fn apply_windows_gpu_pref(_asar_path: &Path) {}

#[cfg(target_os = "windows")]
pub fn restore_windows_gpu_pref(asar_path: &Path) {
    use std::process::Command;
    let Some(exe) = executable_for_asar(asar_path) else {
        return;
    };
    let _ = Command::new("reg")
        .args([
            "delete",
            r"HKCU\Software\Microsoft\DirectX\UserGpuPreferences",
            "/v",
            &exe.to_string_lossy(),
            "/f",
        ])
        .status();
    println!("[OK] Windows DirectX GPU preference removed.");
}

#[cfg(not(target_os = "windows"))]
pub fn restore_windows_gpu_pref(_asar_path: &Path) {}

/// Re-signs the macOS `.app` bundle ad-hoc after modifying `app.asar` so Gatekeeper does not
/// report the app as damaged.
#[cfg(target_os = "macos")]
pub fn resign_macos_bundle(asar_path: &Path) {
    use std::process::Command;
    let mut cur = asar_path.parent();
    while let Some(dir) = cur {
        if dir.extension().and_then(|e| e.to_str()) == Some("app") {
            let status = Command::new("codesign")
                .args(["--force", "--deep", "--sign", "-", &dir.to_string_lossy()])
                .status();
            if status.map(|s| s.success()).unwrap_or(false) {
                println!("[OK] Re-signed macOS bundle (ad-hoc): {}", dir.display());
            } else {
                eprintln!(
                    "[WARN] codesign failed for {}. If macOS blocks launch, run: xattr -cr \"{}\"",
                    dir.display(),
                    dir.display()
                );
            }
            return;
        }
        cur = dir.parent();
    }
}

#[cfg(not(target_os = "macos"))]
pub fn resign_macos_bundle(_asar_path: &Path) {}

pub fn create_direct_shortcut(asar_path: &Path) -> Result<PathBuf, String> {
    let exe = executable_for_asar(asar_path).ok_or_else(|| {
        "Could not locate Tortuga Game Club executable next to app.asar".to_string()
    })?;
    let icon_path = asar_path.parent().map(|r| {
        r.join("app.asar.unpacked")
            .join("icons")
            .join("Avataria.ico")
    });

    #[cfg(target_os = "windows")]
    {
        use std::process::Command;
        let desktop = env::var("USERPROFILE")
            .map(|u| PathBuf::from(u).join("Desktop"))
            .map_err(|_| "Could not resolve Desktop directory".to_string())?;
        let lnk = desktop.join("Аватария Turbo (Direct).lnk");
        let work_dir = exe.parent().unwrap_or_else(|| Path::new("."));
        let icon_str = icon_path
            .as_ref()
            .filter(|p| p.is_file())
            .unwrap_or(&exe)
            .to_string_lossy()
            .replace('\'', "''");
        let ps = format!(
            "$ws = New-Object -ComObject WScript.Shell; \
             $s = $ws.CreateShortcut('{lnk}'); \
             $s.TargetPath = '{exe}'; \
             $s.Arguments = 'app=1'; \
             $s.WorkingDirectory = '{wd}'; \
             $s.IconLocation = '{icon},0'; \
             $s.Save()",
            lnk = lnk.to_string_lossy().replace('\'', "''"),
            exe = exe.to_string_lossy().replace('\'', "''"),
            wd = work_dir.to_string_lossy().replace('\'', "''"),
            icon = icon_str,
        );
        let status = Command::new("powershell")
            .args(["-NoProfile", "-Command", &ps])
            .status()
            .map_err(|e| format!("Failed to invoke PowerShell: {e}"))?;
        if !status.success() {
            return Err("PowerShell shortcut creation failed".to_string());
        }
        Ok(lnk)
    }

    #[cfg(target_os = "macos")]
    {
        let _ = icon_path;
        let home = env::var("HOME").map_err(|_| "Could not resolve HOME".to_string())?;
        let path = PathBuf::from(home).join("Desktop/Avataria Direct.command");
        let script = format!("#!/bin/bash\n\"{}\" app=1 &\n", exe.display());
        fs::write(&path, script).map_err(|e| format!("Failed to write shortcut: {e}"))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(&path, fs::Permissions::from_mode(0o755));
        }
        Ok(path)
    }

    #[cfg(target_os = "linux")]
    {
        let _ = icon_path;
        let home = env::var("HOME").map_err(|_| "Could not resolve HOME".to_string())?;
        let path = PathBuf::from(home).join("Desktop/avataria-direct.desktop");
        let desktop_entry = format!(
            "[Desktop Entry]\nType=Application\nName=Avataria Direct (TGC)\nExec=\"{}\" app=1\nTerminal=false\nCategories=Game;\n",
            exe.display()
        );
        fs::write(&path, desktop_entry).map_err(|e| format!("Failed to write .desktop: {e}"))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(&path, fs::Permissions::from_mode(0o755));
        }
        Ok(path)
    }
}

/// Returns true if the current Windows process is the sole owner of its console window
/// (meaning the user likely double-clicked the `.exe` in Explorer).
#[cfg(target_os = "windows")]
pub fn should_pause_on_exit() -> bool {
    extern "system" {
        fn GetConsoleProcessList(list: *mut u32, count: u32) -> u32;
    }
    let mut pids = [0u32; 4];
    let n = unsafe { GetConsoleProcessList(pids.as_mut_ptr(), 4) };
    n == 1
}

#[cfg(not(target_os = "windows"))]
pub fn should_pause_on_exit() -> bool {
    false
}

fn tgc_is_running(exe: &Path) -> bool {
    use std::process::Command;
    #[cfg(target_os = "windows")]
    {
        let Some(name) = exe.file_name().and_then(|n| n.to_str()) else {
            return false;
        };
        let mut cmd = Command::new("tasklist");
        cmd.args(["/FI", &format!("IMAGENAME eq {name}"), "/NH"]);
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000);
        }
        match cmd.output() {
            Ok(o) => String::from_utf8_lossy(&o.stdout)
                .to_lowercase()
                .contains(&name.to_lowercase()),
            Err(_) => false,
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        Command::new("pgrep")
            .args(["-f", &exe.to_string_lossy()])
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false)
    }
}

/// Closes a running Tortuga Game Club (all of its processes). Returns true if it was running.
pub fn close_tgc(asar_path: &Path) -> bool {
    use std::process::Command;
    let Some(exe) = executable_for_asar(asar_path) else {
        return false;
    };
    if !tgc_is_running(&exe) {
        return false;
    }
    println!("[INFO] Tortuga Game Club is running — closing it...");
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        if let Some(name) = exe.file_name().and_then(|n| n.to_str()) {
            let _ = Command::new("taskkill")
                .args(["/F", "/T", "/IM", name])
                .creation_flags(0x0800_0000)
                .output();
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = Command::new("pkill")
            .args(["-f", &exe.to_string_lossy()])
            .output();
    }
    for _ in 0..40 {
        if !tgc_is_running(&exe) {
            println!("[OK] Tortuga Game Club closed");
            std::thread::sleep(std::time::Duration::from_millis(500));
            return true;
        }
        std::thread::sleep(std::time::Duration::from_millis(250));
    }
    println!("[WARN] Tortuga Game Club may still be running");
    true
}
