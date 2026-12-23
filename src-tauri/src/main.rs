#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::env;
use std::fs;
use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};

const EQ_INJECT_NAME: &str = "equicord-inject.exe";
const EQ_DLL_NAME: &str = "equicord.dll";
const EQ_BRANDING_ANSWER: &[u8] = b"y\n";

// Copy Equicord binaries to temp dir at runtime so the EXE is self-contained
fn get_eq_dir() -> Result<PathBuf, String> {
    let temp_dir = env::temp_dir().join("arctic-phoenix-patcher");
    fs::create_dir_all(&temp_dir).map_err(|e| format!("Failed to create temp dir: {}", e))?;

    let inject_path = temp_dir.join(EQ_INJECT_NAME);
    let dll_path = temp_dir.join(EQ_DLL_NAME);

    // Try multiple source locations for the embedded binaries
    let exe_dir = env::current_exe().ok().and_then(|p| p.parent().map(|d| d.to_path_buf()));
    let manifest_dir = env::var("CARGO_MANIFEST_DIR").ok().map(PathBuf::from);

    let mut sources: Vec<PathBuf> = Vec::new();
    if let Some(d) = exe_dir {
        sources.push(d);
    }
    if let Some(m) = manifest_dir {
        sources.push(m.join("bin"));
        sources.push(m);
    }

    for src_dir in sources {
        let src_inject = src_dir.join(EQ_INJECT_NAME);
        let src_dll = src_dir.join(EQ_DLL_NAME);
        if src_inject.is_file() && src_dll.is_file() {
            if !inject_path.is_file() {
                fs::copy(&src_inject, &inject_path).map_err(|e| format!("Failed to copy inject: {}", e))?;
            }
            if !dll_path.is_file() {
                fs::copy(&src_dll, &dll_path).map_err(|e| format!("Failed to copy dll: {}", e))?;
            }
            return Ok(temp_dir);
        }
    }

    Err("Equicord binaries not found next to patcher".to_string())
}

#[derive(serde::Serialize)]
struct PhxInfo {
    installed: bool,
    path: Option<String>,
    paths: Vec<String>,
    equicord_installed: Option<bool>,
}

fn phoenix_dirs(discord_dir: &PathBuf) -> Vec<PathBuf> {
    let mut paths: Vec<PathBuf> = Vec::new();
    if let Ok(entries) = fs::read_dir(discord_dir) {
        for entry in entries.into_iter().flatten() {
            let path = entry.path();
            if !path.is_dir() {
                continue;
            }
            let name = path.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
            if !name.contains("phoenix") {
                continue;
            }
            if path.join("Discord.exe").is_file() || path.join("DiscordDevelopment.exe").is_file() {
                paths.push(path);
            }
        }
    }
    paths
}

#[tauri::command]
fn check_phoenix() -> Result<PhxInfo, String> {
    let local_appdata = env::var("LOCALAPPDATA").map_err(|e| format!("LOCALAPPDATA not set: {}", e))?;
    let discord_dir = PathBuf::from(&local_appdata).join("Discord");
    let discord_dir = discord_dir.canonicalize().unwrap_or(discord_dir.clone());

    let dirs = phoenix_dirs(&discord_dir);

    if dirs.is_empty() {
        return Ok(PhxInfo {
            installed: false,
            path: None,
            paths: Vec::new(),
            equicord_installed: None,
        });
    }

    let mut equicord_installed_flag = false;
    for p in &dirs {
        if p.join("version.dll").is_file() {
            equicord_installed_flag = true;
            break;
        }
    }

    let primary_path = dirs[0].to_string_lossy().to_string();
    let paths: Vec<String> = dirs.iter().map(|p| p.to_string_lossy().to_string()).collect();

    Ok(PhxInfo {
        installed: true,
        path: Some(primary_path),
        paths,
        equicord_installed: Some(equicord_installed_flag),
    })
}

#[derive(serde::Serialize)]
struct InstallResult {
    success: bool,
    message: String,
}

