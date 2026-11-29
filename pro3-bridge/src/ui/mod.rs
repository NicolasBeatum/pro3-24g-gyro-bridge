//! Main window: sidebar navigation, page routing, live state and dialogs.

mod dialogs;
mod pages;
pub mod theme;
mod viz;
mod widgets;

use crate::bridge::{BridgeControl, BridgeStatus, ConnState};
use crate::config::*;
use crate::setup::{self, InstallState};
use crate::snapshot::{Scene, Snapshot};
use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, Layout, Pos2, Rect, Sense, Stroke, StrokeKind,
    UiBuilder, Vec2,
};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use theme::*;
use tray_icon::menu::MenuItem;
use tray_icon::TrayIcon;
use viz::GyroSample;
use widgets::*;

const REPO_URL: &str = "https://github.com/NicolasBeatum/pro3-24g-gyro-bridge";
const APP_ICON_SVG: &[u8] = include_bytes!("../../../assets/app_icon.svg");

/// Seconds of gyro history kept for the chart.
const GYRO_HISTORY_SECS: f64 = 4.0;
/// Below this window width the sidebar collapses to icons.
const COMPACT_BELOW: f32 = 900.0;

/// Bilingual string picker.
pub fn t(lang: Language, es: &'static str, en: &'static str) -> &'static str {
    match lang {
        Language::Es => es,
        Language::En => en,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Page {
    Dashboard,
    Output,
    Gyro,
    Paddles,
    Settings,
    About,
}

impl Page {
    fn title(self, l: Language) -> &'static str {
        match self {
            Page::Dashboard => t(l, "Panel", "Dashboard"),
            Page::Output => t(l, "Salida", "Output"),
            Page::Gyro => t(l, "Giroscopio en PC", "PC Gyro"),
            Page::Paddles => t(l, "Botones traseros", "Back Paddles"),
            Page::Settings => t(l, "Ajustes", "Settings"),
            Page::About => t(l, "Acerca de", "About"),
        }
    }

    fn glyph(self) -> char {
        match self {
            Page::Dashboard => icon::DASHBOARD,
            Page::Output => icon::GAMEPAD,
            Page::Gyro => icon::GYRO,
            Page::Paddles => icon::REMAP,
            Page::Settings => icon::SETTINGS,
            Page::About => icon::INFO,
        }
    }
}

pub struct Pro3App {
    ctrl: Arc<BridgeControl>,
    cfg: BridgeConfig,
    page: Page,
    pro3_tex: Option<egui::TextureHandle>,
    icon_tex: Option<egui::TextureHandle>,
    tex_loaded: bool,
    _tray: Option<TrayIcon>,
    /// Tray menu items (Show, Exit) and the language their labels are in.
    tray_items: Option<(MenuItem, MenuItem)>,
    tray_lang: Language,
    force_exit: Arc<AtomicBool>,
    show_close_modal: bool,
    remember_close_choice: bool,
    show_setup_modal: bool,
    vigem_installed: bool,
    dongle_present: bool,
    last_setup_probe: Instant,
    install_state: Arc<Mutex<InstallState>>,
    gyro_hist: VecDeque<GyroSample>,
    /// When the DSU address was last copied (for the "Copied" feedback).
    dsu_copied_at: Option<Instant>,
    /// Dev-only snapshot harness (synthetic data, scripted scenes); `None` in normal use.
    snapshot: Option<Snapshot>,
}

fn render_svg(data: &[u8], scale: f32) -> Option<egui::ColorImage> {
    let mut opt = resvg::usvg::Options::default();
    opt.fontdb_mut().load_system_fonts();
    let tree = resvg::usvg::Tree::from_data(data, &opt).ok()?;
    let w = (tree.size().width() * scale).round() as u32;
    let h = (tree.size().height() * scale).round() as u32;
    let mut pixmap = resvg::tiny_skia::Pixmap::new(w, h)?;
    resvg::render(
        &tree,
        resvg::tiny_skia::Transform::from_scale(scale, scale),
        &mut pixmap.as_mut(),
    );
    Some(egui::ColorImage::from_rgba_premultiplied(
        [w as usize, h as usize],
        pixmap.data(),
    ))
}

