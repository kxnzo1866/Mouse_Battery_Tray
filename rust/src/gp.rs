// Thin safe layer over GDI+ (drawing library of Windows): every object frees itself.
// Colours are 0xAARRGGBB.

use crate::win::w;
use std::{cell::RefCell, ffi::c_void, ptr::null_mut, rc::Rc};
use windows_sys::Win32::{Graphics::Gdi::HDC, UI::WindowsAndMessaging::HICON};

pub type Color = u32;
type P = *mut c_void;

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

pub fn rect(x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect { x, y, w, h }
}

impl Rect {
    pub fn right(&self) -> f32 {
        self.x + self.w
    }
    pub fn bottom(&self) -> f32 {
        self.y + self.h
    }
    pub fn inflate(&self, d: f32) -> Rect {
        rect(self.x - d, self.y - d, self.w + 2.0 * d, self.h + 2.0 * d)
    }
}

#[repr(C)]
struct Startup {
    version: u32,
    callback: P,
    no_thread: i32,
    no_codecs: i32,
}

macro_rules! gdiplus {
    ($($name:ident($($a:ident: $t:ty),*);)*) => {
        $( windows_targets::link!("gdiplus.dll" "system" fn $name($($a: $t),*) -> i32); )*
    };
}

gdiplus! {
    GdiplusStartup(token: *mut usize, input: *const Startup, output: P);
    GdipCreateFromHDC(hdc: HDC, g: *mut P);
    GdipGetImageGraphicsContext(image: P, g: *mut P);
    GdipDeleteGraphics(g: P);
    GdipFlush(g: P, mode: i32);
    GdipSetSmoothingMode(g: P, mode: i32);
    GdipSetPixelOffsetMode(g: P, mode: i32);
    GdipSetInterpolationMode(g: P, mode: i32);
    GdipSetCompositingMode(g: P, mode: i32);
    GdipSetTextRenderingHint(g: P, mode: i32);
    GdipGraphicsClear(g: P, color: u32);
    GdipSaveGraphics(g: P, state: *mut u32);
    GdipRestoreGraphics(g: P, state: u32);
    GdipTranslateWorldTransform(g: P, x: f32, y: f32, order: i32);
    GdipScaleWorldTransform(g: P, x: f32, y: f32, order: i32);
    GdipSetClipPath(g: P, path: P, mode: i32);
    GdipFillRectangle(g: P, brush: P, x: f32, y: f32, w: f32, h: f32);
    GdipFillEllipse(g: P, brush: P, x: f32, y: f32, w: f32, h: f32);
    GdipFillPolygon(g: P, brush: P, points: *const c_void, n: i32, mode: i32);
    GdipFillPath(g: P, brush: P, path: P);
    GdipDrawPath(g: P, pen: P, path: P);
    GdipDrawRectangle(g: P, pen: P, x: f32, y: f32, w: f32, h: f32);
    GdipDrawEllipse(g: P, pen: P, x: f32, y: f32, w: f32, h: f32);
    GdipDrawLines(g: P, pen: P, points: *const c_void, n: i32);
    GdipDrawImageRectRect(g: P, image: P, dx: f32, dy: f32, dw: f32, dh: f32, sx: f32, sy: f32, sw: f32, sh: f32, unit: i32, attributes: P, callback: P, data: P);
    GdipDrawString(g: P, text: *const u16, len: i32, font: P, layout: *const Rect, format: P, brush: P);
    GdipMeasureString(g: P, text: *const u16, len: i32, font: P, layout: *const Rect, format: P, bounds: *mut Rect, chars: *mut i32, lines: *mut i32);
    GdipCreateSolidFill(color: u32, brush: *mut P);
    GdipCreateLineBrushFromRectWithAngle(r: *const Rect, c1: u32, c2: u32, angle: f32, scalable: i32, wrap: i32, brush: *mut P);
    GdipCreatePathGradientFromPath(path: P, brush: *mut P);
    GdipSetPathGradientCenterColor(brush: P, color: u32);
    GdipSetPathGradientSurroundColorsWithCount(brush: P, colors: *const u32, n: *mut i32);
    GdipDeleteBrush(brush: P);
    GdipCreatePen1(color: u32, width: f32, unit: i32, pen: *mut P);
    GdipCreatePen2(brush: P, width: f32, unit: i32, pen: *mut P);
    GdipSetPenLineCap197819(pen: P, start: i32, end: i32, dash: i32);
    GdipSetPenLineJoin(pen: P, join: i32);
    GdipSetPenDashStyle(pen: P, style: i32);
    GdipDeletePen(pen: P);
    GdipCreatePath(mode: i32, path: *mut P);
    GdipDeletePath(path: P);
    GdipAddPathArc(path: P, x: f32, y: f32, w: f32, h: f32, start: f32, sweep: f32);
    GdipAddPathRectangle(path: P, x: f32, y: f32, w: f32, h: f32);
    GdipAddPathEllipse(path: P, x: f32, y: f32, w: f32, h: f32);
    GdipAddPathLine(path: P, x1: f32, y1: f32, x2: f32, y2: f32);
    GdipAddPathBezier(path: P, x1: f32, y1: f32, x2: f32, y2: f32, x3: f32, y3: f32, x4: f32, y4: f32);
    GdipAddPathPolygon(path: P, points: *const c_void, n: i32);
    GdipAddPathString(path: P, text: *const u16, len: i32, family: P, style: i32, size: f32, layout: *const Rect, format: P);
    GdipClosePathFigure(path: P);
    GdipGetPathWorldBounds(path: P, bounds: *mut Rect, matrix: P, pen: P);
    GdipTransformPath(path: P, matrix: P);
    GdipCreateMatrix2(m11: f32, m12: f32, m21: f32, m22: f32, dx: f32, dy: f32, matrix: *mut P);
    GdipDeleteMatrix(matrix: P);
    GdipCreateFontFamilyFromName(name: *const u16, collection: P, family: *mut P);
    GdipDeleteFontFamily(family: P);
    GdipCreateFont(family: P, size: f32, style: i32, unit: i32, font: *mut P);
    GdipDeleteFont(font: P);
    GdipCreateStringFormat(flags: i32, lang: u16, format: *mut P);
    GdipDeleteStringFormat(format: P);
    GdipStringFormatGetGenericTypographic(format: *mut P);
    GdipSetStringFormatAlign(format: P, align: i32);
    GdipSetStringFormatTrimming(format: P, trimming: i32);
    GdipCreateBitmapFromScan0(w: i32, h: i32, stride: i32, format: i32, data: P, bitmap: *mut P);
    GdipDisposeImage(image: P);
    GdipCreateHICONFromBitmap(bitmap: P, icon: *mut HICON);
    GdipCreateImageAttributes(a: *mut P);
    GdipDisposeImageAttributes(a: P);
    GdipSetImageAttributesWrapMode(a: P, wrap: i32, color: u32, clamp: i32);
}
windows_targets::link!("gdiplus.dll" "system" fn GdipSaveImageToFile(image: P, file: *const u16, encoder: *const windows_sys::core::GUID, params: P) -> i32);
windows_targets::link!("gdiplus.dll" "system" fn GdipCreateBitmapFromHBITMAP(hbm: P, palette: P, bitmap: *mut P) -> i32);

