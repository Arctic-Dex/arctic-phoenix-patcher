#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::env;
use std::fs;
use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};

// Embed Equicord binaries directly into the EXE so it's self-contained
const EQ_INJECT_NAME: &str = "equicord-inject.exe";
const EQ_DLL_NAME: &str = "equicord.dll";
const EQ_BRANDING_ANSWER: &[u8] = b"y\n";

// Read embedded binaries at build time
const EQ_INJECT_BYTES: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/equicord-inject.exe"));
const EQ_DLL_BYTES: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/equicord.dll"));

// Extract Equicord binaries to temp dir at runtime
fn get_eq_dir() -> Result<PathBuf, String> {
    let temp_dir = env::temp_dir().join("arctic-phoenix-patcher");
    fs::create_dir_all(&temp_dir).map_err(|e| format!("Failed to create temp dir: {}", e))?;

    let inject_path = temp_dir.join(EQ_INJECT_NAME);
    let dll_path = temp_dir.join(EQ_DLL_NAME);

    // Always extract fresh from embedded bytes (works on any machine)
    fs::write(&inject_path, EQ_INJECT_BYTES).map_err(|e| format!("Failed to write inject: {}", e))?;
    fs::write(&dll_path, EQ_DLL_BYTES).map_err(|e| format!("Failed to write dll: {}", e))?;

    Ok(temp_dir)
}

#[derive(serde::Serialize)]
struct StatusInfo {
    phoenix_found: bool,
    equicord_installed: bool,
    message: String,
}

#[tauri::command]
fn check_status() -> Result<StatusInfo, String> {
    let eq_dir = get_eq_dir()?;
    let inject_exe = eq_dir.join(EQ_INJECT_NAME);
    if !inject_exe.is_file() {
        return Ok(StatusInfo {
            phoenix_found: false,
            equicord_installed: false,
            message: "Equicord binaries not found".to_string(),
        });
    }

    // Run equicord-inject without args to probe Phoenix status
    let output = Command::new(&inject_exe).output()
        .map_err(|e| format!("Failed to run equicord-inject: {}", e))?;
    
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    let combined = format!("{} {}", stdout, stderr);
    
    let phoenix_found = combined.contains("Discord Phoenix") || combined.contains("phoenix");
    let equicord_installed = combined.contains("version.dll is installed") || combined.contains("already installed");
    
    let message = if combined.contains("could not open") && combined.contains("Discord.exe") {
        "Close Discord Phoenix first".to_string()
    } else if combined.contains("version.dll is installed") {
        "Equicord already installed".to_string()
    } else if phoenix_found {
        "Phoenix detected, Equicord not installed".to_string()
    } else {
        "Discord Phoenix not found".to_string()
    };

    Ok(StatusInfo {
        phoenix_found,
        equicord_installed,
        message,
    })
}

#[derive(serde::Serialize)]
struct ActionResult {
    success: bool,
    message: String,
}

