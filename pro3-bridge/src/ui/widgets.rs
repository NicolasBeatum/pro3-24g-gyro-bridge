//! Reusable components painted from the theme tokens: buttons, switches, segmented controls,
//! cards, settings rows, KPI tiles, info bars, choice cards, badges and navigation items.

use super::t;
use super::theme::{self, *};
use crate::config::Language;
use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, CursorIcon, FontId, Layout, Pos2, Rect, Response,
    RichText, Sense, Stroke, StrokeKind, Ui, UiBuilder, Vec2,
};

// ── Text helpers ───────────────────────────────────────────────────────────

pub fn text_width(ui: &Ui, text: &str, font: &FontId) -> f32 {
    ui.painter()
        .layout_no_wrap(text.to_owned(), font.clone(), Color32::WHITE)
        .size()
        .x
}

/// Shortens `text` with an ellipsis so it fits in `max_w`.
pub fn fit_text(ui: &Ui, text: &str, font: &FontId, max_w: f32) -> String {
    if text_width(ui, text, font) <= max_w {
        return text.to_owned();
    }
    let chars: Vec<char> = text.chars().collect();
    let mut n = chars.len();
    while n > 1 {
        n -= 1;
        let s: String = chars[..n].iter().collect::<String>().trim_end().to_owned() + "…";
        if text_width(ui, &s, font) <= max_w {
            return s;
        }
    }
    "…".into()
}

pub fn paint_icon(p: &egui::Painter, center: Pos2, glyph: char, size: f32, color: Color32) {
    if theme::has_icons() {
        p.text(center, Align2::CENTER_CENTER, glyph, theme::icon_font(size), color);
    }
}

/// Allocates a square slot and paints an icon in it.
pub fn icon(ui: &mut Ui, glyph: char, size: f32, color: Color32) -> Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(size + 2.0), Sense::hover());
    paint_icon(ui.painter(), rect.center(), glyph, size, color);
    resp
}

pub fn hairline(ui: &mut Ui, color: Color32) {
    let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 1.0), Sense::hover());
    ui.painter().rect_filled(r, CornerRadius::ZERO, color);
}

/// Status dot with an optional soft pulse halo (`pulse` in 0..=1).
pub fn status_dot(p: &egui::Painter, c: Pos2, color: Color32, pulse: f32) {
    if pulse > 0.0 {
        p.circle_filled(c, 3.5 + 3.5 * pulse, with_alpha(color, (70.0 * (1.0 - pulse)) as u8));
    }
    p.circle_filled(c, 3.5, color);
}

// ── Buttons ────────────────────────────────────────────────────────────────

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Btn {
    Primary,
    Secondary,
    Danger,
    Subtle,
}

fn button_metrics(ui: &Ui, kind: Btn, glyph: Option<char>, text: &str) -> (FontId, f32, f32, f32) {
    let font = if kind == Btn::Primary { strong(13.0) } else { body(13.0) };
    let tw = if text.is_empty() { 0.0 } else { text_width(ui, text, &font) };
    let icon_w = if glyph.is_some() && theme::has_icons() { 16.0 } else { 0.0 };
    let gap = if icon_w > 0.0 && tw > 0.0 { 8.0 } else { 0.0 };
    let pad = if tw > 0.0 { 14.0 } else { 8.0 };
    let w = (pad * 2.0 + icon_w + gap + tw).max(32.0);
    (font, tw, icon_w, w)
}

pub fn button_width(ui: &Ui, kind: Btn, glyph: Option<char>, text: &str) -> f32 {
    button_metrics(ui, kind, glyph, text).3
}

