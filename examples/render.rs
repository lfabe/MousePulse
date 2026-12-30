//! Render reference frames into a memory DC. No windows, receiver access or profile IO.
use mousepulse::{
    catalog, draw,
    layout::{self, Action, Control, Page, View},
    model::{Device, State},
};
use std::ptr::{null, null_mut};
use windows_sys::{
    core::GUID,
    Win32::Graphics::{Gdi::*, GdiPlus::*},
};

fn save(name: &str, view: &View, dpi: u32, max_height: i32) {
    let layout = layout::measure(view, max_height);
    let pixels = |x: i32| (x * dpi as i32 + 48) / 96;
    let path = format!("target/{name}.png");
    let filename: Vec<u16> = path.encode_utf16().chain([0]).collect();
    let info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: pixels(layout.width),
            biHeight: -pixels(layout.height),
            biPlanes: 1,
            biBitCount: 32,
            ..Default::default()
        },
        ..Default::default()
    };
    // The destination bitmap is allocated here, never copied from a display.
    unsafe {
        let dc = CreateCompatibleDC(null_mut());
        assert!(!dc.is_null());
        let mut bits = null_mut();
        let bitmap = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
        assert!(!bitmap.is_null());
        let old = SelectObject(dc, bitmap);
        draw::Renderer::default()
            .paint(dc, dpi, view, &layout)
            .unwrap();
        // Only DWM may shape the outside edge. A painted rectangle or a
        // second radius would leave a contrasting stroke inside these corners.
        let extent = pixels(8);
        for x in [0, pixels(layout.width) - extent] {
            for y in [0, pixels(layout.height) - extent] {
                let bg = GetPixel(dc, x, y);
                assert_ne!(bg, u32::MAX);
                for col in x..x + extent {
                    for row in y..y + extent {
                        let c = GetPixel(dc, col, row);
                        for shift in [0, 8, 16] {
                            assert!(
                                ((bg >> shift) & 255u32).abs_diff((c >> shift) & 255u32) <= 4,
                                "Unexpected corner stroke in {name} at {col}, {row}"
                            );
                        }
                    }
                }
            }
        }
        SelectObject(dc, old);
        DeleteDC(dc);
        let mut token = 0;
        let init = GdiplusStartupInput {
            GdiplusVersion: 1,
            SuppressExternalCodecs: 1,
            ..Default::default()
        };
        assert_eq!(GdiplusStartup(&mut token, &init, null_mut()), 0);
        let mut image = null_mut();
        assert_eq!(
            GdipCreateBitmapFromHBITMAP(bitmap, null_mut(), &mut image),
            0
        );
        const PNG: GUID = GUID::from_u128(0x557cf406_1a04_11d3_9a73_0000f81ef32e);
        assert_eq!(
            GdipSaveImageToFile(image.cast(), filename.as_ptr(), &PNG, null()),
            0
        );
        GdipDisposeImage(image.cast());
        GdiplusShutdown(token);
        DeleteObject(bitmap);
    }
    println!(
        "{path}: {} x {}",
        pixels(layout.width),
        pixels(layout.height)
    );
}

/// Generate the five README views with localized labels, values and tooltip.
fn readme_frames(device: &Device, now: i64, ru: bool) {
    let lang = if ru { "ru" } else { "en" };
    let folder = format!("screenshots/{lang}");
    std::fs::create_dir_all(format!("target/{folder}")).unwrap();
    let capture = |name: &str, v: &View| save(&format!("{folder}/{name}"), v, 192, 720);

    let mut d = device.clone();
    d.hover = [
        "remaining",
        "active_today",
        "clicks_today",
        "distance_today",
    ]
    .map(String::from)
    .into();
    let mut v = View {
        ru,
        model: d.name.clone(),
        connected: d.connected,
        m650: true,
        connection: catalog::connection(&d, ru, now),
        level: d.level,
        charge: catalog::level(&d, ru),
        rows: catalog::panel(&d, ru, now),
        ..Default::default()
    };
    capture("panel-dark", &v);
    v.page = Page::Settings;
    v.items = catalog::list(&d, false, ru, "");
    v.selected = catalog::selected_count(&d, false);
    capture("on-click", &v);

    v.light = true;
    v.theme = 1;
    v.hover = true;
    v.items = catalog::list(&d, true, ru, "");
    v.selected = catalog::selected_count(&d, true);
    capture("on-hover", &v);
    v.page = Page::Tip;
    v.lines = catalog::tooltip(&d, ru, now);
    capture("tooltip", &v);

    d.panel = [
        "remaining",
        "active_today",
        "clicks_today",
        "wheel_today",
        "distance_today",
    ]
    .map(String::from)
    .into();
    v.page = Page::Panel;
    v.rows = catalog::panel(&d, ru, now);
    capture("panel-light", &v);
}

