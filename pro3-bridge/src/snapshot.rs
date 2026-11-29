//! Development-only UI snapshot harness.
//!
//! Run the app with `PRO3_UI_SNAPSHOT=<dir>` (optional: `PRO3_UI_SNAPSHOT_LANG=en`,
//! `PRO3_UI_SNAPSHOT_SIZE=780x580`) to render a fixed list of scenes with synthetic telemetry,
//! save `<dir>/<nn>_<scene>.png` for each one and exit. In this mode the bridge thread and the tray icon are not started and the
//! config is never saved, so it is safe to run with or without the dongle plugged in.

use crate::bridge::{BridgeStatus, ConnState};
use crate::config::{BridgeConfig, GyroPcMode, Language, PadMode, PaddleAction};
use crate::protocol::*;
use eframe::egui;
use std::path::PathBuf;

/// What the UI must show for each snapshot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scene {
    /// Main / dashboard page: bridge running, controller connected, live input.
    HomeLive,
    /// Main / dashboard page: bridge stopped, no controller.
    HomeIdle,
    /// Back-paddle page with PL held down (PL → touchpad click, PR → Space key).
    Paddles,
    /// Advanced / settings page scrolled to the top, Direct PC gyro set to Mouse.
    Settings,
    /// Close-behaviour dialog open over the main page (live).
    CloseDialog,
    /// Steam / ViGEmBus setup assistant open: ViGEmBus missing, dongle detected.
    SetupAssistant,
}

impl Scene {
    pub const ALL: [Scene; 6] = [
        Scene::HomeLive,
        Scene::HomeIdle,
        Scene::Paddles,
        Scene::Settings,
        Scene::CloseDialog,
        Scene::SetupAssistant,
    ];

    fn file_stem(self) -> &'static str {
        match self {
            Scene::HomeLive => "home_live",
            Scene::HomeIdle => "home_idle",
            Scene::Paddles => "paddles",
            Scene::Settings => "settings",
            Scene::CloseDialog => "close_dialog",
            Scene::SetupAssistant => "setup_assistant",
        }
    }

    /// Seconds a scene runs before it is captured (the first one long enough to fill history).
    fn settle_secs(self) -> f64 {
        match self {
            Scene::HomeLive => 4.0,
            _ => 1.0,
        }
    }
}

pub struct Snapshot {
    dir: PathBuf,
    lang: Language,
    size: Option<[f32; 2]>,
    idx: usize,
    scene_start: Option<f64>,
    requested: bool,
}

impl Snapshot {
    /// Snapshot mode is enabled by the `PRO3_UI_SNAPSHOT` environment variable.
    pub fn from_env() -> Option<Self> {
        let dir = PathBuf::from(std::env::var_os("PRO3_UI_SNAPSHOT")?);
        let _ = std::fs::create_dir_all(&dir);
        let lang = match std::env::var("PRO3_UI_SNAPSHOT_LANG").ok().as_deref() {
            Some(s) if s.eq_ignore_ascii_case("en") => Language::En,
            _ => Language::Es,
        };
        let size = std::env::var("PRO3_UI_SNAPSHOT_SIZE").ok().and_then(|s| {
            let (w, h) = s.split_once(['x', 'X'])?;
            Some([w.trim().parse().ok()?, h.trim().parse().ok()?])
        });
        Some(Self {
            dir,
            lang,
            size,
            idx: 0,
            scene_start: None,
            requested: false,
        })
    }

    /// Window inner size requested with `PRO3_UI_SNAPSHOT_SIZE=<width>x<height>`.
    pub fn window_size(&self) -> Option<[f32; 2]> {
        self.size
    }

    pub fn scene(&self) -> Scene {
        Scene::ALL[self.idx.min(Scene::ALL.len() - 1)]
    }

    /// Defaults plus the snapshot language. Use it instead of `BridgeConfig::load()`.
    pub fn base_config(&self) -> BridgeConfig {
        BridgeConfig {
            lang: self.lang,
            ..BridgeConfig::default()
        }
    }

    /// Config for the current scene. Apply it every frame; never save it.
    pub fn config(&self) -> BridgeConfig {
        let mut c = self.base_config();
        match self.scene() {
            Scene::Paddles => {
                c.paddle_p1 = PaddleAction::TouchpadClick;
                c.paddle_p2 = PaddleAction::KeySpace;
            }
            Scene::Settings => c.gyro_pc_mode = GyroPcMode::Mouse,
            _ => {}
        }
        c
    }

