//! A single Direct2D surface in logical pixels. Only decoding the device photo
//! needs GDI+. Text uses DirectWrite's natural metrics at the monitor's DPI.
use crate::layout::{Layout, View};
use std::{cell::RefCell, collections::HashMap, ptr::null_mut, sync::OnceLock};
use windows::{
    core::{w, Result},
    Win32::{
        Foundation::RECT,
        Graphics::{
            Direct2D::{Common::*, *},
            DirectWrite::*,
            Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM,
            Gdi::HDC,
        },
    },
};
use windows_numerics::Vector2;
use windows_sys::{
    core::IUnknown_Vtbl,
    Win32::{Graphics::Gdi::*, UI::Shell::SHCreateMemStream},
};

pub(super) type Color = u32;
pub(super) const BOLD: i32 = 680;
pub(super) const SEMI: i32 = 600;
pub(super) const NORMAL: i32 = 445;
pub(super) const LEFT: u32 = DT_LEFT;
pub(super) const RIGHT: u32 = DT_RIGHT;
pub(super) const CENTER: u32 = DT_CENTER;

pub(super) fn rgb(c: Color) -> u32 {
    (c >> 16) & 255 | (c & 0xff00) | ((c & 255) << 16)
}
fn color(c: Color) -> D2D1_COLOR_F {
    D2D1_COLOR_F {
        r: ((c >> 16) & 255) as f32 / 255.,
        g: ((c >> 8) & 255) as f32 / 255.,
        b: (c & 255) as f32 / 255.,
        a: 1.,
    }
}
fn point(x: f32, y: f32) -> Vector2 {
    Vector2 { X: x, Y: y }
}
fn rect([x, y, w, h]: [f32; 4]) -> D2D_RECT_F {
    D2D_RECT_F {
        left: x,
        top: y,
        right: x + w,
        bottom: y + h,
    }
}
fn rounded(b: [f32; 4], r: f32) -> D2D1_ROUNDED_RECT {
    let r = r.min(b[2] * 0.5).min(b[3] * 0.5);
    D2D1_ROUNDED_RECT {
        rect: rect(b),
        radiusX: r,
        radiusY: r,
    }
}

#[derive(Clone, Copy)]
pub(super) struct Palette {
    pub bg: Color,
    pub shade: Color,
    pub fg: Color,
    pub sub: Color,
    pub border: Color,
    pub accent: Color,
    pub ink: Color,
    pub rule: Color,
    pub field: Color,
    pub track: Color,
    pub active: Color,
    pub warning: Color,
    pub critical: Color,
    pub end: Color,
}

impl Palette {
    pub(super) fn new(v: &View) -> Self {
        if v.high_contrast {
            let sys = |id| rgb(unsafe { GetSysColor(id) });
            let bg = sys(COLOR_WINDOW);
            let fg = sys(COLOR_WINDOWTEXT);
            let accent = sys(COLOR_HIGHLIGHT);
            let ink = sys(COLOR_HIGHLIGHTTEXT);
            return Self {
                bg,
                shade: bg,
                fg,
                sub: fg,
                border: fg,
                accent,
                ink,
                rule: fg,
                field: bg,
                track: fg,
                active: bg,
                warning: fg,
                critical: fg,
                end: accent,
            };
        }
        if v.light {
            Self {
                bg: 0xfbfcfe,
                shade: 0xf4f6fa,
                fg: 0x161e2e,
                sub: 0x4a566a,
                border: 0xb4bfce,
                accent: 0x007653,
                ink: 0xffffff,
                rule: 0xd7dee8,
                field: 0xffffff,
                track: 0xc3ccdc,
                active: 0xe5edf4,
                warning: 0x935600,
                critical: 0xb82733,
                end: 0x00855d,
            }
        } else {
            Self {
                bg: 0x1e2434,
                shade: 0x131a2a,
                fg: 0xfafaff,
                sub: 0xbac2d4,
                border: 0x59647a,
                accent: 0x6ef6b5,
                ink: 0x041016,
                rule: 0x3c465a,
                field: 0x232c3f,
                track: 0x555e71,
                active: 0x2c354b,
                warning: 0xffc052,
                critical: 0xff747e,
                end: 0x8ff3bb,
            }
        }
    }
}

