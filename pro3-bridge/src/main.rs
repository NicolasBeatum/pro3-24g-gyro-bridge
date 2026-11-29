#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod bridge;
mod config;
mod dsu;
mod input_sim;
mod protocol;
mod setup;
mod snapshot;
mod ui;
mod vigem;

use bridge::{spawn_bridge_thread, BridgeControl};
use config::{BridgeConfig, Language};
use eframe::egui;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tray_icon::menu::{Menu, MenuEvent, MenuItem};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use tray_icon::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};
use ui::Pro3App;

/// Dedicated square application icon (the .exe icon is the same artwork, see build.rs).
const APP_ICON_SVG: &[u8] = include_bytes!("../../assets/app_icon.svg");

/// Renders the embedded app icon SVG into a square RGBA icon (for window taskbar + system tray).
fn render_square_icon(size: u32) -> Option<Vec<u8>> {
    let opt = resvg::usvg::Options::default();
    let tree = resvg::usvg::Tree::from_data(APP_ICON_SVG, &opt).ok()?;
    let tw = tree.size().width();
    let th = tree.size().height();
    let scale = (size as f32 / tw).min(size as f32 / th);
    let dx = (size as f32 - tw * scale) * 0.5;
    let dy = (size as f32 - th * scale) * 0.5;
    let mut pixmap = resvg::tiny_skia::Pixmap::new(size, size)?;
    let tf = resvg::tiny_skia::Transform::from_scale(scale, scale).post_translate(dx, dy);
    resvg::render(&tree, tf, &mut pixmap.as_mut());
    // Un-premultiply alpha for standard RGBA icons
    let mut rgba = pixmap.take();
    for px in rgba.chunks_exact_mut(4) {
        let a = px[3] as u32;
        if a > 0 && a < 255 {
            px[0] = ((px[0] as u32 * 255) / a).min(255) as u8;
            px[1] = ((px[1] as u32 * 255) / a).min(255) as u8;
            px[2] = ((px[2] as u32 * 255) / a).min(255) as u8;
        }
    }
    Some(rgba)
}

/// Tray menu labels for the selected UI language.
pub fn tray_labels(lang: Language) -> (&'static str, &'static str) {
    match lang {
        Language::Es => ("Mostrar", "Salir"),
        Language::En => ("Show", "Exit"),
    }
}

/// Shows and focuses the main window through Win32.
///
/// While the window is hidden (minimized to tray) eframe stops running frames, so egui
/// `ViewportCommand`s sent from the tray thread are never applied. Showing the window
/// natively resumes frames; the queued egui commands then run normally.
fn show_native_window(hwnd: isize) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        IsIconic, SetForegroundWindow, ShowWindow, SW_RESTORE, SW_SHOW,
    };
    if hwnd == 0 {
        return;
    }
    let h = hwnd as windows_sys::Win32::Foundation::HWND;
    unsafe {
        ShowWindow(h, SW_SHOW);
        if IsIconic(h) != 0 {
            ShowWindow(h, SW_RESTORE);
        }
        SetForegroundWindow(h);
    }
}

fn create_tray_icon(
    icon_rgba: Option<&[u8]>,
    lang: Language,
) -> Option<(TrayIcon, MenuItem, MenuItem)> {
    let menu = Menu::new();
    let (show_label, quit_label) = tray_labels(lang);
    let show_item = MenuItem::new(show_label, true, None);
    let quit_item = MenuItem::new(quit_label, true, None);
    let _ = menu.append(&show_item);
    let _ = menu.append(&quit_item);

    let icon = if let Some(rgba) = icon_rgba {
        tray_icon::Icon::from_rgba(rgba.to_vec(), 32, 32).ok()?
    } else {
        tray_icon::Icon::from_rgba(vec![88, 90, 190, 255].repeat(32 * 32), 32, 32).ok()?
    };

    let tray = TrayIconBuilder::new()
        .with_menu(Box::new(menu))
        // Left click opens the window (handled in the tray thread); right click shows the menu.
        .with_menu_on_left_click(false)
        .with_tooltip("8BitDo Pro 3 · 2.4 GHz Gyro Bridge (200 Hz)")
        .with_icon(icon)
        .build()
        .ok()?;
    Some((tray, show_item, quit_item))
}

