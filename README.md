<h1 align="center">
  <img src="docs/mousepulse.png" width="64" height="64" alt=""><br>
  MousePulse
</h1>

<p align="center">
  See your mouse’s battery level and estimated time left in the Windows 11 system tray.<br>
  Track active time, clicks, scrolling and distance. Your history stays on your PC.
</p>

<p align="center">
  <strong><a href="https://github.com/lfabe/MousePulse/releases/latest">Download for Windows x64</a></strong>
  &nbsp; · &nbsp; <a href="README.ru.md" lang="ru">Русский</a>
  &nbsp; · &nbsp; <a href="https://github.com/lfabe/MousePulse/issues">Report an issue</a>
</p>

<p align="center">
  <img src="docs/screenshots/en/panel-dark.png" width="360" alt="Dark panel showing 75% charge, 126 days on this battery and an estimated 10 months left">
  &nbsp;
  <img src="docs/screenshots/en/panel-light.png" width="360" alt="Light panel showing today's active time, 1,842 clicks, 526 scroll steps and 32.6 metres of travel">
</p>

<p align="center"><em>Two ways to set up the same panel, shown with demo data.</em></p>

## Get started

MousePulse runs on **Windows 11 x64** without administrator rights, a custom driver or an account. It works offline.

| Download | How to use it |
| --- | --- |
| [Installer](https://github.com/lfabe/MousePulse/releases/latest/download/MousePulse-Setup.exe) | Run the installer for the current Windows user. It adds a Start menu shortcut. |
| [Portable ZIP](https://github.com/lfabe/MousePulse/releases/latest/download/MousePulse-portable-x64.zip) | Extract the archive and run `MousePulse.exe`. Only the EXE is required. |

Both builds are unsigned. [SHA-256 checksums](https://github.com/lfabe/MousePulse/releases/latest/download/SHA256SUMS.txt) cover both downloads and the EXE inside the ZIP. Before updating, right-click the tray icon and choose **Quit**. Your settings and history carry over.

1. **Move your mouse** to trigger the first battery check. If the tray icon is hidden, open the overflow menu next to the clock.
2. **Hover** for a quick summary, **click** for the full panel or **right-click** to choose a mouse, pause tracking or quit.
3. **Switch to English** if the app opens in Russian. Click the gear, choose the sliders icon to the right of the tabs, then click the third row to change the language.

<p align="center">
  <img src="docs/screenshots/en/tooltip.png" width="240" alt="Tray tooltip showing charge, estimated time left, today's active time, clicks and distance">
</p>

To try the interface without reading a device or touching your history, run `MousePulse.exe --demo`.

## Mouse support

| Device or connection | What to expect |
| --- | --- |
| **Logitech Signature M650 L · Logi Bolt** | Battery percentage, DPI, firmware and activity tested on a Bolt receiver (046D:C548) with Logi Options+ running. |
| Other mice on the same receiver model | Available readings depend on the HID++ features the mouse exposes. Other models and multi-mouse pairing still need hardware testing. |
| Bluetooth LE | Battery readings require an accessible standard Battery Service. Tested with simulated data only. |
| Other USB and HID mice | Activity tracking only, where Windows provides mouse events through Raw Input. |

If several mice share one input stream, MousePulse counts activity once for the receiver. It can still display individual battery readings. The tray icon is mint above 30%, amber at 11–30% and red at 10% or below. A mouse outline means the percentage is unknown. A red slash marks a disconnected source.

**Logi Options+ is optional.** If you installed it in a standard location, click the mouse image to open it. Turn this off in **Settings → General → Open Logi Options+ on image click**. If the app is absent, the image is inactive and the switch is hidden. Reopen the panel or **General** after installing or removing Options+. MousePulse leaves button assignments, sensitivity, profiles and pairing unchanged.

## Choose what you see

Click the gear and choose **On click** for the panel or **On hover** for the tooltip. Each mouse has its own two lists. For example, keep battery history in the panel and show the forecast and today’s activity in the tooltip.

<p align="center">
  <img src="docs/screenshots/en/on-click.png" width="360" alt="On click settings in dark mode with five selected metrics and drag handles">
  &nbsp;
  <img src="docs/screenshots/en/on-hover.png" width="360" alt="On hover settings in light mode with four selected metrics for the tooltip">
</p>

- Drag a row by its six dots or use **Ctrl + ↑ / ↓** to move it. Press **Ctrl + F** to search. **Reset selection** affects only the current tab. Hiding a metric keeps its history.
- Choose **Dark** or **Light**, or select **Auto** to follow the Windows theme. Under **General**, choose your primary mouse, enable **Start with Windows** or adjust the idle threshold.
- Set **Low battery alerts** to a list such as `20, 10`. Each threshold triggers at most once per battery cycle. Crossing several thresholds in one reading produces a single alert. Clear the field to turn alerts off.

## How the numbers work

**Battery life.** After changing the battery, choose **General → Replaced battery**. For a rechargeable device, use **Charged battery**. If you don't know the date, leave it blank. A jump in charge never resets the counters by itself.

**Why does it say “Collecting data”?** MousePulse needs at least 14 days of readings, three new lows in the current cycle and a reading from the past seven days. A mouse that reports only broad battery levels cannot provide a percentage-based forecast.

<details>
<summary>Battery polling and forecast calculation</summary>

While you use the mouse, MousePulse typically checks the battery once every ten minutes. A missed reading keeps the last value and allows an earlier retry. After 15 minutes or a disconnect, the panel shows the age of the reading.

The forecast uses the last percentage recorded each day in the current cycle, looking back up to 180 days. It filters isolated spikes, then estimates the daily discharge rate from the median of rates between readings at least seven days apart. The trend resets if the charge rises by at least five percentage points, or if it falls by at least ten points within seven days. The estimate divides the current percentage by the daily rate. Results of 60 days or more appear in months.

</details>

<details>
<summary>Active time, clicks, scrolling and distance</summary>

- **Active time** adds intervals between consecutive events from the same mouse. With the default 30-second threshold, a 12-second gap counts in full and a 45-second gap adds nothing. Locking the PC, sleep and pausing end the current sequence.
- **Clicks** count presses of five buttons. MousePulse accumulates partial vertical scroll steps separately for each direction.
- **Distance** estimates physical travel from relative motion and sensor DPI. If automatic DPI detection is unavailable, set **General → Manual DPI**. Calibration applies to future movement. A ≥ sign means some earlier movement could not be converted.

</details>

## Privacy and storage

MousePulse stores daily totals, battery readings, device profiles, preferences and the time of the last activity. It does not log keystrokes, cursor coordinates, movement paths, window titles or individual clicks.

The installer and portable build share an unencrypted SQLite database at `%LOCALAPPDATA%\MousePulse\history.sqlite3`. Quit the app before copying it for backup. **General → Clear history** deletes history for all mice after confirmation. Your preferences stay in place. Uninstalling leaves the data folder intact.

## Build and contribute

Use stable Rust for x64 MSVC with `rustfmt`, `clippy` and `rust-docs`, Visual Studio C++ Build Tools, the Windows SDK and PowerShell 7. If the SDK is in a custom location, set `RC` to the path of `rc.exe`.

```powershell
cargo fmt --all -- --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --workspace
cargo build --locked --release
.\target\release\mousepulse.exe --demo
```

Run `pwsh -NoProfile -File scripts/package.ps1` to create the installer, portable archive, checksums and dependency notices in `dist`. On first use it downloads NSIS and verifies its SHA-256 checksum.

[Windows CI](https://github.com/lfabe/MousePulse/actions/workflows/windows.yml) · [Test results and limitations](docs/verification.md)

For a [bug report](https://github.com/lfabe/MousePulse/issues/new), include your MousePulse version, Windows version, mouse model, connection type and steps to reproduce. Please omit serial numbers, device identifiers and your history database.

## License

The code and documentation are licensed under [MIT](LICENSE). The M650 L illustration is distributed with MousePulse by permission and is excluded from the MIT license. Third-party notices ship with the binaries.

MousePulse is an independent project and is not affiliated with Logitech.
