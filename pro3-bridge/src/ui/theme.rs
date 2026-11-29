//! Design system: color tokens, typography and the egui visuals built from them.
//!
//! Neutral graphite surfaces, one blue accent, semantic colors reserved for status, native
//! Windows typography (Segoe UI + Semibold) and the Segoe Fluent / MDL2 icon font.

use eframe::egui::{
    self, Color32 as C, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Shadow,
    Stroke, TextStyle,
};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

// ── Surfaces ───────────────────────────────────────────────────────────────
pub const BG_BASE: C = C::from_rgb(14, 15, 17); // window chrome + sidebar
pub const BG_LAYER: C = C::from_rgb(20, 21, 25); // content sheet
pub const BG_CARD: C = C::from_rgb(26, 27, 32);
pub const BG_CARD_HOVER: C = C::from_rgb(31, 33, 39);
pub const BG_INSET: C = C::from_rgb(16, 17, 20); // wells, tracks, charts
pub const BG_CONTROL: C = C::from_rgb(37, 39, 46);
pub const BG_CONTROL_HOVER: C = C::from_rgb(45, 48, 56);
pub const BG_CONTROL_PRESSED: C = C::from_rgb(32, 34, 40);
pub const BG_DIALOG: C = C::from_rgb(25, 26, 31);
pub const BG_DIALOG_FOOTER: C = C::from_rgb(20, 21, 25);
pub const BG_NAV_SELECTED: C = C::from_rgb(30, 32, 38);
pub const BG_NAV_HOVER: C = C::from_rgb(24, 25, 30);

// ── Strokes ────────────────────────────────────────────────────────────────
pub const BORDER: C = C::from_rgb(37, 39, 45);
pub const BORDER_SUBTLE: C = C::from_rgb(31, 32, 37);
pub const BORDER_STRONG: C = C::from_rgb(53, 56, 64);

// ── Text ───────────────────────────────────────────────────────────────────
pub const TEXT_1: C = C::from_rgb(236, 237, 240);
pub const TEXT_2: C = C::from_rgb(164, 168, 178);
pub const TEXT_3: C = C::from_rgb(113, 118, 130);
pub const TEXT_DISABLED: C = C::from_rgb(78, 82, 92);

// ── Accent & semantic ──────────────────────────────────────────────────────
pub const ACCENT: C = C::from_rgb(56, 132, 255);
pub const ACCENT_HOVER: C = C::from_rgb(82, 150, 255);
pub const ACCENT_PRESSED: C = C::from_rgb(46, 112, 222);
pub const ACCENT_TEXT: C = C::from_rgb(122, 176, 255);
pub const SUCCESS: C = C::from_rgb(52, 199, 128);
pub const WARNING: C = C::from_rgb(240, 178, 62);
pub const DANGER: C = C::from_rgb(242, 99, 107);

// ── Data series (gyro axes) ────────────────────────────────────────────────
pub const SERIES_PITCH: C = C::from_rgb(96, 160, 255);
pub const SERIES_YAW: C = C::from_rgb(178, 138, 255);
pub const SERIES_ROLL: C = C::from_rgb(64, 204, 176);

// ── Shape ──────────────────────────────────────────────────────────────────
pub const R_CARD: u8 = 8;
pub const R_CONTROL: u8 = 6;

/// Font family names registered by [`apply`].
const SEMIBOLD: &str = "semibold";
const ICONS: &str = "icons";

static HAS_ICONS: AtomicBool = AtomicBool::new(false);

/// Whether a Segoe icon font was found (icons are skipped otherwise).
pub fn has_icons() -> bool {
    HAS_ICONS.load(Ordering::Relaxed)
}

pub fn body(size: f32) -> FontId {
    FontId::proportional(size)
}

pub fn strong(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(SEMIBOLD.into()))
}

pub fn mono(size: f32) -> FontId {
    FontId::monospace(size)
}

pub fn icon_font(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(ICONS.into()))
}

pub fn with_alpha(c: C, a: u8) -> C {
    C::from_rgba_unmultiplied(c.r(), c.g(), c.b(), a)
}

/// Linear blend of two opaque colors.
pub fn mix(a: C, b: C, t: f32) -> C {
    let m = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t.clamp(0.0, 1.0)).round() as u8;
    C::from_rgb(m(a.r(), b.r()), m(a.g(), b.g()), m(a.b(), b.b()))
}