pub(super) struct Canvas {
    factory: ID2D1Factory,
    target: ID2D1DCRenderTarget,
    brush: ID2D1SolidColorBrush,
    stroke: ID2D1StrokeStyle,
    write: IDWriteFactory6,
    formats: RefCell<HashMap<(i32, i32), IDWriteTextFormat3>>,
    photo: Option<ID2D1Bitmap>,
    pub p: Palette,
    scale: f32,
}

impl Canvas {
    pub(super) unsafe fn new(v: &View) -> Result<Self> {
        let factory: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
        let write: IDWriteFactory6 = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
        let props = D2D1_RENDER_TARGET_PROPERTIES {
            r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE,
            pixelFormat: D2D1_PIXEL_FORMAT {
                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                alphaMode: D2D1_ALPHA_MODE_IGNORE,
            },
            ..Default::default()
        };
        let target = factory.CreateDCRenderTarget(&props)?;
        target.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
        let brush = target.CreateSolidColorBrush(&color(0), None)?;
        let stroke = factory.CreateStrokeStyle(
            &D2D1_STROKE_STYLE_PROPERTIES {
                startCap: D2D1_CAP_STYLE_ROUND,
                endCap: D2D1_CAP_STYLE_ROUND,
                lineJoin: D2D1_LINE_JOIN_ROUND,
                miterLimit: 10.,
                ..Default::default()
            },
            None,
        )?;
        Ok(Self {
            factory,
            target,
            brush,
            stroke,
            write,
            formats: RefCell::default(),
            photo: None,
            p: Palette::new(v),
            scale: 1.,
        })
    }

    pub(super) unsafe fn render(
        &mut self,
        dc: windows_sys::Win32::Graphics::Gdi::HDC,
        dpi: u32,
        v: &View,
        l: &Layout,
        f: impl FnOnce(&Self),
    ) -> Result<()> {
        self.scale = dpi as f32 / 96.;
        self.p = Palette::new(v);
        let bounds = RECT {
            left: 0,
            top: 0,
            right: (l.width as f32 * self.scale).round() as i32,
            bottom: (l.height as f32 * self.scale).round() as i32,
        };
        self.target.BindDC(HDC(dc), &bounds)?;
        self.target.SetDpi(dpi as f32, dpi as f32);
        if v.m650 && v.page == crate::layout::Page::Panel && self.photo.is_none() {
            self.photo = self.device_bitmap();
        }
        self.target.BeginDraw();
        self.target.Clear(Some(&color(self.p.bg)));
        f(self);
        self.target.EndDraw(None, None)
    }

    fn tint(&self, c: Color) -> &ID2D1SolidColorBrush {
        unsafe {
            self.brush.SetColor(&color(c));
        }
        &self.brush
    }
    pub fn clip(&self, l: &Layout) {
        unsafe {
            self.target.PushAxisAlignedClip(
                &rect([0., l.top as f32, l.width as f32, (l.bottom - l.top) as f32]),
                D2D1_ANTIALIAS_MODE_ALIASED,
            );
        }
    }
    pub fn unclip(&self) {
        unsafe {
            self.target.PopAxisAlignedClip();
        }
    }

    unsafe fn format(&self, size: i32, weight: i32) -> Result<IDWriteTextFormat3> {
        let mut formats = self.formats.borrow_mut();
        if let Some(format) = formats.get(&(size, weight)) {
            return Ok(format.clone());
        }
        let axes = [
            DWRITE_FONT_AXIS_VALUE {
                axisTag: DWRITE_FONT_AXIS_TAG_WEIGHT,
                value: weight as f32,
            },
            DWRITE_FONT_AXIS_VALUE {
                axisTag: DWRITE_FONT_AXIS_TAG_OPTICAL_SIZE,
                value: (size as f32 * 0.75).clamp(8., 36.),
            },
        ];
        let format = self.write.CreateTextFormat(
            w!("Segoe UI Variable"),
            None,
            &axes,
            size as f32,
            w!("ru-RU"),
        )?;
        format.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
        format.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
        formats.insert((size, weight), format.clone());
        Ok(format)
    }