/// Command button. Wrap in `ui.add_enabled_ui` to disable it.
pub fn button(ui: &mut Ui, kind: Btn, glyph: Option<char>, text: &str) -> Response {
    let (font, tw, icon_w, w) = button_metrics(ui, kind, glyph, text);
    let gap = if icon_w > 0.0 && tw > 0.0 { 8.0 } else { 0.0 };
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 32.0), Sense::click());
    let enabled = ui.is_enabled();
    let resp = if enabled {
        resp.on_hover_cursor(CursorIcon::PointingHand)
    } else {
        resp
    };
    if !ui.is_rect_visible(rect) {
        return resp;
    }
    let hovered = enabled && resp.hovered();
    let pressed = enabled && resp.is_pointer_button_down_on();
    let (fill, stroke, fg, icon_col) = match kind {
        Btn::Primary => {
            let f = if !enabled {
                BG_CONTROL
            } else if pressed {
                ACCENT_PRESSED
            } else if hovered {
                ACCENT_HOVER
            } else {
                ACCENT
            };
            let fg = if enabled { Color32::WHITE } else { TEXT_DISABLED };
            (f, Stroke::NONE, fg, fg)
        }
        Btn::Secondary => {
            let f = if pressed {
                BG_CONTROL_PRESSED
            } else if hovered {
                BG_CONTROL_HOVER
            } else {
                BG_CONTROL
            };
            let fg = if enabled { TEXT_1 } else { TEXT_DISABLED };
            (f, Stroke::new(1.0, BORDER_STRONG), fg, fg)
        }
        Btn::Danger => {
            let k = if pressed {
                0.10
            } else if hovered {
                0.22
            } else {
                0.15
            };
            let fg = if enabled { Color32::from_rgb(255, 205, 208) } else { TEXT_DISABLED };
            (
                mix(BG_CONTROL, DANGER, k),
                Stroke::new(1.0, with_alpha(DANGER, 95)),
                fg,
                if enabled { DANGER } else { TEXT_DISABLED },
            )
        }
        Btn::Subtle => {
            let f = if pressed {
                BG_CONTROL_PRESSED
            } else if hovered {
                BG_CONTROL
            } else {
                Color32::TRANSPARENT
            };
            let fg = if enabled { TEXT_1 } else { TEXT_DISABLED };
            (f, Stroke::NONE, fg, if enabled { TEXT_2 } else { TEXT_DISABLED })
        }
    };
    let p = ui.painter();
    let cr = CornerRadius::same(R_CONTROL);
    p.rect_filled(rect, cr, fill);
    if stroke.width > 0.0 {
        p.rect_stroke(rect, cr, stroke, StrokeKind::Inside);
    }
    let mut x = rect.center().x - (icon_w + gap + tw) * 0.5;
    if let (Some(g), true) = (glyph, icon_w > 0.0) {
        paint_icon(p, Pos2::new(x + icon_w * 0.5, rect.center().y), g, 14.0, icon_col);
        x += icon_w + gap;
    }
    if tw > 0.0 {
        p.text(Pos2::new(x, rect.center().y), Align2::LEFT_CENTER, text, font, fg);
    }
    resp
}

// ── Toggle switch ──────────────────────────────────────────────────────────

/// Fluent-style toggle switch (40×20).
pub fn switch(ui: &mut Ui, on: &mut bool) -> Response {
    let (rect, mut resp) = ui.allocate_exact_size(Vec2::new(40.0, 20.0), Sense::click());
    if resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }
    let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
    let k = ui.ctx().animate_bool_with_time(resp.id, *on, 0.12);
    let hovered = resp.hovered();
    let p = ui.painter();
    let cr = CornerRadius::same(10);
    let off_fill = if hovered { BG_CONTROL } else { BG_INSET };
    let on_fill = if hovered { ACCENT_HOVER } else { ACCENT };
    p.rect_filled(rect, cr, mix(off_fill, on_fill, k));
    if k < 0.99 {
        p.rect_stroke(
            rect,
            cr,
            Stroke::new(1.0, with_alpha(TEXT_2, (190.0 * (1.0 - k)) as u8)),
            StrokeKind::Inside,
        );
    }
    let kx = egui::lerp((rect.left() + 10.0)..=(rect.right() - 10.0), k);
    let r = egui::lerp(4.5..=6.0, k) + if hovered { 0.5 } else { 0.0 };
    p.circle_filled(Pos2::new(kx, rect.center().y), r, mix(TEXT_2, Color32::WHITE, k));
    resp
}

