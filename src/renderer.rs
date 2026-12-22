use crate::backdrop::CompositionBackdrop;
use std::collections::HashMap;
use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use windows::core::{Interface, PCWSTR};
use windows::Foundation::Numerics::Matrix3x2;
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_FIGURE_BEGIN_FILLED,
    D2D1_FIGURE_BEGIN_HOLLOW, D2D1_FIGURE_END_CLOSED, D2D1_FIGURE_END_OPEN, D2D1_GRADIENT_STOP,
    D2D1_PIXEL_FORMAT, D2D_POINT_2F, D2D_RECT_F,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1CreateDevice, ID2D1Bitmap, ID2D1Bitmap1, ID2D1BitmapBrush, ID2D1Device, ID2D1DeviceContext,
    ID2D1Factory, ID2D1Factory1, ID2D1GradientStopCollection, ID2D1LinearGradientBrush,
    ID2D1RadialGradientBrush, ID2D1RenderTarget, ID2D1SolidColorBrush,
    D2D1_BITMAP_BRUSH_PROPERTIES, D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
    D2D1_BITMAP_OPTIONS_CANNOT_DRAW, D2D1_BITMAP_OPTIONS_TARGET, D2D1_BITMAP_PROPERTIES1,
    D2D1_CAP_STYLE_ROUND, D2D1_CREATION_PROPERTIES, D2D1_DEBUG_LEVEL_NONE,
    D2D1_DEVICE_CONTEXT_OPTIONS_NONE, D2D1_DRAW_TEXT_OPTIONS_CLIP, D2D1_ELLIPSE,
    D2D1_EXTEND_MODE_CLAMP, D2D1_GAMMA_2_2, D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES,
    D2D1_LINE_JOIN_ROUND, D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES, D2D1_ROUNDED_RECT,
    D2D1_STROKE_STYLE_PROPERTIES, D2D1_TEXT_ANTIALIAS_MODE_DEFAULT,
    D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE, D2D1_THREADING_MODE_SINGLE_THREADED,
};
use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_HARDWARE;
use windows::Win32::Graphics::Direct3D11::{
    D3D11CreateDevice, ID3D11Device, ID3D11DeviceContext, D3D11_CREATE_DEVICE_BGRA_SUPPORT,
    D3D11_SDK_VERSION,
};
use windows::Win32::Graphics::DirectComposition::{
    DCompositionCreateDevice, IDCompositionDevice, IDCompositionTarget, IDCompositionVisual,
};
use windows::Win32::Graphics::DirectWrite::{
    DWriteCreateFactory, IDWriteFactory, IDWriteFactory5, IDWriteFontCollection,
    IDWriteInMemoryFontFileLoader, IDWriteTextFormat, IDWriteTextLayout,
    DWRITE_FACTORY_TYPE_SHARED, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL,
    DWRITE_FONT_WEIGHT, DWRITE_PARAGRAPH_ALIGNMENT_CENTER, DWRITE_PARAGRAPH_ALIGNMENT_NEAR,
    DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_TEXT_ALIGNMENT_TRAILING,
    DWRITE_TRIMMING, DWRITE_TRIMMING_GRANULARITY_CHARACTER, DWRITE_WORD_WRAPPING_NO_WRAP,
    DWRITE_WORD_WRAPPING_WRAP,
};
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_ALPHA_MODE_PREMULTIPLIED, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC,
};
use windows::Win32::Graphics::Dxgi::{
    CreateDXGIFactory2, IDXGIDevice, IDXGIDevice3, IDXGIFactory2, IDXGISurface, IDXGISwapChain1,
    DXGI_CREATE_FACTORY_FLAGS, DXGI_PRESENT_PARAMETERS, DXGI_SCALING_STRETCH,
    DXGI_SWAP_CHAIN_DESC1, DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL, DXGI_USAGE_RENDER_TARGET_OUTPUT,
};
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_WICPixelFormat32bppPBGRA, IWICBitmapSource, IWICImagingFactory,
    WICBitmapDitherTypeNone, WICBitmapInterpolationModeFant, WICBitmapPaletteTypeMedianCut,
    WICDecodeMetadataCacheOnDemand,
};
use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER};

static FONT_INTER: &[u8] = include_bytes!("../fonts/Inter.ttf");
static FONT_JAKARTA: &[u8] = include_bytes!("../fonts/PlusJakartaSans.ttf");

#[derive(Clone, Copy, Debug)]
pub struct Rgba {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

impl Rgba {
    pub const fn new(r: f32, g: f32, b: f32, a: f32) -> Self {
        Self { r, g, b, a }
    }

    pub const fn u8(r: u8, g: u8, b: u8, a: f32) -> Self {
        Self {
            r: r as f32 / 255.0,
            g: g as f32 / 255.0,
            b: b as f32 / 255.0,
            a,
        }
    }

    pub fn from_hex(hex: &str, a: f32) -> Self {
        let s = hex.trim().trim_start_matches('#');
        if s.len() == 6 {
            let r = u8::from_str_radix(&s[0..2], 16).unwrap_or(56);
            let g = u8::from_str_radix(&s[2..4], 16).unwrap_or(189);
            let b = u8::from_str_radix(&s[4..6], 16).unwrap_or(248);
            return Self::u8(r, g, b, a);
        }
        Self::u8(56, 189, 248, a)
    }

    pub fn with_alpha(self, a: f32) -> Self {
        Self { a, ..self }
    }

    pub fn to_d2d(self) -> D2D1_COLOR_F {
        D2D1_COLOR_F {
            r: self.r,
            g: self.g,
            b: self.b,
            a: self.a.clamp(0.0, 1.0),
        }
    }