impl Pro3App {
    pub fn new(
        ctrl: Arc<BridgeControl>,
        cfg: BridgeConfig,
        tray: Option<TrayIcon>,
        tray_items: Option<(MenuItem, MenuItem)>,
        force_exit: Arc<AtomicBool>,
        snapshot: Option<Snapshot>,
    ) -> Self {
        let vigem_installed = setup::is_vigem_installed();
        let dongle_present = setup::is_dongle_present();
        let show_setup_modal = !vigem_installed && cfg.pad_mode != PadMode::None;
        let tray_lang = cfg.lang;
        Self {
            ctrl,
            cfg,
            page: Page::Dashboard,
            pro3_tex: None,
            icon_tex: None,
            tex_loaded: false,
            _tray: tray,
            tray_items,
            tray_lang,
            force_exit,
            show_close_modal: false,
            remember_close_choice: true,
            show_setup_modal,
            vigem_installed,
            dongle_present,
            last_setup_probe: Instant::now(),
            install_state: Arc::new(Mutex::new(InstallState::Idle)),
            gyro_hist: VecDeque::with_capacity(512),
            dsu_copied_at: None,
            snapshot,
        }
    }

    fn ensure_textures(&mut self, ctx: &egui::Context) {
        if self.tex_loaded {
            return;
        }
        self.tex_loaded = true;
        if let Some(img) = render_svg(&viz::pro3_svg_neutral(), 2.0) {
            self.pro3_tex = Some(ctx.load_texture("pro3_svg", img, egui::TextureOptions::LINEAR));
        }
        if let Some(img) = render_svg(APP_ICON_SVG, 0.25) {
            self.icon_tex = Some(ctx.load_texture("app_icon", img, egui::TextureOptions::LINEAR));
        }
    }

    fn sync_config(&self) {
        if let Ok(mut c) = self.ctrl.config.lock() {
            *c = self.cfg.clone();
        }
        if self.snapshot.is_none() {
            self.cfg.save();
        }
    }

    /// Keeps the tray menu labels in the selected UI language.
    fn sync_tray_language(&mut self) {
        if self.tray_lang == self.cfg.lang {
            return;
        }
        self.tray_lang = self.cfg.lang;
        if let Some((show, quit)) = &self.tray_items {
            let (s, q) = crate::tray_labels(self.cfg.lang);
            show.set_text(s);
            quit.set_text(q);
        }
    }

    fn refresh_setup_probes(&mut self) {
        if self.snapshot.is_some() {
            return;
        }
        self.vigem_installed = setup::is_vigem_installed();
        self.dongle_present = setup::is_dongle_present();
        self.last_setup_probe = Instant::now();
    }

    fn open_setup_assistant(&mut self) {
        self.refresh_setup_probes();
        self.show_setup_modal = true;
    }

    /// Puts the UI in the state a snapshot scene asks for (called every frame in snapshot mode).
    fn apply_snapshot_scene(&mut self, scene: Scene) {
        let Some(snap) = &self.snapshot else { return };
        self.cfg = snap.config();
        self.vigem_installed = snap.vigem_installed();
        self.dongle_present = snap.dongle_present();
        self.last_setup_probe = Instant::now();
        self.page = match scene {
            Scene::Paddles => Page::Paddles,
            Scene::Settings => Page::Gyro,
            _ => Page::Dashboard,
        };
        self.show_close_modal = scene == Scene::CloseDialog;
        self.show_setup_modal = scene == Scene::SetupAssistant;
    }

    /// Appends the bias-corrected pitch / yaw / roll rates to the chart history.
    fn record_gyro(&mut self, now: f64, status: &BridgeStatus) {
        if !status.connected {
            self.gyro_hist.clear();
            return;
        }
        {
            let st = &status.telemetry;
            let b = status.gyro_bias;
            self.gyro_hist.push_back(GyroSample {
                t: now,
                v: [-(st.gy_dps - b[1]), st.gz_dps - b[2], -(st.gx_dps - b[0])],
            });
        }
        while self
            .gyro_hist
            .front()
            .is_some_and(|s| now - s.t > GYRO_HISTORY_SECS + 0.5)
        {
            self.gyro_hist.pop_front();
        }
    }