    /// Keep the typeface's natural proportions. Fit a rare long value using
    /// the measured advance, then use end trimming only for oversized names.
    unsafe fn layout_text(
        &self,
        s: &str,
        width: i32,
        size: i32,
        weight: i32,
        align: u32,
    ) -> Result<IDWriteTextLayout> {
        let format = self.format(size, weight)?;
        let utf16: Vec<_> = s.encode_utf16().collect();
        let width = width as f32;
        let layout = self
            .write
            .CreateTextLayout(&utf16, &format, width, size as f32 * 2.)?;
        layout.SetTextAlignment(match align {
            RIGHT => DWRITE_TEXT_ALIGNMENT_TRAILING,
            CENTER => DWRITE_TEXT_ALIGNMENT_CENTER,
            _ => DWRITE_TEXT_ALIGNMENT_LEADING,
        })?;
        let mut metrics = DWRITE_TEXT_METRICS::default();
        layout.GetMetrics(&mut metrics)?;
        if metrics.width > width {
            let size = (size as f32 * (width - 0.5) / metrics.width).max(11.);
            layout.SetFontSize(
                size,
                DWRITE_TEXT_RANGE {
                    startPosition: 0,
                    length: utf16.len() as u32,
                },
            )?;
            layout.GetMetrics(&mut metrics)?;
            if metrics.width > width {
                let end = self.write.CreateEllipsisTrimmingSign(&format)?;
                layout.SetTrimming(
                    &DWRITE_TRIMMING {
                        granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER,
                        ..Default::default()
                    },
                    &end,
                )?;
            }
        }
        Ok(layout)
    }

    /// Measure an unconstrained line, including spaces after the last glyph.
    fn single_line(&self, s: &str, size: i32, weight: i32) -> Result<(IDWriteTextLayout, f32)> {
        unsafe {
            let layout = self.layout_text(s, 16384, size, weight, LEFT)?;
            let mut metrics = DWRITE_TEXT_METRICS::default();
            layout.GetMetrics(&mut metrics)?;
            Ok((layout, metrics.widthIncludingTrailingWhitespace))
        }
    }

    pub fn advance(&self, s: &str, size: i32, weight: i32) -> i32 {
        self.single_line(s, size, weight)
            .map_or(0, |(_, w)| w.ceil() as i32)
    }

    /// The editor appends at the end. Keep that insertion point in view,
    /// even when a long search would otherwise trigger layout trimming.
    pub fn edit_text(&self, s: &str, [x, y, width]: [i32; 3], size: i32, selected: bool) {
        let Ok((layout, advance)) = self.single_line(s, size, NORMAL) else {
            return;
        };
        let (x, y, width) = (x as f32, y as f32, width as f32);
        let start = x - (advance - width + 3.).max(0.);
        let selected = selected && !s.is_empty();
        unsafe {
            self.target.PushAxisAlignedClip(
                &rect([x - 2., y - 12., width + 2., 24.]),
                D2D1_ANTIALIAS_MODE_ALIASED,
            );
            if selected {
                self.fill([start - 2., y - 11., advance + 4., 22.], 2., self.p.accent);
            }
            self.target.DrawTextLayout(
                point(start, y - size as f32),
                &layout,
                self.tint(if selected { self.p.ink } else { self.p.fg }),
                D2D1_DRAW_TEXT_OPTIONS_NONE,
            );
            if !selected {
                let caret = ((start + advance + 1.) * self.scale).round() / self.scale;
                self.fill([caret, y - 9., 1. / self.scale, 18.], 0., self.p.fg);
            }
            self.target.PopAxisAlignedClip();
        }
    }
    #[allow(clippy::too_many_arguments)]
    pub fn text(
        &self,
        s: &str,
        x: i32,
        y: i32,
        width: i32,
        size: i32,
        weight: i32,
        c: Color,
        align: u32,
    ) {
        if s.is_empty() || width <= 0 {
            return;
        }
        unsafe {
            if let Ok(layout) = self.layout_text(s, width, size, weight, align) {
                self.target.DrawTextLayout(
                    point(x as f32, (y - size) as f32),
                    &layout,
                    self.tint(c),
                    D2D1_DRAW_TEXT_OPTIONS_NONE,
                );
            }
        }
    }
    pub fn line(&self, x: f32, y: f32, xx: f32, yy: f32, w: f32, c: Color) {
        if y == yy && w <= 1. {
            // A divider occupies a whole physical pixel, even at 125% DPI.
            let thickness = (w * self.scale).round().max(1.);
            let top = ((y * self.scale - thickness / 2.).round()) / self.scale;
            self.fill([x, top, xx - x, thickness / self.scale], 0., c);
            return;
        }
        unsafe {
            self.target
                .DrawLine(point(x, y), point(xx, yy), self.tint(c), w, &self.stroke)
        }
    }

