//! Modal dialogs: close behavior and the Steam / ViGEmBus setup assistant.

use super::theme::{self, *};
use super::widgets::*;
use super::{t, Pro3App};
use crate::config::*;
use crate::setup::{self, InstallState};
use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, Layout, Pos2, Rect, RichText, Sense, Stroke, Vec2,
};
use std::sync::atomic::Ordering;
use std::time::Duration;

#[derive(Clone, Copy)]
enum ModalChoice {
    Tray,
    Exit,
    Cancel,
}

fn dialog_frame() -> egui::Frame {
    egui::Frame::default()
        .fill(BG_DIALOG)
        .stroke(Stroke::new(1.0, BORDER_STRONG))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(egui::Margin::ZERO)
}

fn dialog_body(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui)) {
    egui::Frame::default()
        .inner_margin(egui::Margin { left: 24, right: 24, top: 22, bottom: 20 })
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 6.0;
            add(ui);
        });
}

/// Footer band: secondary actions on the left, main actions right-aligned
/// (`right` adds them right-to-left, so the first one is the rightmost).
fn dialog_footer(
    ui: &mut egui::Ui,
    left: impl FnOnce(&mut egui::Ui),
    right: impl FnOnce(&mut egui::Ui),
) {
    hairline(ui, BORDER);
    egui::Frame::default()
        .fill(BG_DIALOG_FOOTER)
        .corner_radius(CornerRadius { nw: 0, ne: 0, sw: 10, se: 10 })
        .inner_margin(egui::Margin::symmetric(24, 14))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                left(ui);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    right(ui);
                });
            });
        });
}

fn dialog_title(ui: &mut egui::Ui, title: &str, subtitle: &str) {
    ui.label(RichText::new(title).font(strong(18.0)).color(TEXT_1));
    ui.add(egui::Label::new(RichText::new(subtitle).font(body(12.5)).color(TEXT_2)).wrap());
}

/// Icon tile + title + description (explains one choice of the close dialog).
fn option_row(
    ui: &mut egui::Ui,
    glyph: char,
    accent: Color32,
    title: &str,
    badge_: Option<(&str, Color32)>,
    desc: &str,
) {
    let w = ui.available_width();
    let icon_col = if theme::has_icons() { 48.0 } else { 0.0 };
    let text_w = w - 28.0 - icon_col;
    let tg = ui.painter().layout(title.to_owned(), strong(13.5), TEXT_1, text_w);
    let dg = ui.painter().layout(desc.to_owned(), body(12.0), TEXT_2, text_w);
    let h = 14.0 + tg.size().y + 3.0 + dg.size().y + 14.0;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, h), Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect, CornerRadius::same(R_CARD), BG_CARD);
    p.rect_stroke(rect, CornerRadius::same(R_CARD), Stroke::new(1.0, BORDER), egui::StrokeKind::Inside);
    if icon_col > 0.0 {
        let tile = Rect::from_min_size(Pos2::new(rect.left() + 14.0, rect.top() + 14.0), Vec2::splat(34.0));
        p.rect_filled(tile, CornerRadius::same(7), mix(BG_CONTROL, accent, 0.16));
        paint_icon(p, tile.center(), glyph, 17.0, accent);
    }
    let x = rect.left() + 14.0 + icon_col;
    let (tw, th) = (tg.size().x, tg.size().y);
    p.galley(Pos2::new(x, rect.top() + 14.0), tg, TEXT_1);
    if let Some((b, c)) = badge_ {
        paint_badge(p, Pos2::new(x + tw + 10.0, rect.top() + 14.0 + th * 0.5), b, c);
    }
    p.galley(Pos2::new(x, rect.top() + 14.0 + th + 3.0), dg, TEXT_2);
}

#[derive(Clone, Copy, PartialEq)]
enum StepState {
    Done,
    Pending,
    Info,
}