    // ── Sidebar ────────────────────────────────────────────────────────────

    fn ui_sidebar(&mut self, ctx: &egui::Context, status: &BridgeStatus, compact: bool) {
        let l = self.cfg.lang;
        let width = if compact { 64.0 } else { 216.0 };
        egui::SidePanel::left("nav")
            .exact_width(width)
            .resizable(false)
            .show_separator_line(false)
            .frame(
                egui::Frame::default()
                    .fill(BG_BASE)
                    .inner_margin(egui::Margin { left: 10, right: 10, top: 14, bottom: 12 }),
            )
            .show(ctx, |ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                self.sidebar_brand(ui, compact);
                ui.add_space(18.0);

                let top = [Page::Dashboard, Page::Output, Page::Gyro, Page::Paddles];
                let bottom = [Page::Settings, Page::About];
                let mut sel_rect = None;
                for page in top {
                    let r = nav_item(ui, page.glyph(), page.title(l), self.page == page, compact);
                    if r.clicked() {
                        self.page = page;
                    }
                    if self.page == page {
                        sel_rect = Some(r.rect);
                    }
                }

                ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    self.sidebar_language(ui, compact);
                    ui.add_space(10.0);
                    self.sidebar_device(ui, status, compact);
                    ui.add_space(12.0);
                    for page in bottom.into_iter().rev() {
                        let r = nav_item(ui, page.glyph(), page.title(l), self.page == page, compact);
                        if r.clicked() {
                            self.page = page;
                        }
                        if self.page == page {
                            sel_rect = Some(r.rect);
                        }
                    }
                });