    fn path(&self, x: f32, y: f32, w: f32, c: Color, add: impl FnOnce(&ID2D1GeometrySink)) {
        unsafe {
            let Ok(path) = self.factory.CreatePathGeometry() else {
                return;
            };
            let Ok(sink) = path.Open() else { return };
            sink.BeginFigure(point(x, y), D2D1_FIGURE_BEGIN_HOLLOW);
            add(&sink);
            sink.EndFigure(D2D1_FIGURE_END_OPEN);
            if sink.Close().is_ok() {
                self.target
                    .DrawGeometry(&path, self.tint(c), w, &self.stroke)
            }
        }
    }
    pub fn strip(&self, points: &[(f32, f32)], w: f32, c: Color) {
        let Some((&(x, y), rest)) = points.split_first() else {
            return;
        };
        self.path(x, y, w, c, |sink| unsafe {
            for &(x, y) in rest {
                sink.AddLine(point(x, y))
            }
        });
    }
    pub fn arc(&self, (x, y): (f32, f32), r: f32, start: f32, angle: f32, w: f32, c: Color) {
        if angle >= 360. {
            let ellipse = D2D1_ELLIPSE {
                point: point(x, y),
                radiusX: r,
                radiusY: r,
            };
            unsafe {
                self.target
                    .DrawEllipse(&ellipse, self.tint(c), w, &self.stroke)
            }
            return;
        }
        let pos = |a: f32| {
            let (s, k) = a.to_radians().sin_cos();
            point(x + k * r, y + s * r)
        };
        let origin = pos(start);
        self.path(origin.X, origin.Y, w, c, |sink| unsafe {
            sink.AddArc(&D2D1_ARC_SEGMENT {
                point: pos(start + angle),
                size: D2D_SIZE_F {
                    width: r,
                    height: r,
                },
                rotationAngle: 0.,
                sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
                arcSize: if angle > 180. {
                    D2D1_ARC_SIZE_LARGE
                } else {
                    D2D1_ARC_SIZE_SMALL
                },
            })
        });
    }
    pub fn oval(&self, [x, y, w, h]: [f32; 4], c: Color, alpha: u8) {
        unsafe {
            self.brush.SetColor(&D2D1_COLOR_F {
                a: alpha as f32 / 255.,
                ..color(c)
            });
            self.target.FillEllipse(
                &D2D1_ELLIPSE {
                    point: point(x + w / 2., y + h / 2.),
                    radiusX: w / 2.,
                    radiusY: h / 2.,
                },
                &self.brush,
            )
        }
    }
    pub fn dot(&self, x: f32, y: f32, r: f32, c: Color) {
        self.oval([x - r, y - r, r * 2., r * 2.], c, 255)
    }