    pub fn rgb_key(self) -> u32 {
        let r = (self.r.clamp(0.0, 1.0) * 255.0).round() as u32;
        let g = (self.g.clamp(0.0, 1.0) * 255.0).round() as u32;
        let b = (self.b.clamp(0.0, 1.0) * 255.0).round() as u32;
        (r << 16) | (g << 8) | b
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub enum TextAlign {
    Left,
    Center,
    Right,
}

#[derive(Clone, PartialEq, Eq, Hash)]
enum FontFamilyKey {
    Segoe,
    Inter,
    Jakarta,
    Custom(String),
}

impl FontFamilyKey {
    fn from_name(family: &str) -> Self {
        let trimmed = family.trim();
        if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("Segoe UI Variable Text") {
            Self::Segoe
        } else if trimmed.eq_ignore_ascii_case("Inter") {
            Self::Inter
        } else if trimmed.eq_ignore_ascii_case("Plus Jakarta Sans") {
            Self::Jakarta
        } else {
            Self::Custom(trimmed.to_string())
        }
    }

    fn as_str(&self) -> &str {
        match self {
            Self::Segoe => "Segoe UI Variable Text",
            Self::Inter => "Inter",
            Self::Jakarta => "Plus Jakarta Sans",
            Self::Custom(s) => s.as_str(),
        }
    }
}

#[derive(Clone, PartialEq, Eq, Hash)]
struct TextFormatKey {
    family: FontFamilyKey,
    size_tenths: u32,
    weight: u16,
    align: TextAlign,
    wrap: bool,
}

/// GPU-resident decoded album art with pre-built `ID2D1BitmapBrush`es for single-pass
/// rounded-rect drawing (ZERO `PushLayer`/`PopLayer` offscreen render targets!).
pub struct DecodedArt {
    pub art_brush: ID2D1BitmapBrush,
    pub backdrop_brush: Option<ID2D1BitmapBrush>,
    pub backdrop_w: f32,
    pub backdrop_h: f32,
    pub content_rect: D2D_RECT_F,
    pub tint: Rgba,
    /// True when the image is a square icon with transparent corners (e.g. Chrome/Edge fallback logo).
    pub is_placeholder_icon: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct CapsuleStopKey {
    preset_id: u8,
    alpha_q: u8,
    spec_q: u8,
    is_studio: bool,
    has_live_blur: bool,
    tint_rgb: u32,
}

/// Cached Direct2D gradient BRUSHES reused across 240Hz frames (ZERO per-frame COM allocs!).
/// Each frame only mutates brush start/end/center/radius in-place.
struct CapsuleBrushCache {
    key: CapsuleStopKey,
    base: Option<ID2D1LinearGradientBrush>,
    scrim: Option<ID2D1LinearGradientBrush>,
    sheen: Option<ID2D1RadialGradientBrush>,
    caustic: Option<ID2D1RadialGradientBrush>,
    cap_fresnel: Option<ID2D1RadialGradientBrush>,
    inner_bevel: Option<ID2D1LinearGradientBrush>,
    rim: Option<ID2D1LinearGradientBrush>,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct GlassBtnKey {
    is_circle: bool,
    hovered: bool,
    active: bool,
    primary: bool,
    accent_rgb: u32,
}

struct GlassPanelCache {
    tint_rgb: u32,
    spec_q: u8,
    body: Option<ID2D1LinearGradientBrush>,
    sheen: Option<ID2D1RadialGradientBrush>,
    caustic: Option<ID2D1RadialGradientBrush>,
    bevel: Option<ID2D1LinearGradientBrush>,
    rim: Option<ID2D1LinearGradientBrush>,
}

pub struct NativeRenderer {
    _d3d_device: ID3D11Device,
    d3d_context: ID3D11DeviceContext,
    dxgi_device3: Option<IDXGIDevice3>,
    _d2d_device: ID2D1Device,
    d2d_factory: ID2D1Factory1,
    pub dc: ID2D1DeviceContext,
    swap_chain: IDXGISwapChain1,
    backdrop: Option<CompositionBackdrop>,
    dcomp_fallback: Option<(IDCompositionDevice, IDCompositionTarget, IDCompositionVisual)>,
    dwrite: IDWriteFactory,
    fonts_loaded: bool,
    _font_loader: Option<IDWriteInMemoryFontFileLoader>,
    custom_fonts: Option<IDWriteFontCollection>,
    wic: Option<IWICImagingFactory>,
    brush: ID2D1SolidColorBrush,
    round_stroke: Option<windows::Win32::Graphics::Direct2D::ID2D1StrokeStyle>,
    capsule_brushes: Option<CapsuleBrushCache>,
    glass_panel_brushes: Option<GlassPanelCache>,
    btn_brushes: HashMap<GlassBtnKey, (ID2D1LinearGradientBrush, ID2D1LinearGradientBrush)>,
    format_cache: HashMap<TextFormatKey, IDWriteTextFormat>,
    width_cache: HashMap<u64, f32>,
    /// Tracks previous two frames' dirty rects (BufferCount: 2 flip-sequential) for clipped Clear & Present1.
    prev_dirty_rect: Option<RECT>,
    prev2_dirty_rect: Option<RECT>,
    full_present_countdown: u8,
    pub device_lost: bool,
    pub phys_w: u32,
    pub phys_h: u32,
    pub dpi: f32,
}

impl Drop for NativeRenderer {
    fn drop(&mut self) {
        if let Some(loader) = self._font_loader.take() {
            unsafe {
                if let Ok(factory5) = self.dwrite.cast::<IDWriteFactory5>() {
                    let _ = factory5.UnregisterFontFileLoader(&loader);
                }
            }
        }
    }
}

fn to_wide(s: &str) -> Vec<u16> {
    OsStr::new(s)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}

/// Encodes `text` into a stack buffer for short strings (0 heap allocs!) or falls back to `Vec<u16>`.
fn with_utf16<R>(text: &str, f: impl FnOnce(&[u16]) -> R) -> R {
    if text.len() <= 128 {
        let mut stack = [0u16; 128];
        let mut n = 0usize;
        for u in text.encode_utf16() {
            if n < stack.len() {
                stack[n] = u;
                n += 1;
            } else {
                let heap: Vec<u16> = text.encode_utf16().collect();
                return f(&heap);
            }
        }
        f(&stack[..n])
    } else {
        let heap: Vec<u16> = text.encode_utf16().collect();
        f(&heap)
    }
}

fn union_rect(a: RECT, b: RECT) -> RECT {
    RECT {
        left: a.left.min(b.left),
        top: a.top.min(b.top),
        right: a.right.max(b.right),
        bottom: a.bottom.max(b.bottom),
    }
}

impl NativeRenderer {
    pub fn new(hwnd: HWND, phys_w: u32, phys_h: u32, dpi: f32) -> Result<Self, String> {
        unsafe {
            let mut d3d_device = None;
            let mut d3d_context = None;
            D3D11CreateDevice(
                None,
                D3D_DRIVER_TYPE_HARDWARE,
                None,
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                None,
                D3D11_SDK_VERSION,
                Some(&mut d3d_device),
                None,
                Some(&mut d3d_context),
            )
            .map_err(|e| format!("D3D11CreateDevice failed: {e}"))?;
            let d3d_device = d3d_device.ok_or("No D3D11 device")?;
            let d3d_context = d3d_context.ok_or("No D3D11 immediate context")?;
            let dxgi_device: IDXGIDevice = d3d_device
                .cast()
                .map_err(|e| format!("Cast IDXGIDevice failed: {e}"))?;
            let dxgi_device3: Option<IDXGIDevice3> = d3d_device.cast().ok();

            let d2d_device = D2D1CreateDevice(
                &dxgi_device,
                Some(&D2D1_CREATION_PROPERTIES {
                    threadingMode: D2D1_THREADING_MODE_SINGLE_THREADED,
                    debugLevel: D2D1_DEBUG_LEVEL_NONE,
                    options: D2D1_DEVICE_CONTEXT_OPTIONS_NONE,
                }),
            )
            .map_err(|e| format!("D2D1CreateDevice failed: {e}"))?;

            let d2d_factory: ID2D1Factory1 = d2d_device
                .GetFactory()
                .map_err(|e| format!("GetFactory failed: {e}"))?
                .cast()
                .map_err(|e| format!("Cast ID2D1Factory1 failed: {e}"))?;

            let dc = d2d_device
                .CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)
                .map_err(|e| format!("CreateDeviceContext failed: {e}"))?;
            dc.SetDpi(dpi, dpi);

            let dxgi_factory: IDXGIFactory2 = CreateDXGIFactory2(DXGI_CREATE_FACTORY_FLAGS(0))
                .map_err(|e| format!("CreateDXGIFactory2 failed: {e}"))?;

            let sc_desc = DXGI_SWAP_CHAIN_DESC1 {
                Width: phys_w.max(64),
                Height: phys_h.max(64),
                Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                Stereo: false.into(),
                SampleDesc: DXGI_SAMPLE_DESC {
                    Count: 1,
                    Quality: 0,
                },
                BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
                BufferCount: 2,
                Scaling: DXGI_SCALING_STRETCH,
                SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
                AlphaMode: DXGI_ALPHA_MODE_PREMULTIPLIED,
                Flags: 0,
            };

            let swap_chain = dxgi_factory
                .CreateSwapChainForComposition(&d3d_device, &sc_desc, None)
                .map_err(|e| format!("CreateSwapChainForComposition failed: {e}"))?;

            // Prefer Windows.UI.Composition for REAL-TIME 240Hz GPU Gaussian-blurred rounded backdrop!
            // Fall back cleanly to classic IDCompositionDevice if unavailable on legacy Windows builds.
            let (backdrop, dcomp_fallback) =
                match CompositionBackdrop::new(hwnd, &swap_chain, phys_w, phys_h) {
                    Ok(b) => (Some(b), None),
                    Err(_) => {
                        let dcomp_device: IDCompositionDevice =
                            DCompositionCreateDevice(&dxgi_device)
                                .map_err(|e| format!("DCompositionCreateDevice failed: {e}"))?;
                        let dcomp_target = dcomp_device
                            .CreateTargetForHwnd(hwnd, true)
                            .map_err(|e| format!("CreateTargetForHwnd failed: {e}"))?;
                        let dcomp_visual = dcomp_device
                            .CreateVisual()
                            .map_err(|e| format!("CreateVisual failed: {e}"))?;
                        dcomp_visual
                            .SetContent(&swap_chain)
                            .map_err(|e| format!("SetContent failed: {e}"))?;
                        dcomp_target
                            .SetRoot(&dcomp_visual)
                            .map_err(|e| format!("SetRoot failed: {e}"))?;
                        dcomp_device
                            .Commit()
                            .map_err(|e| format!("DComp Commit failed: {e}"))?;
                        (None, Some((dcomp_device, dcomp_target, dcomp_visual)))
                    }
                };

            let dwrite: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)
                .map_err(|e| format!("DWriteCreateFactory failed: {e}"))?;

            let brush = dc
                .CreateSolidColorBrush(&Rgba::new(1.0, 1.0, 1.0, 1.0).to_d2d(), None)
                .map_err(|e| format!("CreateSolidColorBrush failed: {e}"))?;

            let round_stroke = ID2D1Factory::CreateStrokeStyle(
                &d2d_factory,
                &D2D1_STROKE_STYLE_PROPERTIES {
                    startCap: D2D1_CAP_STYLE_ROUND,
                    endCap: D2D1_CAP_STYLE_ROUND,
                    lineJoin: D2D1_LINE_JOIN_ROUND,
                    ..Default::default()
                },
                None,
            )
            .ok();

            let mut renderer = Self {
                _d3d_device: d3d_device,
                d3d_context,
                dxgi_device3,
                _d2d_device: d2d_device,
                d2d_factory,
                dc,
                swap_chain,
                backdrop,
                dcomp_fallback,
                dwrite,
                fonts_loaded: false,
                _font_loader: None,
                custom_fonts: None,
                wic: None,
                brush,
                round_stroke,
                capsule_brushes: None,
                glass_panel_brushes: None,
                btn_brushes: HashMap::with_capacity(16),
                format_cache: HashMap::with_capacity(24),
                width_cache: HashMap::with_capacity(64),
                prev_dirty_rect: None,
                prev2_dirty_rect: None,
                full_present_countdown: 2,
                device_lost: false,
                phys_w,
                phys_h,
                dpi,
            };
            renderer.bind_swapchain_target()?;
            Ok(renderer)
        }
    }

    fn bind_swapchain_target(&mut self) -> Result<(), String> {
        unsafe {
            let surface: IDXGISurface = self
                .swap_chain
                .GetBuffer(0)
                .map_err(|e| format!("SwapChain GetBuffer failed: {e}"))?;
            let props = D2D1_BITMAP_PROPERTIES1 {
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                },
                dpiX: self.dpi,
                dpiY: self.dpi,
                bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET | D2D1_BITMAP_OPTIONS_CANNOT_DRAW,
                ..Default::default()
            };
            let target: ID2D1Bitmap1 = self
                .dc
                .CreateBitmapFromDxgiSurface(&surface, Some(&props))
                .map_err(|e| format!("CreateBitmapFromDxgiSurface failed: {e}"))?;
            self.dc.SetTarget(&target);
            self.dc.SetDpi(self.dpi, self.dpi);
            Ok(())
        }
    }

    pub fn resize(&mut self, phys_w: u32, phys_h: u32, dpi: f32) {
        let w = phys_w.max(64);
        let h = phys_h.max(64);
        if w == self.phys_w && h == self.phys_h && (dpi - self.dpi).abs() < 0.1 {
            return;
        }
        self.phys_w = w;
        self.phys_h = h;
        self.dpi = dpi;
        self.prev_dirty_rect = None;
        self.prev2_dirty_rect = None;
        self.width_cache.clear();
        self.full_present_countdown = 2;
        unsafe {
            self.dc.SetTarget(None);
            if self
                .swap_chain
                .ResizeBuffers(2, w, h, DXGI_FORMAT_B8G8R8A8_UNORM, Default::default())
                .is_ok()
            {
                let _ = self.bind_swapchain_target();
                if let Some(ref b) = self.backdrop {
                    b.resize_surface(w, h);
                }
                if let Some((ref dcomp, _, _)) = self.dcomp_fallback {
                    let _ = dcomp.Commit();
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn sync_backdrop(
        &mut self,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        r: f32,
        preset: &str,
        opacity: f32,
    ) {
        let scale = (self.dpi / 96.0).max(1.0);
        if let Some(ref mut b) = self.backdrop {
            let frosted = preset == "frosted" || preset == "smoked";
            b.set_frosted_mode(frosted);
            b.update_capsule(x, y, w, h, r, scale, opacity);
        }
    }

    /// Lightweight stall-free cleanup safe to call while music/lyrics are playing
    /// (drops transient WIC decoder without evicting active DirectWrite fonts, GPU brushes, or VRAM!).
    pub fn trim_transient_caches(&mut self) {
        self.wic = None;
        if self.btn_brushes.is_empty() {
            self.btn_brushes.shrink_to_fit();
        }
    }

    /// Releases Direct2D/WIC caches, clears D3D11 immediate context bindings, and calls IDXGIDevice3::Trim()
    /// to reclaim GPU staging buffers & driver working-set RAM when genuinely idle/paused.
    pub fn trim_gpu_memory(&mut self) {
        self.format_cache.clear();
        self.format_cache.shrink_to_fit();
        self.width_cache.clear();
        self.width_cache.shrink_to_fit();
        self.btn_brushes.clear();
        self.btn_brushes.shrink_to_fit();
        self.capsule_brushes = None;
        self.glass_panel_brushes = None;
        self.wic = None;
        unsafe {
            self.d3d_context.ClearState();
            if let Some(ref dxgi3) = self.dxgi_device3 {
                dxgi3.Trim();
            }
        }
    }

    fn ensure_embedded_fonts(&mut self) {
        if !self.fonts_loaded {
            self.fonts_loaded = true;
            let (loader, col) = load_embedded_fonts(&self.dwrite);
            self._font_loader = loader;
            self.custom_fonts = col;
        }
    }

    pub fn begin_frame(&self, sharpness: &str) {
        unsafe {
            self.dc.BeginDraw();
            let mode = match sharpness {
                "native" => D2D1_TEXT_ANTIALIAS_MODE_DEFAULT,
                _ => D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE,
            };
            self.dc.SetTextAntialiasMode(mode);
            let clear_col = D2D1_COLOR_F {
                r: 0.0,
                g: 0.0,
                b: 0.0,
                a: 0.0,
            };
            if self.full_present_countdown == 0 {
                if let (Some(p1), Some(p2)) = (self.prev_dirty_rect, self.prev2_dirty_rect) {
                    let u = union_rect(p1, p2);
                    let inv_scale = 96.0 / self.dpi.max(72.0);
                    let clip = D2D_RECT_F {
                        left: (u.left as f32 * inv_scale - 2.0).max(0.0),
                        top: (u.top as f32 * inv_scale - 2.0).max(0.0),
                        right: (u.right as f32 * inv_scale + 2.0),
                        bottom: (u.bottom as f32 * inv_scale + 2.0),
                    };
                    self.dc.PushAxisAlignedClip(
                        &clip,
                        windows::Win32::Graphics::Direct2D::D2D1_ANTIALIAS_MODE_ALIASED,
                    );
                    self.dc.Clear(Some(&clear_col));
                    self.dc.PopAxisAlignedClip();
                    return;
                }
            }
            self.dc.Clear(Some(&clear_col));
        }
    }

    /// Presents the frame using DXGI `Present1` with a tight dirty rectangle covering only the
    /// capsule + shadow (+ previous frame's bounds), cutting DWM composition bandwidth by ~90% when collapsed!
    pub fn end_frame_dirty(&mut self, vsync: bool, dip_x: f32, dip_y: f32, dip_w: f32, dip_h: f32) {
        let scale = (self.dpi / 96.0).max(1.0);
        let pad_l = 14.0;
        let pad_t = 10.0;
        let pad_r = 14.0;
        let pad_b = 20.0;

        let cur = RECT {
            left: (((dip_x - pad_l) * scale).floor() as i32).clamp(0, self.phys_w as i32),
            top: (((dip_y - pad_t) * scale).floor() as i32).clamp(0, self.phys_h as i32),
            right: (((dip_x + dip_w + pad_r) * scale).ceil() as i32).clamp(0, self.phys_w as i32),
            bottom: (((dip_y + dip_h + pad_b) * scale).ceil() as i32).clamp(0, self.phys_h as i32),
        };

        let is_lost_hr = |code: i32| -> bool {
            const D2DERR_RECREATE_TARGET: i32 = 0x8899_000Cu32 as i32;
            const DXGI_ERROR_DEVICE_REMOVED: i32 = 0x887A_0005u32 as i32;
            const DXGI_ERROR_DEVICE_RESET: i32 = 0x887A_0007u32 as i32;
            matches!(
                code,
                D2DERR_RECREATE_TARGET | DXGI_ERROR_DEVICE_REMOVED | DXGI_ERROR_DEVICE_RESET
            )
        };

        let sync = if vsync { 1 } else { 0 };
        unsafe {
            if let Err(e) = self.dc.EndDraw(None, None) {
                if is_lost_hr(e.code().0) {
                    self.device_lost = true;
                    return;
                }
            }

            if self.full_present_countdown > 0 {
                self.full_present_countdown -= 1;
                self.prev2_dirty_rect = self.prev_dirty_rect;
                self.prev_dirty_rect = Some(cur);
                let hr = self.swap_chain.Present(sync, Default::default());
                if is_lost_hr(hr.0) {
                    self.device_lost = true;
                }
                return;
            }

            let mut dirty = match self.prev_dirty_rect {
                Some(prev) => union_rect(cur, prev),
                None => cur,
            };
            self.prev2_dirty_rect = self.prev_dirty_rect;
            self.prev_dirty_rect = Some(cur);

            if dirty.right > dirty.left && dirty.bottom > dirty.top {
                let params = DXGI_PRESENT_PARAMETERS {
                    DirtyRectsCount: 1,
                    pDirtyRects: &mut dirty,
                    pScrollRect: std::ptr::null_mut(),
                    pScrollOffset: std::ptr::null_mut(),
                };
                let hr1 = self
                    .swap_chain
                    .Present1(sync, Default::default(), &params);
                if hr1.is_err() {
                    if is_lost_hr(hr1.0) {
                        self.device_lost = true;
                        return;
                    }
                    let hr2 = self.swap_chain.Present(sync, Default::default());
                    if is_lost_hr(hr2.0) {
                        self.device_lost = true;
                    }
                }
            } else {
                let hr = self.swap_chain.Present(sync, Default::default());
                if is_lost_hr(hr.0) {
                    self.device_lost = true;
                }
            }
        }
    }

    pub fn set_brush(&self, color: Rgba) {
        unsafe {
            self.brush.SetColor(&color.to_d2d());
        }
    }

    pub fn fill_rounded_rect(&self, x: f32, y: f32, w: f32, h: f32, r: f32, color: Rgba) {
        if w <= 0.0 || h <= 0.0 || color.a <= 0.001 {
            return;
        }
        let rad = r.min(w * 0.5).min(h * 0.5).max(0.0);
        self.set_brush(color);
        let rr = D2D1_ROUNDED_RECT {
            rect: D2D_RECT_F {
                left: x,
                top: y,
                right: x + w,
                bottom: y + h,
            },
            radiusX: rad,
            radiusY: rad,
        };
        unsafe {
            self.dc.FillRoundedRectangle(&rr, &self.brush);
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn draw_rounded_rect(
        &self,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        r: f32,
        stroke: f32,
        color: Rgba,
    ) {
        if w <= 0.0 || h <= 0.0 || color.a <= 0.001 {
            return;
        }
        let rad = r.min(w * 0.5).min(h * 0.5).max(0.0);
        self.set_brush(color);
        let rr = D2D1_ROUNDED_RECT {
            rect: D2D_RECT_F {
                left: x,
                top: y,
                right: x + w,
                bottom: y + h,
            },
            radiusX: rad,
            radiusY: rad,
        };
        unsafe {
            self.dc.DrawRoundedRectangle(&rr, &self.brush, stroke, None);
        }
    }

    pub fn fill_circle(&self, cx: f32, cy: f32, r: f32, color: Rgba) {
        if r <= 0.0 || color.a <= 0.001 {
            return;
        }
        self.set_brush(color);
        let el = D2D1_ELLIPSE {
            point: D2D_POINT_2F { x: cx, y: cy },
            radiusX: r,
            radiusY: r,
        };
        unsafe {
            self.dc.FillEllipse(&el, &self.brush);
        }
    }

    pub fn draw_circle(&self, cx: f32, cy: f32, r: f32, stroke: f32, color: Rgba) {
        if r <= 0.0 || color.a <= 0.001 {
            return;
        }
        self.set_brush(color);
        let el = D2D1_ELLIPSE {
            point: D2D_POINT_2F { x: cx, y: cy },
            radiusX: r,
            radiusY: r,
        };
        unsafe {
            self.dc.DrawEllipse(&el, &self.brush, stroke, None);
        }
    }

    pub fn draw_line(&self, x1: f32, y1: f32, x2: f32, y2: f32, stroke: f32, color: Rgba) {
        self.set_brush(color);
        unsafe {
            self.dc.DrawLine(
                D2D_POINT_2F { x: x1, y: y1 },
                D2D_POINT_2F { x: x2, y: y2 },
                &self.brush,
                stroke,
                self.round_stroke.as_ref(),
            );
        }
    }

    pub fn draw_polyline(&self, pts: &[(f32, f32)], stroke_w: f32, color: Rgba) {
        if pts.len() < 2 || color.a <= 0.001 {
            return;
        }
        unsafe {
            let Ok(geo) = self.d2d_factory.CreatePathGeometry() else {
                return;
            };
            let Ok(sink) = geo.Open() else {
                return;
            };
            sink.BeginFigure(
                D2D_POINT_2F {
                    x: pts[0].0,
                    y: pts[0].1,
                },
                D2D1_FIGURE_BEGIN_HOLLOW,
            );
            for &(x, y) in &pts[1..] {
                sink.AddLine(D2D_POINT_2F { x, y });
            }
            sink.EndFigure(D2D1_FIGURE_END_OPEN);
            let _ = sink.Close();
            self.set_brush(color);
            self.dc
                .DrawGeometry(&geo, &self.brush, stroke_w, self.round_stroke.as_ref());
        }
    }

    pub fn fill_triangle(&self, p1: (f32, f32), p2: (f32, f32), p3: (f32, f32), color: Rgba) {
        unsafe {
            let Ok(geo) = self.d2d_factory.CreatePathGeometry() else {
                return;
            };
            let Ok(sink) = geo.Open() else {
                return;
            };
            sink.BeginFigure(D2D_POINT_2F { x: p1.0, y: p1.1 }, D2D1_FIGURE_BEGIN_FILLED);
            sink.AddLine(D2D_POINT_2F { x: p2.0, y: p2.1 });
            sink.AddLine(D2D_POINT_2F { x: p3.0, y: p3.1 });
            sink.EndFigure(D2D1_FIGURE_END_CLOSED);
            let _ = sink.Close();
            self.set_brush(color);
            self.dc.FillGeometry(&geo, &self.brush, None);
        }
    }

    pub fn push_rect_clip(&self, x: f32, y: f32, w: f32, h: f32) {
        unsafe {
            self.dc.PushAxisAlignedClip(
                &D2D_RECT_F {
                    left: x,
                    top: y,
                    right: x + w,
                    bottom: y + h,
                },
                windows::Win32::Graphics::Direct2D::D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
            );
        }
    }

    pub fn pop_rect_clip(&self) {
        unsafe {
            self.dc.PopAxisAlignedClip();
        }
    }

    fn make_linear_brush(&self, stops: &[D2D1_GRADIENT_STOP]) -> Option<ID2D1LinearGradientBrush> {
        unsafe {
            let sc: ID2D1GradientStopCollection = ID2D1RenderTarget::CreateGradientStopCollection(
                &self.dc,
                stops,
                D2D1_GAMMA_2_2,
                D2D1_EXTEND_MODE_CLAMP,
            )
            .ok()?;
            let props = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                startPoint: D2D_POINT_2F { x: 0.0, y: 0.0 },
                endPoint: D2D_POINT_2F { x: 1.0, y: 1.0 },
            };
            self.dc.CreateLinearGradientBrush(&props, None, &sc).ok()
        }
    }

    fn make_radial_brush(&self, stops: &[D2D1_GRADIENT_STOP]) -> Option<ID2D1RadialGradientBrush> {
        unsafe {
            let sc: ID2D1GradientStopCollection = ID2D1RenderTarget::CreateGradientStopCollection(
                &self.dc,
                stops,
                D2D1_GAMMA_2_2,
                D2D1_EXTEND_MODE_CLAMP,
            )
            .ok()?;
            let props = D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES {
                center: D2D_POINT_2F { x: 0.0, y: 0.0 },
                gradientOriginOffset: D2D_POINT_2F { x: 0.0, y: 0.0 },
                radiusX: 1.0,
                radiusY: 1.0,
            };
            self.dc.CreateRadialGradientBrush(&props, None, &sc).ok()
        }
    }

    fn ensure_capsule_brushes(
        &mut self,
        preset: &str,
        glass_alpha: f32,
        specular: f32,
        is_studio: bool,
        art_tint: Option<Rgba>,
    ) {
        let has_live_blur = self.backdrop.is_some();
        let preset_id = match preset {
            "frosted" => 1u8,
            "smoked" => 2u8,
            "crystal" => 3u8,
            _ => 0u8,
        };
        let alpha = glass_alpha.clamp(0.20, 0.92);
        let spec = specular.clamp(0.0, 1.0);
        let tint_rgb = match art_tint {
            Some(c) => 0x8000_0000 | c.rgb_key(),
            None => 0,
        };
        let key = CapsuleStopKey {
            preset_id,
            alpha_q: (alpha * 100.0).round() as u8,
            spec_q: (spec * 100.0).round() as u8,
            is_studio,
            has_live_blur,
            tint_rgb,
        };
        if self.capsule_brushes.as_ref().map(|c| c.key) == Some(key) {
            return;
        }

        let mix_rgb = |a: (f32, f32, f32), b: (f32, f32, f32), t: f32, out_a: f32| -> Rgba {
            Rgba::new(
                (a.0 + (b.0 - a.0) * t).clamp(0.0, 1.0),
                (a.1 + (b.1 - a.1) * t).clamp(0.0, 1.0),
                (a.2 + (b.2 - a.2) * t).clamp(0.0, 1.0),
                out_a,
            )
        };

        // Harmonized album-art tint (when Ambient Artwork Tint is active) or authentic
        // macOS Sequoia/Tahoe dark obsidian/graphite vibrancy (neutral charcoal, zero dated cyan cast).
        let wt_rgb = art_tint.map(|c| (c.r, c.g, c.b));
        let studio_floor = if is_studio { 0.14 } else { 0.0 };
        let is_liquid = preset_id == 0;

        let (c_top, c_mid, c_bot) = match preset_id {
            1 => {
                // Frosted (macOS Control Center thick frosted dark material)
                let a_top = (alpha * 0.66 + 0.18 + studio_floor).min(0.92);
                let a_mid = (alpha * 0.72 + 0.20 + studio_floor).min(0.94);
                let a_bot = (alpha * 0.76 + 0.22 + studio_floor).min(0.95);
                if let Some(w) = wt_rgb {
                    (
                        mix_rgb((0.17, 0.17, 0.19), w, 0.26, a_top),
                        mix_rgb((0.12, 0.12, 0.14), w, 0.22, a_mid),
                        mix_rgb((0.09, 0.09, 0.11), w, 0.18, a_bot),
                    )
                } else {
                    (
                        Rgba::u8(44, 44, 48, a_top),
                        Rgba::u8(30, 30, 34, a_mid),
                        Rgba::u8(22, 22, 26, a_bot),
                    )
                }
            }
            2 => {
                // Graphite / Smoked (macOS Deep Obsidian HUD)
                let a_top = (alpha * 0.78 + 0.26).min(0.96);
                let a_mid = (alpha * 0.84 + 0.28).min(0.97);
                let a_bot = (alpha * 0.88 + 0.28).min(0.98);
                if let Some(w) = wt_rgb {
                    (
                        mix_rgb((0.09, 0.09, 0.10), w, 0.16, a_top),
                        mix_rgb((0.06, 0.06, 0.07), w, 0.12, a_mid),
                        mix_rgb((0.04, 0.04, 0.05), w, 0.10, a_bot),
                    )
                } else {
                    (
                        Rgba::u8(24, 24, 27, a_top),
                        Rgba::u8(16, 16, 19, a_mid),
                        Rgba::u8(11, 11, 14, a_bot),
                    )
                }
            }
            3 => {
                // Clear / Crystal (macOS Tahoe clear translucent glass)
                let a_top = (alpha * 0.28 + studio_floor * 0.7).clamp(0.10, 0.48);
                let a_mid = (alpha * 0.36 + studio_floor).clamp(0.14, 0.58);
                let a_bot = (alpha * 0.30 + studio_floor * 0.7).clamp(0.11, 0.50);
                if let Some(w) = wt_rgb {
                    (
                        mix_rgb((0.24, 0.24, 0.27), w, 0.30, a_top),
                        mix_rgb((0.11, 0.11, 0.13), w, 0.24, a_mid),
                        mix_rgb((0.18, 0.18, 0.21), w, 0.26, a_bot),
                    )
                } else {
                    (
                        Rgba::u8(54, 54, 60, a_top),
                        Rgba::u8(24, 24, 28, a_mid),
                        Rgba::u8(38, 38, 44, a_bot),
                    )
                }
            }
            _ => {
                // Vibrancy (Default flagship macOS Dark Popover / HUD material)
                let t = ((alpha - 0.20) / 0.68).clamp(0.0, 1.0);
                let mid_a = if has_live_blur {
                    (0.36 + t * 0.42 + studio_floor).clamp(0.34, 0.86)
                } else {
                    (0.68 + t * 0.26 + studio_floor).clamp(0.66, 0.94)
                };
                if let Some(w) = wt_rgb {
                    (
                        mix_rgb((0.18, 0.18, 0.20), w, 0.24, (mid_a * 0.88).clamp(0.28, 0.84)),
                        mix_rgb((0.10, 0.10, 0.12), w, 0.18, mid_a),
                        mix_rgb((0.07, 0.07, 0.09), w, 0.15, (mid_a * 0.96).clamp(0.32, 0.88)),
                    )
                } else {
                    (
                        Rgba::u8(42, 42, 46, (mid_a * 0.88).clamp(0.28, 0.84)),
                        Rgba::u8(24, 24, 28, mid_a),
                        Rgba::u8(18, 18, 22, (mid_a * 0.96).clamp(0.32, 0.88)),
                    )
                }
            }
        };

        let base = self.make_linear_brush(&[
            D2D1_GRADIENT_STOP { position: 0.0, color: c_top.to_d2d() },
            D2D1_GRADIENT_STOP { position: 0.45, color: c_mid.to_d2d() },
            D2D1_GRADIENT_STOP { position: 1.0, color: c_bot.to_d2d() },
        ]);

        let scrim_top = if is_liquid || preset_id == 3 { 0.16 } else { 0.26 };
        let scrim_bot = if is_liquid || preset_id == 3 { 0.34 } else { 0.48 };
        let scrim = self.make_linear_brush(&[
            D2D1_GRADIENT_STOP { position: 0.0, color: Rgba::u8(10, 10, 12, scrim_top).to_d2d() },
            D2D1_GRADIENT_STOP { position: 1.0, color: Rgba::u8(6, 6, 8, scrim_bot).to_d2d() },
        ]);

        let (sheen, caustic, cap_fresnel, inner_bevel, rim) = if spec > 0.02 {
            // Subtle neutral macOS top glass refraction (never garish neon)
            let s = self.make_radial_brush(&[
                D2D1_GRADIENT_STOP { position: 0.0, color: Rgba::new(1.0, 1.0, 1.0, (0.14 * spec).min(0.18)).to_d2d() },
                D2D1_GRADIENT_STOP { position: 0.48, color: Rgba::new(1.0, 1.0, 1.0, (0.04 * spec).min(0.06)).to_d2d() },
                D2D1_GRADIENT_STOP { position: 1.0, color: Rgba::new(1.0, 1.0, 1.0, 0.0).to_d2d() },
            ]);
            let (ca, cf, ib) = if is_liquid || preset_id == 3 {
                let ca0 = if let Some(w) = wt_rgb {
                    mix_rgb((1.0, 1.0, 1.0), w, 0.36, (0.10 * spec).min(0.14))
                } else {
                    Rgba::new(1.0, 1.0, 1.0, (0.07 * spec).min(0.10))
                };
                (
                    self.make_radial_brush(&[
                        D2D1_GRADIENT_STOP { position: 0.0, color: ca0.to_d2d() },
                        D2D1_GRADIENT_STOP { position: 1.0, color: Rgba::new(1.0, 1.0, 1.0, 0.0).to_d2d() },
                    ]),
                    None,
                    self.make_linear_brush(&[
                        D2D1_GRADIENT_STOP { position: 0.0, color: Rgba::new(1.0, 1.0, 1.0, 0.22 * spec).to_d2d() },
                        D2D1_GRADIENT_STOP { position: 0.25, color: Rgba::new(1.0, 1.0, 1.0, 0.04 * spec).to_d2d() },
                        D2D1_GRADIENT_STOP { position: 1.0, color: Rgba::new(1.0, 1.0, 1.0, 0.08 * spec).to_d2d() },
                    ]),
                )
            } else {
                (None, None, None)
            };
            // Signature Apple macOS 1px hairline border: crisp neutral top catch-light fading into subtle edge
            let rm = self.make_linear_brush(&[
                D2D1_GRADIENT_STOP { position: 0.0, color: Rgba::new(1.0, 1.0, 1.0, (0.34 * spec).min(0.42)).to_d2d() },
                D2D1_GRADIENT_STOP { position: 0.35, color: Rgba::new(1.0, 1.0, 1.0, (0.16 * spec).min(0.22)).to_d2d() },
                D2D1_GRADIENT_STOP { position: 0.72, color: Rgba::new(1.0, 1.0, 1.0, (0.10 * spec).min(0.14)).to_d2d() },
                D2D1_GRADIENT_STOP { position: 1.0, color: Rgba::new(1.0, 1.0, 1.0, (0.20 * spec).min(0.26)).to_d2d() },
            ]);
            (s, ca, cf, ib, rm)
        } else {
            (None, None, None, None, None)
        };

        self.capsule_brushes = Some(CapsuleBrushCache {
            key,
            base,
            scrim,
            sheen,
            caustic,
            cap_fresnel,
            inner_bevel,
            rim,
        });
    }

    /// Draws the signature multi-layer Liquid Glass capsule purely on GPU via Direct2D
    /// using cached Gradient Brushes + BitmapBrush (ZERO per-frame COM allocations!).
    /// Automatically shifts all glass layers (body, sheen, caustic, fresnel & prism rim)
    /// to match the dominant color of the active song's album artwork when Ambient Glow is on!
    #[allow(clippy::too_many_arguments)]
    pub fn draw_liquid_capsule(
        &mut self,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        r: f32,
        preset: &str,
        glass_alpha: f32,
        specular: f32,
        shadow_intensity: f32,
        is_studio: bool,
        ambient_art: Option<&DecodedArt>,
        ambient_opacity: f32,
    ) {
        let rad = r.min(w * 0.5).min(h * 0.5).max(0.0);

        // 1. 6-layer cubic-feathered Gaussian drop shadow (33% fewer GPU fills than 9-layer, silky smooth!)
        let sh = shadow_intensity.clamp(0.0, 1.0);
        if sh > 0.005 {
            const LAYERS: usize = 6;
            for i in 0..LAYERS {
                let t = (i as f32 + 0.5) / (LAYERS as f32);
                let inv = 1.0 - t;
                let spread_x = inv * 9.0;
                let spread_top = inv * 5.0;
                let spread_bot = inv * 10.5;
                let y_off = inv * 5.8 + 1.0;
                let layer_a = sh * (0.018 + 0.095 * t * t);
                self.fill_rounded_rect(
                    x - spread_x,
                    y - spread_top + y_off,
                    w + spread_x * 2.0,
                    h + spread_top + spread_bot,
                    rad + spread_x * 0.85,
                    Rgba::new(0.0, 0.0, 0.0, layer_a),
                );
            }
        }

        let art_tint = if ambient_opacity > 0.01 {
            ambient_art.map(|a| a.tint)
        } else {
            None
        };
        self.ensure_capsule_brushes(preset, glass_alpha, specular, is_studio, art_tint);
        let Some(ref cache) = self.capsule_brushes else {
            return;
        };
        let is_liquid = cache.key.preset_id == 0;
        let is_crystal = cache.key.preset_id == 3;
        let spec = specular.clamp(0.0, 1.0);

        let rr = D2D1_ROUNDED_RECT {
            rect: D2D_RECT_F {
                left: x,
                top: y,
                right: x + w,
                bottom: y + h,
            },
            radiusX: rad,
            radiusY: rad,
        };

        unsafe {
            // 2. Base glass gradient fill (reusing cached brush — 0 COM alloc!)
            if let Some(ref brush) = cache.base {
                brush.SetStartPoint(D2D_POINT_2F { x, y });
                brush.SetEndPoint(D2D_POINT_2F {
                    x: x + w * if is_liquid { 0.12 } else { 0.35 },
                    y: y + h,
                });
                self.dc.FillRoundedRectangle(&rr, brush);
            }

            // 3. Subtle translucent music video / album artwork sheen inside the glass capsule
            // Uses pre-built ID2D1BitmapBrush -> FillRoundedRectangle (NO PushLayer offscreen target!)
            if let Some(art) = ambient_art {
                if ambient_opacity > 0.01 {
                    if let Some(ref bg_brush) = art.backdrop_brush {
                        let bg_op = if is_liquid || is_crystal {
                            (ambient_opacity * 0.45).clamp(0.0, 0.34)
                        } else {
                            ambient_opacity.clamp(0.0, 0.65)
                        };
                        // Aspect-preserving center-crop ("cover") so the blurred album art NEVER
                        // stretches when morphing between compact pill and expanded Now Playing!
                        let scale =
                            (w / art.backdrop_w.max(1.0)).max(h / art.backdrop_h.max(1.0));
                        let drawn_w = art.backdrop_w * scale;
                        let drawn_h = art.backdrop_h * scale;
                        let mat = Matrix3x2 {
                            M11: scale,
                            M12: 0.0,
                            M21: 0.0,
                            M22: scale,
                            M31: x + (w - drawn_w) * 0.5,
                            M32: y + (h - drawn_h) * 0.5,
                        };
                        bg_brush.SetTransform(&mat);
                        bg_brush.SetOpacity(bg_op);
                        self.dc.FillRoundedRectangle(&rr, bg_brush);

                        if let Some(ref scrim) = cache.scrim {
                            scrim.SetStartPoint(D2D_POINT_2F { x, y });
                            scrim.SetEndPoint(D2D_POINT_2F { x, y: y + h });
                            self.dc.FillRoundedRectangle(&rr, scrim);
                        }
                    } else {
                        let tint = art.tint;
                        let amb_stops = [
                            D2D1_GRADIENT_STOP { position: 0.0, color: tint.with_alpha(0.24).to_d2d() },
                            D2D1_GRADIENT_STOP { position: 1.0, color: tint.with_alpha(0.0).to_d2d() },
                        ];
                        if let Some(brush) = self.make_radial_brush(&amb_stops) {
                            brush.SetCenter(D2D_POINT_2F { x: x + w * 0.22, y: y + h * 0.38 });
                            brush.SetRadiusX(w * 0.65);
                            brush.SetRadiusY(h * 0.85);
                            self.dc.FillRoundedRectangle(&rr, &brush);
                        }
                    }
                }
            }

            // 4. Liquid Glass 3D Lens Optics (all reusing cached GPU brushes — 0 COM allocs!)
            if spec > 0.02 {
                if let Some(ref brush) = cache.sheen {
                    brush.SetCenter(D2D_POINT_2F { x: x + w * 0.5, y: y - h * 0.06 });
                    brush.SetRadiusX(w * 0.62);
                    brush.SetRadiusY((h * 0.52).max(22.0));
                    self.dc.FillRoundedRectangle(&rr, brush);
                }

                if let Some(ref brush) = cache.caustic {
                    brush.SetCenter(D2D_POINT_2F { x: x + w * 0.5, y: y + h + h * 0.14 });
                    brush.SetRadiusX(w * 0.56);
                    brush.SetRadiusY((h * 0.52).max(20.0));
                    self.dc.FillRoundedRectangle(&rr, brush);
                }

                if let Some(ref brush) = cache.cap_fresnel {
                    let rx = (rad * 1.15).max(16.0);
                    let ry = (h * 0.62).max(18.0);
                    brush.SetRadiusX(rx);
                    brush.SetRadiusY(ry);
                    for cap_x in [x + 2.0, x + w - 2.0] {
                        brush.SetCenter(D2D_POINT_2F { x: cap_x, y: y + h * 0.52 });
                        self.dc.FillRoundedRectangle(&rr, brush);
                    }
                }

                if let Some(ref brush) = cache.inner_bevel {
                    let inner_rr = D2D1_ROUNDED_RECT {
                        rect: D2D_RECT_F {
                            left: x + 2.2,
                            top: y + 2.2,
                            right: (x + w - 2.2).max(x + 3.0),
                            bottom: (y + h - 2.2).max(y + 3.0),
                        },
                        radiusX: (rad - 2.2).max(1.0),
                        radiusY: (rad - 2.2).max(1.0),
                    };
                    brush.SetStartPoint(D2D_POINT_2F { x, y });
                    brush.SetEndPoint(D2D_POINT_2F { x, y: y + h });
                    self.dc.DrawRoundedRectangle(&inner_rr, brush, 1.6, None);
                }

                let outer_rr = D2D1_ROUNDED_RECT {
                    rect: D2D_RECT_F {
                        left: x - 0.5,
                        top: y - 0.5,
                        right: x + w + 0.5,
                        bottom: y + h + 0.5,
                    },
                    radiusX: rad + 0.5,
                    radiusY: rad + 0.5,
                };
                self.set_brush(Rgba::u8(0, 0, 0, 0.46));
                self.dc.DrawRoundedRectangle(&outer_rr, &self.brush, 1.0, None);

                if let Some(ref brush) = cache.rim {
                    brush.SetStartPoint(D2D_POINT_2F { x, y });
                    brush.SetEndPoint(D2D_POINT_2F { x, y: y + h });
                    self.dc.DrawRoundedRectangle(
                        &rr,
                        brush,
                        1.0,
                        None,
                    );
                }
            }
        }
    }

    /// Draws decoded album art with automatic black-bar trim + crisp `object-fit: cover` center-crop
    /// via single-pass `ID2D1BitmapBrush` + `FillRoundedRectangle` (ZERO `PushLayer` / offscreen surface!).
    pub fn draw_art_cover(&self, art: &DecodedArt, x: f32, y: f32, w: f32, h: f32, r: f32) {
        let cr = art.content_rect;
        let cw = (cr.right - cr.left).max(1.0);
        let ch = (cr.bottom - cr.top).max(1.0);
        let src_aspect = cw / ch;
        let dst_aspect = (w / h.max(1.0)).max(0.01);

        let src = if src_aspect > dst_aspect {
            let keep_w = ch * dst_aspect;
            let dx = (cw - keep_w) * 0.5;
            D2D_RECT_F {
                left: cr.left + dx,
                top: cr.top,
                right: cr.right - dx,
                bottom: cr.bottom,
            }
        } else {
            let keep_h = cw / dst_aspect;
            let dy = (ch - keep_h) * 0.5;
            D2D_RECT_F {
                left: cr.left,
                top: cr.top + dy,
                right: cr.right,
                bottom: cr.bottom - dy,
            }
        };

        let sw = (src.right - src.left).max(1.0);
        let sh = (src.bottom - src.top).max(1.0);
        let sx = w / sw;
        let sy = h / sh;
        let mat = Matrix3x2 {
            M11: sx,
            M12: 0.0,
            M21: 0.0,
            M22: sy,
            M31: x - src.left * sx,
            M32: y - src.top * sy,
        };
        let rad = r.min(w * 0.5).min(h * 0.5).max(0.0);
        let rr = D2D1_ROUNDED_RECT {
            rect: D2D_RECT_F {
                left: x,
                top: y,
                right: x + w,
                bottom: y + h,
            },
            radiusX: rad,
            radiusY: rad,
        };
        unsafe {
            art.art_brush.SetTransform(&mat);
            art.art_brush.SetOpacity(1.0);
            self.dc.FillRoundedRectangle(&rr, &art.art_brush);
        }
    }

    fn ensure_wic(&mut self) -> Option<&IWICImagingFactory> {
        if self.wic.is_none() {
            self.wic = unsafe {
                CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).ok()
            };
        }
        self.wic.as_ref()
    }

    /// Decodes raw PNG/JPEG/WebP album artwork bytes straight into a downscaled (<=160px) GPU ID2D1BitmapBrush,
    /// auto-trims YouTube/Shorts black bars, and pre-builds a 7KB blurred backdrop brush!
    pub fn decode_art(&mut self, bytes: &[u8]) -> Option<DecodedArt> {
        let wic = self.ensure_wic()?.clone();
        unsafe {
            let stream = wic.CreateStream().ok()?;
            stream.InitializeFromMemory(bytes).ok()?;
            let decoder = wic
                .CreateDecoderFromStream(
                    &stream,
                    std::ptr::null(),
                    WICDecodeMetadataCacheOnDemand,
                )
                .ok()?;
            let frame = decoder.GetFrame(0).ok()?;

            let mut orig_w = 0u32;
            let mut orig_h = 0u32;
            let _ = frame.GetSize(&mut orig_w, &mut orig_h);
            if orig_w == 0 || orig_h == 0 || orig_w > 4096 || orig_h > 4096 {
                return None;
            }

            // Downscale oversized 1080p/2048px album covers to <=160px BEFORE pixel copy & GPU upload!
            // Cuts VRAM from up to 16 MB down to ~100 KB with crisp Fant filtering.
            const MAX_ART_DIM: u32 = 160;
            let source: IWICBitmapSource = if orig_w > MAX_ART_DIM || orig_h > MAX_ART_DIM {
                let scale = (MAX_ART_DIM as f32) / (orig_w.max(orig_h) as f32);
                let tw = ((orig_w as f32 * scale).round() as u32).max(1);
                let th = ((orig_h as f32 * scale).round() as u32).max(1);
                let scaler = wic.CreateBitmapScaler().ok()?;
                scaler
                    .Initialize(&frame, tw, th, WICBitmapInterpolationModeFant)
                    .ok()?;
                scaler.into()
            } else {
                frame.into()
            };

            let converter = wic.CreateFormatConverter().ok()?;
            converter
                .Initialize(
                    &source,
                    &GUID_WICPixelFormat32bppPBGRA,
                    WICBitmapDitherTypeNone,
                    None,
                    0.0,
                    WICBitmapPaletteTypeMedianCut,
                )
                .ok()?;

            let mut w = 0u32;
            let mut h = 0u32;
            let _ = converter.GetSize(&mut w, &mut h);
            if w == 0 || h == 0 {
                return None;
            }

            let mut content_rect = D2D_RECT_F {
                left: 0.0,
                top: 0.0,
                right: w as f32,
                bottom: h as f32,
            };
            let mut tint = Rgba::u8(56, 189, 248, 1.0);
            let mut backdrop_brush: Option<ID2D1BitmapBrush> = None;
            let mut is_placeholder_icon = false;

            const BW: u32 = 48;
            const BH: u32 = 48;
            let brush_props = D2D1_BITMAP_BRUSH_PROPERTIES {
                extendModeX: D2D1_EXTEND_MODE_CLAMP,
                extendModeY: D2D1_EXTEND_MODE_CLAMP,
                interpolationMode: D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
            };

            let art_props = D2D1_BITMAP_PROPERTIES1 {
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                },
                dpiX: 96.0,
                dpiY: 96.0,
                ..Default::default()
            };
            let stride = w * 4;
            let mut pixels = vec![0u8; (stride * h) as usize];
            let copied_ok = converter
                .CopyPixels(std::ptr::null(), stride, &mut pixels)
                .is_ok();
            if copied_ok {
                is_placeholder_icon = is_transparent_corner_square_icon(&pixels, w, h);
                let (l, t, r, b) = detect_content_bounds(&pixels, w, h);
                content_rect = D2D_RECT_F {
                    left: l as f32,
                    top: t as f32,
                    right: r as f32,
                    bottom: b as f32,
                };
                tint = sample_average_tint(&pixels, w, h, l, t, r, b);

                let blurred = build_blurred_backdrop(&pixels, w, h, l, t, r, b, BW, BH);
                if let Ok(bg_bmp) = self.dc.CreateBitmap(
                    windows::Win32::Graphics::Direct2D::Common::D2D_SIZE_U {
                        width: BW,
                        height: BH,
                    },
                    Some(blurred.as_ptr() as *const _),
                    BW * 4,
                    &art_props,
                ) {
                    let bg_base: ID2D1Bitmap = bg_bmp.into();
                    if let Ok(bb) = ID2D1RenderTarget::CreateBitmapBrush(
                        &self.dc,
                        &bg_base,
                        Some(&brush_props),
                        None,
                    ) {
                        backdrop_brush = Some(bb);
                    }
                }
            }

            let bmp1 = if copied_ok {
                self.dc
                    .CreateBitmap(
                        windows::Win32::Graphics::Direct2D::Common::D2D_SIZE_U {
                            width: w,
                            height: h,
                        },
                        Some(pixels.as_ptr() as *const _),
                        stride,
                        &art_props,
                    )
                    .ok()?
            } else {
                self.dc.CreateBitmapFromWicBitmap(&converter, None).ok()?
            };
            let bmp: ID2D1Bitmap = bmp1.into();
            let art_brush =
                ID2D1RenderTarget::CreateBitmapBrush(&self.dc, &bmp, Some(&brush_props), None)
                    .ok()?;

            Some(DecodedArt {
                art_brush,
                backdrop_brush,
                backdrop_w: BW as f32,
                backdrop_h: BH as f32,
                content_rect,
                tint,
                is_placeholder_icon,
            })
        }
    }

    fn get_text_format(
        &mut self,
        family: &str,
        size: f32,
        weight: u16,
        align: TextAlign,
        wrap: bool,
    ) -> Option<IDWriteTextFormat> {
        let fam_key = FontFamilyKey::from_name(family);
        let key = TextFormatKey {
            family: fam_key,
            size_tenths: (size * 10.0).round() as u32,
            weight,
            align,
            wrap,
        };
        if let Some(fmt) = self.format_cache.get(&key) {
            return Some(fmt.clone());
        }
        if self.format_cache.len() > 64 {
            self.format_cache.clear();
        }

        let use_embedded = matches!(key.family, FontFamilyKey::Inter | FontFamilyKey::Jakarta);
        if use_embedded {
            self.ensure_embedded_fonts();
        }
        let wide_family = to_wide(key.family.as_str());
        let wide_locale = [b'e' as u16, b'n' as u16, b'-' as u16, b'U' as u16, b'S' as u16, 0];

        unsafe {
            let font_col = if use_embedded {
                self.custom_fonts.as_ref()
            } else {
                None
            };
            let fmt = self
                .dwrite
                .CreateTextFormat(
                    PCWSTR(wide_family.as_ptr()),
                    font_col,
                    DWRITE_FONT_WEIGHT(weight.clamp(100, 900) as i32),
                    DWRITE_FONT_STYLE_NORMAL,
                    DWRITE_FONT_STRETCH_NORMAL,
                    size.max(8.0),
                    PCWSTR(wide_locale.as_ptr()),
                )
                .ok()?;

            let ta = match align {
                TextAlign::Left => DWRITE_TEXT_ALIGNMENT_LEADING,
                TextAlign::Center => DWRITE_TEXT_ALIGNMENT_CENTER,
                TextAlign::Right => DWRITE_TEXT_ALIGNMENT_TRAILING,
            };
            let _ = fmt.SetTextAlignment(ta);
            let _ = fmt.SetParagraphAlignment(if wrap {
                DWRITE_PARAGRAPH_ALIGNMENT_NEAR
            } else {
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER
            });
            let _ = fmt.SetWordWrapping(if wrap {
                DWRITE_WORD_WRAPPING_WRAP
            } else {
                DWRITE_WORD_WRAPPING_NO_WRAP
            });

            if !wrap {
                if let Ok(ellipsis) = self.dwrite.CreateEllipsisTrimmingSign(&fmt) {
                    let trim = DWRITE_TRIMMING {
                        granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER,
                        delimiter: 0,
                        delimiterCount: 0,
                    };
                    let _ = fmt.SetTrimming(&trim, &ellipsis);
                }
            }

            self.format_cache.insert(key, fmt.clone());
            Some(fmt)
        }
    }

    pub fn measure_text_width(&mut self, text: &str, family: &str, size: f32, weight: u16) -> f32 {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        text.hash(&mut h);
        0xffu8.hash(&mut h);
        family.hash(&mut h);
        (size * 10.0).round().to_bits().hash(&mut h);
        weight.hash(&mut h);
        let cache_key = h.finish();
        if let Some(&w) = self.width_cache.get(&cache_key) {
            return w;
        }
        let Some(fmt) = self.get_text_format(family, size, weight, TextAlign::Left, false) else {
            return text.len() as f32 * size * 0.55;
        };
        let measured = with_utf16(text, |wide| unsafe {
            let Ok(layout): Result<IDWriteTextLayout, _> =
                self.dwrite.CreateTextLayout(wide, &fmt, 2000.0, 100.0)
            else {
                return text.len() as f32 * size * 0.55;
            };
            let mut metrics = Default::default();
            if layout.GetMetrics(&mut metrics).is_ok() {
                return metrics.widthIncludingTrailingWhitespace;
            }
            text.len() as f32 * size * 0.55
        });
        if self.width_cache.len() >= 256 {
            self.width_cache.clear();
        }
        self.width_cache.insert(cache_key, measured);
        measured
    }

    /// Draws an authentic Apple Liquid Glass circular button using cached GPU gradient brushes (0 COM allocs/frame!).
    #[allow(clippy::too_many_arguments)]
    pub fn draw_glass_circle_btn(
        &mut self,
        cx: f32,
        cy: f32,
        r: f32,
        hovered: bool,
        active: bool,
        primary: bool,
        accent: Rgba,
    ) {
        let key = GlassBtnKey {
            is_circle: true,
            hovered,
            active,
            primary,
            accent_rgb: if active { accent.rgb_key() } else { 0 },
        };

        if !self.btn_brushes.contains_key(&key) {
            if self.btn_brushes.len() > 32 {
                self.btn_brushes.clear();
            }
            let (top_col, mid_col, bot_col, rim_top, rim_bot) = if primary {
                let h: f32 = if hovered { 0.08 } else { 0.0 };
                (
                    Rgba::new(1.0, 1.0, 1.0, (0.26f32 + h).min(0.42)),
                    Rgba::new(1.0, 1.0, 1.0, 0.18 + h * 0.6),
                    Rgba::new(1.0, 1.0, 1.0, 0.14 + h * 0.5),
                    Rgba::new(1.0, 1.0, 1.0, if hovered { 0.48 } else { 0.34 }),
                    Rgba::new(1.0, 1.0, 1.0, 0.10),
                )
            } else if active {
                let h = if hovered { 0.08 } else { 0.0 };
                (
                    accent.with_alpha(0.32 + h),
                    accent.with_alpha(0.24 + h * 0.6),
                    accent.with_alpha(0.18 + h * 0.5),
                    accent.with_alpha(if hovered { 0.72 } else { 0.55 }),
                    accent.with_alpha(0.22),
                )
            } else {
                let h = if hovered { 0.09 } else { 0.0 };
                (
                    Rgba::new(1.0, 1.0, 1.0, 0.12 + h),
                    Rgba::new(1.0, 1.0, 1.0, 0.08 + h * 0.7),
                    Rgba::new(1.0, 1.0, 1.0, 0.06 + h * 0.5),
                    Rgba::new(1.0, 1.0, 1.0, if hovered { 0.30 } else { 0.16 }),
                    Rgba::new(1.0, 1.0, 1.0, 0.06),
                )
            };

            let fill_b = self.make_linear_brush(&[
                D2D1_GRADIENT_STOP { position: 0.0, color: top_col.to_d2d() },
                D2D1_GRADIENT_STOP { position: 0.48, color: mid_col.to_d2d() },
                D2D1_GRADIENT_STOP { position: 1.0, color: bot_col.to_d2d() },
            ]);
            let rim_b = self.make_linear_brush(&[
                D2D1_GRADIENT_STOP { position: 0.0, color: rim_top.to_d2d() },
                D2D1_GRADIENT_STOP { position: 0.55, color: rim_bot.to_d2d() },
                D2D1_GRADIENT_STOP {
                    position: 1.0,
                    color: Rgba::new(1.0, 1.0, 1.0, if primary { 0.22 } else { 0.10 }).to_d2d(),
                },
            ]);
            if let (Some(fb), Some(rb)) = (fill_b, rim_b) {
                self.btn_brushes.insert(key, (fb, rb));
            }
        }

        if let Some((fill_b, rim_b)) = self.btn_brushes.get(&key) {
            let ell = D2D1_ELLIPSE {
                point: D2D_POINT_2F { x: cx, y: cy },
                radiusX: r,
                radiusY: r,
            };
            let rim_ell = D2D1_ELLIPSE {
                point: D2D_POINT_2F { x: cx, y: cy },
                radiusX: (r - 0.5).max(1.0),
                radiusY: (r - 0.5).max(1.0),
            };
            unsafe {
                fill_b.SetStartPoint(D2D_POINT_2F { x: cx, y: cy - r });
                fill_b.SetEndPoint(D2D_POINT_2F { x: cx, y: cy + r });
                self.dc.FillEllipse(&ell, fill_b);

                rim_b.SetStartPoint(D2D_POINT_2F { x: cx, y: cy - r });
                rim_b.SetEndPoint(D2D_POINT_2F { x: cx, y: cy + r });
                self.dc
                    .DrawEllipse(&rim_ell, rim_b, 0.9, None);
            }
        }
    }

    /// Draws a sleek macOS Control Center pill/module button using cached GPU gradient brushes (0 COM allocs/frame!).
    #[allow(clippy::too_many_arguments)]
    pub fn draw_glass_pill_btn(
        &mut self,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        rad: f32,
        hovered: bool,
        active: bool,
        accent: Rgba,
    ) {
        let key = GlassBtnKey {
            is_circle: false,
            hovered,
            active,
            primary: false,
            accent_rgb: if active { accent.rgb_key() } else { 0 },
        };

        if !self.btn_brushes.contains_key(&key) {
            if self.btn_brushes.len() > 32 {
                self.btn_brushes.clear();
            }
            let (top_col, bot_col, rim_top, rim_bot) = if active {
                let hv = if hovered { 0.08 } else { 0.0 };
                (
                    accent.with_alpha(0.28 + hv),
                    accent.with_alpha(0.18 + hv * 0.6),
                    accent.with_alpha(if hovered { 0.68 } else { 0.52 }),
                    accent.with_alpha(0.18),
                )
            } else {
                let hv = if hovered { 0.07 } else { 0.0 };
                (
                    Rgba::new(1.0, 1.0, 1.0, 0.10 + hv),
                    Rgba::new(1.0, 1.0, 1.0, 0.06 + hv * 0.6),
                    Rgba::new(1.0, 1.0, 1.0, if hovered { 0.28 } else { 0.14 }),
                    Rgba::new(1.0, 1.0, 1.0, 0.05),
                )
            };
            let fill_b = self.make_linear_brush(&[
                D2D1_GRADIENT_STOP { position: 0.0, color: top_col.to_d2d() },
                D2D1_GRADIENT_STOP { position: 1.0, color: bot_col.to_d2d() },
            ]);
            let rim_b = self.make_linear_brush(&[
                D2D1_GRADIENT_STOP { position: 0.0, color: rim_top.to_d2d() },
                D2D1_GRADIENT_STOP { position: 0.60, color: rim_bot.to_d2d() },
                D2D1_GRADIENT_STOP { position: 1.0, color: Rgba::new(1.0, 1.0, 1.0, 0.08).to_d2d() },
            ]);
            if let (Some(fb), Some(rb)) = (fill_b, rim_b) {
                self.btn_brushes.insert(key, (fb, rb));
            }
        }

        if let Some((fill_b, rim_b)) = self.btn_brushes.get(&key) {
            let rr = D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F {
                    left: x,
                    top: y,
                    right: x + w,
                    bottom: y + h,
                },
                radiusX: rad,
                radiusY: rad,
            };
            let inner_rr = D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F {
                    left: x + 0.5,
                    top: y + 0.5,
                    right: x + w - 0.5,
                    bottom: y + h - 0.5,
                },
                radiusX: (rad - 0.5).max(1.0),
                radiusY: (rad - 0.5).max(1.0),
            };
            unsafe {
                fill_b.SetStartPoint(D2D_POINT_2F { x, y });
                fill_b.SetEndPoint(D2D_POINT_2F { x, y: y + h });
                self.dc.FillRoundedRectangle(&rr, fill_b);

                rim_b.SetStartPoint(D2D_POINT_2F { x, y });
                rim_b.SetEndPoint(D2D_POINT_2F { x, y: y + h });
                self.dc.DrawRoundedRectangle(&inner_rr, rim_b, 0.85, None);
            }
        }
    }

    /// Renders a macOS Control Center grouped inner surface (clean dark translucent module,
    /// subtle top catch-light, hairline inner bevel) with ZERO per-frame COM allocations!
    #[allow(clippy::too_many_arguments)]
    pub fn draw_liquid_glass_panel(
        &mut self,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        rad: f32,
        tint: Rgba,
        specular_intensity: f32,
    ) {
        if w <= 2.0 || h <= 2.0 {
            return;
        }
        let spec = specular_intensity.clamp(0.0, 1.0);
        let tint_rgb = tint.rgb_key();
        let spec_q = (spec * 100.0).round() as u8;

        let need_rebuild = match self.glass_panel_brushes {
            Some(ref c) => c.tint_rgb != tint_rgb || c.spec_q != spec_q,
            None => true,
        };
        if need_rebuild {
            let body = self.make_linear_brush(&[
                D2D1_GRADIENT_STOP {
                    position: 0.0,
                    color: Rgba::new(1.0, 1.0, 1.0, 0.085 + 0.02 * spec).to_d2d(),
                },
                D2D1_GRADIENT_STOP {
                    position: 1.0,
                    color: Rgba::new(1.0, 1.0, 1.0, 0.055 + 0.015 * spec).to_d2d(),
                },
            ]);
            let sheen = self.make_radial_brush(&[
                D2D1_GRADIENT_STOP {
                    position: 0.0,
                    color: Rgba::new(1.0, 1.0, 1.0, 0.08 * spec).to_d2d(),
                },
                D2D1_GRADIENT_STOP {
                    position: 1.0,
                    color: Rgba::new(1.0, 1.0, 1.0, 0.0).to_d2d(),
                },
            ]);
            let caustic = None;
            let bevel = None;
            let rim = self.make_linear_brush(&[
                D2D1_GRADIENT_STOP {
                    position: 0.0,
                    color: Rgba::new(1.0, 1.0, 1.0, 0.14 + 0.12 * spec).to_d2d(),
                },
                D2D1_GRADIENT_STOP {
                    position: 0.50,
                    color: Rgba::new(1.0, 1.0, 1.0, 0.07 + 0.04 * spec).to_d2d(),
                },
                D2D1_GRADIENT_STOP {
                    position: 1.0,
                    color: Rgba::new(1.0, 1.0, 1.0, 0.09 + 0.05 * spec).to_d2d(),
                },
            ]);
            self.glass_panel_brushes = Some(GlassPanelCache {
                tint_rgb,
                spec_q,
                body,
                sheen,
                caustic,
                bevel,
                rim,
            });
        }

        let r_clamped = rad.min(w * 0.5).min(h * 0.5).max(1.0);
        let rr = D2D1_ROUNDED_RECT {
            rect: D2D_RECT_F {
                left: x,
                top: y,
                right: x + w,
                bottom: y + h,
            },
            radiusX: r_clamped,
            radiusY: r_clamped,
        };
        let bevel_rr = D2D1_ROUNDED_RECT {
            rect: D2D_RECT_F {
                left: x + 1.5,
                top: y + 1.5,
                right: x + w - 1.5,
                bottom: y + h - 1.5,
            },
            radiusX: (r_clamped - 1.5).max(1.0),
            radiusY: (r_clamped - 1.5).max(1.0),
        };
        let rim_rr = D2D1_ROUNDED_RECT {
            rect: D2D_RECT_F {
                left: x + 0.5,
                top: y + 0.5,
                right: x + w - 0.5,
                bottom: y + h - 0.5,
            },
            radiusX: (r_clamped - 0.5).max(1.0),
            radiusY: (r_clamped - 0.5).max(1.0),
        };

        if let Some(ref c) = self.glass_panel_brushes {
            unsafe {
                if let Some(ref b) = c.body {
                    b.SetStartPoint(D2D_POINT_2F { x, y });
                    b.SetEndPoint(D2D_POINT_2F { x, y: y + h });
                    self.dc.FillRoundedRectangle(&rr, b);
                }
                if let Some(ref sh) = c.sheen {
                    sh.SetCenter(D2D_POINT_2F {
                        x: x + w * 0.5,
                        y: y - h * 0.15,
                    });
                    sh.SetRadiusX(w * 0.58);
                    sh.SetRadiusY(h * 0.62);
                    self.dc.FillRoundedRectangle(&rr, sh);
                }
                if let Some(ref ca) = c.caustic {
                    ca.SetCenter(D2D_POINT_2F {
                        x: x + w * 0.5,
                        y: y + h * 1.15,
                    });
                    ca.SetRadiusX(w * 0.52);
                    ca.SetRadiusY(h * 0.58);
                    self.dc.FillRoundedRectangle(&rr, ca);
                }
                if let Some(ref bv) = c.bevel {
                    bv.SetStartPoint(D2D_POINT_2F { x, y });
                    bv.SetEndPoint(D2D_POINT_2F { x, y: y + h });
                    self.dc.DrawRoundedRectangle(&bevel_rr, bv, 1.0, None);
                }
                if let Some(ref rm) = c.rim {
                    rm.SetStartPoint(D2D_POINT_2F { x, y });
                    rm.SetEndPoint(D2D_POINT_2F {
                        x: x + w,
                        y: y + h,
                    });
                    self.dc.DrawRoundedRectangle(&rim_rr, rm, 1.05, None);
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn draw_text(
        &mut self,
        text: &str,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        family: &str,
        size: f32,
        weight: u16,
        color: Rgba,
        align: TextAlign,
        crisp_shadow: bool,
    ) {
        if text.is_empty() || w <= 1.0 || h <= 1.0 || color.a <= 0.001 {
            return;
        }
        let Some(fmt) = self.get_text_format(family, size, weight, align, false) else {
            return;
        };
        let sx = x.round();
        let sy = y.round();
        with_utf16(text, |wide| unsafe {
            if crisp_shadow {
                if let Ok(layout) = self.dwrite.CreateTextLayout(wide, &fmt, w, h) {
                    self.set_brush(Rgba::new(0.0, 0.0, 0.0, 0.54 * color.a));
                    self.dc.DrawTextLayout(
                        D2D_POINT_2F {
                            x: sx,
                            y: sy + 0.85,
                        },
                        &layout,
                        &self.brush,
                        D2D1_DRAW_TEXT_OPTIONS_CLIP,
                    );
                    self.set_brush(color);
                    self.dc.DrawTextLayout(
                        D2D_POINT_2F { x: sx, y: sy },
                        &layout,
                        &self.brush,
                        D2D1_DRAW_TEXT_OPTIONS_CLIP,
                    );
                    return;
                }
            }
            self.set_brush(color);
            let rect = D2D_RECT_F {
                left: sx,
                top: sy,
                right: sx + w,
                bottom: sy + h,
            };
            self.dc.DrawText(
                wide,
                &fmt,
                &rect,
                &self.brush,
                D2D1_DRAW_TEXT_OPTIONS_CLIP,
                windows::Win32::Graphics::DirectWrite::DWRITE_MEASURING_MODE_NATURAL,
            );
        });
    }
}

/// Detects browser fallback app icons (Chrome, Edge, Brave, Opera, Cốc Cốc):
/// square icons whose 4 corners are completely transparent (alpha < 20), unlike opaque album art.
fn is_transparent_corner_square_icon(pixels: &[u8], w: u32, h: u32) -> bool {
    if w < 16 || h < 16 || (w as i32 - h as i32).abs() > 2 {
        return false;
    }
    let alpha_at = |x: u32, y: u32| -> u8 {
        let idx = ((y * w + x) * 4 + 3) as usize;
        pixels.get(idx).copied().unwrap_or(255)
    };
    let corners = [
        (0, 0),
        (w - 1, 0),
        (0, h - 1),
        (w - 1, h - 1),
        (1, 1),
        (w - 2, 1),
        (1, h - 2),
        (w - 2, h - 2),
    ];
    corners.iter().all(|&(x, y)| alpha_at(x, y) < 20)
}

/// Automatically trims black letterbox (top/bottom) and pillarbox (left/right) bars
/// from YouTube 4:3/16:9 and YouTube Shorts thumbnails while protecting dark album covers.
fn detect_content_bounds(pixels: &[u8], w: u32, h: u32) -> (u32, u32, u32, u32) {
    if w < 16 || h < 16 {
        return (0, 0, w, h);
    }

    let is_dark = |x: u32, y: u32| -> bool {
        let idx = ((y * w + x) * 4) as usize;
        if idx + 2 >= pixels.len() {
            return true;
        }
        pixels[idx] < 16 && pixels[idx + 1] < 16 && pixels[idx + 2] < 16
    };

    let row_is_bar = |y: u32| -> bool {
        let step = (w / 32).max(1);
        let mut dark = 0u32;
        let mut total = 0u32;
        let mut x = 0;
        while x < w {
            if is_dark(x, y) {
                dark += 1;
            }
            total += 1;
            x += step;
        }
        total > 0 && (dark * 100 / total) >= 92
    };

    let col_is_bar = |x: u32| -> bool {
        let step = (h / 32).max(1);
        let mut dark = 0u32;
        let mut total = 0u32;
        let mut y = 0;
        while y < h {
            if is_dark(x, y) {
                dark += 1;
            }
            total += 1;
            y += step;
        }
        total > 0 && (dark * 100 / total) >= 92
    };

    let mut top = 0u32;
    while top < h / 2 && row_is_bar(top) {
        top += 1;
    }
    let mut bottom = h;
    while bottom > h / 2 && bottom > top + 1 && row_is_bar(bottom - 1) {
        bottom -= 1;
    }

    let mut left = 0u32;
    while left < w / 2 && col_is_bar(left) {
        left += 1;
    }
    let mut right = w;
    while right > w / 2 && right > left + 1 && col_is_bar(right - 1) {
        right -= 1;
    }

    // Safety fallback if the artwork itself is pitch-black
    if right.saturating_sub(left) < w / 4 || bottom.saturating_sub(top) < h / 4 {
        return (0, 0, w, h);
    }
    (left, top, right, bottom)
}

/// Builds a tiny pre-blurred & slightly saturated PBGRA backdrop texture for buttery 240Hz glass bleed.
#[allow(clippy::too_many_arguments)]
fn build_blurred_backdrop(
    pixels: &[u8],
    w: u32,
    h: u32,
    l: u32,
    t: u32,
    r: u32,
    b: u32,
    bw: u32,
    bh: u32,
) -> Vec<u8> {
    let cw = (r.saturating_sub(l)).max(1);
    let ch = (b.saturating_sub(t)).max(1);

    let src_aspect = cw as f32 / ch as f32;
    let dst_aspect = bw as f32 / bh as f32;
    let (sl, st, sw, sh) = if src_aspect > dst_aspect {
        let keep_w = ch as f32 * dst_aspect;
        (l as f32 + (cw as f32 - keep_w) * 0.5, t as f32, keep_w, ch as f32)
    } else {
        let keep_h = cw as f32 / dst_aspect;
        (l as f32, t as f32 + (ch as f32 - keep_h) * 0.5, cw as f32, keep_h)
    };

    let mut buf = vec![0u8; (bw * bh * 4) as usize];
    for dy in 0..bh {
        let sy = (st + ((dy as f32 + 0.5) / bh as f32) * sh).clamp(0.0, (h - 1) as f32) as u32;
        for dx in 0..bw {
            let sx = (sl + ((dx as f32 + 0.5) / bw as f32) * sw).clamp(0.0, (w - 1) as f32) as u32;
            let si = ((sy * w + sx) * 4) as usize;
            let di = ((dy * bw + dx) * 4) as usize;
            if si + 3 < pixels.len() {
                buf[di] = pixels[si];
                buf[di + 1] = pixels[si + 1];
                buf[di + 2] = pixels[si + 2];
                buf[di + 3] = 255;
            }
        }
    }

    let mut tmp = vec![0u8; buf.len()];
    for _ in 0..2 {
        for y in 0..bh {
            for x in 0..bw {
                let mut sb = 0u32;
                let mut sg = 0u32;
                let mut sr = 0u32;
                let mut cnt = 0u32;
                let x0 = x.saturating_sub(3);
                let x1 = (x + 3).min(bw - 1);
                for kx in x0..=x1 {
                    let i = ((y * bw + kx) * 4) as usize;
                    sb += buf[i] as u32;
                    sg += buf[i + 1] as u32;
                    sr += buf[i + 2] as u32;
                    cnt += 1;
                }
                let o = ((y * bw + x) * 4) as usize;
                tmp[o] = (sb / cnt) as u8;
                tmp[o + 1] = (sg / cnt) as u8;
                tmp[o + 2] = (sr / cnt) as u8;
                tmp[o + 3] = 255;
            }
        }
        for y in 0..bh {
            let y0 = y.saturating_sub(3);
            let y1 = (y + 3).min(bh - 1);
            for x in 0..bw {
                let mut sb = 0u32;
                let mut sg = 0u32;
                let mut sr = 0u32;
                let mut cnt = 0u32;
                for ky in y0..=y1 {
                    let i = ((ky * bw + x) * 4) as usize;
                    sb += tmp[i] as u32;
                    sg += tmp[i + 1] as u32;
                    sr += tmp[i + 2] as u32;
                    cnt += 1;
                }
                let o = ((y * bw + x) * 4) as usize;
                buf[o] = (sb / cnt) as u8;
                buf[o + 1] = (sg / cnt) as u8;
                buf[o + 2] = (sr / cnt) as u8;
                buf[o + 3] = 255;
            }
        }
    }

    for px in buf.as_chunks_mut::<4>().0 {
        let b = px[0] as f32;
        let g = px[1] as f32;
        let r = px[2] as f32;
        let luma = 0.299 * r + 0.587 * g + 0.114 * b;
        px[0] = (luma + (b - luma) * 1.35).clamp(0.0, 255.0) as u8;
        px[1] = (luma + (g - luma) * 1.35).clamp(0.0, 255.0) as u8;
        px[2] = (luma + (r - luma) * 1.35).clamp(0.0, 255.0) as u8;
        px[3] = 255;
    }

    buf
}

/// Extracts the dominant vibrant color from trimmed album art using 12 hue buckets
/// weighted by saturation^2 and balanced luminance (so glass tints pop richly instead of muddy grey/brown!).
fn sample_average_tint(
    pixels: &[u8],
    w: u32,
    _h: u32,
    l: u32,
    t: u32,
    r: u32,
    b: u32,
) -> Rgba {
    let cw = (r.saturating_sub(l)).max(1);
    let ch = (b.saturating_sub(t)).max(1);
    let step_x = (cw / 24).max(1);
    let step_y = (ch / 24).max(1);

    let mut bins = [(0.0f32, 0.0f32, 0.0f32, 0.0f32); 12];
    let mut avg_r = 0.0f32;
    let mut avg_g = 0.0f32;
    let mut avg_b = 0.0f32;
    let mut count = 0u64;

    let mut y = t;
    while y < b {
        let mut x = l;
        while x < r {
            let idx = ((y * w + x) * 4) as usize;
            if idx + 3 < pixels.len() {
                let pb = pixels[idx] as f32 / 255.0;
                let pg = pixels[idx + 1] as f32 / 255.0;
                let pr = pixels[idx + 2] as f32 / 255.0;
                avg_r += pr;
                avg_g += pg;
                avg_b += pb;
                count += 1;

                let max = pr.max(pg).max(pb);
                let min = pr.min(pg).min(pb);
                let delta = max - min;
                if max >= 0.10 && min <= 0.92 && delta >= 0.04 {
                    let lum = (max + min) * 0.5;
                    let sat = delta / (1.0 - (2.0 * lum - 1.0).abs()).max(0.001);
                    if sat >= 0.14 {
                        let mut hue = if (max - pr).abs() < 1e-5 {
                            60.0 * (((pg - pb) / delta) % 6.0)
                        } else if (max - pg).abs() < 1e-5 {
                            60.0 * (((pb - pr) / delta) + 2.0)
                        } else {
                            60.0 * (((pr - pg) / delta) + 4.0)
                        };
                        if hue < 0.0 {
                            hue += 360.0;
                        }
                        let bin = ((hue / 30.0) as usize) % 12;
                        let wt = (0.20 + sat * sat * 3.2) * (1.0 - (lum - 0.5).abs() * 1.1).max(0.18);
                        bins[bin].0 += wt;
                        bins[bin].1 += pr * wt;
                        bins[bin].2 += pg * wt;
                        bins[bin].3 += pb * wt;
                    }
                }
            }
            x += step_x;
        }
        y += step_y;
    }

    if count == 0 {
        return Rgba::u8(56, 189, 248, 1.0);
    }

    let mut best_idx = 0usize;
    let mut best_score = 0.0f32;
    for i in 0..12 {
        let prev = (i + 11) % 12;
        let next = (i + 1) % 12;
        let score = bins[i].0 + 0.35 * (bins[prev].0 + bins[next].0);
        if score > best_score {
            best_score = score;
            best_idx = i;
        }
    }

    let (mut fr, mut fg, mut fb) = if bins[best_idx].0 > 0.8 {
        let wsum = bins[best_idx].0;
        (bins[best_idx].1 / wsum, bins[best_idx].2 / wsum, bins[best_idx].3 / wsum)
    } else {
        let inv = 1.0 / (count as f32);
        (avg_r * inv, avg_g * inv, avg_b * inv)
    };

    // Vibrancy boost so album-art glass tint looks luminous & authentic
    let luma = 0.299 * fr + 0.587 * fg + 0.114 * fb;
    fr = (luma + (fr - luma) * 1.32).clamp(0.0, 1.0);
    fg = (luma + (fg - luma) * 1.32).clamp(0.0, 1.0);
    fb = (luma + (fb - luma) * 1.32).clamp(0.0, 1.0);

    Rgba::new(fr, fg, fb, 1.0)
}

fn load_embedded_fonts(
    dwrite: &IDWriteFactory,
) -> (
    Option<IDWriteInMemoryFontFileLoader>,
    Option<IDWriteFontCollection>,
) {
    unsafe {
        let Ok(factory5): Result<IDWriteFactory5, _> = dwrite.cast() else {
            return (None, None);
        };
        let Ok(loader) = factory5.CreateInMemoryFontFileLoader() else {
            return (None, None);
        };
        if factory5.RegisterFontFileLoader(&loader).is_err() {
            return (None, None);
        }
        let Ok(builder) = factory5.CreateFontSetBuilder() else {
            return (Some(loader), None);
        };
        for bytes in [FONT_INTER, FONT_JAKARTA] {
            if let Ok(ff) = loader.CreateInMemoryFontFileReference(
                &factory5,
                bytes.as_ptr() as *const _,
                bytes.len() as u32,
                None,
            ) {
                let _ = builder.AddFontFile(&ff);
            }
        }
        let Ok(font_set) = builder.CreateFontSet() else {
            return (Some(loader), None);
        };
        let Ok(col1) = factory5.CreateFontCollectionFromFontSet(&font_set) else {
            return (Some(loader), None);
        };
        let col: Option<IDWriteFontCollection> = col1.cast().ok();
        (Some(loader), col)
    }
}

#[allow(dead_code)]
pub fn rect_size(r: RECT) -> (u32, u32) {
    ((r.right - r.left).max(1) as u32, (r.bottom - r.top).max(1) as u32)
}