#[tauri::command]
fn install_equicord(phoenix_path: Option<String>) -> Result<InstallResult, String> {
    let phoenix_dir = match phoenix_path {
        Some(p) => {
            let pb = PathBuf::from(&p);
            if !pb.is_dir() {
                return Ok(InstallResult { success: false, message: "Phoenix path does not exist".to_string() });
            }
            pb.canonicalize().map_err(|e| format!("Invalid path: {}", e))?
        }
        None => {
            let local_appdata = env::var("LOCALAPPDATA").map_err(|e| format!("LOCALAPPDATA not set: {}", e))?;
            let discord_dir = PathBuf::from(&local_appdata).join("Discord");
            let dirs = phoenix_dirs(&discord_dir);
            dirs.into_iter().next().ok_or_else(|| "Discord Phoenix not found".to_string())?
        }
    };

    if !phoenix_dir.join("Discord.exe").is_file() && !phoenix_dir.join("DiscordDevelopment.exe").is_file() {
        return Ok(InstallResult { success: false, message: "Discord executable not found in Phoenix directory".to_string() });
    }

    let eq_dir = get_eq_dir()?;
    let inject_exe = eq_dir.join(EQ_INJECT_NAME);
    if !inject_exe.is_file() {
        return Ok(InstallResult { success: false, message: "Equicord binaries not found".to_string() });
    }

    let mut child = Command::new(&inject_exe)
        .arg("--install")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("Failed to run equicord-inject: {}", e))?;

    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(EQ_BRANDING_ANSWER);
        let _ = stdin.flush();
    }

    let output = child.wait_with_output().map_err(|e| format!("Failed to wait on equicord-inject: {}", e))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Ok(InstallResult { success: false, message: format!("Equicord install failed: {}", stderr) });
    }

    Ok(InstallResult { success: true, message: "Equicord applied! Restart Discord Phoenix.".to_string() })
}

#[tauri::command]
fn uninstall_equicord(phoenix_path: Option<String>) -> Result<InstallResult, String> {
    let _phoenix_dir = match phoenix_path {
        Some(p) => {
            let pb = PathBuf::from(&p);
            if !pb.is_dir() {
                return Ok(InstallResult { success: false, message: "Phoenix path does not exist".to_string() });
            }
            pb.canonicalize().map_err(|e| format!("Invalid path: {}", e))?
        }
        None => {
            let local_appdata = env::var("LOCALAPPDATA").map_err(|e| format!("LOCALAPPDATA not set: {}", e))?;
            let discord_dir = PathBuf::from(&local_appdata).join("Discord");
            let dirs = phoenix_dirs(&discord_dir);
            dirs.into_iter().next().ok_or_else(|| "Discord Phoenix not found".to_string())?
        }
    };

    let eq_dir = get_eq_dir()?;
    let inject_exe = eq_dir.join(EQ_INJECT_NAME);
    if !inject_exe.is_file() {
        return Ok(InstallResult { success: false, message: "Equicord binaries not found".to_string() });
    }

    let output = Command::new(&inject_exe).arg("--uninstall").output()
        .map_err(|e| format!("Failed to run equicord-inject --uninstall: {}", e))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Ok(InstallResult { success: false, message: format!("Equicord uninstall failed: {}", stderr) });
    }

    Ok(InstallResult { success: true, message: "Equicord removed! Restart Discord Phoenix.".to_string() })
}

#[tauri::command]
fn repair_equicord(phoenix_path: Option<String>) -> Result<InstallResult, String> {
    let _ = uninstall_equicord(phoenix_path.clone());
    install_equicord(phoenix_path)
}

#[tauri::command]
fn browse_folder() -> Result<Option<String>, String> {
    let fd = rfd::FileDialog::new().set_title("Select Discord Phoenix folder").pick_folder();
    Ok(fd.map(|p| p.to_string_lossy().to_string()))
}

