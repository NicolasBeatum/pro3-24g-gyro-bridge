//! Page bodies: Dashboard, Output, PC Gyro, Back Paddles, Settings and About.

use super::theme::*;
use super::viz;
use super::widgets::*;
use super::{t, Page, Pro3App, REPO_URL};
use crate::bridge::{BridgeStatus, ConnState};
use crate::config::*;
use crate::protocol::*;
use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, Layout, Pos2, Rect, RichText, Sense, Stroke,
    StrokeKind, UiBuilder, Vec2,
};
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

const GAP: f32 = 12.0;

/// Blank icon slot, to align sub-rows with the rows above them.
const NO_ICON: char = ' ';

fn pad_mode_name(l: Language, m: PadMode) -> &'static str {
    match m {
        PadMode::Ds4NativeGyro => "DualShock 4",
        PadMode::Xbox360 => "Xbox 360",
        PadMode::None => t(l, "Solo DSU", "DSU only"),
    }
}

fn trigger_label(l: Language, g: GyroTrigger) -> &'static str {
    match g {
        GyroTrigger::LeftTrigger => t(l, "Mantener L2", "Hold L2"),
        GyroTrigger::RightTrigger => t(l, "Mantener R2", "Hold R2"),
        GyroTrigger::LeftBumper => t(l, "Mantener L1", "Hold L1"),
        GyroTrigger::RightBumper => t(l, "Mantener R1", "Hold R1"),
        GyroTrigger::AlwaysOn => t(l, "Siempre activo", "Always on"),
        GyroTrigger::ToggleCapture => t(l, "Alternar con Star", "Toggle with Star"),
    }
}

/// Names of the inputs currently held, using the selected button layout.
fn pressed_inputs(st: &TelemetryState, layout: ButtonLayout) -> Vec<&'static str> {
    let on = |m: u32| st.btns & m != 0;
    let (s, e, w, n) = match layout {
        ButtonLayout::XboxPs => ("A", "B", "X", "Y"),
        ButtonLayout::Nintendo => ("B", "A", "Y", "X"),
    };
    let mut v = Vec::new();
    for (mask, name) in [
        (BTN_SOUTH, s),
        (BTN_EAST, e),
        (BTN_WEST, w),
        (BTN_NORTH, n),
        (BTN_DUP, "↑"),
        (BTN_DDOWN, "↓"),
        (BTN_DLEFT, "←"),
        (BTN_DRIGHT, "→"),
        (BTN_L1, "L1"),
        (BTN_R1, "R1"),
    ] {
        if on(mask) {
            v.push(name);
        }
    }
    if on(BTN_L2_DIG) || st.l2 > 30 {
        v.push("L2");
    }
    if on(BTN_R2_DIG) || st.r2 > 30 {
        v.push("R2");
    }
    for (mask, name) in [
        (BTN_L3, "L3"),
        (BTN_R3, "R3"),
        (BTN_MINUS, "−"),
        (BTN_PLUS, "+"),
        (BTN_CAPTURE, "★"),
        (BTN_HOME, "Home"),
        (BTN_P1, "PL"),
        (BTN_P2, "PR"),
    ] {
        if on(mask) {
            v.push(name);
        }
    }
    v
}

fn stick_xy(x: u8, y: u8) -> (f32, f32) {
    ((x as f32 - 127.5) / 127.5, -(y as f32 - 127.5) / 127.5)
}

/// Legend dot + axis name + right-aligned rate ("—" without data).
fn axis_readout(ui: &mut egui::Ui, label: &str, value: Option<f32>, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 22.0), Sense::hover());
    // Drop the unit when the column is too narrow for label + value + unit.
    let unit = if rect.width() >= 118.0 { " °/s" } else { "" };
    let p = ui.painter();
    p.circle_filled(Pos2::new(rect.left() + 4.0, rect.center().y), 3.5, color);
    p.text(Pos2::new(rect.left() + 14.0, rect.center().y), Align2::LEFT_CENTER, label, body(12.5), TEXT_2);
    p.text(
        Pos2::new(rect.right(), rect.center().y),
        Align2::RIGHT_CENTER,
        value.map_or("—".to_owned(), |v| format!("{v:+.1}{unit}")),
        mono(12.0),
        if value.is_some() { TEXT_1 } else { TEXT_3 },
    );
}

/// Muted key followed by a monospace value.
fn kv_line(ui: &mut egui::Ui, key: &str, value: &str) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 18.0), Sense::hover());
    let p = ui.painter();
    p.text(Pos2::new(rect.left(), rect.center().y), Align2::LEFT_CENTER, key, body(11.5), TEXT_3);
    p.text(Pos2::new(rect.right(), rect.center().y), Align2::RIGHT_CENTER, value, mono(11.0), TEXT_2);
    resp
}

/// How a slider value is shown in its value box.
#[derive(Clone, Copy)]
enum Unit {
    /// Multiplier, e.g. "1.40×".
    Times,
    /// 0..=1 shown as a percentage, e.g. "35 %".
    Percent,
    /// Degrees per second, e.g. "0.8 °/s".
    Dps,
}

fn parse_percent(s: &str) -> Option<f64> {
    s.trim().trim_end_matches('%').trim().parse::<f64>().ok().map(|v| v / 100.0)
}

/// A slider with its formatted value box on the right, for right-to-left settings rows.
fn slider_with_value(
    ui: &mut egui::Ui,
    value: &mut f32,
    range: std::ops::RangeInclusive<f32>,
    unit: Unit,
    width: f32,
) {
    let drag = egui::DragValue::new(value)
        .range(range.clone())
        .speed((range.end() - range.start()) / 300.0);
    let drag = match unit {
        Unit::Times => drag.fixed_decimals(2).suffix("×"),
        Unit::Dps => drag.fixed_decimals(1).suffix(" °/s"),
        Unit::Percent => drag
            .custom_formatter(|v, _| format!("{:.0} %", v * 100.0))
            .custom_parser(parse_percent),
    };
    // Fixed-width value box so the slider rails line up across rows.
    ui.add_sized([VALUE_BOX_W, 30.0], drag);
    ui.spacing_mut().slider_width = width;
    ui.add(egui::Slider::new(value, range).show_value(false));
}

const VALUE_BOX_W: f32 = 70.0;

impl Pro3App {
    // ═══════════════════════════════════════════════════════════════════════
    // Dashboard
    // ═══════════════════════════════════════════════════════════════════════

