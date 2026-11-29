//! Live visualizations: controller overlay, artificial horizon, gyro chart, battery gauge and
//! the raw button bit strip.

use super::theme::*;
use crate::config::ButtonLayout;
use crate::protocol::*;
use eframe::egui::{
    self, Align2, Color32, CornerRadius, FontId, Painter, Pos2, Rect, Sense, Shape, Stroke,
    StrokeKind, Vec2,
};
use std::collections::VecDeque;
use std::f32::consts::{FRAC_PI_2, TAU};

pub const PRO3_SVG: &[u8] = include_bytes!("../../../assets/8bitdo_pro3.svg");

/// Controller line art recolored to the neutral palette (the overlays below are anchored on
/// the SVG's 640×430 viewBox coordinates, so the geometry itself is left untouched).
pub fn pro3_svg_neutral() -> Vec<u8> {
    String::from_utf8_lossy(PRO3_SVG)
        .replace("#94A3B8", "#A2A7B2")
        .replace("#8B9BB2", "#8D929D")
        .into_bytes()
}

// ═══════════════════════════════════════════════════════════════════════════
// Controller
// ═══════════════════════════════════════════════════════════════════════════

/// Height the controller drawing needs at `width` (artwork + trigger rails).
pub fn controller_height(width: f32) -> f32 {
    width * (430.0 / 640.0) + 26.0
}

