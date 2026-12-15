#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::env;
use std::path::{Path, PathBuf};
use std::process::Command;
#[cfg(windows)]
use std::os::windows::process::CommandExt;
#[cfg(windows)]
use std::os::windows::fs::symlink_dir;

const SUNBIRD_VERSION: &str = "v0.8.2";
const SUNBIRD_INSTALLER_URL: &str = "https://github.com/sunbird-tools/sunbird/releases/download/v0.8.2/sunbird-windows-x86_64.exe";
const SUNBIRD_INSTALLER_NAME: &str = "sunbird-windows-x86_64.exe";

fn get_sunbird_installer_path() -> Result<PathBuf, String> {
    let exe_path = env::current_exe().map_err(|e| format!("Failed to get exe path: {}", e))?;
    let exe_dir = exe_path.parent().ok_or("Failed to get exe directory")?;
    let installer_path = exe_dir.join(SUNBIRD_INSTALLER_NAME);
    
    if installer_path.is_file() {
        return Ok(installer_path);
    }
    
    // Try to find in temp directory (if downloaded previously)
    let temp_dir = env::temp_dir();
    let temp_installer = temp_dir.join(SUNBIRD_INSTALLER_NAME);
    if temp_installer.is_file() {
        return Ok(temp_installer);
    }
    
    // Not found - return path where we'll download it
    Ok(installer_path)
}

async fn ensure_sunbird_installer() -> Result<PathBuf, String> {
    let installer_path = get_sunbird_installer_path()?;
    
    if installer_path.is_file() {
        return Ok(installer_path);
    }
    
    // Download the installer
    log::info!("Downloading Sunbird installer from {}", SUNBIRD_INSTALLER_URL);
    
    let response = reqwest::get(SUNBIRD_INSTALLER_URL)
        .await
        .map_err(|e| format!("Failed to download Sunbird installer: {}", e))?;
    
    if !response.status().is_success() {
        return Err(format!("Failed to download Sunbird installer: HTTP {}", response.status()));
    }
    
    let bytes = response.bytes()
        .await
        .map_err(|e| format!("Failed to read Sunbird installer: {}", e))?;
    
    // Write to the exe directory (preferred) or temp
    let exe_path = env::current_exe().map_err(|e| format!("Failed to get exe path: {}", e))?;
    let exe_dir = exe_path.parent().ok_or("Failed to get exe directory")?;
    let target_path = exe_dir.join(SUNBIRD_INSTALLER_NAME);
    
    std::fs::write(&target_path, &bytes)
        .map_err(|e| format!("Failed to write Sunbird installer: {}", e))?;
    
    log::info!("Sunbird installer downloaded to {}", target_path.display());
    Ok(target_path)
}

#[derive(serde::Serialize)]
struct PhxInfo {
    installed: bool,
    path: Option<String>,
    paths: Vec<String>,
    sunbird_installed: Option<bool>,
}

#[tauri::command]
fn check_phoenix() -> Result<PhxInfo, String> {
    let local_appdata = env::var("LOCALAPPDATA")
        .map_err(|e| format!("LOCALAPPDATA not set: {}", e))?;
    let discord_dir = PathBuf::from(&local_appdata).join("Discord");

    // Canonicalize to resolve symlinks and normalize — rejects relative path injection
    let discord_dir = discord_dir.canonicalize().unwrap_or(discord_dir.clone());

    let mut found_paths: Vec<String> = Vec::new();
    let mut sunbird_installed_flag = false;

    // Scan all phoenix installations under Discord directory
    if let Ok(entries) = std::fs::read_dir(&discord_dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_dir() {
                continue;
            }
            let name = path.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
            if !name.contains("phoenix") {
                continue;
            }
            // Verify Discord.exe or DiscordDevelopment.exe exists inside — prevents false positives
            if path.join("Discord.exe").is_file() || path.join("DiscordDevelopment.exe").is_file() {
                // Strip Windows extended-length prefix (\\\\?\\\\) for clean display
                let mut display_path = path.to_string_lossy().to_string();
                if display_path.starts_with(r"\\?\") {
                    display_path = display_path[4..].to_string();
                }
                found_paths.push(display_path);
            }
        }
    }

    if found_paths.is_empty() {
        return Ok(PhxInfo {
            installed: false,
            path: None,
            paths: Vec::new(),
            sunbird_installed: None,
        });
    }

    // Deep check for Sunbird: hook DLLs present in ANY of the found paths
    for p in &found_paths {
        let base = PathBuf::from(p);
        let hook32 = base.join("DiscordHook.dll").is_file();
        let hook64 = base.join("DiscordHook64.dll").is_file();
        if hook32 && hook64 {
            sunbird_installed_flag = true;
            break;
        }
    }

    let primary_path = found_paths.first().cloned();
    Ok(PhxInfo {
        installed: !found_paths.is_empty(),
        path: primary_path,
        paths: found_paths,
        sunbird_installed: Some(sunbird_installed_flag),
    })
}