pub fn start() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| unsafe {
        let mut token = 0;
        GdiplusStartup(&mut token, &Startup { version: 1, callback: null_mut(), no_thread: 0, no_codecs: 0 }, null_mut());
    });
}

// Creates an object: null if GDI+ refuses (it then ignores the drawing calls that use it).
fn make(f: impl FnOnce(*mut P) -> i32) -> P {
    let mut p = null_mut();
    f(&mut p);
    p
}

macro_rules! owned {
    ($($name:ident $free:ident;)*) => {$(
        pub struct $name(P);
        impl Drop for $name {
            fn drop(&mut self) {
                if !self.0.is_null() {
                    unsafe { $free(self.0) };
                }
            }
        }
    )*};
}
owned! {
    Brush GdipDeleteBrush;
    Pen GdipDeletePen;
    Path GdipDeletePath;
    Bitmap GdipDisposeImage;
    Gfx GdipDeleteGraphics;
    Font GdipDeleteFont;
    Format GdipDeleteStringFormat;
}

impl Brush {
    pub fn solid(c: Color) -> Brush {
        Brush(make(|p| unsafe { GdipCreateSolidFill(c, p) }))
    }
    pub fn linear(r: Rect, from: Color, to: Color, angle: f32) -> Brush {
        Brush(make(|p| unsafe { GdipCreateLineBrushFromRectWithAngle(&r, from, to, angle, 0, 0, p) }))
    }
    // From the centre of the path to its edge.
    pub fn radial(path: &Path, center: Color, edge: Color) -> Brush {
        let b = Brush(make(|p| unsafe { GdipCreatePathGradientFromPath(path.0, p) }));
        unsafe {
            GdipSetPathGradientCenterColor(b.0, center);
            GdipSetPathGradientSurroundColorsWithCount(b.0, &edge, &mut 1);
        }
        b
    }
}