/// Switch with a clickable label on its right.
pub fn switch_labeled(ui: &mut Ui, on: &mut bool, label: &str) -> Response {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 10.0;
        let mut r = switch(ui, on);
        let lbl = ui.add(
            egui::Label::new(RichText::new(label).font(body(13.0)).color(TEXT_1))
                .sense(Sense::click()),
        );
        if lbl.clicked() {
            *on = !*on;
            r.mark_changed();
        }
        lbl.on_hover_cursor(CursorIcon::PointingHand);
        r
    })
    .inner
}

/// Switch preceded by its state text, for right-aligned settings rows.
pub fn switch_state(ui: &mut Ui, on: &mut bool, lang: Language) -> Response {
    let r = switch(ui, on);
    ui.label(
        RichText::new(if *on { t(lang, "Activado", "On") } else { t(lang, "Desactivado", "Off") })
            .font(body(12.5))
            .color(TEXT_2),
    );
    r
}

pub const SWITCH_STATE_W: f32 = 140.0;

// ── Segmented control ──────────────────────────────────────────────────────

const SEG_PAD_X: f32 = 12.0;
const SEG_INSET: f32 = 3.0;

pub fn segmented_width(ui: &Ui, labels: &[&str]) -> f32 {
    let f = strong(12.5);
    labels
        .iter()
        .map(|l| text_width(ui, l, &f) + SEG_PAD_X * 2.0)
        .sum::<f32>()
        + SEG_INSET * 2.0
}

/// Segmented control with an animated thumb.
pub fn segmented<T: PartialEq + Copy>(
    ui: &mut Ui,
    value: &mut T,
    options: &[(T, &str)],
    tips: &[&str],
) -> bool {
    let font = body(12.5);
    let font_sel = strong(12.5);
    let h = 30.0;
    let widths: Vec<f32> = options
        .iter()
        .map(|(_, l)| text_width(ui, l, &font_sel) + SEG_PAD_X * 2.0)
        .collect();
    let total: f32 = widths.iter().sum::<f32>() + SEG_INSET * 2.0;
    let (rect, base) = ui.allocate_exact_size(Vec2::new(total, h), Sense::hover());

    let mut changed = false;
    let mut segs = Vec::with_capacity(options.len());
    let mut x = rect.left() + SEG_INSET;
    for (i, ((val, _), w)) in options.iter().zip(&widths).enumerate() {
        let seg = Rect::from_min_size(
            Pos2::new(x, rect.top() + SEG_INSET),
            Vec2::new(*w, h - SEG_INSET * 2.0),
        );
        let mut r = ui
            .interact(seg, base.id.with(i), Sense::click())
            .on_hover_cursor(CursorIcon::PointingHand);
        if let Some(tip) = tips.get(i).filter(|t| !t.is_empty()) {
            r = r.on_hover_text(*tip);
        }
        if r.clicked() && *value != *val {
            *value = *val;
            changed = true;
        }
        segs.push((seg, r.hovered()));
        x += w;
    }

    let sel = options.iter().position(|(v, _)| *v == *value).unwrap_or(0);
    let ctx = ui.ctx().clone();
    let tx = ctx.animate_value_with_time(base.id.with("thumb_x"), segs[sel].0.left(), 0.14);
    let tw = ctx.animate_value_with_time(base.id.with("thumb_w"), segs[sel].0.width(), 0.14);

    let p = ui.painter();
    p.rect_filled(rect, CornerRadius::same(R_CONTROL), BG_INSET);
    p.rect_stroke(rect, CornerRadius::same(R_CONTROL), Stroke::new(1.0, BORDER), StrokeKind::Inside);
    for (i, (seg, hovered)) in segs.iter().enumerate() {
        if *hovered && i != sel {
            p.rect_filled(*seg, CornerRadius::same(4), BG_NAV_HOVER);
        }
    }
    let thumb = Rect::from_min_size(
        Pos2::new(tx, rect.top() + SEG_INSET),
        Vec2::new(tw, h - SEG_INSET * 2.0),
    );
    p.rect_filled(thumb, CornerRadius::same(4), BG_CONTROL_HOVER);
    p.rect_stroke(thumb, CornerRadius::same(4), Stroke::new(1.0, BORDER_STRONG), StrokeKind::Inside);

    for (i, ((_, lbl), (seg, hovered))) in options.iter().zip(&segs).enumerate() {
        let (f, col) = if i == sel {
            (font_sel.clone(), TEXT_1)
        } else if *hovered {
            (font.clone(), TEXT_1)
        } else {
            (font.clone(), TEXT_2)
        };
        p.text(seg.center(), Align2::CENTER_CENTER, *lbl, f, col);
    }
    changed
}