#[derive(serde::Serialize)]
struct InstallResult {
    success: bool,
    message: String,
}

#[tauri::command]
async fn install_sunbird(phoenix_path: Option<String>) -> Result<InstallResult, String> {
    // Resolve target directory
    let phoenix_dir = match phoenix_path {
        Some(p) => {
            let pb = PathBuf::from(&p);
            if !pb.is_dir() {
                return Ok(InstallResult {
                    success: false,
                    message: "Phoenix path does not exist".to_string(),
                });
            }
            pb.canonicalize().map_err(|e| format!("Invalid path: {}", e))?
        }
        None => {
            let local_appdata = env::var("LOCALAPPDATA")
                .map_err(|e| format!("LOCALAPPDATA not set: {}", e))?;
            let discord_dir = PathBuf::from(&local_appdata).join("Discord");
            let mut found = None;
            for version in &["phoenix-2.0.101321", "phoenix"] {
                let path = discord_dir.join(version);
                if path.is_dir() && (path.join("Discord.exe").is_file() || path.join("DiscordDevelopment.exe").is_file()) {
                    found = Some(path);
                    break;
                }
            }
            found.ok_or_else(|| "Discord Phoenix not found".to_string())?
        }
    };

    if !phoenix_dir.join("Discord.exe").is_file() && !phoenix_dir.join("DiscordDevelopment.exe").is_file() {
        return Ok(InstallResult {
            success: false,
            message: "Discord executable not found in Phoenix directory".to_string(),
        });
    }

    // Run sunbird-installer FIRST with explicit path (before creating junction)
    // This avoids Sunbird seeing two paths and showing the "which discord" dialog
    let installer_path = ensure_sunbird_installer().await?;

    // Remove any existing DiscordPhoenix directory/junction so Sunbird only sees --path
    #[cfg(windows)]
    {
        let local_appdata = env::var("LOCALAPPDATA").map_err(|e| format!("LOCALAPPDATA not set: {}", e))?;
        let expected_dir = PathBuf::from(&local_appdata).join("DiscordPhoenix");
        if expected_dir.exists() {
            let _ = std::fs::remove_dir_all(&expected_dir);
        }
    }

    let output = std::process::Command::new(&installer_path)
        .args(["--path", phoenix_dir.to_string_lossy().as_ref()])
        .output();

    let output = match output {
        Ok(o) => o,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Ok(InstallResult {
                success: false,
                message: "Failed to run Sunbird installer".to_string(),
            });
        }
        Err(e) => {
            return Ok(InstallResult {
                success: false,
                message: format!("Failed to run Sunbird installer: {}", e),
            });
        }
    };

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Ok(InstallResult {
            success: false,
            message: format!("Patching failed: {}", stderr),
        });
    }

    // No junction needed — --path argument is sufficient for Sunbird
    Ok(InstallResult {
        success: true,
        message: "Arctic Patcher applied! Restart Discord Phoenix.".to_string(),
    })
}