    pub(super) fn page_dashboard(&mut self, ui: &mut egui::Ui, status: &BridgeStatus, view_h: f32) {
        let l = self.cfg.lang;
        let top = ui.cursor().top();

        if !self.vigem_installed && self.cfg.pad_mode != PadMode::None {
            let msg = t(
                l,
                "ViGEmBus no está instalado: es necesario para el mando virtual (DualShock 4 / Xbox 360) en Steam.",
                "ViGEmBus is not installed: it is required for the virtual pad (DualShock 4 / Xbox 360) in Steam.",
            );
            if info_bar(ui, Tone::Warning, msg, Some((t(l, "Instalar ViGEmBus", "Install ViGEmBus"), Some(icon::DOWNLOAD)))) {
                self.open_setup_assistant();
            }
            ui.add_space(4.0);
        }
        if let ConnState::HidError(_) = &status.conn_state {
            info_bar(ui, Tone::Danger, &status.conn_state.label(l), None);
            ui.add_space(4.0);
        }

        self.kpi_row(ui, status);
        ui.add_space(4.0);

        let used = ui.cursor().top() - top;
        let main_h = (view_h - used).max(372.0);
        let w = ui.available_width();
        let right_w = (w * 0.40).clamp(258.0, 330.0);
        let left_w = w - right_w - GAP;
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = GAP;
            ui.allocate_ui_with_layout(Vec2::new(left_w, main_h), Layout::top_down(Align::Min), |ui| {
                self.controller_card(ui, status, main_h);
            });
            ui.allocate_ui_with_layout(Vec2::new(right_w, main_h), Layout::top_down(Align::Min), |ui| {
                self.motion_card(ui, status, main_h);
            });
        });
    }

    fn kpi_row(&mut self, ui: &mut egui::Ui, status: &BridgeStatus) {
        let l = self.cfg.lang;
        let w = ui.available_width();
        let tile_w = ((w - 3.0 * GAP) / 4.0).floor();
        let time = ui.input(|i| i.time) as f32;
        let pulse = (time * 2.6).sin() * 0.5 + 0.5;

        // Link
        let (link_value, link_col, link_caption): (String, Color32, &str) = match &status.conn_state {
            ConnState::Connected => (
                format!("{:.0} Hz", status.rate_hz),
                TEXT_1,
                t(l, "Telemetría activa", "Telemetry active"),
            ),
            ConnState::Stopped => (t(l, "Detenido", "Stopped").into(), TEXT_2, t(l, "Pulsa Iniciar", "Click Start")),
            ConnState::Starting => (t(l, "Iniciando", "Starting").into(), WARNING, t(l, "Preparando el dongle", "Preparing the dongle")),
            ConnState::SwitchingMode => (t(l, "Activando", "Enabling").into(), WARNING, t(l, "Modo de 200 Hz", "200 Hz mode")),
            ConnState::WaitingForController => (t(l, "En espera", "Waiting").into(), WARNING, t(l, "Enciende el mando", "Turn on the controller")),
            ConnState::DongleNotFound => (t(l, "Sin dongle", "No dongle").into(), WARNING, t(l, "Conecta el dongle USB", "Plug in the USB dongle")),
            ConnState::Calibrating => (t(l, "Calibrando", "Calibrating").into(), ACCENT_TEXT, t(l, "Deja el mando quieto", "Keep it still")),
            ConnState::RestoringXInput => (t(l, "Restaurando", "Restoring").into(), WARNING, t(l, "Volviendo a XInput (~6 s)", "Back to XInput (~6 s)")),
            ConnState::HidError(_) => ("Error".into(), DANGER, "HIDAPI"),
        };
        let (_, dot_col, dot_pulse) = self.device_state(status);

        // Battery
        let bat_known = status.connected || status.battery > 0;
        let bat_value = if bat_known { format!("{} %", status.battery) } else { "—".into() };
        let bat_caption = if !bat_known {
            t(l, "Se muestra al conectar", "Shown when connected")
        } else if status.battery < 20 {
            t(l, "Batería baja: carga el mando", "Low battery: charge it")
        } else {
            t(l, "Nivel del mando", "Controller charge")
        };

        // Virtual pad
        let (pad_value, pad_col, pad_caption, pad_dot): (&str, Color32, &str, Option<Color32>) =
            if status.vigem_error.is_some() {
                (t(l, "No disponible", "Unavailable"), DANGER, t(l, "Instala ViGEmBus", "Install ViGEmBus"), Some(DANGER))
            } else {
                match status.vigem_mode_active {
                    Some(PadMode::Ds4NativeGyro) => ("DualShock 4", TEXT_1, t(l, "Giroscopio en Steam", "Native Steam gyro"), Some(SUCCESS)),
                    Some(PadMode::Xbox360) => ("Xbox 360", TEXT_1, t(l, "XInput · sin giroscopio", "XInput · no gyro"), Some(SUCCESS)),
                    Some(PadMode::None) => (t(l, "Solo DSU", "DSU only"), TEXT_1, t(l, "Sin mando virtual", "No virtual pad"), None),
                    None => (pad_mode_name(l, self.cfg.pad_mode), TEXT_2, t(l, "Se crea al iniciar", "Created on Start"), None),
                }
            };

        // DSU
        let (dsu_value, dsu_col, dsu_caption, dsu_dot): (String, Color32, String, Option<Color32>) = if !self.cfg.dsu_enabled {
            (t(l, "Desactivado", "Off").into(), TEXT_2, t(l, "Sin movimiento en emuladores", "No emulator motion").into(), None)
        } else if let Some(err) = &status.dsu_error {
            ("Error".into(), DANGER, err.clone(), Some(DANGER))
        } else {
            let n = status.dsu_clients;
            let unit = match (l, n) {
                (Language::Es, 1) => "cliente",
                (Language::Es, _) => "clientes",
                (Language::En, 1) => "client",
                (Language::En, _) => "clients",
            };
            (
                format!("{n} {unit}"),
                TEXT_1,
                format!("UDP · {} {}", t(l, "puerto", "port"), self.cfg.dsu_port),
                (n > 0).then_some(SUCCESS),
            )
        };

        let mut goto_output = false;
        let mut new_mode = None;
        let current_mode = self.cfg.pad_mode;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = GAP;
            kpi_tile(
                ui,
                tile_w,
                &Kpi {
                    glyph: icon::ANTENNA,
                    label: t(l, "Enlace", "Link"),
                    value: &link_value,
                    value_color: link_col,
                    caption: link_caption,
                    dot: Some((dot_col, if dot_pulse { pulse } else { 0.0 })),
                    action: KpiAction::None,
                },
                |_, _| {},
            );
            kpi_tile(
                ui,
                tile_w,
                &Kpi {
                    glyph: icon::BATTERY,
                    label: t(l, "Batería", "Battery"),
                    value: &bat_value,
                    value_color: if bat_known && status.battery < 20 { DANGER } else { TEXT_1 },
                    caption: bat_caption,
                    dot: None,
                    action: KpiAction::None,
                },
                |p, at| viz::paint_battery(p, at, status.battery, bat_known),
            );
            let pad = kpi_tile(
                ui,
                tile_w,
                &Kpi {
                    glyph: icon::GAMEPAD,
                    label: t(l, "Mando virtual", "Virtual pad"),
                    value: pad_value,
                    value_color: pad_col,
                    caption: pad_caption,
                    dot: pad_dot.map(|c| (c, 0.0)),
                    action: KpiAction::Menu,
                },
                |_, _| {},
            );
            let dsu = kpi_tile(
                ui,
                tile_w,
                &Kpi {
                    glyph: icon::NETWORK,
                    label: t(l, "Servidor DSU", "DSU server"),
                    value: &dsu_value,
                    value_color: dsu_col,
                    caption: &dsu_caption,
                    dot: dsu_dot.map(|c| (c, 0.0)),
                    action: KpiAction::Link,
                },
                |_, _| {},
            );
            if dsu.clicked() {
                goto_output = true;
            }

            // Quick output switch: the virtual-pad tile opens a menu right on the dashboard.
            let menu_id = ui.make_persistent_id("pad_mode_menu");
            if pad.clicked() {
                ui.memory_mut(|m| m.toggle_popup(menu_id));
            }
            egui::popup::popup_below_widget(
                ui,
                menu_id,
                &pad,
                egui::PopupCloseBehavior::CloseOnClickOutside,
                |ui| {
                    ui.set_width(tile_w.max(270.0));
                    ui.spacing_mut().item_spacing.y = 2.0;
                    for (mode, title, desc) in [
                        (PadMode::Ds4NativeGyro, "DualShock 4", t(l, "Giroscopio nativo en Steam", "Native gyro in Steam")),
                        (PadMode::Xbox360, "Xbox 360", t(l, "XInput, sin giroscopio", "XInput, no gyro")),
                        (PadMode::None, t(l, "Solo DSU", "DSU only"), t(l, "Solo movimiento para emuladores", "Motion for emulators only")),
                    ] {
                        if menu_choice(ui, current_mode == mode, title, desc).clicked() {
                            new_mode = Some(mode);
                        }
                    }
                    ui.add_space(4.0);
                    hairline(ui, BORDER);
                    ui.add_space(4.0);
                    if button(ui, Btn::Subtle, Some(icon::SETTINGS), t(l, "Más opciones de salida…", "More output options…")).clicked() {
                        goto_output = true;
                    }
                },
            );
            if new_mode.is_some() || goto_output {
                ui.memory_mut(|m| m.close_popup());
            }
        });
        if let Some(mode) = new_mode {
            self.cfg.pad_mode = mode;
        }
        if goto_output {
            self.page = Page::Output;
        }
    }

    fn controller_card(&mut self, ui: &mut egui::Ui, status: &BridgeStatus, h: f32) {
        let l = self.cfg.lang;
        let st = if status.connected {
            status.telemetry
        } else {
            TelemetryState { lx: 128, ly: 128, rx: 128, ry: 128, ..Default::default() }
        };
        let layout = self.cfg.layout;
        let tex = self.pro3_tex.clone();
        card(ui, |ui| {
            ui.set_min_height(h - 34.0);
            let meta = if status.connected {
                (t(l, "En vivo", "Live"), SUCCESS)
            } else {
                (t(l, "Sin señal", "No signal"), TEXT_3)
            };
            card_title(ui, Some(icon::GAMEPAD), t(l, "Mando", "Controller"), Some(meta));

            let inner = ui.max_rect();
            let area = Rect::from_min_max(Pos2::new(inner.left(), ui.cursor().top() + 6.0), inner.max);
            ui.allocate_rect(area, Sense::hover());
            let footer = Rect::from_min_max(Pos2::new(area.left(), area.bottom() - 20.0), area.max);
            let draw = Rect::from_min_max(area.min, Pos2::new(area.right(), footer.top() - 8.0));
            let cw = draw
                .width()
                .min((draw.height() - 26.0) * 640.0 / 430.0)
                .clamp(200.0, 600.0);
            let ch = viz::controller_height(cw);
            let origin = Pos2::new(draw.center().x - cw * 0.5, draw.center().y - ch * 0.5);
            let p = ui.painter();
            let art = if status.connected { Color32::WHITE } else { Color32::from_gray(150) };
            viz::draw_controller(p, origin, cw, tex.as_ref(), &st, status.rumble_l, status.rumble_r, art, layout);

            // Footer: stick positions on the left, held inputs on the right.
            p.line_segment(
                [Pos2::new(footer.left(), footer.top() - 2.0), Pos2::new(footer.right(), footer.top() - 2.0)],
                Stroke::new(1.0, BORDER_SUBTLE),
            );
            let fy = footer.center().y + 3.0;
            let (lx, ly) = stick_xy(st.lx, st.ly);
            let (rx, ry) = stick_xy(st.rx, st.ry);
            let mut x = footer.left();
            for (name, (sx, sy)) in [("LS", (lx, ly)), ("RS", (rx, ry))] {
                let r = p.text(Pos2::new(x, fy), Align2::LEFT_CENTER, name, strong(11.0), TEXT_3);
                let txt = if status.connected { format!("{sx:+.2} {sy:+.2}") } else { "—".to_owned() };
                let r2 = p.text(Pos2::new(r.right() + 6.0, fy), Align2::LEFT_CENTER, txt, mono(11.0), TEXT_2);
                x = r2.right() + 16.0;
            }
            let held = pressed_inputs(&st, layout);
            let held_txt = if held.is_empty() { "—".to_owned() } else { held.join("  ") };
            let r = p.text(Pos2::new(footer.right(), fy), Align2::RIGHT_CENTER, held_txt, strong(11.5), ACCENT_TEXT);
            if r.left() - 70.0 > x {
                p.text(
                    Pos2::new(r.left() - 8.0, fy),
                    Align2::RIGHT_CENTER,
                    t(l, "Pulsado", "Held"),
                    body(11.0),
                    TEXT_3,
                );
            }
        });
    }

    fn motion_card(&mut self, ui: &mut egui::Ui, status: &BridgeStatus, h: f32) {
        let l = self.cfg.lang;
        let st = status.telemetry;
        let b = status.gyro_bias;
        let pitch = -(st.gy_dps - b[1]);
        let yaw = st.gz_dps - b[2];
        let roll = -(st.gx_dps - b[0]);
        let now = ui.input(|i| i.time);
        card(ui, |ui| {
            ui.set_min_height(h - 34.0);
            let hz = format!("{:.0} Hz", status.rate_hz);
            let col = if status.rate_hz > 150.0 {
                SUCCESS
            } else if status.rate_hz > 1.0 {
                WARNING
            } else {
                TEXT_3
            };
            card_title(ui, Some(icon::GYRO), t(l, "Movimiento", "Motion"), Some((&hz, col)));
            ui.add_space(6.0);

            let inner = ui.max_rect();
            let avail_h = inner.bottom() - ui.cursor().top();
            let gauge = (avail_h * 0.36).clamp(92.0, 128.0).min(inner.width() * 0.44);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 16.0;
                viz::draw_horizon(ui, -st.ay_g, st.az_g, -st.ax_g, yaw, gauge);
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    ui.add_space(((gauge - 3.0 * 22.0 - 4.0) * 0.5).max(0.0));
                    let live = status.connected;
                    axis_readout(ui, "Pitch", live.then_some(pitch), SERIES_PITCH);
                    axis_readout(ui, "Yaw", live.then_some(yaw), SERIES_YAW);
                    axis_readout(ui, "Roll", live.then_some(roll), SERIES_ROLL);
                });
            });
            ui.add_space(4.0);
            let footer_h = 2.0 * 18.0 + 8.0;
            let chart_h = (inner.bottom() - ui.cursor().top() - footer_h - 8.0).clamp(56.0, 240.0);
            viz::gyro_chart(
                ui,
                Vec2::new(inner.width(), chart_h),
                &self.gyro_hist,
                now,
                4.0,
                t(l, "Sin datos de movimiento", "No motion data"),
            );
            ui.add_space(2.0);
            ui.spacing_mut().item_spacing.y = 2.0;
            let (accel, bias) = if status.connected {
                (
                    format!("{:+.2}  {:+.2}  {:+.2} g", -st.ay_g, st.az_g, -st.ax_g),
                    format!("{:+.2}  {:+.2}  {:+.2} °/s", b[0], b[1], b[2]),
                )
            } else {
                ("—".to_owned(), "—".to_owned())
            };
            kv_line(ui, t(l, "Acelerómetro", "Accelerometer"), &accel);
            kv_line(ui, t(l, "Sesgo", "Gyro bias"), &bias)
            .on_hover_text(t(
                l,
                "Mantén Minus + Plus para recalibrar el giroscopio",
                "Hold Minus + Plus to recalibrate the gyroscope",
            ));
        });
    }

    // ═══════════════════════════════════════════════════════════════════════
    // Output
    // ═══════════════════════════════════════════════════════════════════════

    pub(super) fn page_output(&mut self, ui: &mut egui::Ui, status: &BridgeStatus) {
        let l = self.cfg.lang;

        section(ui, t(l, "Mando virtual", "Virtual controller"));
        let choices = [
            (
                PadMode::Ds4NativeGyro,
                Choice {
                    glyph: icon::GAMEPAD,
                    title: "DualShock 4",
                    desc: t(
                        l,
                        "Giroscopio nativo en Steam Input y vibración. La opción recomendada para Steam.",
                        "Native gyro in Steam Input plus rumble. The recommended choice for Steam.",
                    ),
                    badge: Some(t(l, "Recomendado", "Recommended")),
                },
            ),
            (
                PadMode::Xbox360,
                Choice {
                    glyph: icon::GAMEPAD,
                    title: "Xbox 360",
                    desc: t(
                        l,
                        "Mando XInput con la máxima compatibilidad. Sin giroscopio: usa Giroscopio en PC si lo necesitas.",
                        "XInput pad with the widest compatibility. No gyro: use PC Gyro if you need it.",
                    ),
                    badge: None,
                },
            ),
            (
                PadMode::None,
                Choice {
                    glyph: icon::NETWORK,
                    title: t(l, "Solo DSU", "DSU only"),
                    desc: t(
                        l,
                        "Sin mando virtual: solo envía el movimiento por DSU a los emuladores.",
                        "No virtual pad: only sends motion over DSU to emulators.",
                    ),
                    badge: None,
                },
            ),
        ];
        let w = ui.available_width();
        let cw = ((w - 2.0 * GAP) / 3.0).floor();
        let ch = choices
            .iter()
            .map(|(_, c)| choice_height(ui, cw, c))
            .fold(0.0, f32::max);
        let (row, _) = ui.allocate_exact_size(Vec2::new(w, ch), Sense::hover());
        for (i, (mode, c)) in choices.iter().enumerate() {
            let r = Rect::from_min_size(
                Pos2::new(row.left() + i as f32 * (cw + GAP), row.top()),
                Vec2::new(cw, ch),
            );
            let id = ui.id().with(("pad_mode_choice", i));
            if choice_card(ui, r, id, self.cfg.pad_mode == *mode, c).clicked() {
                self.cfg.pad_mode = *mode;
            }
        }
        if !self.vigem_installed && self.cfg.pad_mode != PadMode::None {
            ui.add_space(4.0);
            if info_bar(
                ui,
                Tone::Warning,
                t(
                    l,
                    "Este modo necesita el driver ViGEmBus, que no está instalado.",
                    "This mode needs the ViGEmBus driver, which is not installed.",
                ),
                Some((t(l, "Instalar ViGEmBus", "Install ViGEmBus"), Some(icon::DOWNLOAD))),
            ) {
                self.open_setup_assistant();
            }
        }

        section(ui, t(l, "Botones y vibración", "Buttons & rumble"));
        let connected = status.connected;
        let ctrl = self.ctrl.clone();
        settings_card(ui, |ui| {
            let seg_w = segmented_width(ui, &["Xbox / PS", "Nintendo"]);
            setting_row(
                ui,
                Some(icon::GAMEPAD),
                t(l, "Distribución de botones", "Button layout"),
                Some(t(
                    l,
                    "Xbox / PS: A abajo y B a la derecha. Nintendo: intercambia A/B y X/Y.",
                    "Xbox / PS: A at the bottom, B on the right. Nintendo: swaps A/B and X/Y.",
                )),
                seg_w,
                |ui| {
                    segmented(
                        ui,
                        &mut self.cfg.layout,
                        &[(ButtonLayout::XboxPs, "Xbox / PS"), (ButtonLayout::Nintendo, "Nintendo")],
                        &[],
                    );
                },
            );
            row_divider(ui);
            setting_row(
                ui,
                Some(icon::VIBRATE),
                t(l, "Vibración", "Rumble"),
                Some(t(
                    l,
                    "Reenvía al mando la vibración que piden los juegos.",
                    "Forwards the games' rumble to the controller.",
                )),
                SWITCH_STATE_W,
                |ui| {
                    switch_state(ui, &mut self.cfg.rumble_enabled, l);
                },
            );
            if self.cfg.rumble_enabled {
                row_divider(ui);
                setting_row(ui, Some(NO_ICON), t(l, "Intensidad", "Strength"), None, 330.0, |ui| {
                    ui.add_enabled_ui(connected, |ui| {
                        if button(ui, Btn::Secondary, Some(icon::VIBRATE), t(l, "Probar", "Test"))
                            .on_hover_text(t(l, "Envía un breve pulso de vibración de prueba", "Sends a short test rumble pulse"))
                            .on_disabled_hover_text(t(l, "Primero conecta el mando", "Connect the controller first"))
                            .clicked()
                        {
                            ctrl.request_test_rumble.store(true, Ordering::Relaxed);
                        }
                    });
                    ui.add_sized(
                        [VALUE_BOX_W, 30.0],
                        egui::DragValue::new(&mut self.cfg.rumble_strength)
                            .range(0.1..=1.0)
                            .speed(0.005)
                            .custom_formatter(|v, _| format!("{:.0} %", v * 100.0))
                            .custom_parser(parse_percent),
                    );
                    ui.spacing_mut().slider_width = 150.0;
                    ui.add(egui::Slider::new(&mut self.cfg.rumble_strength, 0.1..=1.0).show_value(false))
                        .on_hover_text(t(l, "Intensidad de la vibración", "Rumble strength"));
                });
            }
        });

        section(ui, t(l, "Emuladores (DSU / Cemuhook)", "Emulators (DSU / Cemuhook)"));
        settings_card(ui, |ui| {
            setting_row(
                ui,
                Some(icon::NETWORK),
                t(l, "Servidor DSU", "DSU server"),
                Some(t(
                    l,
                    "Movimiento por UDP local (solo este PC) para Dolphin, Cemu, Ryujinx, Yuzu y Eden.",
                    "Local UDP motion (this PC only) for Dolphin, Cemu, Ryujinx, Yuzu and Eden.",
                )),
                SWITCH_STATE_W,
                |ui| {
                    switch_state(ui, &mut self.cfg.dsu_enabled, l);
                },
            );
            if self.cfg.dsu_enabled {
                row_divider(ui);
                let desc = if let Some(err) = &status.dsu_error {
                    err.clone()
                } else {
                    let n = status.dsu_clients;
                    let unit = match (l, n) {
                        (Language::Es, 1) => "cliente conectado",
                        (Language::Es, _) => "clientes conectados",
                        (Language::En, 1) => "client connected",
                        (Language::En, _) => "clients connected",
                    };
                    format!("127.0.0.1:{} · {n} {unit}", self.cfg.dsu_port)
                };
                let copied = self
                    .dsu_copied_at
                    .is_some_and(|at| at.elapsed() < Duration::from_millis(1600));
                let (copy_glyph, copy_label) = if copied {
                    (icon::CHECK, t(l, "Copiado", "Copied"))
                } else {
                    (icon::COPY, t(l, "Copiar dirección", "Copy address"))
                };
                let ctrl_w = 118.0
                    + button_width(ui, Btn::Secondary, Some(icon::COPY), t(l, "Copiar dirección", "Copy address"));
                let mut copy_now = false;
                setting_row(ui, Some(NO_ICON), t(l, "Puerto UDP", "UDP port"), Some(&desc), ctrl_w, |ui| {
                    if button(ui, Btn::Secondary, Some(copy_glyph), copy_label)
                        .on_hover_text(t(
                            l,
                            "Copia 127.0.0.1:puerto para pegarlo en el emulador",
                            "Copies 127.0.0.1:port to paste into the emulator",
                        ))
                        .clicked()
                    {
                        copy_now = true;
                    }
                    ui.add(egui::DragValue::new(&mut self.cfg.dsu_port).range(1024..=65535));
                });
                if copy_now {
                    ui.ctx().copy_text(format!("127.0.0.1:{}", self.cfg.dsu_port));
                    self.dsu_copied_at = Some(Instant::now());
                }
            }
        });

        section(ui, t(l, "Guía rápida", "Quick guide"));
        self.quick_guide(ui);
    }

    fn quick_guide(&mut self, ui: &mut egui::Ui) {
        let l = self.cfg.lang;
        let addr = format!("127.0.0.1 : {}", self.cfg.dsu_port);
        let rows: [(&str, String); 5] = [
            (
                "Steam",
                t(
                    l,
                    "Parámetros → Mando → Activar Steam Input para mandos de PlayStation.",
                    "Settings → Controller → Enable Steam Input for PlayStation controllers.",
                )
                .into(),
            ),
            (
                "Dolphin",
                format!("{} → {addr}", t(l, "Mandos → Fuentes de entrada alternativas", "Controllers → Alternate Input Sources")),
            ),
            (
                "Cemu",
                format!(
                    "{} → {addr}",
                    t(l, "Opciones → Entrada → API: DSUController o Motion Source", "Options → Input Settings → API: DSUController or Motion Source")
                ),
            ),
            (
                "Ryujinx / Yuzu / Eden",
                format!("{} → {addr}", t(l, "Controles → Movimiento → CemuHookUDP", "Controls → Motion → Use CemuHookUDP")),
            ),
            (
                t(l, "XInput de fábrica", "Stock XInput"),
                t(
                    l,
                    "Al pulsar Detener o salir, el dongle vuelve solo a XInput (~6 s). El mando se apagará un momento: vuelve a encenderlo y funcionará con normalidad.",
                    "Clicking Stop or exiting returns the dongle to stock XInput automatically (~6 s). The controller turns off briefly — just turn it back on and it works as usual.",
                )
                .into(),
            ),
        ];
        settings_card(ui, |ui| {
            let w = ui.available_width();
            let name_w = if w > 560.0 { 170.0 } else { 140.0 };
            for (i, (name, desc)) in rows.iter().enumerate() {
                if i > 0 {
                    row_divider(ui);
                }
                let g = ui.painter().layout(desc.clone(), body(12.5), TEXT_2, w - name_w);
                let h = g.size().y.max(18.0) + 22.0;
                let (rect, _) = ui.allocate_exact_size(Vec2::new(w, h), Sense::hover());
                let p = ui.painter();
                let name = fit_text(ui, name, &strong(12.5), name_w - 12.0);
                p.text(Pos2::new(rect.left(), rect.top() + 11.0 + 9.0), Align2::LEFT_CENTER, name, strong(12.5), TEXT_1);
                p.galley(Pos2::new(rect.left() + name_w, rect.top() + 11.0), g, TEXT_2);
            }
        });
    }

    // ═══════════════════════════════════════════════════════════════════════
    // PC gyro
    // ═══════════════════════════════════════════════════════════════════════

    pub(super) fn page_gyro(&mut self, ui: &mut egui::Ui, status: &BridgeStatus) {
        let l = self.cfg.lang;
        info_bar(
            ui,
            Tone::Info,
            t(
                l,
                "En modo DualShock 4, déjalo en «Desactivado» para que Steam Input gestione el giroscopio de forma nativa. Usa Gyro → Mouse o Gyro → Stick derecho solo en juegos fuera de Steam o en modo Xbox 360.",
                "In DualShock 4 mode, leave this Off so Steam Input handles the gyro natively. Use Gyro → Mouse or Gyro → Right Stick only for non-Steam games or in Xbox 360 mode.",
            ),
            None,
        );

        section(ui, t(l, "Modo", "Mode"));
        let trig = trigger_label(l, self.cfg.gyro_trigger);
        let state_desc: String = if self.cfg.gyro_pc_mode == GyroPcMode::Off {
            t(l, "Desactivado: Steam Input gestiona el giroscopio.", "Off: Steam Input handles the gyro.").into()
        } else if status.gyro_pc_active {
            t(l, "Activo ahora.", "Active now.").into()
        } else {
            format!("{} {}.", t(l, "En espera · se activa con:", "Standby · activates with:"), trig.to_lowercase())
        };
        settings_card(ui, |ui| {
            let labels = [t(l, "Desactivado", "Off"), "Gyro → Mouse", t(l, "Gyro → Stick derecho", "Gyro → Right Stick")];
            let seg_w = segmented_width(ui, &labels);
            setting_row(ui, Some(icon::GYRO), t(l, "Giroscopio en PC", "PC gyro"), Some(&state_desc), seg_w, |ui| {
                segmented(
                    ui,
                    &mut self.cfg.gyro_pc_mode,
                    &[
                        (GyroPcMode::Off, labels[0]),
                        (GyroPcMode::Mouse, labels[1]),
                        (GyroPcMode::RightStick, labels[2]),
                    ],
                    &[
                        t(l, "Recomendado en modo DualShock 4", "Recommended in DualShock 4 mode"),
                        t(l, "Mueve el ratón con el giroscopio", "Moves the mouse with the gyro"),
                        t(l, "Envía el giroscopio al stick derecho del mando virtual", "Sends the gyro to the virtual pad's right stick"),
                    ],
                );
            });
        });

        if self.cfg.gyro_pc_mode == GyroPcMode::Off {
            return;
        }

        section(ui, t(l, "Activación y ajuste", "Activation & tuning"));
        settings_card(ui, |ui| {
            setting_row(
                ui,
                Some(icon::TOUCH),
                t(l, "Activar con", "Activate with"),
                Some(t(l, "Botón que habilita el giroscopio en PC.", "Button that enables the PC gyro.")),
                210.0,
                |ui| {
                    egui::ComboBox::from_id_salt("gyro_trigger")
                        .width(200.0)
                        .selected_text(trigger_label(l, self.cfg.gyro_trigger))
                        .show_ui(ui, |ui| {
                            for g in [
                                GyroTrigger::LeftTrigger,
                                GyroTrigger::RightTrigger,
                                GyroTrigger::LeftBumper,
                                GyroTrigger::RightBumper,
                                GyroTrigger::AlwaysOn,
                                GyroTrigger::ToggleCapture,
                            ] {
                                ui.selectable_value(&mut self.cfg.gyro_trigger, g, trigger_label(l, g));
                            }
                        });
                },
            );
            row_divider(ui);
            setting_row(ui, Some(icon::SPEED), t(l, "Sensibilidad", "Sensitivity"), None, 300.0, |ui| {
                slider_with_value(ui, &mut self.cfg.gyro_sens, 0.2..=4.0, Unit::Times, 220.0);
            });
            row_divider(ui);
            setting_row(
                ui,
                Some(icon::SYNC),
                t(l, "Mezcla de roll en eje X", "Roll mix on X axis"),
                Some(t(l, "Suma la inclinación lateral (roll) al giro horizontal.", "Adds sideways tilt (roll) to horizontal turning.")),
                300.0,
                |ui| {
                    slider_with_value(ui, &mut self.cfg.gyro_roll_mix, 0.0..=1.0, Unit::Percent, 220.0);
                },
            );
            row_divider(ui);
            setting_row(
                ui,
                Some(icon::SLIDERS),
                t(l, "Zona muerta", "Deadzone"),
                Some(t(l, "Ignora giros más lentos que este valor (°/s).", "Ignores rotation slower than this (°/s).")),
                300.0,
                |ui| {
                    slider_with_value(ui, &mut self.cfg.gyro_deadzone, 0.0..=5.0, Unit::Dps, 220.0);
                },
            );
            row_divider(ui);
            setting_row(ui, Some(icon::SWAP_V), t(l, "Inversión", "Inversion"), None, 300.0, |ui| {
                ui.spacing_mut().item_spacing.x = 20.0;
                switch_labeled(ui, &mut self.cfg.invert_y, t(l, "Invertir eje Y", "Invert Y axis"));
                switch_labeled(ui, &mut self.cfg.invert_x, t(l, "Invertir eje X", "Invert X axis"));
            });
        });
    }

    // ═══════════════════════════════════════════════════════════════════════
    // Back paddles
    // ═══════════════════════════════════════════════════════════════════════

    pub(super) fn page_paddles(&mut self, ui: &mut egui::Ui, status: &BridgeStatus) {
        let l = self.cfg.lang;
        let btns = status.telemetry.btns;
        let w = ui.available_width();
        let cw = ((w - GAP) / 2.0).floor();
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = GAP;
            paddle_card(
                ui,
                cw,
                "PL",
                t(l, "Trasero izquierdo", "Left back paddle"),
                "bit 26 · 0x04000000",
                btns & BTN_P1 != 0,
                "p1",
                &mut self.cfg.paddle_p1,
                l,
            );
            paddle_card(
                ui,
                cw,
                "PR",
                t(l, "Trasero derecho", "Right back paddle"),
                "bit 25 · 0x02000000",
                btns & BTN_P2 != 0,
                "p2",
                &mut self.cfg.paddle_p2,
                l,
            );
        });

        section(ui, t(l, "Diagnóstico", "Diagnostics"));
        card(ui, |ui| {
            let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 20.0), Sense::hover());
            let p = ui.painter();
            p.text(
                rect.left_center(),
                Align2::LEFT_CENTER,
                t(l, "Máscara de botones en bruto", "Raw button mask"),
                body(12.5),
                TEXT_2,
            );
            p.text(rect.right_center(), Align2::RIGHT_CENTER, format!("0x{btns:08X}"), mono(12.5), ACCENT_TEXT);
            ui.add_space(6.0);
            viz::bit_strip(ui, btns);
            ui.label(
                RichText::new(t(
                    l,
                    "Los bits 26 (PL) y 25 (PR) están marcados. Pasa el ratón por una celda para ver su valor.",
                    "Bits 26 (PL) and 25 (PR) are outlined. Hover a cell to see its value.",
                ))
                .font(body(11.5))
                .color(TEXT_3),
            );
        });

        ui.add_space(4.0);
        note_card(
            ui,
            icon::INFO,
            t(l, "¿Y los botones L4 y R4?", "What about L4 and R4?"),
            t(
                l,
                "Por la conexión 2.4 GHz, el dongle solo envía PL y PR como bits independientes; L4 y R4 sin asignar no generan un bit propio. Para usarlos, asígnales un botón estándar desde el propio mando o con 8BitDo Ultimate Software y funcionarán en cualquier juego.",
                "Over the 2.4 GHz link, the dongle only sends PL and PR as independent bits; unmapped L4 and R4 do not produce a bit of their own. To use them, map them to a standard button on the controller itself or with 8BitDo Ultimate Software and they will work in any game.",
            ),
        );
    }

    // ═══════════════════════════════════════════════════════════════════════
    // Settings
    // ═══════════════════════════════════════════════════════════════════════

    pub(super) fn page_settings(&mut self, ui: &mut egui::Ui) {
        let l = self.cfg.lang;
        if self.last_setup_probe.elapsed() > Duration::from_secs(3) {
            self.refresh_setup_probes();
        }

        section(ui, t(l, "Ventana y bandeja", "Window & tray"));
        settings_card(ui, |ui| {
            let hint = match self.cfg.close_action {
                CloseAction::Ask => t(l, "Se mostrará un diálogo cada vez que cierres la ventana.", "A dialog appears every time you close the window."),
                CloseAction::MinimizeToTray => t(
                    l,
                    "La ventana se oculta en la bandeja del sistema y el puente sigue funcionando.",
                    "The window hides to the system tray and the bridge keeps running.",
                ),
                CloseAction::Exit => t(
                    l,
                    "La app se cierra y devuelve el dongle a XInput (~6 s): el mando se apaga un momento, solo tienes que volver a encenderlo.",
                    "The app exits and returns the dongle to stock XInput (~6 s): the controller turns off briefly — just turn it back on.",
                ),
            };
            let close_label = |a: CloseAction| match a {
                CloseAction::Ask => t(l, "Preguntar siempre", "Always ask"),
                CloseAction::MinimizeToTray => t(l, "Minimizar a la bandeja", "Minimize to tray"),
                CloseAction::Exit => t(l, "Cerrar completamente", "Exit completely"),
            };
            setting_row(ui, Some(icon::WINDOW), t(l, "Al pulsar X (cerrar)", "When clicking X (close)"), Some(hint), 220.0, |ui| {
                egui::ComboBox::from_id_salt("close_action")
                    .width(210.0)
                    .selected_text(close_label(self.cfg.close_action))
                    .show_ui(ui, |ui| {
                        for a in [CloseAction::Ask, CloseAction::MinimizeToTray, CloseAction::Exit] {
                            ui.selectable_value(&mut self.cfg.close_action, a, close_label(a));
                        }
                    });
            });
            row_divider(ui);
            setting_row(
                ui,
                Some(icon::PLAY),
                t(l, "Iniciar el puente al abrir la app", "Start the bridge when the app opens"),
                Some(t(l, "Activa la telemetría y el mando virtual sin pulsar Iniciar.", "Enables telemetry and the virtual pad without clicking Start.")),
                SWITCH_STATE_W,
                |ui| {
                    switch_state(ui, &mut self.cfg.auto_start, l);
                },
            );
            row_divider(ui);
            setting_row(
                ui,
                Some(icon::RESTORE),
                t(l, "Restaurar XInput de fábrica al detener o salir", "Restore stock XInput on Stop or Exit"),
                Some(t(l, "Tarda ~6 s; luego vuelve a encender el mando.", "Takes ~6 s; then turn the controller back on.")),
                SWITCH_STATE_W,
                |ui| {
                    switch_state(ui, &mut self.cfg.restore_xinput_on_exit, l);
                },
            );
        });

        section(ui, t(l, "Idioma", "Language"));
        settings_card(ui, |ui| {
            let seg_w = segmented_width(ui, &["Español", "English"]);
            setting_row(
                ui,
                Some(icon::GLOBE),
                t(l, "Idioma de la interfaz", "Interface language"),
                Some(t(l, "También cambia el menú de la bandeja del sistema.", "Also changes the system tray menu.")),
                seg_w,
                |ui| {
                    segmented(ui, &mut self.cfg.lang, &[(Language::Es, "Español"), (Language::En, "English")], &[]);
                },
            );
        });

        section(ui, t(l, "Controladores y dispositivo", "Drivers & device"));
        let mut open_assistant = false;
        let vigem = self.vigem_installed;
        let dongle = self.dongle_present;
        settings_card(ui, |ui| {
            let (desc, badge_txt, badge_col) = if vigem {
                (
                    t(l, "Driver firmado de Nefarius. Listo para el mando virtual en Steam.", "Signed Nefarius driver. Ready for the virtual pad in Steam."),
                    t(l, "Instalado", "Installed"),
                    SUCCESS,
                )
            } else {
                (
                    t(l, "Necesario para DualShock 4 / Xbox 360 en Steam (opcional si solo usas emuladores DSU).", "Required for DualShock 4 / Xbox 360 in Steam (optional for DSU-only emulators)."),
                    t(l, "No instalado", "Missing"),
                    WARNING,
                )
            };
            let btn_label = t(l, "Asistente", "Assistant");
            let ctrl_w = button_width(ui, Btn::Secondary, Some(icon::SHIELD), btn_label) + 110.0;
            setting_row(ui, Some(icon::SHIELD), "ViGEmBus", Some(desc), ctrl_w, |ui| {
                if button(ui, Btn::Secondary, Some(icon::SHIELD), btn_label)
                    .on_hover_text(t(l, "Asistente de Steam / ViGEmBus", "Steam / ViGEmBus setup assistant"))
                    .clicked()
                {
                    open_assistant = true;
                }
                badge(ui, badge_txt, badge_col);
            });
            row_divider(ui);
            let (desc, badge_txt, badge_col) = if dongle {
                (t(l, "Conectado a este PC.", "Plugged into this PC."), t(l, "Detectado", "Detected"), SUCCESS)
            } else {
                (t(l, "Conecta el dongle 2.4 GHz del 8BitDo Pro 3.", "Plug in the 8BitDo Pro 3 2.4 GHz dongle."), t(l, "No detectado", "Not found"), TEXT_3)
            };
            setting_row(ui, Some(icon::USB), t(l, "Dongle USB 2.4 GHz", "2.4 GHz USB dongle"), Some(desc), 120.0, |ui| {
                badge(ui, badge_txt, badge_col);
            });
        });
        if open_assistant {
            self.open_setup_assistant();
        }
    }

    // ═══════════════════════════════════════════════════════════════════════
    // About
    // ═══════════════════════════════════════════════════════════════════════

    pub(super) fn page_about(&mut self, ui: &mut egui::Ui) {
        let l = self.cfg.lang;
        let version = format!("v{}", env!("CARGO_PKG_VERSION"));
        let icon_tex = self.icon_tex.clone();
        card(ui, |ui| {
            let w = ui.available_width();
            let row = Rect::from_min_size(ui.cursor().min, Vec2::new(w, 56.0));
            let mut child = ui.new_child(
                UiBuilder::new()
                    .id_salt("about_actions")
                    .max_rect(row)
                    .layout(Layout::right_to_left(Align::Center)),
            );
            if button(&mut child, Btn::Secondary, Some(icon::EXTERNAL), t(l, "Ver en GitHub", "View on GitHub"))
                .on_hover_text(REPO_URL)
                .clicked()
            {
                child.ctx().open_url(egui::OpenUrl::new_tab(REPO_URL));
            }
            let p = ui.painter();
            let ir = Rect::from_min_size(Pos2::new(row.left(), row.center().y - 26.0), Vec2::splat(52.0));
            if let Some(tex) = &icon_tex {
                p.image(tex.id(), ir, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
            }
            let x = ir.right() + 16.0;
            p.text(Pos2::new(x, row.top() + 16.0), Align2::LEFT_CENTER, "Pro 3 Gyro Bridge", strong(18.0), TEXT_1);
            p.text(
                Pos2::new(x, row.top() + 40.0),
                Align2::LEFT_CENTER,
                format!("{version} · {}", t(l, "Licencia MIT", "MIT License")),
                body(12.5),
                TEXT_2,
            );
            ui.allocate_rect(row, Sense::hover());
            ui.add_space(8.0);
            ui.add(
                egui::Label::new(
                    RichText::new(t(
                        l,
                        "Puente de giroscopio a 200 Hz para el 8BitDo Pro 3 por 2.4 GHz: DualShock 4 virtual para Steam, Xbox 360 y servidor DSU para emuladores.",
                        "200 Hz gyro bridge for the 8BitDo Pro 3 over 2.4 GHz: virtual DualShock 4 for Steam, Xbox 360 and a DSU server for emulators.",
                    ))
                    .font(body(12.5))
                    .color(TEXT_2),
                )
                .wrap(),
            );
            ui.add_space(2.0);
            ui.hyperlink_to(
                RichText::new("github.com/NicolasBeatum/pro3-24g-gyro-bridge").font(body(12.5)),
                REPO_URL,
            );
        });

        section(ui, t(l, "Avisos", "Notices"));
        settings_card(ui, |ui| {
            setting_row(
                ui,
                Some(icon::BULB),
                t(l, "Desarrollo asistido por IA", "AI-assisted development"),
                Some(t(
                    l,
                    "Este proyecto se desarrolló con ayuda de herramientas de inteligencia artificial (Gemini Neon y Claude Opus 5.5) y su autor lo revisó y probó con hardware real. Aun así, puede contener errores: úsalo bajo tu propia responsabilidad.",
                    "This project was built with the help of AI coding tools (Gemini Neon and Claude Opus 5.5), then reviewed and tested by its author on real hardware. It may still contain bugs: use it at your own risk.",
                )),
                0.0,
                |_| {},
            );
            row_divider(ui);
            setting_row(
                ui,
                Some(icon::SHIELD),
                t(l, "Proyecto no oficial", "Unofficial project"),
                Some(t(
                    l,
                    "Proyecto comunitario independiente de interoperabilidad. No está afiliado, respaldado ni patrocinado por 8BitDo, Sony ni Microsoft; todas las marcas pertenecen a sus respectivos dueños. No modifica ningún firmware: todo ocurre en RAM y es reversible. Se ofrece «tal cual», sin garantías, bajo licencia MIT.",
                    "Independent community interoperability project. Not affiliated with, endorsed by, or sponsored by 8BitDo, Sony, or Microsoft; all trademarks belong to their respective owners. No firmware is ever modified: everything is RAM-only and reversible. Provided \"as is\", without warranty, under the MIT License.",
                )),
                0.0,
                |_| {},
            );
        });

        section(ui, t(l, "Atajo en el mando", "Controller shortcut"));
        settings_card(ui, |ui| {
            setting_row(
                ui,
                Some(icon::CALIBRATE),
                t(l, "Recalibrar el giroscopio", "Recalibrate the gyroscope"),
                Some(t(l, "Mantén Minus + Plus con el mando quieto.", "Hold Minus + Plus with the controller still.")),
                0.0,
                |_| {},
            );
        });
    }
}