/// One stepper entry: numbered marker with a connector, title, optional badge, description
/// and optional extra content (buttons, progress text).
#[allow(clippy::too_many_arguments)]
fn step(
    ui: &mut egui::Ui,
    n: u32,
    state: StepState,
    title: &str,
    badge_: Option<(&str, Color32)>,
    desc: &str,
    last: bool,
    extra: impl FnOnce(&mut egui::Ui),
) {
    let rail_w = 40.0;
    let resp = ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        let (marker, _) = ui.allocate_exact_size(Vec2::new(rail_w, 26.0), Sense::hover());
        let col = ui
            .vertical(|ui| {
                ui.set_width(ui.available_width());
                ui.spacing_mut().item_spacing.y = 4.0;
                ui.horizontal(|ui| {
                    ui.set_min_height(26.0);
                    ui.label(RichText::new(title).font(strong(13.5)).color(TEXT_1));
                    if let Some((b, c)) = badge_ {
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            badge(ui, b, c);
                        });
                    }
                });
                ui.add(egui::Label::new(RichText::new(desc).font(body(12.0)).color(TEXT_2)).wrap());
                extra(ui);
            })
            .response
            .rect;
        (marker, col)
    });
    let (marker, col) = resp.inner;
    let p = ui.painter();
    let c = Pos2::new(marker.left() + 13.0, marker.center().y);
    if !last {
        p.line_segment(
            [Pos2::new(c.x, c.y + 17.0), Pos2::new(c.x, col.bottom() + 14.0)],
            Stroke::new(1.0, BORDER_STRONG),
        );
    }
    match state {
        StepState::Done => {
            p.circle_filled(c, 13.0, SUCCESS);
            if theme::has_icons() {
                paint_icon(p, c, icon::CHECK, 13.0, BG_DIALOG);
            } else {
                p.text(c, Align2::CENTER_CENTER, n.to_string(), strong(12.5), BG_DIALOG);
            }
        }
        StepState::Pending => {
            p.circle_filled(c, 13.0, mix(BG_DIALOG, WARNING, 0.16));
            p.circle_stroke(c, 12.5, Stroke::new(1.2, WARNING));
            p.text(c, Align2::CENTER_CENTER, n.to_string(), strong(12.5), WARNING);
        }
        StepState::Info => {
            p.circle_filled(c, 13.0, mix(BG_DIALOG, ACCENT, 0.16));
            p.circle_stroke(c, 12.5, Stroke::new(1.2, ACCENT_TEXT));
            p.text(c, Align2::CENTER_CENTER, n.to_string(), strong(12.5), ACCENT_TEXT);
        }
    }
    if !last {
        ui.add_space(16.0);
    }
}

impl Pro3App {
    pub(super) fn handle_close_request(&mut self, ctx: &egui::Context) {
        if ctx.input(|i| i.viewport().close_requested()) && !self.force_exit.load(Ordering::Relaxed) {
            match self.cfg.close_action {
                CloseAction::Ask => {
                    ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                    self.show_close_modal = true;
                }
                CloseAction::MinimizeToTray => {
                    ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                    ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
                }
                CloseAction::Exit => {
                    // Allow normal close
                }
            }
        }
    }