// ── Cards & layout ─────────────────────────────────────────────────────────

pub fn card_frame() -> egui::Frame {
    egui::Frame::default()
        .fill(BG_CARD)
        .stroke(Stroke::new(1.0, BORDER))
        .corner_radius(CornerRadius::same(R_CARD))
        .inner_margin(egui::Margin::same(16))
}

pub fn card<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> egui::InnerResponse<R> {
    card_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        add(ui)
    })
}

/// Card title row: optional icon, semibold title and an optional right-aligned status.
pub fn card_title(ui: &mut Ui, glyph: Option<char>, title: &str, meta: Option<(&str, Color32)>) {
    let row = Rect::from_min_size(ui.cursor().min, Vec2::new(ui.available_width(), 20.0));
    let p = ui.painter();
    let mut x = row.left();
    if let Some(g) = glyph.filter(|_| theme::has_icons()) {
        paint_icon(p, Pos2::new(x + 8.0, row.center().y), g, 15.0, TEXT_2);
        x += 26.0;
    }
    let mut right = row.right();
    if let Some((m, col)) = meta {
        let r = p.text(Pos2::new(right, row.center().y), Align2::RIGHT_CENTER, m, body(12.0), TEXT_2);
        status_dot(p, Pos2::new(r.left() - 10.0, row.center().y), col, 0.0);
        right = r.left() - 22.0;
    }
    let title = fit_text(ui, title, &strong(13.5), right - x);
    ui.painter()
        .text(Pos2::new(x, row.center().y), Align2::LEFT_CENTER, title, strong(13.5), TEXT_1);
    ui.allocate_rect(row, Sense::hover());
}

/// Group heading above a settings card.
pub fn section(ui: &mut Ui, title: &str) {
    ui.add_space(10.0);
    ui.label(RichText::new(title).font(strong(13.0)).color(TEXT_1));
    ui.add_space(2.0);
}

/// Card holding settings rows separated by hairlines.
pub fn settings_card(ui: &mut Ui, add: impl FnOnce(&mut Ui)) {
    egui::Frame::default()
        .fill(BG_CARD)
        .stroke(Stroke::new(1.0, BORDER))
        .corner_radius(CornerRadius::same(R_CARD))
        .inner_margin(egui::Margin::symmetric(16, 0))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 0.0;
            add(ui);
        });
}

pub fn row_divider(ui: &mut Ui) {
    hairline(ui, BORDER_SUBTLE);
}

