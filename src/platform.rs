use std::env;
use std::fs;
use std::path::PathBuf;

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
    }
    #[cfg(target_os = "macos")]
    {
        let p = PathBuf::from("/Applications/Tortuga Game Club.app/Contents/Resources/app.asar");
        if p.is_file() {
            return Some(p);
        }
    }
    #[cfg(target_os = "linux")]
    {
        for base in ["/opt/Tortuga Game Club", "/usr/lib/tortuga-game-club"] {
            let p = PathBuf::from(base).join("resources").join("app.asar");
            if p.is_file() {
                return Some(p);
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
    let content = "OverrideGPUValidation=1\r\nAutoUpdateDisable=1\r\nSilentAutoUpdateEnable=0\r\n";
    if fs::write(&path, content).is_ok() {
        println!("[OK] mms.cfg updated: {}", path.display());
    }
}

pub fn restore_mms_cfg() {
    if let Some(path) = mms_cfg_path() {
        if path.is_file() {
            let _ = fs::remove_file(&path);
            println!("[OK] Removed mms.cfg: {}", path.display());
        }
    }
}

#[cfg(target_os = "windows")]
pub fn apply_windows_gpu_pref() {
    use std::process::Command;
    if let Ok(local) = env::var("LOCALAPPDATA") {
        let exe = PathBuf::from(local)
            .join("Programs")
            .join("Tortuga Game Club")
            .join("Tortuga Game Club.exe");
        if exe.is_file() {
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
    }
}

#[cfg(not(target_os = "windows"))]
pub fn apply_windows_gpu_pref() {}

#[cfg(target_os = "windows")]
pub fn restore_windows_gpu_pref() {
    use std::process::Command;
    if let Ok(local) = env::var("LOCALAPPDATA") {
        let exe = PathBuf::from(local)
            .join("Programs")
            .join("Tortuga Game Club")
            .join("Tortuga Game Club.exe");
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
}

#[cfg(not(target_os = "windows"))]
pub fn restore_windows_gpu_pref() {}