impl Pen {
    pub fn new(c: Color, width: f32) -> Pen {
        Pen(make(|p| unsafe { GdipCreatePen1(c, width, 0, p) }))
    }
    pub fn brush(b: &Brush, width: f32) -> Pen {
        Pen(make(|p| unsafe { GdipCreatePen2(b.0, width, 0, p) }))
    }
    pub fn round(self) -> Pen {
        unsafe {
            GdipSetPenLineCap197819(self.0, 2, 2, 0);
            GdipSetPenLineJoin(self.0, 2);
        }
        self
    }
    pub fn dotted(self) -> Pen {
        unsafe { GdipSetPenDashStyle(self.0, 2) };
        self
    }
}

impl Path {
    pub fn new() -> Path {
        Path(make(|p| unsafe { GdipCreatePath(0, p) }))
    }
    pub fn rounded(r: Rect, radius: f32) -> Path {
        let p = Path::new();
        let d = radius * 2.0;
        unsafe {
            if d <= 0.0 || d > r.w || d > r.h {
                GdipAddPathRectangle(p.0, r.x, r.y, r.w, r.h);
                return p;
            }
            GdipAddPathArc(p.0, r.x, r.y, d, d, 180.0, 90.0);
            GdipAddPathArc(p.0, r.right() - d, r.y, d, d, 270.0, 90.0);
            GdipAddPathArc(p.0, r.right() - d, r.bottom() - d, d, d, 0.0, 90.0);
            GdipAddPathArc(p.0, r.x, r.bottom() - d, d, d, 90.0, 90.0);
        }
        p.close()
    }
    pub fn line(self, x1: f32, y1: f32, x2: f32, y2: f32) -> Path {
        unsafe { GdipAddPathLine(self.0, x1, y1, x2, y2) };
        self
    }
    pub fn bezier(self, a: (f32, f32), b: (f32, f32), c: (f32, f32), d: (f32, f32)) -> Path {
        unsafe { GdipAddPathBezier(self.0, a.0, a.1, b.0, b.1, c.0, c.1, d.0, d.1) };
        self
    }
    pub fn polygon(self, p: &[(f32, f32)]) -> Path {
        unsafe { GdipAddPathPolygon(self.0, p.as_ptr() as P, p.len() as i32) };
        self
    }
    pub fn ellipse(self, r: Rect) -> Path {
        unsafe { GdipAddPathEllipse(self.0, r.x, r.y, r.w, r.h) };
        self
    }
    pub fn close(self) -> Path {
        unsafe { GdipClosePathFigure(self.0) };
        self
    }

    // Bold digits stretched to fill the height of `area`, centred, squeezed when they are too wide.
    pub fn digits(text: &str, area: Rect) -> Path {
        let p = Path::new();
        let t = w(text);
        let origin = rect(0.0, 0.0, 0.0, 0.0);
        let mut b = origin;
        unsafe {
            let family = make(|f| GdipCreateFontFamilyFromName(w("Segoe UI").as_ptr(), null_mut(), f));
            let format = make(|f| GdipStringFormatGetGenericTypographic(f)); // shared object: not freed
            GdipAddPathString(p.0, t.as_ptr(), -1, family, 1, 100.0, &origin, format);
            GdipDeleteFontFamily(family);
            GdipGetPathWorldBounds(p.0, &mut b, null_mut(), null_mut());
            if b.w > 0.0 && b.h > 0.0 {
                let sy = area.h / b.h;
                let sx = sy.min(area.w / b.w);
                let m = make(|m| GdipCreateMatrix2(sx, 0.0, 0.0, sy, area.x + (area.w - b.w * sx) / 2.0 - b.x * sx, area.y - b.y * sy, m));
                GdipTransformPath(p.0, m);
                GdipDeleteMatrix(m);
            }
        }
        p
    }
}

