# MousePulse

[Русский](README.ru.md) · [Download for Windows x64](https://github.com/lfabe/MousePulse/releases/latest) · [Verification & limits](docs/verification.md)

A Windows 11 x64 tray utility for mouse battery level, active time, clicks, wheel steps and estimated distance. Rust, native Win32, SQLite. Runs as a standard user. No driver, WebView, cloud account or network connection at runtime.

| Dark theme · Русский | Light theme · English |
| --- | --- |
| <img src="docs/panel.png" width="360" alt="Dark panel for a Logitech M650 L"> | <img src="docs/panel-light.png" width="360" alt="Light panel with English labels"> |

Screenshots use the built-in demo profile. Hover over the tray icon for a quick summary, or click it for the full panel.

<img src="docs/tip.png" width="216" alt="Hover preview of battery life and daily mouse activity">

## Start

Extract **MousePulse-portable-x64.zip** and run **MousePulse.exe**. The executable is self-contained. Alternatively run **MousePulse-Setup.exe** to install in `%LOCALAPPDATA%\Programs\MousePulse` with a Start menu shortcut. Close running copies before updating. The builds are unsigned.

- Move the mouse once to trigger the first power query. Check the hidden icons area if the icon is missing. Mint means 31–100%, amber 11–30%, red 0–10%. A mouse outline means no percentage. A red slash indicates an offline source.
- Hover to see the compact summary. Click to toggle the panel. Press Esc or click outside to dismiss it. Right-click for device selection, settings, pause or exit.
- Use the gear to edit **On click** and **On hover** independently. The charge stays in the header. Drag the six dots to reorder or use Ctrl+↑/↓. Tab, arrows, Space, Enter, PgUp/PgDn, Home/End and Ctrl+F are available. Reset affects the current tab. Hiding a row preserves its history.
- **General** controls startup, language, mouse, pause, idle threshold, manual sensor DPI, warning percentages, battery cycles and history deletion. Enter a comma-separated list of thresholds or clear the field to disable warnings. Once crossed, each threshold is suppressed until a confirmed new cycle. Windows may suppress notifications.
- Run `MousePulse.exe --demo` for an isolated synthetic preview. It uses the same renderer and formatter, skips input, hardware discovery, profile storage and startup changes. Changes last for the demo session only.

## Open Logi Options+

Click the mouse image in the panel or select it with Tab and press Enter. A highlight and arrow indicate the shortcut. To disable it, turn off **Settings → General → Open Logi Options+ on image click**. The preference applies to all mice and survives restarts.

If MousePulse cannot find Logi Options+ in the standard installation folders, the image is inactive and the switch is hidden. Reopen the panel or General after installing or removing Logi Options+. MousePulse remembers your preference across reinstalls. Demo mode never starts external applications.

## Customize the panel and tooltip

| On click | On hover |
| --- | --- |
| <img src="docs/settings.png" width="375" alt="Choose and reorder panel metrics"> | <img src="docs/settings-ru-light.png" width="375" alt="Choose tooltip metrics in light mode"> |

The previews show the client area. Windows 11 adds rounded corners, a border and a shadow on screen.

## Hardware

| Connection | Evidence and limits |
| --- | --- |
| Logitech Signature M650 L, Bolt 046D:C548 | Tested locally with Options+ running. HID++ 0x1004 returned a percentage, 0x2201 returned DPI and 0x0003 returned firmware. Back/Forward reporting values matched before and after a diagnostic poll. |
| Other mice paired with C548 | Capability detection, including a fallback to 0x1000. Qualitative battery levels remain words. Other models and simultaneous pairing need physical validation. |
| Bluetooth LE | Implemented for accessible Battery Service 0x180F and Battery Level 0x2A19, matching the Windows device container. Tested with fixtures only. Access, caching and support depend on Windows and the mouse. |
| Other USB/HID mice | Raw Input counters are available where Windows exposes a mouse collection. A second source was observed in testing. There is no generic USB charge estimate. |

The background reader uses shared, overlapped handles to both vendor collections. It sends short information requests and accepts short and long replies. The receiver inventory checks six slots. HID++ 2.0 uses software ID 0xD. No button assignments, notification flags, profiles, sensitivity or pairing settings are written. The optional console probe reads two additional button reporting fields. The small transport implements just these reads directly. [openlogi-hidpp](https://docs.rs/openlogi-hidpp/latest/hidpp/) was considered for the protocol layer.

Battery reads follow activity, typically once every ten minutes, with a shorter retry after a missing measurement. An idle mouse is never polled on a repeating timer. A resumed session or a long input gap makes the next movement eligible. A missing answer retains the previous value. Its age appears after 15 minutes or on disconnect. Receiver presence alone cannot prove that a sleeping mouse is online.

A known shared Bolt stream is counted once under the receiver. Individual paired devices retain their own power data. Windows can omit notifications when pairings change behind a connected receiver. Until rediscovery, attribution may reflect the previous pairing. For devices with missing or duplicate serials, moving ports or swapping identical models can change the identity. See [verification notes](docs/verification.md).

## How the numbers work

- A monotonic difference between successive actions on the same source is counted in full if it is at most 30 seconds by default. Longer gaps count as zero. No tail is added. Local midnight splits an interval. Lock, sleep, pause, removal, exit and a confirmed battery change break the series. The database stores milliseconds.
- Clicks count button-down transitions for five buttons. Vertical wheel fractions accumulate separately in each direction, 120 units per step. Relative movement is converted to metres using confirmed DPI or a manual value. Uncalibrated samples cannot be reconstructed. A ≥ prefix marks partial coverage. Averages include all observed calendar days, or accumulated active hours for the hourly click rate.
- Confirm a replacement or recharge in General. Today's change starts at confirmation, preserving today's totals. A past date uses already recorded data from local midnight. Leave an unknown date empty for “since observation”. A jump in charge never resets activity.
- The estimate uses the last percentage per local day of this cycle over a 180-day lookback. It requires at least three new lows over at least 14 days and a measurement within seven days. A median of pairwise discharge rates at least seven days apart limits the effect of steps. Isolated outliers are removed. A rise of 5 points or a drop of 10 points within a week restarts trend collection. The percentage divided by a positive daily rate gives days left. Estimates of 60 days or more use 30.4375-day months. Insufficient history shows “Collecting data”. Weekly and monthly drains require both endpoints.

## Privacy

The portable and installed builds share `%LOCALAPPDATA%\MousePulse\history.sqlite3`. The directory also holds an instance lock. Device profiles, preferences, aggregate day/cycle counters, charge samples and last-event timestamps stay local. No keyboard monitoring, coordinates, paths of motion, window titles, app lists or per-action logs. The window accepts normal local text input for search and settings. SQLite is unencrypted. Transactions flush changed days about once a minute, on preference changes, suspend and orderly exit. A crash can lose the last unflushed interval.

History deletion requires confirmation and clears all device histories while retaining preferences. Uninstall leaves local data intact. For complete removal, exit MousePulse, disable startup and remove the data directory. Startup is a per-user `HKCU\Software\Microsoft\Windows\CurrentVersion\Run\MousePulse` value.

## Build on Windows

Use stable Rust for x64 MSVC, Visual Studio C++ Build Tools, a Windows SDK with rc.exe and PowerShell 7. The verified compiler was Rust 1.91.0. Set `RC` to the SDK resource compiler if installed outside the standard location.

```powershell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo build --release --locked
.\target\release\mousepulse.exe --demo
```

Run `pwsh -NoProfile -File scripts/package.ps1` for the complete **dist** directory. The script needs the Rust documentation component for bundled notices and downloads a hash-pinned NSIS 3.13 compiler into target on first use. It checks the portable payload against the EXE and writes SHA256SUMS.txt. GitHub Actions builds artifacts without publishing a release. Run `cargo run --example render` for offscreen previews or `cargo run --example probe` for an explicit read-only hardware check.

## Project map and licensing

The model, storage and metric catalogue are in `src/model.rs`, `src/storage.rs`, `src/catalog.rs`. Device providers live in `src/hardware/`. The tray, message loop and UI are independent of the underlying battery transport.

Original code is [MIT](LICENSE). The owner supplied M650L.png for distribution with MousePulse. The illustration and third-party marks are excluded from the code license. The release includes THIRD-PARTY.txt. The installer uses NSIS with zlib compression, copyright 1999–2026 NSIS contributors. MousePulse is independent of Logitech.