/// Draws the controller artwork scaled to `width`, with live overlays for every input.
pub fn draw_controller(
    p: &Painter,
    origin: Pos2,
    width: f32,
    tex: Option<&egui::TextureHandle>,
    st: &TelemetryState,
    rumble_l: u8,
    rumble_r: u8,
    art_tint: Color32,
    layout: ButtonLayout,
) {
    let top_pad = 26.0;
    let scale = width / 640.0;
    let ox = origin.x;
    let oy = origin.y + top_pad;
    let pt = |x: f32, y: f32| Pos2::new(ox + x * scale, oy + y * scale);
    let sc = |v: f32| v * scale;
    let on = |mask: u32| (st.btns & mask) != 0;

    // L2 / R2 analog rails above the shoulders.
    trigger_rail(p, ox + 70.0 * scale, ox + 206.0 * scale, origin.y, "L2", st.l2, on(BTN_L2_DIG), false);
    trigger_rail(p, ox + 434.0 * scale, ox + 570.0 * scale, origin.y, "R2", st.r2, on(BTN_R2_DIG), true);

    // Rumble halos behind the grips.
    for (val, cx) in [(rumble_l, 118.0), (rumble_r, 522.0)] {
        if val > 0 {
            let k = val as f32 / 255.0;
            let c = pt(cx, 334.0);
            for (rr, a) in [(70.0, 12.0), (50.0, 24.0), (32.0, 40.0)] {
                p.circle_filled(c, sc(rr), with_alpha(WARNING, (a * k) as u8));
            }
        }
    }

    if let Some(tx) = tex {
        p.image(
            tx.id(),
            Rect::from_min_size(Pos2::new(ox, oy), Vec2::new(640.0 * scale, 430.0 * scale)),
            Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
            art_tint,
        );
    }

    // L1 / R1 bands concentric with the upper lobes.
    let bumper = |mirror: bool| {
        let (lcx, lcy, br) = (162.0f32, 148.0f32, 116.25f32);
        let a0 = (-152.0f32).to_radians();
        let mut pts: Vec<Pos2> = (0..=28)
            .map(|i| {
                let a = a0 + (-FRAC_PI_2 - a0) * (i as f32 / 28.0);
                (lcx + br * a.cos(), lcy + br * a.sin())
            })
            .chain(std::iter::once((205.0, lcy - br)))
            .map(|(x, y)| if mirror { pt(640.0 - x, y) } else { pt(x, y) })
            .collect();
        pts.dedup();
        let band = sc(7.5);
        p.add(Shape::line(pts.clone(), Stroke::new(band + sc(7.0), with_alpha(ACCENT, 34))));
        p.circle_filled(pts[0], (band + sc(7.0)) * 0.5, with_alpha(ACCENT, 34));
        p.circle_filled(pts[0], band * 0.5, ACCENT);
        p.add(Shape::line(pts, Stroke::new(band, ACCENT)));
    };
    if on(BTN_L1) {
        bumper(false);
    }
    if on(BTN_R1) {
        bumper(true);
    }

    // D-pad arms.
    let dpad = [
        (BTN_DUP, (146.5, 77.0, 177.5, 108.5)),
        (BTN_DDOWN, (146.5, 133.5, 177.5, 165.0)),
        (BTN_DLEFT, (118.0, 105.5, 149.5, 136.5)),
        (BTN_DRIGHT, (174.5, 105.5, 206.0, 136.5)),
    ];
    for (mask, (x0, y0, x1, y1)) in dpad {
        if on(mask) {
            lit_rect(p, Rect::from_min_max(pt(x0, y0), pt(x1, y1)), sc(5.0), scale);
        }
    }

    // Face buttons, with legends that follow the selected button layout.
    let (s, e, w, n) = match layout {
        ButtonLayout::XboxPs => ("A", "B", "X", "Y"),
        ButtonLayout::Nintendo => ("B", "A", "Y", "X"),
    };
    for (mask, (x, y), legend) in [
        (BTN_NORTH, (478.0, 78.0), n),
        (BTN_WEST, (434.0, 122.0), w),
        (BTN_EAST, (522.0, 122.0), e),
        (BTN_SOUTH, (478.0, 166.0), s),
    ] {
        let lit = on(mask);
        if lit {
            lit_circle(p, pt(x, y), sc(18.0));
        }
        p.text(
            pt(x, y),
            Align2::CENTER_CENTER,
            legend,
            strong(sc(15.0).max(9.0)),
            if lit { Color32::WHITE } else { TEXT_3 },
        );
    }

    // Minus / Plus / Star / Home.
    if on(BTN_MINUS) {
        lit_rect(p, Rect::from_min_max(pt(273.0, 115.5), pt(313.0, 128.5)), sc(6.5), scale);
    }
    if on(BTN_PLUS) {
        lit_rect(p, Rect::from_min_max(pt(327.0, 115.5), pt(367.0, 128.5)), sc(6.5), scale);
    }
    if on(BTN_CAPTURE) {
        lit_circle(p, pt(162.0, 216.0), sc(11.0));
    }
    if on(BTN_HOME) {
        lit_circle(p, pt(478.0, 216.0), sc(11.0));
    }

    // Analog sticks: dark well, crosshair, travel vector and knob.
    let stick = |cx: f32, cy: f32, x: u8, y: u8, clicked: bool| {
        let c = pt(cx, cy);
        let mut nx = (x as f32 - 127.5) / 127.5;
        let mut ny = (y as f32 - 127.5) / 127.5;
        let mag = (nx * nx + ny * ny).sqrt();
        if mag > 1.0 {
            nx /= mag;
            ny /= mag;
        }
        let moved = mag > 0.06;
        let well_r = sc(31.0);
        let col = if clicked || moved { ACCENT_TEXT } else { TEXT_3 };
        if clicked {
            p.circle_filled(c, well_r + sc(5.0), with_alpha(ACCENT, 40));
        }
        p.circle_filled(c, well_r, Color32::from_rgba_unmultiplied(12, 13, 16, 220));
        p.circle_stroke(
            c,
            well_r,
            Stroke::new(1.0, if clicked { ACCENT } else { with_alpha(TEXT_2, 60) }),
        );
        let ch = with_alpha(TEXT_2, 24);
        let inset = sc(6.0);
        p.line_segment(
            [Pos2::new(c.x - well_r + inset, c.y), Pos2::new(c.x + well_r - inset, c.y)],
            Stroke::new(1.0, ch),
        );
        p.line_segment(
            [Pos2::new(c.x, c.y - well_r + inset), Pos2::new(c.x, c.y + well_r - inset)],
            Stroke::new(1.0, ch),
        );
        let travel = well_r - sc(10.0);
        let knob = Pos2::new(c.x + nx * travel, c.y + ny * travel);
        if moved {
            p.line_segment([c, knob], Stroke::new(1.2, with_alpha(col, 120)));
        }
        if clicked {
            p.circle_filled(knob, sc(8.5), ACCENT);
        }
        p.circle_stroke(knob, sc(8.5), Stroke::new(1.6, col));
        p.circle_filled(knob, sc(2.8).max(1.8), if clicked { Color32::WHITE } else { col });
    };
    stick(240.0, 206.0, st.lx, st.ly, on(BTN_L3));
    stick(400.0, 206.0, st.rx, st.ry, on(BTN_R3));

    // PL / PR rear paddle pills between the grips.
    let pill = |cx: f32, cy: f32, text: &str, active: bool| {
        let size = Vec2::new(sc(52.0).max(36.0), sc(22.0).max(16.0));
        let r = Rect::from_center_size(pt(cx, cy), size);
        let cr = CornerRadius::same((size.y * 0.5) as u8);
        if active {
            p.rect_filled(r.expand(3.0), CornerRadius::same((size.y * 0.5 + 3.0) as u8), with_alpha(ACCENT, 40));
            p.rect_filled(r, cr, ACCENT);
        } else {
            p.rect_filled(r, cr, Color32::from_rgba_unmultiplied(18, 19, 23, 230));
            p.rect_stroke(r, cr, Stroke::new(1.0, BORDER_STRONG), StrokeKind::Inside);
        }
        p.text(
            r.center(),
            Align2::CENTER_CENTER,
            text,
            strong(sc(12.0).max(10.0)),
            if active { Color32::WHITE } else { TEXT_2 },
        );
    };
    pill(276.0, 326.0, "PL", on(BTN_P1));
    pill(364.0, 326.0, "PR", on(BTN_P2));
}