/// Settings row: icon, title, optional description, and a control on the right
/// (stacked under the text when the row is too narrow).
pub fn setting_row(
    ui: &mut Ui,
    glyph: Option<char>,
    title: &str,
    desc: Option<&str>,
    control_w: f32,
    add_control: impl FnOnce(&mut Ui),
) {
    let avail = ui.available_width();
    let icon_col = if glyph.is_some() && theme::has_icons() { 34.0 } else { 0.0 };
    let gap = 20.0;
    let side_text_w = avail - icon_col - control_w - gap;
    let stacked = side_text_w < 190.0;
    let text_w = if stacked { avail - icon_col } else { side_text_w };

    let title_g = ui.painter().layout(title.to_owned(), body(13.0), TEXT_1, text_w);
    let desc_g = desc.map(|d| ui.painter().layout(d.to_owned(), body(11.5), TEXT_3, text_w));
    let text_h = title_g.size().y + desc_g.as_ref().map_or(0.0, |g| g.size().y + 1.0);
    let ctrl_h = 30.0;
    let pad_y = 12.0;
    let row_h = if stacked {
        text_h + 10.0 + ctrl_h
    } else {
        text_h.max(ctrl_h)
    } + pad_y * 2.0;
    let rect = Rect::from_min_size(ui.cursor().min, Vec2::new(avail, row_h));

    let text_top = if stacked {
        rect.top() + pad_y
    } else {
        rect.center().y - text_h * 0.5
    };
    let tx = rect.left() + icon_col;
    {
        let p = ui.painter();
        if let Some(g) = glyph {
            let iy = if stacked { text_top + title_g.size().y * 0.5 } else { rect.center().y };
            paint_icon(p, Pos2::new(rect.left() + 9.0, iy), g, 16.0, TEXT_2);
        }
        let th = title_g.size().y;
        p.galley(Pos2::new(tx, text_top), title_g, TEXT_1);
        if let Some(dg) = desc_g {
            p.galley(Pos2::new(tx, text_top + th + 1.0), dg, TEXT_3);
        }
    }

    let (ctrl_rect, layout) = if stacked {
        (
            Rect::from_min_size(
                Pos2::new(tx, rect.bottom() - pad_y - ctrl_h),
                Vec2::new(avail - icon_col, ctrl_h),
            ),
            Layout::left_to_right(Align::Center),
        )
    } else {
        (
            Rect::from_min_max(
                Pos2::new(rect.right() - control_w, rect.center().y - ctrl_h * 0.5),
                Pos2::new(rect.right(), rect.center().y + ctrl_h * 0.5),
            ),
            Layout::right_to_left(Align::Center),
        )
    };
    let mut child = ui.new_child(
        UiBuilder::new()
            .id_salt(("setting_row", title))
            .max_rect(ctrl_rect)
            .layout(layout),
    );
    child.spacing_mut().item_spacing.x = 8.0;
    add_control(&mut child);
    ui.allocate_rect(rect, Sense::hover());
}

/// Page title + subtitle with right-aligned actions.
pub fn page_header(
    ui: &mut Ui,
    title: &str,
    subtitle: &str,
    subtitle_color: Color32,
    add_actions: impl FnOnce(&mut Ui),
) {
    let row = Rect::from_min_size(ui.cursor().min, Vec2::new(ui.available_width(), 50.0));
    let mut child = ui.new_child(
        UiBuilder::new()
            .id_salt("page_actions")
            .max_rect(row)
            .layout(Layout::right_to_left(Align::Center)),
    );
    child.spacing_mut().item_spacing.x = 8.0;
    add_actions(&mut child);
    let actions_w = child.min_rect().width();
    let text_w = (row.width() - actions_w - 24.0).max(80.0);
    let title = fit_text(ui, title, &strong(21.0), text_w);
    let subtitle = fit_text(ui, subtitle, &body(12.5), text_w);
    let p = ui.painter();
    p.text(Pos2::new(row.left(), row.top() + 14.0), Align2::LEFT_CENTER, title, strong(21.0), TEXT_1);
    p.text(
        Pos2::new(row.left(), row.top() + 38.0),
        Align2::LEFT_CENTER,
        subtitle,
        body(12.5),
        subtitle_color,
    );
    ui.allocate_rect(row, Sense::hover());
}

// ── Status surfaces ────────────────────────────────────────────────────────

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Info,
    Warning,
    Danger,
}

pub fn tone_color(tone: Tone) -> Color32 {
    match tone {
        Tone::Info => ACCENT_TEXT,
        Tone::Warning => WARNING,
        Tone::Danger => DANGER,
    }
}

fn tone_icon(tone: Tone) -> char {
    match tone {
        Tone::Info => icon::INFO,
        Tone::Warning => icon::WARNING,
        Tone::Danger => icon::ERROR,
    }
}