#[tauri::command]
fn install_equicord() -> Result<ActionResult, String> {
    let eq_dir = get_eq_dir()?;
    let inject_exe = eq_dir.join(EQ_INJECT_NAME);
    if !inject_exe.is_file() {
        return Ok(ActionResult { success: false, message: "Equicord binaries not found".to_string() });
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
    let stderr = String::from_utf8_lossy(&output.stderr);
    let stdout = String::from_utf8_lossy(&output.stdout);
    let combined = format!("{} {}", stdout, stderr);

    if output.status.success() {
        Ok(ActionResult { success: true, message: "Equicord applied! Restart Discord Phoenix.".to_string() })
    } else if combined.contains("could not open") && combined.contains("Discord.exe") {
        Ok(ActionResult { success: false, message: "Close Discord Phoenix first, then try again.".to_string() })
    } else if combined.contains("already installed") || combined.contains("version.dll is installed") {
        Ok(ActionResult { success: true, message: "Equicord already installed.".to_string() })
    } else {
        Ok(ActionResult { success: false, message: format!("Install failed: {}", combined.trim()) })
    }
}

#[tauri::command]
fn uninstall_equicord() -> Result<ActionResult, String> {
    let eq_dir = get_eq_dir()?;
    let inject_exe = eq_dir.join(EQ_INJECT_NAME);
    if !inject_exe.is_file() {
        return Ok(ActionResult { success: false, message: "Equicord binaries not found".to_string() });
    }

    let output = Command::new(&inject_exe).arg("--uninstall").output()
        .map_err(|e| format!("Failed to run equicord-inject --uninstall: {}", e))?;
    
    let stderr = String::from_utf8_lossy(&output.stderr);
    let stdout = String::from_utf8_lossy(&output.stdout);
    let combined = format!("{} {}", stdout, stderr);

    if output.status.success() {
        Ok(ActionResult { success: true, message: "Equicord removed! Restart Discord Phoenix.".to_string() })
    } else if combined.contains("could not open") && combined.contains("Discord.exe") {
        Ok(ActionResult { success: false, message: "Close Discord Phoenix first, then try again.".to_string() })
    } else if combined.contains("not installed") || combined.contains("no version.dll") || combined.contains("not found") {
        Ok(ActionResult { success: true, message: "Equicord not installed.".to_string() })
    } else {
        Ok(ActionResult { success: false, message: format!("Uninstall failed: {}", combined.trim()) })
    }
}

#[tauri::command]
fn repair_equicord() -> Result<ActionResult, String> {
    let _ = uninstall_equicord()?;
    install_equicord()
}

#[tauri::command]
fn launch_phoenix() -> Result<ActionResult, String> {
    let local_appdata = env::var("LOCALAPPDATA").map_err(|e| format!("LOCALAPPDATA not set: {}", e))?;
    let discord_dir = PathBuf::from(&local_appdata).join("Discord");
    
    // Find phoenix folder
    let mut phoenix_path = None;
    if let Ok(entries) = fs::read_dir(&discord_dir) {
        for entry in entries.into_iter().flatten() {
            let path = entry.path();
            if !path.is_dir() { continue; }
            let name = path.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
            if name.contains("phoenix") {
                if path.join("Discord.exe").is_file() || path.join("DiscordDevelopment.exe").is_file() {
                    phoenix_path = Some(path);
                    break;
                }
            }
        }
    }
    
    let phoenix_dir = match phoenix_path {
        Some(p) => p,
        None => return Ok(ActionResult { success: false, message: "Discord Phoenix not found".to_string() }),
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

    Ok(ActionResult { success: true, message: "Discord Phoenix launched successfully!".to_string() })
}

#[tauri::command]
fn switch_from_sunbird() -> Result<ActionResult, String> {
    let local_appdata = env::var("LOCALAPPDATA").map_err(|e| format!("LOCALAPPDATA not set: {}", e))?;
    let discord_dir = PathBuf::from(&local_appdata).join("Discord");

    // Remove Sunbird hook directories
    let mut removed = false;
    if let Ok(entries) = fs::read_dir(&discord_dir) {
        for entry in entries.into_iter().flatten() {
            let path = entry.path();
            if !path.is_dir() { continue; }
            let name = path.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
            if name.contains("app-") {
                let modules_dir = path.join("modules");
                if let Ok(mod_entries) = fs::read_dir(&modules_dir) {
                    for mod_entry in mod_entries.into_iter().flatten() {
                        let mod_path = mod_entry.path();
                        if !mod_path.is_dir() { continue; }
                        let mod_name = mod_path.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
                        if mod_name.contains("discord_hook-1") {
                            if let Err(e) = fs::remove_dir_all(&mod_path) {
                                return Ok(ActionResult { 
                                    success: false, 
                                    message: format!("Failed to remove Sunbird hooks: {}", e) 
                                });
                            }
                            removed = true;
                        }
                    }
                }
            }
        }
    }

    if !removed {
        return Ok(ActionResult { 
            success: false, 
            message: "No Sunbird installation found to switch from.".to_string() 
        });
    }

    // Then install Equicord
    install_equicord()
}

fn main() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![
            check_status,
            install_equicord,
            uninstall_equicord,
            repair_equicord,
            launch_phoenix,
            switch_from_sunbird
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}