                // Animated selection pill on the left edge of the active item.
                if let Some(r) = sel_rect {
                    let y = ui.ctx().animate_value_with_time(
                        egui::Id::new("nav_pill_y"),
                        r.center().y,
                        0.16,
                    );
                    let pill = Rect::from_center_size(
                        Pos2::new(r.left() + 2.5, y),
                        Vec2::new(3.0, 16.0),
                    );
                    ui.painter().rect_filled(pill, CornerRadius::same(2), ACCENT);
                }
            });
    }

    fn sidebar_brand(&mut self, ui: &mut egui::Ui, compact: bool) {
        let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 36.0), Sense::hover());
        let p = ui.painter();
        let icon_size = 30.0;
        let icon_rect = if compact {
            Rect::from_center_size(rect.center(), Vec2::splat(icon_size))
        } else {
            Rect::from_min_size(
                Pos2::new(rect.left() + 6.0, rect.center().y - icon_size * 0.5),
                Vec2::splat(icon_size),
            )
        };
        if let Some(tex) = &self.icon_tex {
            p.image(
                tex.id(),
                icon_rect,
                Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                Color32::WHITE,
            );
        }
        if !compact {
            let x = icon_rect.right() + 10.0;
            p.text(Pos2::new(x, rect.center().y - 8.0), Align2::LEFT_CENTER, "Pro 3 Bridge", strong(14.5), TEXT_1);
            p.text(
                Pos2::new(x, rect.center().y + 9.0),
                Align2::LEFT_CENTER,
                "Gyro · 2.4 GHz · 200 Hz",
                body(11.0),
                TEXT_3,
            );
        }
    }

    /// Short state for the sidebar device card: (text, color, pulse?).
    fn device_state(&self, status: &BridgeStatus) -> (&'static str, Color32, bool) {
        let l = self.cfg.lang;
        match &status.conn_state {
            ConnState::Connected => (t(l, "Conectado", "Connected"), SUCCESS, false),
            ConnState::Stopped => (t(l, "Puente detenido", "Bridge stopped"), TEXT_3, false),
            ConnState::Starting => (t(l, "Iniciando…", "Starting…"), WARNING, true),
            ConnState::SwitchingMode => (t(l, "Activando 200 Hz…", "Enabling 200 Hz…"), WARNING, true),
            ConnState::WaitingForController => (t(l, "Esperando al mando", "Waiting for controller"), WARNING, true),
            ConnState::DongleNotFound => (t(l, "Dongle no detectado", "Dongle not found"), WARNING, true),
            ConnState::Calibrating => (t(l, "Calibrando…", "Calibrating…"), ACCENT_TEXT, true),
            ConnState::RestoringXInput => (t(l, "Restaurando XInput…", "Restoring XInput…"), WARNING, true),
            ConnState::HidError(_) => (t(l, "Error de HID", "HID error"), DANGER, false),
        }
    }

    fn sidebar_device(&mut self, ui: &mut egui::Ui, status: &BridgeStatus, compact: bool) {
        let l = self.cfg.lang;
        let (state_txt, col, pulse) = self.device_state(status);
        let time = ui.input(|i| i.time) as f32;
        let pulse_k = if pulse { (time * 2.6).sin() * 0.5 + 0.5 } else { 0.0 };
        let bat_known = status.connected || status.battery > 0;
        let full_state = status.conn_state.label(l);

        if compact {
            let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 46.0), Sense::hover());
            let p = ui.painter();
            p.rect_filled(rect, CornerRadius::same(R_CARD), BG_CARD);
            p.rect_stroke(rect, CornerRadius::same(R_CARD), Stroke::new(1.0, BORDER), StrokeKind::Inside);
            status_dot(p, Pos2::new(rect.center().x, rect.top() + 14.0), col, pulse_k);
            let bat = if bat_known { format!("{}%", status.battery) } else { "—".into() };
            p.text(Pos2::new(rect.center().x, rect.top() + 32.0), Align2::CENTER_CENTER, bat, strong(11.0), TEXT_2);
            resp.on_hover_text(full_state);
            return;
        }

        let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 74.0), Sense::hover());
        let p = ui.painter();
        p.rect_filled(rect, CornerRadius::same(R_CARD), BG_CARD);
        p.rect_stroke(rect, CornerRadius::same(R_CARD), Stroke::new(1.0, BORDER), StrokeKind::Inside);
        let x = rect.left() + 12.0;
        paint_icon(p, Pos2::new(x + 8.0, rect.top() + 18.0), icon::GAMEPAD, 15.0, TEXT_2);
        p.text(
            Pos2::new(x + if theme::has_icons() { 24.0 } else { 0.0 }, rect.top() + 18.0),
            Align2::LEFT_CENTER,
            "8BitDo Pro 3",
            strong(12.5),
            TEXT_1,
        );
        status_dot(p, Pos2::new(x + 4.0, rect.top() + 38.0), col, pulse_k);
        p.text(Pos2::new(x + 14.0, rect.top() + 38.0), Align2::LEFT_CENTER, state_txt, body(12.0), TEXT_2);

        viz::paint_battery(p, Pos2::new(x, rect.top() + 58.0), status.battery, bat_known);
        let bat = if bat_known { format!("{} %", status.battery) } else { "—".into() };
        p.text(Pos2::new(x + 32.0, rect.top() + 58.0), Align2::LEFT_CENTER, bat, body(12.0), TEXT_2);
        if status.connected {
            p.text(
                Pos2::new(rect.right() - 12.0, rect.top() + 58.0),
                Align2::RIGHT_CENTER,
                format!("{:.0} Hz", status.rate_hz),
                mono(11.5),
                TEXT_2,
            );
        }
        resp.on_hover_text(full_state);
    }

    fn sidebar_language(&mut self, ui: &mut egui::Ui, compact: bool) {
        if compact {
            let next = match self.cfg.lang {
                Language::Es => Language::En,
                Language::En => Language::Es,
            };
            let label = match self.cfg.lang {
                Language::Es => "ES",
                Language::En => "EN",
            };
            let w = ui.available_width();
            let row = Rect::from_min_size(
                Pos2::new(ui.cursor().left(), ui.cursor().bottom() - 32.0),
                Vec2::new(w, 32.0),
            );
            let mut child = ui.new_child(
                UiBuilder::new()
                    .id_salt("sidebar_lang_compact")
                    .max_rect(row)
                    .layout(Layout::top_down(Align::Center)),
            );
            let r = button(&mut child, Btn::Subtle, None, label).on_hover_text("Español / English");
            if r.clicked() {
                self.cfg.lang = next;
            }
            ui.allocate_rect(row, Sense::hover());
            return;
        }
        let w = ui.available_width();
        let row = Rect::from_min_size(Pos2::new(ui.cursor().left(), ui.cursor().bottom() - 30.0), Vec2::new(w, 30.0));
        let mut child = ui.new_child(
            UiBuilder::new()
                .id_salt("sidebar_lang")
                .max_rect(row)
                .layout(Layout::left_to_right(Align::Center)),
        );
        child.spacing_mut().item_spacing.x = 8.0;
        icon(&mut child, icon::GLOBE, 14.0, TEXT_3);
        child.add_space(2.0);
        segmented(
            &mut child,
            &mut self.cfg.lang,
            &[(Language::Es, "Español"), (Language::En, "English")],
            &[],
        );
        ui.allocate_rect(row, Sense::hover());
    }

    // ── Content ────────────────────────────────────────────────────────────

    fn ui_content(&mut self, ui: &mut egui::Ui, status: &BridgeStatus) {
        let full = ui.max_rect();
        let sheet_cr = CornerRadius { nw: 10, ne: 0, sw: 0, se: 0 };
        ui.painter().rect_filled(full, sheet_cr, BG_LAYER);
        ui.painter()
            .rect_stroke(full, sheet_cr, Stroke::new(1.0, BORDER_SUBTLE), StrokeKind::Inside);

        let header = Rect::from_min_max(
            Pos2::new(full.left() + 28.0, full.top() + 20.0),
            Pos2::new(full.right() - 28.0, full.top() + 70.0),
        );
        let mut hui = ui.new_child(UiBuilder::new().id_salt("page_header").max_rect(header));
        self.ui_page_header(&mut hui, status);

        let body = Rect::from_min_max(Pos2::new(full.left() + 28.0, header.bottom() + 18.0), full.max);
        let mut bui = ui.new_child(UiBuilder::new().id_salt("page_body").max_rect(body));
        let view_h = body.height();
        egui::ScrollArea::vertical()
            .id_salt(("page_scroll", self.page))
            .auto_shrink([false, false])
            .show(&mut bui, |ui| {
                egui::Frame::default()
                    .inner_margin(egui::Margin { left: 0, right: 28, top: 0, bottom: 24 })
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.spacing_mut().item_spacing.y = 8.0;
                        match self.page {
                            Page::Dashboard => self.page_dashboard(ui, status, view_h - 24.0),
                            Page::Output => self.page_output(ui, status),
                            Page::Gyro => self.page_gyro(ui, status),
                            Page::Paddles => self.page_paddles(ui, status),
                            Page::Settings => self.page_settings(ui),
                            Page::About => self.page_about(ui),
                        }
                    });
            });
    }

    fn ui_page_header(&mut self, ui: &mut egui::Ui, status: &BridgeStatus) {
        let l = self.cfg.lang;
        let title = self.page.title(l);
        let (subtitle, sub_col): (String, Color32) = match self.page {
            Page::Dashboard => {
                let col = match status.conn_state {
                    ConnState::Connected => TEXT_2,
                    ConnState::HidError(_) => DANGER,
                    ConnState::Stopped => TEXT_2,
                    _ => WARNING,
                };
                (status.conn_state.label(l), col)
            }
            Page::Output => (
                t(l, "El mando virtual que verán los juegos, la vibración y el servidor DSU.", "The virtual pad games will see, rumble and the DSU server.").into(),
                TEXT_2,
            ),
            Page::Gyro => (
                t(l, "Apunta con el giroscopio fuera de Steam Input, como ratón o stick derecho.", "Gyro aiming outside Steam Input, as a mouse or right stick.").into(),
                TEXT_2,
            ),
            Page::Paddles => (
                t(l, "Asigna una acción a PL y PR. Pulsa cada uno para comprobarlo.", "Assign an action to PL and PR. Press each one to test it.").into(),
                TEXT_2,
            ),
            Page::Settings => (
                t(l, "Ventana, inicio, idioma y controladores.", "Window, startup, language and drivers.").into(),
                TEXT_2,
            ),
            Page::About => (
                t(l, "Versión, licencia y avisos del proyecto.", "Version, license and project notices.").into(),
                TEXT_2,
            ),
        };
        let show_device_actions = self.page == Page::Dashboard;
        let ctrl = self.ctrl.clone();
        let icon_only = ui.available_width() < 700.0;
        page_header(ui, title, &subtitle, sub_col, |ui| {
            bridge_button(ui, &ctrl, l);
            if show_device_actions {
                device_actions(ui, &ctrl, status.connected, l, icon_only);
            }
        });
    }
}