/// Inline message bar with an optional action button. Returns true when the action is clicked.
pub fn info_bar(ui: &mut Ui, tone: Tone, text: &str, action: Option<(&str, Option<char>)>) -> bool {
    let col = tone_color(tone);
    let mut clicked = false;
    egui::Frame::default()
        .fill(mix(BG_CARD, col, 0.07))
        .stroke(Stroke::new(1.0, with_alpha(col, 64)))
        .corner_radius(CornerRadius::same(R_CARD))
        .inner_margin(egui::Margin::symmetric(14, 10))
        .show(ui, |ui| {
            let w = ui.available_width();
            ui.set_width(w);
            let action_w = action.map_or(0.0, |(l, g)| button_width(ui, Btn::Secondary, g, l) + 12.0);
            let icon_w = if theme::has_icons() { 28.0 } else { 0.0 };
            let text_w = (w - action_w - icon_w).max(120.0);
            let galley = ui.painter().layout(text.to_owned(), body(12.5), TEXT_1, text_w);
            let h = galley.size().y.max(if action.is_some() { 32.0 } else { 18.0 });
            let rect = Rect::from_min_size(ui.cursor().min, Vec2::new(w, h));
            let p = ui.painter();
            paint_icon(p, Pos2::new(rect.left() + 8.0, rect.center().y), tone_icon(tone), 16.0, col);
            let gh = galley.size().y;
            p.galley(Pos2::new(rect.left() + icon_w, rect.center().y - gh * 0.5), galley, TEXT_1);
            if let Some((label, glyph)) = action {
                let mut child = ui.new_child(
                    UiBuilder::new()
                        .id_salt(("info_bar_action", label))
                        .max_rect(rect)
                        .layout(Layout::right_to_left(Align::Center)),
                );
                if button(&mut child, Btn::Secondary, glyph, label).clicked() {
                    clicked = true;
                }
            }
            ui.allocate_rect(rect, Sense::hover());
        });
    clicked
}

/// Small tinted pill label. Returns its width.
pub fn paint_badge(p: &egui::Painter, left_center: Pos2, text: &str, color: Color32) -> f32 {
    let galley = p.layout_no_wrap(text.to_owned(), strong(11.0), color);
    let size = Vec2::new(galley.size().x + 14.0, 20.0);
    let rect = Rect::from_min_size(Pos2::new(left_center.x, left_center.y - size.y * 0.5), size);
    p.rect_filled(rect, CornerRadius::same(10), with_alpha(color, 30));
    p.galley(
        Pos2::new(rect.left() + 7.0, rect.center().y - galley.size().y * 0.5),
        galley,
        color,
    );
    size.x
}

pub fn badge(ui: &mut Ui, text: &str, color: Color32) -> Response {
    let w = text_width(ui, text, &strong(11.0)) + 14.0;
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 20.0), Sense::hover());
    paint_badge(ui.painter(), rect.left_center(), text, color);
    resp
}

// ── KPI tile ───────────────────────────────────────────────────────────────

/// What clicking a KPI tile does.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum KpiAction {
    None,
    /// Navigates somewhere (chevron shown on hover).
    Link,
    /// Opens a menu (chevron always shown).
    Menu,
}

pub struct Kpi<'a> {
    pub glyph: char,
    pub label: &'a str,
    pub value: &'a str,
    pub value_color: Color32,
    pub caption: &'a str,
    pub dot: Option<(Color32, f32)>,
    pub action: KpiAction,
}

pub const KPI_H: f32 = 80.0;