    pub fn outline(&self, b: [f32; 4], r: f32, w: f32, c: Color) {
        // Inset the stroke so its outside coincides with the fill bounds.
        let [x, y, bw, bh] = b;
        let inset = w / 2.;
        let shape = rounded([x + inset, y + inset, bw - w, bh - w], r - inset);
        unsafe {
            self.target
                .DrawRoundedRectangle(&shape, self.tint(c), w, None)
        }
    }
    pub fn fill(&self, b: [f32; 4], r: f32, c: Color) {
        unsafe {
            self.target
                .FillRoundedRectangle(&rounded(b, r), self.tint(c))
        }
    }
    pub fn gradient(&self, b: [f32; 4], r: f32, a: Color, z: Color) {
        let [x, y, w, h] = b;
        if w <= 0. || h <= 0. {
            return;
        }
        if a == z {
            self.fill(b, r, a);
            return;
        }
        unsafe {
            let stops = [
                D2D1_GRADIENT_STOP {
                    position: 0.,
                    color: color(a),
                },
                D2D1_GRADIENT_STOP {
                    position: 1.,
                    color: color(z),
                },
            ];
            let props = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                startPoint: point(x, y),
                endPoint: point(x + w, y + h),
            };
            let brush = self
                .target
                .CreateGradientStopCollection(&stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)
                .and_then(|s| self.target.CreateLinearGradientBrush(&props, None, &s));
            if let Ok(brush) = brush {
                self.target.FillRoundedRectangle(&rounded(b, r), &brush)
            } else {
                self.fill(b, r, a)
            }
        }
    }
    unsafe fn device_bitmap(&self) -> Option<ID2D1Bitmap> {
        static PIXELS: OnceLock<Option<Vec<u8>>> = OnceLock::new();
        let data = PIXELS.get_or_init(|| decode()).as_ref()?;
        let props = D2D1_BITMAP_PROPERTIES {
            pixelFormat: D2D1_PIXEL_FORMAT {
                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
            },
            dpiX: 96.,
            dpiY: 96.,
        };
        self.target
            .CreateBitmap(
                D2D_SIZE_U {
                    width: SIDE as u32,
                    height: SIDE as u32,
                },
                Some(data.as_ptr().cast()),
                SIDE as u32 * 4,
                &props,
            )
            .ok()
    }
    pub fn photo(&self) -> bool {
        let Some(photo) = &self.photo else {
            return false;
        };
        unsafe {
            self.target.DrawBitmap(
                photo,
                Some(&rect([-3., 40., 161., 161.])),
                1.,
                D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
                None,
            )
        }
        true
    }
}

const SIDE: i32 = 322;
const PARGB: i32 = 0x000e200b; // PixelFormat32bppPARGB from gdipluspixelformats.h

unsafe fn decode() -> Option<Vec<u8>> {
    use windows_sys::Win32::Graphics::GdiPlus::*;
    let startup = GdiplusStartupInput {
        GdiplusVersion: 1,
        SuppressExternalCodecs: 1,
        ..Default::default()
    };
    let mut token = 0;
    if GdiplusStartup(&mut token, &startup, null_mut()) != 0 {
        return None;
    }
    struct Session(usize);
    impl Drop for Session {
        fn drop(&mut self) {
            unsafe { GdiplusShutdown(self.0) }
        }
    }
    let _session = Session(token);
    let data = include_bytes!("../../M650L.png");
    let stream = SHCreateMemStream(data.as_ptr(), data.len() as u32);
    if stream.is_null() {
        return None;
    }
    let mut photo = null_mut();
    let mut image = null_mut();
    let mut graphics = null_mut();
    let mut pixels = vec![0u8; (SIDE * SIDE * 4) as usize];
    let mut success = false;
    if GdipLoadImageFromStream(stream, &mut photo) == 0 {
        if GdipCreateBitmapFromScan0(SIDE, SIDE, SIDE * 4, PARGB, pixels.as_mut_ptr(), &mut image)
            == 0
        {
            if GdipGetImageGraphicsContext(image.cast(), &mut graphics) == 0 {
                GdipSetInterpolationMode(graphics, InterpolationModeHighQualityBicubic);
                success = GdipDrawImageRect(graphics, photo, 0., 0., SIDE as f32, SIDE as f32) == 0;
                GdipDeleteGraphics(graphics);
            }
            GdipDisposeImage(image.cast());
        }
        GdipDisposeImage(photo);
    }
    // IStream starts with IUnknown. Keep our reference until the image has been disposed.
    let vtbl = *stream.cast::<*const IUnknown_Vtbl>();
    ((*vtbl).Release)(stream);
    success.then_some(pixels)
}