fn main() {
    let now = 1_790_000_000_000;
    let demo = State::demo(now);
    let d = &demo.devices["demo"];
    for ru in [false, true] {
        readme_frames(d, now, ru);
    }
    let mut v = View {
        ru: true,
        theme: 2,
        model: d.name.clone(),
        connected: d.connected,
        m650: true,
        open_logi_options: true,
        connection: d.connection.clone(),
        level: d.level,
        charge: catalog::level(d, true),
        rows: catalog::panel(d, true, now),
        lines: catalog::tooltip(d, true, now),
        items: catalog::list(d, false, true, ""),
        selected: catalog::selected_count(d, false),
        ..Default::default()
    };
    std::fs::create_dir_all("target").unwrap();
    save("panel", &v, 192, 720);
    save("panel-100", &v, 96, 720);
    v.hot = Some(Action::OpenLogiOptions);
    save("panel-logi", &v, 96, 720);
    v.hot = None;
    v.logi_notice = "Запуск Logi Options+ отключён в демо".into();
    save("panel-demo-notice", &v, 96, 720);
    v.logi_notice.clear();
    v.open_logi_options = false;
    save("panel-no-logi", &v, 96, 720);
    v.page = Page::Tip;
    save("tip", &v, 192, 720);
    let long_name = View {
        model: "Большое имя устройства с несколькими дополнительными обозначениями модели".into(),
        ..v.clone()
    };
    save("tip-long", &long_name, 96, 720);
    v.page = Page::Settings;
    save("settings", &v, 192, 720);
    save("settings-100", &v, 96, 720);
    v.light = true;
    v.hover = true;
    save("settings-ru-light", &v, 96, 720);
    let search = View {
        focus: Some(Action::Search),
        query: "Очень длинный запрос для проверки положения ввода".into(),
        items: vec![],
        ..v.clone()
    };
    save("settings-search", &search, 96, 720);
    v.light = false;
    v.hover = false;
    save("settings-compact", &v, 96, 335);
    v.ru = false;
    v.light = true;
    v.theme = 1;
    v.items = catalog::list(d, true, false, "");
    v.hover = true;
    save("settings-light", &v, 120, 640);
    v.page = Page::Panel;
    v.rows = catalog::panel(d, false, now);
    save("panel-light", &v, 144, 720);
    v.m650 = false;
    v.connected = false;
    v.level = None;
    v.charge = "Unknown".into();
    v.model = "USB Mouse".into();
    v.connection = "Disconnected".into();
    v.rows.clear();
    save("unknown", &v, 144, 720);
    v.page = Page::General;
    v.options = vec![
        (
            "Primary mouse".into(),
            Control::Text("Logitech M650 L".into()),
        ),
        ("Start with Windows".into(), Control::Switch(true)),
        ("Language".into(), Control::Text("English".into())),
        ("Idle threshold".into(), Control::Text("30 s".into())),
        ("Pause".into(), Control::Switch(false)),
        ("Manual DPI".into(), Control::Text("Auto".into())),
        (
            "Low battery alerts".into(),
            Control::Text("20%, 10%".into()),
        ),
        (
            "Open Logi Options+ on image click".into(),
            Control::Switch(true),
        ),
        ("Replaced battery".into(), Control::Navigate),
        ("Clear history".into(), Control::Delete),
    ];
    save("general", &v, 144, 720);
    v.options.remove(7);
    save("general-no-logi", &v, 144, 720);
    v.page = Page::Menu;
    v.options = vec![
        ("Logitech M650 L".into(), Control::Mouse(true)),
        ("USB Mouse".into(), Control::Mouse(false)),
        ("Settings".into(), Control::Settings),
        ("Pause".into(), Control::Pause(false)),
        ("Quit".into(), Control::Quit),
    ];
    save("menu", &v, 96, 720);
    v.light = false;
    save("menu-dark", &v, 96, 720);
    v.light = true;
    v.page = Page::Confirm;
    v.title = "Confirm replacement".into();
    v.edit = Some("2026-12-30".into());
    v.lines = vec![
        "Date YYYY-MM-DD or leave empty if unknown.".into(),
        "Past dates include recorded activity only.".into(),
    ];
    save("confirm", &v, 144, 720);
    v.focus = Some(Action::Edit);
    v.replace_text = true;
    save("confirm-selected", &v, 96, 720);
}