    /// Use instead of `setup::is_vigem_installed()` while in snapshot mode.
    pub fn vigem_installed(&self) -> bool {
        self.scene() != Scene::SetupAssistant
    }

    /// Use instead of `setup::is_dongle_present()` while in snapshot mode.
    pub fn dongle_present(&self) -> bool {
        true
    }

    /// Advances the harness and returns the scene to draw. Call once at the top of `update()`.
    pub fn begin_frame(&mut self, ctx: &egui::Context) -> Scene {
        let now = ctx.input(|i| i.time);
        let shot = ctx.input(|i| {
            i.raw.events.iter().find_map(|e| match e {
                egui::Event::Screenshot { image, .. } => Some(image.clone()),
                _ => None,
            })
        });
        if self.requested {
            if let Some(img) = shot {
                self.save(&img);
                self.idx += 1;
                self.requested = false;
                self.scene_start = None;
                if self.idx >= Scene::ALL.len() {
                    std::process::exit(0);
                }
            }
        }
        let start = *self.scene_start.get_or_insert(now);
        // egui_glow panics reading a 0×0 framebuffer, so wait while the window is minimized.
        let visible = ctx.input(|i| {
            i.viewport().minimized != Some(true)
                && i.screen_rect.width() >= 1.0
                && i.screen_rect.height() >= 1.0
        });
        if !self.requested && visible && now - start >= self.scene().settle_secs() {
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::UserData::default()));
            self.requested = true;
        }
        ctx.request_repaint();
        self.scene()
    }

    fn save(&self, img: &egui::ColorImage) {
        let [w, h] = img.size;
        let path = self
            .dir
            .join(format!("{:02}_{}.png", self.idx + 1, self.scene().file_stem()));
        let Some(mut pm) = resvg::tiny_skia::Pixmap::new(w as u32, h as u32) else {
            return;
        };
        for (dst, px) in pm.data_mut().chunks_exact_mut(4).zip(&img.pixels) {
            dst.copy_from_slice(&[px.r(), px.g(), px.b(), 255]);
        }
        if let Err(e) = pm.save_png(&path) {
            eprintln!("snapshot: failed to save {}: {e}", path.display());
        }
    }

    /// Synthetic bridge status for the current scene (animated over time).
    pub fn status(&self, ctx: &egui::Context) -> BridgeStatus {
        let t = ctx.input(|i| i.time) as f32;
        let scene = self.scene();
        if matches!(scene, Scene::HomeIdle | Scene::SetupAssistant) {
            return BridgeStatus::default();
        }

        let bias = [0.21, -0.14, 0.08];
        let still = scene == Scene::Paddles;
        let motion = if still { 0.03 } else { 1.0 };
        let gx = motion * (38.0 * (1.7 * t).sin() + 7.0 * (5.3 * t).sin()) + bias[0];
        let gy = motion * (-52.0 * (1.1 * t + 0.6).sin() + 5.0 * (4.1 * t).cos()) + bias[1];
        let gz = motion * (27.0 * (0.8 * t + 1.4).sin() + 4.0 * (6.2 * t).sin()) + bias[2];

        let (btns, lx, ly, rx, ry, l2, r2) = match scene {
            Scene::Paddles => (BTN_P1, 128, 127, 127, 128, 0, 0),
            _ => (
                BTN_SOUTH | BTN_R1,
                196,
                74,
                (127.5 + 52.0 * (0.9 * t).cos()) as u8,
                (127.5 + 52.0 * (0.9 * t).sin()) as u8,
                0,
                186,
            ),
        };

        BridgeStatus {
            running: true,
            conn_state: ConnState::Connected,
            connected: true,
            rate_hz: 200.0,
            battery: 88,
            dsu_clients: 1,
            dsu_error: None,
            vigem_mode_active: Some(PadMode::Ds4NativeGyro),
            vigem_error: None,
            vigem_ok: true,
            gyro_bias: bias,
            gyro_pc_active: scene == Scene::Settings,
            rumble_l: 0,
            rumble_r: 0,
            telemetry: TelemetryState {
                btns,
                lx,
                ly,
                rx,
                ry,
                l2,
                r2,
                ax_g: -0.30 + 0.06 * motion * (0.7 * t).sin(),
                ay_g: -0.12 + 0.08 * motion * (0.5 * t + 0.9).sin(),
                az_g: 0.94,
                gx_dps: gx,
                gy_dps: gy,
                gz_dps: gz,
                battery: 88,
            },
        }
    }
}