fn main() -> eframe::Result<()> {
    // Dev-only UI snapshot mode (PRO3_UI_SNAPSHOT=<dir>): synthetic data, no bridge, no tray.
    let snapshot = snapshot::Snapshot::from_env();
    let snapshot_mode = snapshot.is_some();
    let cfg = match &snapshot {
        Some(s) => s.base_config(),
        None => BridgeConfig::load(),
    };
    let ctrl = BridgeControl::new(cfg.clone());
    let worker = (!snapshot_mode).then(|| spawn_bridge_thread(ctrl.clone()));

    let icon_rgba_32 = render_square_icon(32);
    let icon_rgba_64 = render_square_icon(64);

    let mut viewport = egui::ViewportBuilder::default()
        .with_title("8BitDo Pro 3 · 2.4 GHz Gyro Bridge")
        .with_inner_size([980.0, 640.0])
        .with_min_inner_size([780.0, 580.0]);
    if let Some(rgba) = icon_rgba_64 {
        viewport = viewport.with_icon(Arc::new(egui::IconData {
            rgba,
            width: 64,
            height: 64,
        }));
    }

    if let Some(size) = snapshot.as_ref().and_then(|s| s.window_size()) {
        viewport = viewport.with_inner_size(size);
    }

    let native_options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };

    let force_exit = Arc::new(AtomicBool::new(false));
    let force_exit_app = force_exit.clone();
    let ctrl_close = ctrl.clone();

    let res = eframe::run_native(
        "8BitDo Pro 3 · 2.4 GHz Gyro Bridge",
        native_options,
        Box::new(move |cc| {
            ui::theme::apply(&cc.egui_ctx);

            // Create Windows system tray icon on UI thread (where Windows message loop runs)
            let tray_handle = if snapshot_mode {
                None
            } else {
                create_tray_icon(icon_rgba_32.as_deref(), cfg.lang)
            };
            let (tray_keepalive, tray_items, show_id, quit_id) = match tray_handle {
                Some((t, s, q)) => {
                    let (sid, qid) = (s.id().0.clone(), q.id().0.clone());
                    (Some(t), Some((s, q)), sid, qid)
                }
                None => (None, None, String::new(), String::new()),
            };

            // Native window handle, used to un-hide the window from the tray thread.
            let hwnd: isize = cc
                .window_handle()
                .ok()
                .and_then(|h| match h.as_raw() {
                    RawWindowHandle::Win32(w) => Some(w.hwnd.get()),
                    _ => None,
                })
                .unwrap_or(0);

            // Lightweight background listener so tray clicks ALWAYS wake a hidden window immediately
            let ctx_tray = cc.egui_ctx.clone();
            let force_exit_tray = force_exit.clone();
            let shutdown_tray = ctrl.clone();
            std::thread::Builder::new()
                .name("tray-events".into())
                .spawn(move || {
                    let tray_rx = TrayIconEvent::receiver();
                    let menu_rx = MenuEvent::receiver();
                    while !shutdown_tray.shutdown.load(Ordering::Relaxed) {
                        while let Ok(ev) = tray_rx.try_recv() {
                            let is_open = matches!(
                                ev,
                                TrayIconEvent::Click {
                                    button: MouseButton::Left,
                                    button_state: MouseButtonState::Up,
                                    ..
                                } | TrayIconEvent::DoubleClick {
                                    button: MouseButton::Left,
                                    ..
                                }
                            );
                            if is_open {
                                show_native_window(hwnd);
                                ctx_tray.send_viewport_cmd(egui::ViewportCommand::Visible(true));
                                ctx_tray.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
                                ctx_tray.send_viewport_cmd(egui::ViewportCommand::Focus);
                                ctx_tray.request_repaint();
                            }
                        }
                        while let Ok(ev) = menu_rx.try_recv() {
                            if ev.id.0 == show_id {
                                show_native_window(hwnd);
                                ctx_tray.send_viewport_cmd(egui::ViewportCommand::Visible(true));
                                ctx_tray.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
                                ctx_tray.send_viewport_cmd(egui::ViewportCommand::Focus);
                                ctx_tray.request_repaint();
                            } else if ev.id.0 == quit_id {
                                force_exit_tray.store(true, Ordering::Relaxed);
                                // Frames must be running for the Close command to apply.
                                show_native_window(hwnd);
                                ctx_tray.send_viewport_cmd(egui::ViewportCommand::Visible(true));
                                ctx_tray.send_viewport_cmd(egui::ViewportCommand::Close);
                                ctx_tray.request_repaint();
                            }
                        }
                        std::thread::sleep(Duration::from_millis(40));
                    }
                })
                .ok();

            Ok(Box::new(Pro3App::new(
                ctrl,
                cfg,
                tray_keepalive,
                tray_items,
                force_exit_app,
                snapshot,
            )))
        }),
    );

    ctrl_close.shutdown.store(true, Ordering::Relaxed);
    if let Some(worker) = worker {
        let _ = worker.join();
    }
    res
}