#[tauri::command]
async fn uninstall_sunbird(phoenix_path: Option<String>) -> Result<InstallResult, String> {
    // Resolve target directory
    let phoenix_dir = match phoenix_path {
        Some(p) => {
            let pb = PathBuf::from(&p);
            if !pb.is_dir() {
                return Ok(InstallResult {
                    success: false,
                    message: "Phoenix path does not exist".to_string(),
                });
            }
            pb.canonicalize().map_err(|e| format!("Invalid path: {}", e))?
        }
        None => {
            let local_appdata = env::var("LOCALAPPDATA")
                .map_err(|e| format!("LOCALAPPDATA not set: {}", e))?;
            let discord_dir = PathBuf::from(&local_appdata).join("Discord");
            let mut found = None;
            for version in &["phoenix-2.0.101321", "phoenix"] {
                let path = discord_dir.join(version);
                if path.is_dir() && (path.join("Discord.exe").is_file() || path.join("DiscordDevelopment.exe").is_file()) {
                    found = Some(path);
                    break;
                }
            }
            found.ok_or_else(|| "Discord Phoenix not found".to_string())?
        }
    };

    if !phoenix_dir.join("Discord.exe").is_file() && !phoenix_dir.join("DiscordDevelopment.exe").is_file() {
        return Ok(InstallResult {
            success: false,
            message: "Discord executable not found in Phoenix directory".to_string(),
        });
    }

    // Run sunbird-installer with --uninstall flag (auto-downloads if not present)
    let installer_path = ensure_sunbird_installer().await?;

    // Remove any existing DiscordPhoenix directory so Sunbird only sees --path
    #[cfg(windows)]
    {
        let local_appdata = env::var("LOCALAPPDATA").map_err(|e| format!("LOCALAPPDATA not set: {}", e))?;
        let expected_dir = PathBuf::from(&local_appdata).join("DiscordPhoenix");
        if expected_dir.exists() {
            let _ = std::fs::remove_dir_all(&expected_dir);
        }
    }

    let output = std::process::Command::new(&installer_path)
        .args(["--path", phoenix_dir.to_string_lossy().as_ref(), "--uninstall"])
        .output();

    let output = match output {
        Ok(o) => o,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Ok(InstallResult {
                success: false,
                message: "Failed to run Sunbird installer".to_string(),
            });
        }
        Err(e) => {
            return Ok(InstallResult {
                success: false,
                message: format!("Failed to run Sunbird installer: {}", e),
            });
        }
    };

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Ok(InstallResult {
            success: false,
            message: format!("Uninstall failed: {}", stderr),
        });
    }

    // Verify hooks were actually removed
    let hook32 = phoenix_dir.join("DiscordHook.dll");
    let hook64 = phoenix_dir.join("DiscordHook64.dll");
    if hook32.exists() || hook64.exists() {
        // Try to remove them manually
        let _ = std::fs::remove_file(&hook32);
        let _ = std::fs::remove_file(&hook64);
    }

    // Kill any remaining Discord processes so hooks unload
    #[cfg(windows)]
    {
        let _ = Command::new("taskkill")
            .args(["/F", "/IM", "DiscordDevelopment.exe"])
            .output();
        let _ = Command::new("taskkill")
            .args(["/F", "/IM", "Discord.exe"])
            .output();
        let _ = Command::new("taskkill")
            .args(["/F", "/IM", "DiscordHookHelper.exe"])
            .output();
        let _ = Command::new("taskkill")
            .args(["/F", "/IM", "DiscordHookHelper64.exe"])
            .output();
    }

    Ok(InstallResult {
        success: true,
        message: "Arctic Patcher removed! Discord Phoenix is now clean.".to_string(),
    })
}

#[tauri::command]
async fn repair_sunbird(phoenix_path: Option<String>) -> Result<InstallResult, String> {
    // Repair = reinstall (ensures all plugin files are present and correct)
    install_sunbird(phoenix_path).await
}

#[tauri::command]
async fn launch_phoenix(phoenix_path: String) -> Result<InstallResult, String> {
    // Launch via Sunbird launcher (lets Sunbird manage which Discord instance to start)
    let sunbird_launcher = PathBuf::from(&env::var("LOCALAPPDATA").unwrap_or_default())
        .join("Sunbird")
        .join("sunbird.exe");

    if !sunbird_launcher.is_file() {
        return Ok(InstallResult {
            success: false,
            message: "Sunbird launcher not found at %LOCALAPPDATA%\\Sunbird\\sunbird.exe".to_string(),
        });
    }

    // Launch Sunbird launcher with CREATE_NO_WINDOW
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let mut cmd = Command::new(&sunbird_launcher);
        cmd.creation_flags(0x08000000); // CREATE_NO_WINDOW
        cmd.spawn().map_err(|e| format!("Failed to launch Sunbird: {}", e))?;
    }
    #[cfg(not(windows))]
    {
        Command::new(&sunbird_launcher)
            .spawn()
            .map_err(|e| format!("Failed to launch Sunbird: {}", e))?;
    }

    Ok(InstallResult {
        success: true,
        message: "Sunbird launcher opened! Select your Discord Phoenix.".to_string(),
    })
}

#[tauri::command]
fn browse_folder() -> Result<Option<String>, String> {
    // Use native Windows folder picker via PowerShell (hidden window)
    let output = Command::new("powershell")
        .args([
            "-NoProfile",
            "-WindowStyle", "Hidden",
            "-Command",
            r#"
                Add-Type -AssemblyName System.Windows.Forms
                $dialog = New-Object System.Windows.Forms.FolderBrowserDialog
                $dialog.Description = 'Select Discord Phoenix Folder'
                $dialog.ShowNewFolderButton = $true
                $result = $dialog.ShowDialog()
                if ($result -eq 'OK') { $dialog.SelectedPath }
            "#,
        ])
        .creation_flags(0x08000000) // CREATE_NO_WINDOW
        .output()
        .map_err(|e| format!("Failed to run folder picker: {}", e))?;

    let path = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if path.is_empty() {
        Ok(None)
    } else {
        Ok(Some(path))
    }
}

fn main() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![check_phoenix, install_sunbird, uninstall_sunbird, repair_sunbird, browse_folder, launch_phoenix])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
