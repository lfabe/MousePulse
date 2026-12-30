# Verification / Проверка MousePulse 0.1.2

## Local evidence

Test host was Windows x64 with a Signature M650 L on a Logi Bolt USB receiver, a second Raw Input mouse source, and the Logi Options+ agent running. These are local observations. They do not establish compatibility with every device or Options+ version.

| Check | Result |
| --- | --- |
| Real receiver | A read-only console probe detected Unified Battery, charge, DPI and firmware. A repeated probe also returned a partial response. Missing charge does not become zero. |
| Side controls | Back (0x0053) and Forward (0x0056) returned identical six-byte reporting fields before and after a successful battery, DPI and firmware poll. This does not verify the actions assigned by the Options+ UI. |
| Tray application | Isolated release runs observed separate Raw Input aggregates and confirmed that battery and DPI readings reached the tray application. SQLite quick_check returned ok. |
| Interface | Live demo at 96 DPI. Checked the panel, theme controls, General, idle threshold dialog, cancel, search, Esc, tray menu and clean exit without creating a demo database. DWM reported the requested round corner preference across five views. The tray icon remained available after simulating TaskbarCreated. |
| Rendering | 21 test frames at 96, 120, 144 and 192 DPI cover both themes, a short display, selected input, long text and panels with and without Options+. The renderer also produces five README screenshots per language at 192 DPI. It checks all four corners for a second painted outline. Windows adds clipping, the border and the shadow on screen. |
| Logi Options+ shortcut | Tests cover an empty directory, an agent alone, presence and removal of the desktop app, pointer and keyboard targets, conditional settings rows and saved preferences. The smoke test checks the photo, General and the two adjacent confirmation dialogs in demo mode. It cancels both dialogs. |
| Distribution | Stable Rust 1.91.0, MSVC x64, Windows SDK. NSIS is a 32-bit bootstrapper carrying the x64 program. Tested per-user installation and updates through v0.1.2. The installed EXE matched the release checksum. The existing settings, history and startup entry survived the updates. Uninstallation still needs a clean-account test. |

## Measurements

Run `pwsh -NoProfile -File scripts/smoke.ps1 -Measure -Seconds 60` after building release. The script uses a temporary LOCALAPPDATA under target, opens and closes the panel, waits two seconds, samples private working set from Win32_PerfFormattedData_PerfProc_Process and measures the change in TotalProcessorTime divided by elapsed wall time. CPU is relative to one logical processor. The script posts WM_QUIT only to its own process. It leaves the isolated directory for inspection. Avoid moving the mouse during a strict idle test.

| Run, panel closed | Private working set at start and end | CPU |
| --- | --- | --- |
| 60.0 seconds, light activity | 2,482,176 → 2,457,600 bytes | 0.026% |
| 60.0 seconds, light activity after discovery improvements | 2,502,656 → 2,473,984 bytes | 0.078% |

Both runs preceded the DirectWrite update and had some mouse activity. They met the numeric targets for the sampled intervals. They are neither peak values nor certified measurements of uninterrupted idle. The second run used 3,100,672 bytes of private commit at the end. CPU accounting is quantized, so longer runs give better precision.

## Reproducing checks

```powershell
cargo test --workspace --locked
cargo run --example render
cargo run --example probe
cargo build --release --locked
pwsh -NoProfile -File scripts/smoke.ps1
pwsh -NoProfile -File scripts/smoke.ps1 -Measure -Seconds 60
```

The renderer uses the built-in demo profile. It writes localized images to `target/screenshots/en/` and `target/screenshots/ru/`. Review both sets and copy them into the corresponding folders in `docs/screenshots/` when updating the guides.

The probe sends read-only queries. Move the mouse before running it. The two smoke commands open MousePulse on the interactive desktop. The former uses demo data. The latter uses actual input in an isolated profile. Exit the regular tray instance before using `-Measure`. Neither changes the system theme or restarts Explorer.

## Ручные проверки на оборудовании

1. В Options+ запишите действующие назначения боковых кнопок, включая отключённые. Сравните до запуска, после нескольких опросов и после выхода. Сопоставьте заряд с показанием Options+ с учётом времени обновления.
2. Дождитесь сна мыши. Проверьте сохранение заряда и давность, затем подвигайте мышью. Убедитесь, что следующий успешный ответ обновляет значение, а время сна не засчитывается. Повторите после блокировки и сна ПК.
3. Переподключите приёмник в другой порт. Проверьте сохранение истории. Добавьте вторую мышь на тот же Bolt, дождитесь повторного обнаружения или перезапустите программу. У двух мышей должен остаться отдельный заряд и один общий поток активности. Без уведомления Windows об изменении пар возможно запаздывание до следующего сканирования во время работы.
4. Подключите BLE-мыши с Battery Service и без него. Проверьте показания, отказ в доступе, сохранение базовых счётчиков и отсутствие ложного нулевого заряда.
5. Проверьте светлую, тёмную, контрастную темы и смену темы Windows при открытой панели. Проверьте видимость значка на реальной панели задач, включая 0%, 100%, разрыв связи и скрытую область трея. Расположите панели задач на разных экранах с 100–200%. Перезапустите Проводник только в подходящее время и убедитесь, что значок возвращается в одном экземпляре.
6. На чистой тестовой учётной записи установите программу, проверьте автозапуск и повторный запуск. Удалите её через «Установленные приложения». Проверьте удаление ярлыка и записи автозапуска, сохранность локальной истории.

## Design and hardware boundaries

The panel is 360 logical pixels wide. The demo panel with five rows is 362 pixels high. Settings are 470 × 644 before fitting to the work area. The General shortcut shares the tab strip. Unselected metrics start with the Power category. On short displays the counter moves into the footer. Windows DWM owns the outer frame. Direct2D draws the controls, and DirectWrite lays out Segoe UI Variable text at the monitor DPI. GDI+ decodes the product image. The application releases its rendering surface when the popup closes. The panel and tooltip use the same device state.

Device-level time and distance depend on input delivered by Windows. A button consumed by another program might never reach Raw Input. No screen pixel estimates are used. Short input bursts before discovery are held as temporary per-handle aggregates. Resolution and reconnection are best effort for anonymous hardware or duplicate IDs. Receiver removal is detectable, while a wireless mouse switched off behind an attached receiver can appear asleep. BLE batteries expose no universal reliable power-source type, so rechargeable labels require confirmed capability.

## Protocol references

- [Microsoft Raw Input](https://learn.microsoft.com/en-us/windows/win32/inputdev/about-raw-input)
- [Windows notification area](https://learn.microsoft.com/en-us/windows/win32/shell/notification-area)
- [Bluetooth GATT characteristic read](https://learn.microsoft.com/en-us/windows/win32/api/bluetoothleapis/nf-bluetoothleapis-bluetoothgattgetcharacteristicvalue)
- [M650 L feature report](https://github.com/pwr-Solaar/Solaar/issues/2888)
- [Bolt collections on Windows](https://github.com/dvalfrid/rigstats/blob/main/docs/control-architecture.md)
- [Solaar receiver protocol reference](https://github.com/pwr-Solaar/Solaar/blob/master/lib/logitech_receiver/receiver.py)
- [Unified Battery capabilities in the Linux HID++ driver](https://github.com/torvalds/linux/blob/master/drivers/hid/hid-logitech-hidpp.c)