/// Analog trigger rail with label and percentage, mirrored for the right trigger.
#[allow(clippy::too_many_arguments)]
fn trigger_rail(p: &Painter, x0: f32, x1: f32, top: f32, label: &str, value: u8, digital: bool, mirror: bool) {
    let frac = value as f32 / 255.0;
    let active = digital || value > 8;
    let (la, va, lx, vx) = if mirror {
        (Align2::RIGHT_CENTER, Align2::LEFT_CENTER, x1, x0)
    } else {
        (Align2::LEFT_CENTER, Align2::RIGHT_CENTER, x0, x1)
    };
    p.text(Pos2::new(lx, top + 6.0), la, label, strong(11.0), if active { TEXT_1 } else { TEXT_3 });
    p.text(
        Pos2::new(vx, top + 6.0),
        va,
        format!("{:.0}%", frac * 100.0),
        mono(11.0),
        if active { ACCENT_TEXT } else { TEXT_3 },
    );
    let track = Rect::from_min_max(Pos2::new(x0, top + 15.0), Pos2::new(x1, top + 18.0));
    p.rect_filled(track, CornerRadius::same(2), BG_CONTROL);
    if frac > 0.01 {
        let fill = if mirror {
            Rect::from_min_max(Pos2::new(x1 - track.width() * frac, track.top()), track.max)
        } else {
            Rect::from_min_max(track.min, Pos2::new(x0 + track.width() * frac, track.bottom()))
        };
        p.rect_filled(fill, CornerRadius::same(2), ACCENT);
    }
}

fn lit_circle(p: &Painter, c: Pos2, r: f32) {
    p.circle_filled(c, r + 4.0, with_alpha(ACCENT, 36));
    p.circle_filled(c, r, with_alpha(ACCENT, 190));
    p.circle_stroke(c, r, Stroke::new(1.4, ACCENT_TEXT));
}

fn lit_rect(p: &Painter, rect: Rect, radius: f32, scale: f32) {
    let e = 4.0 * scale.max(0.6);
    p.rect_filled(rect.expand(e), CornerRadius::same((radius + e) as u8), with_alpha(ACCENT, 36));
    let cr = CornerRadius::same(radius as u8);
    p.rect_filled(rect, cr, with_alpha(ACCENT, 190));
    p.rect_stroke(rect, cr, Stroke::new(1.2, ACCENT_TEXT), StrokeKind::Inside);
}