    pub(super) fn render_close_modal(&mut self, ctx: &egui::Context) {
        if !self.show_close_modal {
            return;
        }
        let l = self.cfg.lang;
        let mut choice: Option<ModalChoice> = None;
        let exit_desc = if self.cfg.restore_xinput_on_exit {
            t(
                l,
                "Detiene el puente y devuelve el dongle al modo XInput de fábrica (~6 s). El mando se apagará un momento: vuelve a encenderlo y funcionará con normalidad, sin desenchufar nada.",
                "Stops the bridge and returns the dongle to stock XInput mode (~6 s). The controller turns off briefly — just turn it back on and it works as usual, no unplugging needed.",
            )
        } else {
            t(
                l,
                "Detiene el puente. La restauración automática está desactivada: desconecta y vuelve a conectar el dongle USB para volver a XInput.",
                "Stops the bridge. Auto-restore is off, so unplug and replug the USB dongle to return to stock XInput.",
            )
        };

        let modal = egui::Modal::new(egui::Id::new("close_behavior_modal"))
            .backdrop_color(Color32::from_black_alpha(150))
            .frame(dialog_frame())
            .show(ctx, |ui| {
                ui.set_width(468.0);
                ui.spacing_mut().item_spacing.y = 0.0;
                dialog_body(ui, |ui| {
                    dialog_title(
                        ui,
                        t(l, "¿Qué quieres hacer al cerrar?", "What should happen when you close?"),
                        t(l, "Elige qué hace la ventana al pulsar X.", "Choose what the window does when you click X."),
                    );
                    ui.add_space(10.0);
                    option_row(
                        ui,
                        icon::TRAY,
                        ACCENT_TEXT,
                        t(l, "Minimizar a la bandeja", "Minimize to tray"),
                        Some((t(l, "Recomendado", "Recommended"), SUCCESS)),
                        t(
                            l,
                            "Oculta la ventana en la bandeja del sistema (junto al reloj) y mantiene el giroscopio, el DualShock 4 virtual y DSU funcionando en segundo plano.",
                            "Hides the window to the system tray (next to the clock) and keeps the gyro, virtual DualShock 4 and DSU running in the background.",
                        ),
                    );
                    ui.add_space(4.0);
                    option_row(ui, icon::POWER, WARNING, t(l, "Cerrar completamente", "Exit completely"), None, exit_desc);
                    ui.add_space(12.0);
                    ui.checkbox(
                        &mut self.remember_close_choice,
                        RichText::new(t(
                            l,
                            "Recordar mi elección (puedes cambiarla en Ajustes)",
                            "Remember my choice (you can change it in Settings)",
                        ))
                        .font(body(12.5))
                        .color(TEXT_2),
                    );
                });
                dialog_footer(ui, |_| {}, |ui| {
                    if button(ui, Btn::Primary, Some(icon::TRAY), t(l, "Minimizar a la bandeja", "Minimize to tray")).clicked() {
                        choice = Some(ModalChoice::Tray);
                    }
                    if button(ui, Btn::Danger, Some(icon::POWER), t(l, "Cerrar la app", "Exit app")).clicked() {
                        choice = Some(ModalChoice::Exit);
                    }
                    if button(ui, Btn::Subtle, None, t(l, "Cancelar", "Cancel")).clicked() {
                        choice = Some(ModalChoice::Cancel);
                    }
                });
            });

        if choice.is_none() && modal.should_close() {
            choice = Some(ModalChoice::Cancel);
        }

        match choice {
            Some(ModalChoice::Tray) => {
                if self.remember_close_choice {
                    self.cfg.close_action = CloseAction::MinimizeToTray;
                    self.sync_config();
                }
                self.show_close_modal = false;
                ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
            }
            Some(ModalChoice::Exit) => {
                if self.remember_close_choice {
                    self.cfg.close_action = CloseAction::Exit;
                    self.sync_config();
                }
                self.show_close_modal = false;
                self.force_exit.store(true, Ordering::Relaxed);
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            Some(ModalChoice::Cancel) => self.show_close_modal = false,
            None => {}
        }
    }

    pub(super) fn render_setup_modal(&mut self, ctx: &egui::Context) {
        if !self.show_setup_modal {
            return;
        }
        if self.last_setup_probe.elapsed() >= Duration::from_millis(1200) {
            self.refresh_setup_probes();
        }

        let l = self.cfg.lang;
        let inst_state = self
            .install_state
            .lock()
            .map(|s| s.clone())
            .unwrap_or(InstallState::Idle);
        let busy = matches!(
            inst_state,
            InstallState::Downloading | InstallState::Verifying | InstallState::RunningInstaller
        );
        let vigem = self.vigem_installed;
        let dongle = self.dongle_present;

        let mut close_now = false;
        let mut switch_dsu_only = false;
        let mut recheck = false;
        let mut start_install = false;

        let modal = egui::Modal::new(egui::Id::new("steam_setup_modal"))
            .backdrop_color(Color32::from_black_alpha(160))
            .frame(dialog_frame())
            .show(ctx, |ui| {
                ui.set_width(510.0);
                ui.spacing_mut().item_spacing.y = 0.0;
                dialog_body(ui, |ui| {
                    dialog_title(
                        ui,
                        t(l, "Asistente de configuración para Steam", "Steam & Driver Setup Assistant"),
                        t(
                            l,
                            "Revisa los requisitos para usar el giroscopio nativo (DualShock 4) en Steam. Solo se configura una vez.",
                            "Check the requirements for native DualShock 4 gyro in Steam. This is a one-time setup.",
                        ),
                    );
                    ui.add_space(14.0);

                    let (b1, c1) = if vigem {
                        (t(l, "Instalado", "Installed"), SUCCESS)
                    } else {
                        (t(l, "No instalado", "Missing"), WARNING)
                    };
                    step(
                        ui,
                        1,
                        if vigem { StepState::Done } else { StepState::Pending },
                        &format!("{} ViGEmBus (v{})", t(l, "Driver", "Driver"), setup::VIGEM_VERSION),
                        Some((b1, c1)),
                        t(
                            l,
                            "Driver firmado oficial de Nefarius necesario para crear el DualShock 4 virtual en Steam (opcional si solo usas emuladores DSU).",
                            "Official signed driver by Nefarius required to create the virtual DualShock 4 in Steam (optional for DSU-only emulators).",
                        ),
                        false,
                        |ui| {
                            if vigem {
                                return;
                            }
                            ui.add_space(6.0);
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 8.0;
                                let lbl = match &inst_state {
                                    InstallState::Downloading => t(l, "Descargando...", "Downloading..."),
                                    InstallState::Verifying => t(l, "Verificando firma...", "Verifying signature..."),
                                    InstallState::RunningInstaller => t(l, "Instalando...", "Installing..."),
                                    _ => t(l, "Instalar ViGEmBus", "Install ViGEmBus"),
                                };
                                let r = ui
                                    .add_enabled_ui(!busy, |ui| button(ui, Btn::Primary, Some(icon::DOWNLOAD), lbl))
                                    .inner
                                    .on_hover_text(t(
                                        l,
                                        "Descarga el instalador oficial de GitHub, verifica su firma digital de Windows y lo ejecuta",
                                        "Downloads the official GitHub installer, verifies its Windows signature, and launches it",
                                    ));
                                if r.clicked() {
                                    start_install = true;
                                }
                                if button(ui, Btn::Secondary, Some(icon::EXTERNAL), t(l, "Abrir GitHub oficial", "Open official GitHub")).clicked() {
                                    setup::open_url(setup::VIGEM_RELEASE_URL);
                                }
                            });
                            if let InstallState::Error(err) = &inst_state {
                                ui.add(egui::Label::new(RichText::new(err).font(body(11.5)).color(DANGER)).wrap());
                            } else if matches!(inst_state, InstallState::RunningInstaller) {
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(t(
                                            l,
                                            "Completa el instalador de ViGEmBus en la ventana de Windows; se detectará automáticamente al terminar.",
                                            "Finish the ViGEmBus installer window; it will be detected automatically once done.",
                                        ))
                                        .font(body(11.5))
                                        .color(ACCENT_TEXT),
                                    )
                                    .wrap(),
                                );
                            }
                        },
                    );
                    step(
                        ui,
                        2,
                        StepState::Info,
                        t(l, "Activa Steam Input para PlayStation", "Enable PlayStation Steam Input"),
                        None,
                        t(
                            l,
                            "En Steam → Parámetros → Mando, activa «Steam Input para mandos de PlayStation». Luego pulsa Iniciar en esta app y activa el giroscopio en el juego.",
                            "In Steam → Settings → Controller, enable \"Steam Input for PlayStation controllers\". Then click Start in this app and enable gyro in your game.",
                        ),
                        false,
                        |_| {},
                    );
                    let (b3, c3) = if dongle {
                        (t(l, "Detectado", "Detected"), SUCCESS)
                    } else {
                        (t(l, "Esperando conexión", "Waiting"), TEXT_3)
                    };
                    step(
                        ui,
                        3,
                        if dongle { StepState::Done } else { StepState::Info },
                        t(l, "Dongle USB 2.4 GHz", "2.4 GHz USB dongle"),
                        Some((b3, c3)),
                        t(
                            l,
                            "No necesitas HidHide ni drivers extra. Al pulsar Detener o cerrar la app, el dongle vuelve solo a XInput (~6 s).",
                            "No HidHide or extra drivers needed. Clicking Stop or exiting restores stock XInput automatically (~6 s).",
                        ),
                        true,
                        |_| {},
                    );
                });
                dialog_footer(
                    ui,
                    |ui| {
                        if ui
                            .add_enabled_ui(!busy, |ui| button(ui, Btn::Subtle, Some(icon::REFRESH), t(l, "Re-comprobar", "Re-check")))
                            .inner
                            .clicked()
                        {
                            recheck = true;
                        }
                    },
                    |ui| {
                        if vigem {
                            if button(ui, Btn::Primary, None, t(l, "Listo · Empezar", "All set · Continue")).clicked() {
                                close_now = true;
                            }
                        } else {
                            if button(ui, Btn::Secondary, None, t(l, "Ahora no", "Later")).clicked() {
                                close_now = true;
                            }
                            if ui
                                .add_enabled_ui(!busy, |ui| button(ui, Btn::Secondary, Some(icon::NETWORK), t(l, "Solo emuladores (DSU)", "Emulators only (DSU)")))
                                .inner
                                .clicked()
                            {
                                switch_dsu_only = true;
                            }
                        }
                    },
                );
            });

        if start_install {
            setup::spawn_vigem_installer(self.install_state.clone());
        }
        if recheck {
            self.refresh_setup_probes();
        }
        if modal.should_close() && !busy {
            close_now = true;
        }
        if switch_dsu_only {
            self.cfg.pad_mode = PadMode::None;
            self.sync_config();
            self.show_setup_modal = false;
        } else if close_now {
            self.show_setup_modal = false;
        }
    }
}