#[tauri::command]
fn launch_phoenix(phoenix_path: Option<String>) -> Result<InstallResult, String> {
    let phoenix_dir = match phoenix_path {
        Some(p) => {
            let pb = PathBuf::from(&p);
            if !pb.is_dir() {
                return Ok(InstallResult { success: false, message: "Phoenix path does not exist".to_string() });
            }
            pb
        }
        None => {
            let local_appdata = env::var("LOCALAPPDATA").map_err(|e| format!("LOCALAPPDATA not set: {}", e))?;
            let discord_dir = PathBuf::from(&local_appdata).join("Discord");
            let dirs = phoenix_dirs(&discord_dir);
            dirs.into_iter().next().ok_or_else(|| "Discord Phoenix not found".to_string())?
        }
    };

    let discord_exe = phoenix_dir.join("Discord.exe");
    let discord_dev_exe = phoenix_dir.join("DiscordDevelopment.exe");
    let exe = if discord_exe.is_file() { discord_exe } else { discord_dev_exe };

    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let mut cmd = Command::new(&exe);
        cmd.creation_flags(0x00000008); // DETACHED_PROCESS
        cmd.spawn().map_err(|e| format!("Failed to launch Discord Phoenix: {}", e))?;
    }
    #[cfg(not(windows))]
    Command::new(&exe).spawn().map_err(|e| format!("Failed to launch Discord Phoenix: {}", e))?;

    Ok(InstallResult { success: true, message: "Discord Phoenix launched successfully!".to_string() })
}

#[derive(serde::Serialize)]
struct SunbirdInfo {
    sunbird_detected: bool,
    sunbird_paths: Vec<String>,
}

fn sunbird_dirs(discord_dir: &PathBuf) -> Vec<PathBuf> {
    let mut paths: Vec<PathBuf> = Vec::new();
    if let Ok(entries) = fs::read_dir(discord_dir) {
        for entry in entries.into_iter().flatten() {
            let path = entry.path();
            if !path.is_dir() {
                continue;
            }
            let name = path.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
            if name.contains("app-") {
                let modules_dir = path.join("modules");
                if let Ok(mod_entries) = fs::read_dir(&modules_dir) {
                    for mod_entry in mod_entries.into_iter().flatten() {
                        let mod_path = mod_entry.path();
                        if !mod_path.is_dir() { continue; }
                        let mod_name = mod_path.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
                        if mod_name.contains("discord_hook-1") {
                            paths.push(mod_path);
                        }
                    }
                }
            }
        }
    }
    paths
}

#[tauri::command]
fn detect_sunbird() -> Result<SunbirdInfo, String> {
    let local_appdata = env::var("LOCALAPPDATA").map_err(|e| format!("LOCALAPPDATA not set: {}", e))?;
    let discord_dir = PathBuf::from(&local_appdata).join("Discord");

    let dirs = sunbird_dirs(&discord_dir);
    let detected = !dirs.is_empty();
    let paths: Vec<String> = dirs.iter().map(|p| p.to_string_lossy().to_string()).collect();

    Ok(SunbirdInfo {
        sunbird_detected: detected,
        sunbird_paths: paths,
    })
}

#[tauri::command]
fn switch_from_sunbird() -> Result<InstallResult, String> {
    let local_appdata = env::var("LOCALAPPDATA").map_err(|e| format!("LOCALAPPDATA not set: {}", e))?;
    let discord_dir = PathBuf::from(&local_appdata).join("Discord");

    let dirs = sunbird_dirs(&discord_dir);
    if dirs.is_empty() {
        return Ok(InstallResult {
            success: false,
            message: "No Sunbird installation found to switch from.".to_string(),
        });
    }

    // Remove all Sunbird hook directories
    for sunbird_dir in &dirs {
        if let Err(e) = fs::remove_dir_all(sunbird_dir) {
            return Ok(InstallResult {
                success: false,
                message: format!("Failed to remove Sunbird hooks at {}: {}", sunbird_dir.display(), e),
            });
        }
    }

    // Then install Equicord into the default phoenix path
    let phoenix_dirs = phoenix_dirs(&discord_dir);
    if phoenix_dirs.is_empty() {
        return Ok(InstallResult {
            success: false,
            message: "Discord Phoenix not found to install Equicord into.".to_string(),
        });
    }

    let phoenix_path = Some(phoenix_dirs[0].to_string_lossy().to_string());
    install_equicord(phoenix_path)
}

fn main() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![
            check_phoenix,
            install_equicord,
            uninstall_equicord,
            repair_equicord,
            browse_folder,
            launch_phoenix,
            detect_sunbird,
            switch_from_sunbird
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