// ═══════════════════════════════════════════════════════════════════════════
// Artificial horizon
// ═══════════════════════════════════════════════════════════════════════════

/// Attitude indicator from the accelerometer, with roll pointer, pitch ladder and a yaw-rate
/// arc on the bezel.
pub fn draw_horizon(ui: &mut egui::Ui, ax: f32, ay: f32, az: f32, yaw_dps: f32, size: f32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    let p = ui.painter();
    let c = rect.center();
    let r = size * 0.5 - 4.0;
    let face_r = r - 9.0;
    let sky = mix(BG_INSET, ACCENT, 0.05);
    let ground = mix(BG_INSET, ACCENT, 0.20);

    p.circle_filled(c, r, BG_INSET);
    p.circle_stroke(c, r, Stroke::new(1.0, BORDER));
    p.circle_filled(c, face_r, sky);

    let roll = ax.atan2(ay.max(0.05)).clamp(-1.1, 1.1);
    let pitch = az.atan2((ax * ax + ay * ay).sqrt().max(0.05)).clamp(-1.0, 1.0);
    let k = face_r * 0.65;
    let d = Vec2::new(roll.cos(), roll.sin());
    let n = Vec2::new(-roll.sin(), roll.cos());
    let mid = c + n * (pitch * k);

    // Ground: circular segment below the horizon.
    let mut pts: Vec<Pos2> = (0..96)
        .map(|i| {
            let a = i as f32 / 96.0 * TAU;
            c + Vec2::new(a.cos(), a.sin()) * face_r
        })
        .filter(|q| (*q - mid).dot(n) > 0.0)
        .collect();
    let m = mid - c;
    let b = m.dot(d);
    let disc = b * b - (m.length_sq() - face_r * face_r);
    let mut ends = None;
    if disc > 0.0 {
        let s = disc.sqrt();
        let e1 = mid + d * (-b - s);
        let e2 = mid + d * (-b + s);
        pts.push(e1);
        pts.push(e2);
        ends = Some((e1, e2));
    }
    pts.sort_by(|a, bb| {
        let aa = (a.y - c.y).atan2(a.x - c.x);
        let ab = (bb.y - c.y).atan2(bb.x - c.x);
        aa.partial_cmp(&ab).unwrap_or(std::cmp::Ordering::Equal)
    });
    if pts.len() >= 3 {
        p.add(Shape::convex_polygon(pts, ground, Stroke::NONE));
    }

    // Pitch ladder (±10°, ±20°).
    let step = 10f32.to_radians() * k;
    for i in [-2i32, -1, 1, 2] {
        let o = mid + n * (i as f32 * step);
        if (o - c).length() < face_r - 8.0 {
            let half = if i.abs() == 1 { face_r * 0.22 } else { face_r * 0.13 };
            p.line_segment([o - d * half, o + d * half], Stroke::new(1.0, with_alpha(TEXT_1, 50)));
        }
    }
    if let Some((e1, e2)) = ends {
        p.line_segment([e1, e2], Stroke::new(1.6, ACCENT_TEXT));
    }
    p.circle_stroke(c, face_r, Stroke::new(1.0, BORDER_STRONG));

    // Bezel ticks every 30° (major every 90°).
    for deg in (0..360).step_by(30) {
        let a = (deg as f32).to_radians() - FRAC_PI_2;
        let u = Vec2::new(a.cos(), a.sin());
        let major = deg % 90 == 0;
        let len = if major { 5.0 } else { 3.0 };
        p.line_segment(
            [c + u * (r - 2.0), c + u * (r - 2.0 - len)],
            Stroke::new(1.0, if major { TEXT_3 } else { BORDER_STRONG }),
        );
    }

    // Roll pointer.
    let ra = roll - FRAC_PI_2;
    let u = Vec2::new(ra.cos(), ra.sin());
    let perp = Vec2::new(-u.y, u.x);
    let tip = c + u * (face_r - 1.0);
    let base = c + u * (face_r - 8.0);
    p.add(Shape::convex_polygon(
        vec![tip, base + perp * 4.0, base - perp * 4.0],
        ACCENT_TEXT,
        Stroke::NONE,
    ));

    // Yaw-rate arc on the bezel.
    let norm = (yaw_dps / 240.0).clamp(-1.0, 1.0);
    let start = -FRAC_PI_2;
    let sweep = -norm * 1.3;
    if sweep.abs() > 0.02 {
        let arc: Vec<Pos2> = (0..=32)
            .map(|i| {
                let a = start + sweep * (i as f32 / 32.0);
                c + Vec2::new(a.cos(), a.sin()) * (r - 0.5)
            })
            .collect();
        p.add(Shape::line(arc, Stroke::new(2.2, SERIES_YAW)));
    }
    let ya = start + sweep;
    p.circle_filled(c + Vec2::new(ya.cos(), ya.sin()) * (r - 0.5), 3.2, SERIES_YAW);

    // Fixed aircraft reticle.
    let wing = Stroke::new(1.8, WARNING);
    let w = (face_r * 0.32).min(20.0);
    p.line_segment([Pos2::new(c.x - w, c.y), Pos2::new(c.x - 6.0, c.y)], wing);
    p.line_segment([Pos2::new(c.x + 6.0, c.y), Pos2::new(c.x + w, c.y)], wing);
    p.circle_stroke(c, 3.5, Stroke::new(1.5, WARNING));
}