const PARGB: i32 = 0xE200B;

impl Bitmap {
    pub fn new(w: i32, h: i32) -> Bitmap {
        Bitmap(make(|p| unsafe { GdipCreateBitmapFromScan0(w, h, 0, PARGB, null_mut(), p) }))
    }
    pub fn from_hbitmap(h: P) -> Bitmap {
        Bitmap(make(|p| unsafe { GdipCreateBitmapFromHBITMAP(h, null_mut(), p) }))
    }
    pub fn gfx(&self) -> Gfx {
        Gfx(make(|p| unsafe { GdipGetImageGraphicsContext(self.0, p) }))
    }
    pub fn icon(&self) -> HICON {
        let mut h = null_mut();
        unsafe { GdipCreateHICONFromBitmap(self.0, &mut h) };
        h
    }
    pub fn save_png(&self, file: &str) -> bool {
        const PNG: windows_sys::core::GUID = windows_sys::core::GUID::from_u128(0x557cf406_1a04_11d3_9a73_0000f81ef32e);
        unsafe { GdipSaveImageToFile(self.0, w(file).as_ptr(), &PNG, null_mut()) == 0 }
    }
}

pub fn has_family(name: &str) -> bool {
    let f = make(|p| unsafe { GdipCreateFontFamilyFromName(w(name).as_ptr(), null_mut(), p) });
    if !f.is_null() {
        unsafe { GdipDeleteFontFamily(f) };
    }
    !f.is_null()
}

impl Font {
    // Fonts are kept for the whole run (a few per style). size in pixels.
    pub fn get(family: &str, size: f32) -> Rc<Font> {
        type Cache = Vec<(String, u32, Rc<Font>)>;
        thread_local!(static CACHE: RefCell<Cache> = const { RefCell::new(Vec::new()) });
        CACHE.with_borrow_mut(|c| {
            if let Some(f) = c.iter().find(|f| f.0 == family && f.1 == size.to_bits()) {
                return f.2.clone();
            }
            let font = Rc::new(Font(make(|p| unsafe {
                let f = make(|f| GdipCreateFontFamilyFromName(w(family).as_ptr(), null_mut(), f));
                let r = GdipCreateFont(f, size, 0, 2, p);
                GdipDeleteFontFamily(f);
                r
            })));
            c.push((family.into(), size.to_bits(), font.clone()));
            font
        })
    }
}

impl Format {
    // One line. ellipsis: "..." when it is too long.
    pub fn line(right: bool, ellipsis: bool) -> Format {
        let f = Format(make(|p| unsafe { GdipCreateStringFormat(0x1000, 0, p) }));
        unsafe {
            GdipSetStringFormatAlign(f.0, if right { 2 } else { 0 });
            if ellipsis {
                GdipSetStringFormatTrimming(f.0, 3);
            }
        }
        f
    }
}

pub const OFFSET_HIGH_QUALITY: i32 = 2;
pub const OFFSET_HALF: i32 = 4;

