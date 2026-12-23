# Arctic Phoenix Patcher

A simple, portable patcher for Discord Phoenix that installs **Equicord** (modern replacement for Sunbird).

## Features

- **Auto-detects** Discord Phoenix installation (no path picker needed)
- **One-click patch** — injects Equicord via embedded binaries
- **Uninstall** — cleanly restores Discord Phoenix to original state
- **Repair** — reinstalls Equicord if something breaks
- **Launch Phoenix** — starts patched Discord Phoenix directly
- **Switch from Sunbird** — detects old Sunbird hooks and migrates to Equicord
- **Admin elevation** — runs with required permissions (UAC manifest embedded)
- **No console window** — clean GUI experience
- **Portable** — single EXE, no installation required, no external downloads

## Download

[Latest Release](https://github.com/Arctic-Dex/arctic-phoenix-patcher/releases/latest) — download `arctic-phoenix-patcher.exe`

## Usage

1. Run `arctic-phoenix-patcher.exe` (will prompt for admin)
2. Click **Patch** to inject Equicord into Discord Phoenix
3. Click **Launch Phoenix** to start patched Discord
4. Use **Uninstall** to remove Equicord cleanly
5. Use **Repair** to reinstall if needed
6. If Sunbird was previously installed: click **Switch from Sunbird** to remove old hooks and install Equicord

## Requirements

- Windows 10/11
- Discord Phoenix installed at `%LOCALAPPDATA%\Discord\phoenix*` (auto-detected)
- No internet required (Equicord binaries embedded)

## How it works

Equicord modifies `Discord.exe`'s PE header (`DependentLoadFlags` 0x0800 → 0x0A00) to load `version.dll` at runtime. This replaces Sunbird's hook DLL approach with a cleaner injection method. The patcher embeds `equicord-inject.exe` and `equicord.dll`, extracts them to `%TEMP%\arctic-phoenix-patcher\` at runtime, and runs the injection.

## Building

```bash
cd src-tauri
cargo tauri build
```

Output: `target/release/arctic-phoenix-patcher.exe` and NSIS installer in `target/release/bundle/nsis/`

## License

MIT