/// Segoe UI (+ Semibold) for text, Cascadia Mono / Consolas for figures, Segoe Fluent Icons
/// (Windows 11) or Segoe MDL2 Assets (Windows 10) for icons. Every family falls back to egui's
/// bundled fonts, so a missing system font never breaks text rendering.
fn install_fonts(ctx: &egui::Context) {
    let fonts_dir = std::path::PathBuf::from(
        std::env::var("WINDIR").unwrap_or_else(|_| "C:\\Windows".into()),
    )
    .join("Fonts");
    let load = |file: &str| std::fs::read(fonts_dir.join(file)).ok();

    let mut fonts = FontDefinitions::default();
    let insert = |fonts: &mut FontDefinitions, name: &str, bytes: Vec<u8>| {
        fonts
            .font_data
            .insert(name.to_owned(), Arc::new(FontData::from_owned(bytes)));
    };

    if let Some(b) = load("segoeui.ttf") {
        insert(&mut fonts, "segoe_ui", b);
        fonts
            .families
            .entry(FontFamily::Proportional)
            .or_default()
            .insert(0, "segoe_ui".into());
    }
    if let Some(b) = load("CascadiaMono.ttf").or_else(|| load("consola.ttf")) {
        insert(&mut fonts, "native_mono", b);
        fonts
            .families
            .entry(FontFamily::Monospace)
            .or_default()
            .insert(0, "native_mono".into());
    }
    if let Some(b) = load("seguisym.ttf") {
        insert(&mut fonts, "segoe_symbol", b);
        for fam in [FontFamily::Proportional, FontFamily::Monospace] {
            fonts.families.entry(fam).or_default().push("segoe_symbol".into());
        }
    }

    let proportional = fonts
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();

    let mut semibold = Vec::new();
    if let Some(b) = load("seguisb.ttf") {
        insert(&mut fonts, "segoe_semibold", b);
        semibold.push("segoe_semibold".to_owned());
    }
    semibold.extend(proportional.iter().cloned());
    fonts.families.insert(FontFamily::Name(SEMIBOLD.into()), semibold);

    let mut icons = Vec::new();
    if let Some(b) = load("SegoeIcons.ttf").or_else(|| load("segmdl2.ttf")) {
        insert(&mut fonts, "segoe_icons", b);
        icons.push("segoe_icons".to_owned());
        HAS_ICONS.store(true, Ordering::Relaxed);
    }
    icons.extend(proportional.iter().cloned());
    fonts.families.insert(FontFamily::Name(ICONS.into()), icons);

    ctx.set_fonts(fonts);
}