/// Fixed-height metric tile. `extra` paints next to the value (e.g. a battery gauge).
pub fn kpi_tile(
    ui: &mut Ui,
    width: f32,
    k: &Kpi,
    extra: impl FnOnce(&egui::Painter, Pos2),
) -> Response {
    let interactive = k.action != KpiAction::None;
    let sense = if interactive { Sense::click() } else { Sense::hover() };
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, KPI_H), sense);
    let resp = if interactive {
        resp.on_hover_cursor(CursorIcon::PointingHand)
    } else {
        resp
    };
    let hovered = interactive && resp.hovered();
    let p = ui.painter();
    let cr = CornerRadius::same(R_CARD);
    p.rect_filled(rect, cr, if hovered { BG_CARD_HOVER } else { BG_CARD });
    p.rect_stroke(
        rect,
        cr,
        Stroke::new(1.0, if hovered { BORDER_STRONG } else { BORDER }),
        StrokeKind::Inside,
    );

    let x0 = rect.left() + 16.0;
    let mut lx = x0;
    if theme::has_icons() {
        paint_icon(p, Pos2::new(x0 + 7.0, rect.top() + 18.0), k.glyph, 14.0, TEXT_3);
        lx += 22.0;
    }
    let mut right = rect.right() - 14.0;
    let chevron = match k.action {
        KpiAction::Link if hovered => Some((icon::CHEVRON_RIGHT, TEXT_2)),
        KpiAction::Menu => Some((icon::CHEVRON_DOWN, if hovered { TEXT_1 } else { TEXT_3 })),
        _ => None,
    };
    if let (Some((g, c)), true) = (chevron, theme::has_icons()) {
        paint_icon(p, Pos2::new(right - 5.0, rect.top() + 18.0), g, 11.0, c);
        right -= 18.0;
    }
    if let Some((c, pulse)) = k.dot {
        // On narrow tiles drop the dot rather than truncate the label; the value shows the state.
        if text_width(ui, k.label, &body(12.0)) <= right - 14.0 - lx {
            status_dot(p, Pos2::new(right - 4.0, rect.top() + 18.0), c, pulse);
            right -= 14.0;
        }
    }
    let label = fit_text(ui, k.label, &body(12.0), right - lx);
    let p = ui.painter();
    p.text(Pos2::new(lx, rect.top() + 18.0), Align2::LEFT_CENTER, label, body(12.0), TEXT_2);

    let value = fit_text(ui, k.value, &strong(19.0), rect.width() - 32.0);
    let p = ui.painter();
    let vr = p.text(Pos2::new(x0, rect.top() + 43.0), Align2::LEFT_CENTER, value, strong(19.0), k.value_color);
    let caption = fit_text(ui, k.caption, &body(11.5), rect.width() - 32.0);
    let p = ui.painter();
    p.text(Pos2::new(x0, rect.top() + 64.0), Align2::LEFT_CENTER, caption, body(11.5), TEXT_3);
    extra(p, Pos2::new(vr.right() + 10.0, vr.center().y));
    resp
}

/// Radio-style popup menu row: indicator, title and a muted one-line description.
pub fn menu_choice(ui: &mut Ui, selected: bool, title: &str, desc: &str) -> Response {
    let w = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 46.0), Sense::click());
    let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
    let p = ui.painter();
    if resp.hovered() {
        p.rect_filled(rect, CornerRadius::same(R_CONTROL), BG_CONTROL);
    }
    let rc = Pos2::new(rect.left() + 18.0, rect.center().y);
    if selected {
        p.circle_filled(rc, 8.0, ACCENT);
        p.circle_filled(rc, 3.0, Color32::WHITE);
    } else {
        p.circle_stroke(rc, 7.5, Stroke::new(1.2, TEXT_3));
    }
    let x = rect.left() + 36.0;
    p.text(Pos2::new(x, rect.top() + 15.0), Align2::LEFT_CENTER, title, strong(13.0), TEXT_1);
    let desc = fit_text(ui, desc, &body(11.5), rect.right() - x - 8.0);
    ui.painter()
        .text(Pos2::new(x, rect.top() + 32.0), Align2::LEFT_CENTER, desc, body(11.5), TEXT_3);
    resp
}

// ── Choice card ────────────────────────────────────────────────────────────

pub struct Choice<'a> {
    pub glyph: char,
    pub title: &'a str,
    pub desc: &'a str,
    pub badge: Option<&'a str>,
}

/// Height a choice card needs at `width`.
pub fn choice_height(ui: &Ui, width: f32, c: &Choice) -> f32 {
    let g = ui
        .painter()
        .layout(c.desc.to_owned(), body(12.0), TEXT_2, width - 32.0);
    16.0 + 24.0 + 12.0 + 20.0 + 6.0 + g.size().y + 16.0
}

