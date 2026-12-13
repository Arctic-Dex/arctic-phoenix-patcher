# Arctic Phoenix Patcher

A simple, portable patcher for Discord Phoenix that installs Sunbird plugins.

## Features

- **Auto-detects** Discord Phoenix installation
- **One-click patch** — installs Sunbird via official installer
- **Uninstall** — cleanly removes Sunbird hooks
- **Repair** — reinstalls plugins if something breaks
- **Launch Phoenix** — opens Sunbird launcher to start Discord
- **Admin elevation** — runs with required permissions (UAC)
- **No console window** — clean GUI experience
- **Portable** — single EXE, no installation required

## Download

[Latest Release](https://github.com/Arctic-Dex/arctic-phoenix-patcher/releases/latest) — download `arctic-phoenix-patcher.exe`

## Usage

1. Run `arctic-phoenix-patcher.exe` (will prompt for admin)
2. Click **Patch** to install Sunbird plugins
3. Click **Launch Phoenix** to open Sunbird launcher
4. Use **Uninstall** to remove patches cleanly
5. Use **Repair** if plugins stop working

## Requirements

- Windows 10/11
- Discord Phoenix installed at `%LOCALAPPDATA%\Discord\phoenix-2.0.101321` (auto-detected)
- Internet connection (downloads Sunbird installer from GitHub)

## Notes

- Windows Defender may flag the Sunbird installer download — click "More info" → "Run anyway"
- This patcher only runs the official Sunbird installer; it doesn't modify Discord directly
- Custom RPC plugin is included in Sunbird's plugin directory

## Building

```bash
cd src-tauri
cargo tauri build
```

Output: `target/release/arctic-phoenix-patcher.exe` and NSIS installer in `target/release/bundle/nsis/`

## License

MIT