/// Installs fonts and the dark visuals.
pub fn apply(ctx: &egui::Context) {
    ctx.set_theme(egui::ThemePreference::Dark);
    install_fonts(ctx);
    let mut style = (*ctx.style()).clone();

    style.text_styles.insert(TextStyle::Heading, strong(20.0));
    style.text_styles.insert(TextStyle::Body, body(13.0));
    style.text_styles.insert(TextStyle::Button, body(13.0));
    style.text_styles.insert(TextStyle::Small, body(11.0));
    style.text_styles.insert(TextStyle::Monospace, mono(12.0));

    let sp = &mut style.spacing;
    sp.item_spacing = egui::vec2(8.0, 8.0);
    sp.button_padding = egui::vec2(12.0, 6.0);
    sp.interact_size = egui::vec2(40.0, 30.0);
    sp.slider_width = 200.0;
    sp.slider_rail_height = 4.0;
    sp.combo_width = 230.0;
    sp.menu_margin = egui::Margin::same(6);
    sp.scroll.bar_width = 8.0;
    sp.scroll.floating = true;
    sp.icon_width = 16.0;
    sp.icon_width_inner = 10.0;

    let v = &mut style.visuals;
    v.dark_mode = true;
    v.panel_fill = BG_BASE;
    v.window_fill = BG_DIALOG;
    v.window_stroke = Stroke::new(1.0, BORDER_STRONG);
    v.window_corner_radius = CornerRadius::same(10);
    v.menu_corner_radius = CornerRadius::same(8);
    v.window_shadow = Shadow {
        offset: [0, 16],
        blur: 40,
        spread: 0,
        color: C::from_black_alpha(150),
    };
    v.popup_shadow = Shadow {
        offset: [0, 8],
        blur: 20,
        spread: 0,
        color: C::from_black_alpha(120),
    };
    v.extreme_bg_color = BG_INSET;
    v.faint_bg_color = BG_CARD;
    v.code_bg_color = BG_INSET;
    v.hyperlink_color = ACCENT_TEXT;
    v.selection.bg_fill = ACCENT;
    v.selection.stroke = Stroke::new(1.0, TEXT_1);
    v.slider_trailing_fill = true;
    v.handle_shape = egui::style::HandleShape::Circle;
    v.striped = false;

    let cr = CornerRadius::same(R_CONTROL);
    let w = &mut v.widgets;
    w.noninteractive.bg_fill = BG_CARD;
    w.noninteractive.weak_bg_fill = BG_CARD;
    w.noninteractive.bg_stroke = Stroke::new(1.0, BORDER);
    w.noninteractive.fg_stroke = Stroke::new(1.0, TEXT_2);
    w.noninteractive.corner_radius = cr;

    w.inactive.bg_fill = BG_CONTROL;
    w.inactive.weak_bg_fill = BG_CONTROL;
    w.inactive.bg_stroke = Stroke::new(1.0, BORDER_STRONG);
    w.inactive.fg_stroke = Stroke::new(1.0, TEXT_1);
    w.inactive.corner_radius = cr;

    w.hovered.bg_fill = BG_CONTROL_HOVER;
    w.hovered.weak_bg_fill = BG_CONTROL_HOVER;
    w.hovered.bg_stroke = Stroke::new(1.0, C::from_rgb(68, 72, 82));
    w.hovered.fg_stroke = Stroke::new(1.5, TEXT_1);
    w.hovered.corner_radius = cr;
    w.hovered.expansion = 0.0;

    w.active.bg_fill = BG_CONTROL_PRESSED;
    w.active.weak_bg_fill = BG_CONTROL_PRESSED;
    w.active.bg_stroke = Stroke::new(1.0, ACCENT);
    w.active.fg_stroke = Stroke::new(1.5, C::WHITE);
    w.active.corner_radius = cr;
    w.active.expansion = 0.0;

    w.open.bg_fill = BG_CONTROL_HOVER;
    w.open.weak_bg_fill = BG_CONTROL_HOVER;
    w.open.bg_stroke = Stroke::new(1.0, ACCENT);
    w.open.fg_stroke = Stroke::new(1.0, TEXT_1);
    w.open.corner_radius = cr;

    ctx.set_style(style);
}

/// Segoe Fluent Icons / MDL2 Assets code points used across the UI.
pub mod icon {
    pub const DASHBOARD: char = '\u{E9D9}';
    pub const GAMEPAD: char = '\u{E7FC}';
    pub const GYRO: char = '\u{E7AD}';
    pub const REMAP: char = '\u{E8AB}';
    pub const SETTINGS: char = '\u{E713}';
    pub const INFO: char = '\u{E946}';
    pub const PLAY: char = '\u{E768}';
    pub const STOP: char = '\u{E73B}';
    pub const CALIBRATE: char = '\u{E958}';
    pub const VIBRATE: char = '\u{E877}';
    pub const WARNING: char = '\u{E7BA}';
    pub const ERROR: char = '\u{E783}';
    pub const CHECK: char = '\u{E73E}';
    pub const EXTERNAL: char = '\u{E8A7}';
    pub const REFRESH: char = '\u{E72C}';
    pub const DOWNLOAD: char = '\u{E896}';
    pub const SHIELD: char = '\u{EA18}';
    pub const NETWORK: char = '\u{E968}';
    pub const ANTENNA: char = '\u{EC05}';
    pub const SPEED: char = '\u{EC4A}';
    pub const USB: char = '\u{E88E}';
    pub const TRAY: char = '\u{E73F}';
    pub const POWER: char = '\u{E7E8}';
    pub const WINDOW: char = '\u{E737}';
    pub const RESTORE: char = '\u{E777}';
    pub const GLOBE: char = '\u{E774}';
    pub const TOUCH: char = '\u{E7C9}';
    pub const SLIDERS: char = '\u{E9E9}';
    pub const SWAP_V: char = '\u{E8CB}';
    pub const BULB: char = '\u{EA80}';
    pub const SYNC: char = '\u{E895}';
    pub const CHEVRON_RIGHT: char = '\u{E76C}';
    pub const BATTERY: char = '\u{E83F}';
    pub const CHEVRON_DOWN: char = '\u{E70D}';
    pub const COPY: char = '\u{E8C8}';
}