/// Large selectable card with icon, radio indicator, title, badge and description.
pub fn choice_card(ui: &mut Ui, rect: Rect, id: egui::Id, selected: bool, c: &Choice) -> Response {
    let resp = ui
        .interact(rect, id, Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand);
    let hovered = resp.hovered();
    let k = ui.ctx().animate_bool_with_time(id, selected, 0.12);
    let p = ui.painter();
    let cr = CornerRadius::same(R_CARD);
    let base = if hovered { BG_CARD_HOVER } else { BG_CARD };
    p.rect_filled(rect, cr, mix(base, ACCENT, 0.07 * k));
    let stroke = if k > 0.5 {
        Stroke::new(1.5, ACCENT)
    } else if hovered {
        Stroke::new(1.0, BORDER_STRONG)
    } else {
        Stroke::new(1.0, BORDER)
    };
    p.rect_stroke(rect, cr, stroke, StrokeKind::Inside);

    let x0 = rect.left() + 16.0;
    let top = rect.top() + 16.0;
    // Icon tile
    let tile = Rect::from_min_size(Pos2::new(x0, top), Vec2::splat(28.0));
    p.rect_filled(tile, CornerRadius::same(6), mix(BG_CONTROL, ACCENT, 0.18 * k));
    paint_icon(p, tile.center(), c.glyph, 16.0, mix(TEXT_2, ACCENT_TEXT, k));
    // Radio
    let rc = Pos2::new(rect.right() - 24.0, top + 14.0);
    if k > 0.5 {
        p.circle_filled(rc, 9.0, ACCENT);
        p.circle_filled(rc, 3.5, Color32::WHITE);
    } else {
        p.circle_stroke(rc, 8.5, Stroke::new(1.2, if hovered { TEXT_2 } else { TEXT_3 }));
    }
    // Title + badge
    let ty = top + 28.0 + 12.0 + 10.0;
    let tr = p.text(Pos2::new(x0, ty), Align2::LEFT_CENTER, c.title, strong(14.0), TEXT_1);
    if let Some(b) = c.badge {
        paint_badge(p, Pos2::new(tr.right() + 8.0, ty), b, SUCCESS);
    }
    let g = p.layout(c.desc.to_owned(), body(12.0), TEXT_2, rect.width() - 32.0);
    p.galley(Pos2::new(x0, ty + 16.0), g, TEXT_2);
    resp
}

// ── Navigation ─────────────────────────────────────────────────────────────

pub const NAV_ITEM_H: f32 = 38.0;

/// Sidebar navigation item (icon + label, or icon only when compact).
pub fn nav_item(ui: &mut Ui, glyph: char, label: &str, selected: bool, compact: bool) -> Response {
    let (rect, resp) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), NAV_ITEM_H), Sense::click());
    let mut resp = resp.on_hover_cursor(CursorIcon::PointingHand);
    if compact {
        resp = resp.on_hover_text(label);
    }
    let hovered = resp.hovered();
    let p = ui.painter();
    let cr = CornerRadius::same(R_CONTROL);
    if selected {
        p.rect_filled(rect, cr, BG_NAV_SELECTED);
    } else if hovered {
        p.rect_filled(rect, cr, BG_NAV_HOVER);
    }
    let fg = if selected || hovered { TEXT_1 } else { TEXT_2 };
    let icon_col = if selected { ACCENT_TEXT } else { fg };
    if theme::has_icons() {
        let ix = if compact { rect.center().x } else { rect.left() + 24.0 };
        paint_icon(p, Pos2::new(ix, rect.center().y), glyph, 16.0, icon_col);
    } else if compact {
        let first: String = label.chars().take(1).collect();
        p.text(rect.center(), Align2::CENTER_CENTER, first, strong(14.0), icon_col);
    }
    if !compact {
        let x = rect.left() + if theme::has_icons() { 46.0 } else { 16.0 };
        let font = if selected { strong(13.0) } else { body(13.0) };
        let label = fit_text(ui, label, &font, rect.right() - x - 8.0);
        ui.painter()
            .text(Pos2::new(x, rect.center().y), Align2::LEFT_CENTER, label, font, fg);
    }
    resp
}