// ═══════════════════════════════════════════════════════════════════════════
// Gyro chart
// ═══════════════════════════════════════════════════════════════════════════

#[derive(Clone, Copy)]
pub struct GyroSample {
    pub t: f64,
    /// Pitch, yaw, roll in °/s.
    pub v: [f32; 3],
}

/// Full-scale steps for the chart (°/s); picks the smallest one that fits the recent peak.
pub fn chart_scale(hist: &VecDeque<GyroSample>) -> f32 {
    let peak = hist
        .iter()
        .flat_map(|s| s.v)
        .fold(0.0f32, |m, v| m.max(v.abs()));
    [125.0, 250.0, 500.0, 1000.0, 2000.0]
        .into_iter()
        .find(|s| peak * 1.08 <= *s)
        .unwrap_or(2000.0)
}

/// Rolling three-axis rate chart of the last `window` seconds.
pub fn gyro_chart(
    ui: &mut egui::Ui,
    size: Vec2,
    hist: &VecDeque<GyroSample>,
    now: f64,
    window: f64,
    empty_label: &str,
) {
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect, CornerRadius::same(6), BG_INSET);
    p.rect_stroke(rect, CornerRadius::same(6), Stroke::new(1.0, BORDER_SUBTLE), StrokeKind::Inside);

    let plot = rect.shrink2(Vec2::new(8.0, 10.0));
    let mid = plot.center().y;
    let half = plot.height() * 0.5;
    let scale = chart_scale(hist);

    // Grid: zero line, half-scale lines and one vertical line per second.
    for (y, a) in [(mid, 70u8), (mid - half * 0.5, 22), (mid + half * 0.5, 22)] {
        p.line_segment([Pos2::new(plot.left(), y), Pos2::new(plot.right(), y)], Stroke::new(1.0, with_alpha(TEXT_3, a)));
    }
    for s in 1..window as i32 {
        let x = plot.right() - plot.width() * (s as f32 / window as f32);
        p.line_segment([Pos2::new(x, plot.top()), Pos2::new(x, plot.bottom())], Stroke::new(1.0, with_alpha(TEXT_3, 16)));
    }

    for (axis, col) in [(2usize, SERIES_ROLL), (1, SERIES_YAW), (0, SERIES_PITCH)] {
        let pts: Vec<Pos2> = hist
            .iter()
            .filter(|s| now - s.t <= window)
            .map(|s| {
                let x = plot.right() - plot.width() * ((now - s.t) / window) as f32;
                let y = mid - (s.v[axis] / scale).clamp(-1.0, 1.0) * half;
                Pos2::new(x, y)
            })
            .collect();
        if pts.len() >= 2 {
            p.add(Shape::line(pts, Stroke::new(1.4, col)));
        }
    }

    if hist.is_empty() {
        p.text(rect.center(), Align2::CENTER_CENTER, empty_label, body(12.0), TEXT_3);
    }
    p.text(
        Pos2::new(rect.left() + 8.0, rect.top() + 4.0),
        Align2::LEFT_TOP,
        format!("±{scale:.0} °/s"),
        mono(10.0),
        TEXT_3,
    );
    p.text(
        Pos2::new(rect.right() - 8.0, rect.bottom() - 4.0),
        Align2::RIGHT_BOTTOM,
        format!("{window:.0} s"),
        mono(10.0),
        TEXT_3,
    );
}