impl Gfx {
    pub fn from_hdc(hdc: HDC) -> Gfx {
        Gfx(make(|p| unsafe { GdipCreateFromHDC(hdc, p) }))
    }
    // Ends the pending drawing, before using the same surface with GDI.
    pub fn flush(&self) {
        unsafe { GdipFlush(self.0, 1) };
    }
    pub fn smooth(&self, offset: i32) {
        unsafe {
            GdipSetSmoothingMode(self.0, 4);
            GdipSetPixelOffsetMode(self.0, offset);
        }
    }
    pub fn clear(&self, c: Color) {
        unsafe {
            GdipSetCompositingMode(self.0, 1);
            GdipGraphicsClear(self.0, c);
            GdipSetCompositingMode(self.0, 0);
        }
    }
    pub fn text_mode(&self, clear_type: bool) {
        unsafe { GdipSetTextRenderingHint(self.0, if clear_type { 5 } else { 3 }) };
    }
    // Runs `f`, then restores the clipping, position and scale.
    pub fn scoped(&self, f: impl FnOnce()) {
        let mut state = 0;
        unsafe { GdipSaveGraphics(self.0, &mut state) };
        f();
        unsafe { GdipRestoreGraphics(self.0, state) };
    }
    pub fn clip(&self, p: &Path) {
        unsafe { GdipSetClipPath(self.0, p.0, 1) };
    }
    pub fn move_scale(&self, x: f32, y: f32, k: f32) {
        unsafe {
            GdipTranslateWorldTransform(self.0, x, y, 0);
            GdipScaleWorldTransform(self.0, k, k, 0);
        }
    }
    pub fn fill_rect(&self, b: &Brush, r: Rect) {
        unsafe { GdipFillRectangle(self.0, b.0, r.x, r.y, r.w, r.h) };
    }
    pub fn fill_ellipse(&self, b: &Brush, r: Rect) {
        unsafe { GdipFillEllipse(self.0, b.0, r.x, r.y, r.w, r.h) };
    }
    pub fn fill_polygon(&self, b: &Brush, p: &[(f32, f32)]) {
        unsafe { GdipFillPolygon(self.0, b.0, p.as_ptr() as P, p.len() as i32, 0) };
    }
    pub fn fill(&self, b: &Brush, p: &Path) {
        unsafe { GdipFillPath(self.0, b.0, p.0) };
    }
    pub fn stroke(&self, pen: &Pen, p: &Path) {
        unsafe { GdipDrawPath(self.0, pen.0, p.0) };
    }
    pub fn stroke_rect(&self, pen: &Pen, r: Rect) {
        unsafe { GdipDrawRectangle(self.0, pen.0, r.x, r.y, r.w, r.h) };
    }
    pub fn stroke_ellipse(&self, pen: &Pen, r: Rect) {
        unsafe { GdipDrawEllipse(self.0, pen.0, r.x, r.y, r.w, r.h) };
    }
    pub fn lines(&self, pen: &Pen, p: &[(f32, f32)]) {
        unsafe { GdipDrawLines(self.0, pen.0, p.as_ptr() as P, p.len() as i32) };
    }
    pub fn text(&self, s: &str, f: &Font, c: Color, r: Rect, fmt: &Format) {
        unsafe { GdipDrawString(self.0, w(s).as_ptr(), -1, f.0, &r, fmt.0, Brush::solid(c).0) };
    }
    pub fn text_width(&self, s: &str, f: &Font, r: Rect, fmt: &Format) -> f32 {
        let (mut b, mut chars, mut lines) = (rect(0.0, 0.0, 0.0, 0.0), 0, 0);
        unsafe { GdipMeasureString(self.0, w(s).as_ptr(), -1, f.0, &r, fmt.0, &mut b, &mut chars, &mut lines) };
        b.w
    }
    pub fn image(&self, b: &Bitmap, to: Rect, from: Rect) {
        self.image_with(b, to, from, null_mut());
    }
    fn image_with(&self, b: &Bitmap, to: Rect, from: Rect, attributes: P) {
        unsafe { GdipDrawImageRectRect(self.0, b.0, to.x, to.y, to.w, to.h, from.x, from.y, from.w, from.h, 2, attributes, null_mut(), null_mut()) };
    }
    // Enlarges without smoothing (preview sheet).
    pub fn pixelated(&self) {
        unsafe {
            GdipSetInterpolationMode(self.0, 5);
            GdipSetPixelOffsetMode(self.0, OFFSET_HALF);
        }
    }
}

// Cheap blur: shrink, then enlarge with smooth interpolation.
pub fn blur(src: &Bitmap, w: i32, h: i32, factor: i32) -> Bitmap {
    let (sw, sh) = ((w / factor).max(1), (h / factor).max(1));
    let full = rect(0.0, 0.0, w as f32, h as f32);
    let reduced = rect(0.0, 0.0, sw as f32, sh as f32);
    let (small, result) = (Bitmap::new(sw, sh), Bitmap::new(w, h));
    unsafe {
        let g = small.gfx();
        GdipSetInterpolationMode(g.0, 6);
        g.image(src, reduced, full);
        let g = result.gfx();
        let a = make(|a| GdipCreateImageAttributes(a));
        GdipSetImageAttributesWrapMode(a, 3, 0, 0); // no dark fringe at the edges
        GdipSetInterpolationMode(g.0, 7);
        g.image_with(&small, full, reduced, a);
        GdipDisposeImageAttributes(a);
    }
    result
}