/// Start / Stop for the bridge (shown on every page).
fn bridge_button(ui: &mut egui::Ui, ctrl: &BridgeControl, l: Language) {
    let running = ctrl.running.load(Ordering::Relaxed);
    let resp = if running {
        button(ui, Btn::Danger, Some(icon::STOP), t(l, "Detener", "Stop")).on_hover_text(t(
            l,
            "Detiene el puente y devuelve el dongle a XInput de fábrica (~6 s; luego vuelve a encender el mando)",
            "Stops the bridge and returns the dongle to stock XInput (~6 s; then turn the controller back on)",
        ))
    } else {
        button(ui, Btn::Primary, Some(icon::PLAY), t(l, "Iniciar", "Start")).on_hover_text(t(
            l,
            "Activa la telemetría de 200 Hz e inicia el puente (HID → ViGEmBus / DSU)",
            "Enables 200 Hz telemetry and starts the bridge (HID → ViGEmBus / DSU)",
        ))
    };
    if resp.clicked() {
        ctrl.running.store(!running, Ordering::Relaxed);
    }
}

/// Calibrate + test rumble (dashboard header).
fn device_actions(ui: &mut egui::Ui, ctrl: &BridgeControl, connected: bool, l: Language, icon_only: bool) {
    let need = t(l, "Primero conecta el mando", "Connect the controller first");
    ui.add_enabled_ui(connected, |ui| {
        let label = if icon_only { "" } else { t(l, "Vibrar", "Rumble") };
        if button(ui, Btn::Secondary, Some(icon::VIBRATE), label)
            .on_hover_text(t(l, "Envía un breve pulso de vibración de prueba", "Sends a short test rumble pulse"))
            .on_disabled_hover_text(need)
            .clicked()
        {
            ctrl.request_test_rumble.store(true, Ordering::Relaxed);
        }
        let label = if icon_only { "" } else { t(l, "Calibrar", "Calibrate") };
        if button(ui, Btn::Secondary, Some(icon::CALIBRATE), label)
            .on_hover_text(t(
                l,
                "Recalibra el sesgo del giroscopio (deja el mando quieto). Atajo en el mando: mantén Minus + Plus",
                "Recalibrates the gyro bias (keep the controller still). Controller shortcut: hold Minus + Plus",
            ))
            .on_disabled_hover_text(need)
            .clicked()
        {
            ctrl.request_calibrate.store(true, Ordering::Relaxed);
        }
    });
}

impl eframe::App for Pro3App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.ensure_textures(ctx);
        self.handle_close_request(ctx);
        self.sync_tray_language();
        ctx.request_repaint_after(Duration::from_millis(16));

        let scene = self.snapshot.as_mut().map(|s| s.begin_frame(ctx));
        if let Some(scene) = scene {
            self.apply_snapshot_scene(scene);
        }
        let status = match &self.snapshot {
            Some(snap) => {
                let st = snap.status(ctx);
                self.ctrl.running.store(st.running, Ordering::Relaxed);
                st
            }
            None => self
                .ctrl
                .status
                .lock()
                .map(|s| s.clone())
                .unwrap_or_default(),
        };
        let now = ctx.input(|i| i.time);
        self.record_gyro(now, &status);

        let compact = ctx.screen_rect().width() < COMPACT_BELOW;
        let prev_cfg = self.cfg.clone();

        self.ui_sidebar(ctx, &status, compact);
        egui::CentralPanel::default()
            .frame(egui::Frame::default().fill(BG_BASE))
            .show(ctx, |ui| self.ui_content(ui, &status));

        if self.cfg != prev_cfg {
            self.sync_config();
        }

        self.render_close_modal(ctx);
        self.render_setup_modal(ctx);
    }
}