// ═══════════════════════════════════════════════════════════════════════════
// Small gauges
// ═══════════════════════════════════════════════════════════════════════════

/// Horizontal battery gauge (24×12) starting at `left_center`.
pub fn paint_battery(p: &Painter, left_center: Pos2, pct: u8, known: bool) {
    let body = Rect::from_min_size(Pos2::new(left_center.x, left_center.y - 6.0), Vec2::new(22.0, 12.0));
    p.rect_stroke(body, CornerRadius::same(3), Stroke::new(1.0, TEXT_3), StrokeKind::Inside);
    p.rect_filled(
        Rect::from_min_size(Pos2::new(body.right() + 1.0, left_center.y - 2.5), Vec2::new(2.0, 5.0)),
        CornerRadius::same(1),
        TEXT_3,
    );
    if known {
        let frac = (pct as f32 / 100.0).clamp(0.0, 1.0);
        let inner = body.shrink(2.5);
        let col = if pct < 15 {
            DANGER
        } else if pct < 30 {
            WARNING
        } else {
            SUCCESS
        };
        if frac > 0.0 {
            p.rect_filled(
                Rect::from_min_max(inner.min, Pos2::new(inner.left() + inner.width() * frac, inner.bottom())),
                CornerRadius::same(1),
                col,
            );
        }
    }
}

/// 32-cell live view of the raw button bitmask (bit 31 → 0) with PL/PR bits outlined.
pub fn bit_strip(ui: &mut egui::Ui, btns: u32) {
    let gap = 3.0;
    let group_gap = 8.0;
    let avail = ui.available_width();
    let cell_w = ((avail - 31.0 * gap - 3.0 * group_gap) / 32.0).clamp(7.0, 22.0);
    let cell = Vec2::new(cell_w, 18.0);
    let total_w = 32.0 * cell.x + 31.0 * gap + 3.0 * group_gap;
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(total_w, cell.y + 16.0), Sense::hover());
    let p = ui.painter();
    let mut hovered_bit = None;
    for i in 0..32u32 {
        let bit = 31 - i;
        let x = rect.left() + i as f32 * (cell.x + gap) + (i / 8) as f32 * group_gap;
        let r = Rect::from_min_size(Pos2::new(x, rect.top()), cell);
        let set = (btns >> bit) & 1 == 1;
        let paddle = bit == 25 || bit == 26;
        let cr = CornerRadius::same(3);
        if set {
            p.rect_filled(r, cr, ACCENT);
        } else {
            p.rect_filled(r, cr, BG_CONTROL);
            if paddle {
                p.rect_stroke(r, cr, Stroke::new(1.0, with_alpha(ACCENT_TEXT, 150)), StrokeKind::Inside);
            }
        }
        if paddle {
            p.text(
                Pos2::new(r.center().x, r.bottom() + 9.0),
                Align2::CENTER_CENTER,
                if bit == 26 { "PL" } else { "PR" },
                strong(9.5),
                ACCENT_TEXT,
            );
        }
        if bit % 8 == 7 || bit == 0 {
            p.text(
                Pos2::new(r.center().x, r.bottom() + 9.0),
                Align2::CENTER_CENTER,
                bit.to_string(),
                FontId::monospace(9.5),
                TEXT_3,
            );
        }
        if let Some(pos) = resp.hover_pos() {
            if r.expand(1.5).contains(pos) {
                hovered_bit = Some((bit, set));
            }
        }
    }
    if let Some((bit, set)) = hovered_bit {
        resp.on_hover_text(format!("bit {bit} = {}", set as u8));
    }
}