/// Live paddle tile: indicator pill, name, raw bit, and the assigned action.
#[allow(clippy::too_many_arguments)]
fn paddle_card(
    ui: &mut egui::Ui,
    width: f32,
    tag: &str,
    title: &str,
    caption: &str,
    pressed: bool,
    id: &str,
    action: &mut PaddleAction,
    lang: Language,
) {
    ui.allocate_ui_with_layout(Vec2::new(width, 0.0), Layout::top_down(Align::Min), |ui| {
        let k = ui.ctx().animate_bool_with_time(egui::Id::new(("paddle_lit", id)), pressed, 0.08);
        egui::Frame::default()
            .fill(mix(BG_CARD, ACCENT, 0.07 * k))
            .stroke(Stroke::new(1.0, if pressed { with_alpha(ACCENT, 150) } else { BORDER }))
            .corner_radius(CornerRadius::same(R_CARD))
            .inner_margin(egui::Margin::same(16))
            .show(ui, |ui| {
                let w = ui.available_width();
                ui.set_width(w);
                let (row, _) = ui.allocate_exact_size(Vec2::new(w, 40.0), Sense::hover());
                let p = ui.painter();
                let pill = Rect::from_min_size(Pos2::new(row.left(), row.center().y - 16.0), Vec2::new(52.0, 32.0));
                let cr = CornerRadius::same(16);
                if pressed {
                    p.rect_filled(pill.expand(3.0), CornerRadius::same(19), with_alpha(ACCENT, 40));
                    p.rect_filled(pill, cr, ACCENT);
                } else {
                    p.rect_filled(pill, cr, BG_CONTROL);
                    p.rect_stroke(pill, cr, Stroke::new(1.0, BORDER_STRONG), StrokeKind::Inside);
                }
                p.text(pill.center(), Align2::CENTER_CENTER, tag, strong(13.0), if pressed { Color32::WHITE } else { TEXT_2 });
                let x = pill.right() + 14.0;
                p.text(Pos2::new(x, row.top() + 11.0), Align2::LEFT_CENTER, title, strong(14.0), TEXT_1);
                p.text(Pos2::new(x, row.top() + 30.0), Align2::LEFT_CENTER, caption, mono(11.0), TEXT_3);
                let (label, col) = if pressed {
                    (t(lang, "PULSADO", "PRESSED"), ACCENT_TEXT)
                } else {
                    (t(lang, "En reposo", "Idle"), TEXT_3)
                };
                let bw = text_width(ui, label, &strong(11.0)) + 14.0;
                paint_badge(ui.painter(), Pos2::new(row.right() - bw, row.top() + 11.0), label, col);
                ui.add_space(12.0);
                ui.label(RichText::new(t(lang, "Acción asignada", "Assigned action")).font(body(12.0)).color(TEXT_3));
                egui::ComboBox::from_id_salt(id)
                    .selected_text(action.label(lang))
                    .width(w)
                    .height(320.0)
                    .show_ui(ui, |ui| {
                        for &opt in PaddleAction::ALL {
                            ui.selectable_value(action, opt, opt.label(lang));
                        }
                    });
            });
    });
}

/// Card with an icon, a title and a wrapped paragraph.
fn note_card(ui: &mut egui::Ui, glyph: char, title: &str, body_text: &str) {
    settings_card(ui, |ui| {
        setting_row(ui, Some(glyph), title, Some(body_text), 0.0, |_| {});
    });
}
