use eframe::egui;
use std::sync::{Arc, RwLock};
use windows::Win32::Foundation::HWND;
use crate::monitor::MetricsSnapshot;
use crate::config::AppConfig;
use crate::tray::{TrayState, TrayCommand};

pub struct FloatingApp {
    pub snapshot: Arc<RwLock<MetricsSnapshot>>,
    pub config: AppConfig,
    pub hwnd: Option<HWND>,
    pub visible: bool,
    pub settings_open: bool,
    pub tray_state: TrayState,
    init_frame: u32,
    last_desired_size: Option<egui::Vec2>,
    // Drag state
    dragging: bool,
    drag_start_cursor: (i32, i32),
    drag_start_window: (i32, i32),
}

impl FloatingApp {
    pub fn new(
        snapshot: Arc<RwLock<MetricsSnapshot>>,
        config: AppConfig,
        tray_state: TrayState,
    ) -> Self {
        Self {
            snapshot,
            config,
            hwnd: None,
            visible: true,
            settings_open: false,
            tray_state,
            init_frame: 0,
            last_desired_size: None,
            dragging: false,
            drag_start_cursor: (0, 0),
            drag_start_window: (0, 0),
        }
    }

    fn render_settings(&mut self, ctx: &egui::Context) {
        egui::CentralPanel::default().show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label("字体大小");
                ui.add(egui::Slider::new(&mut self.config.font_size, 8..=48));
                ui.label(format!("{}", self.config.font_size));
            });

            ui.separator();

            ui.horizontal(|ui| {
                ui.label("字体颜色  R");
                let (mut r, mut g, mut b) = (
                    self.config.font_color[0],
                    self.config.font_color[1],
                    self.config.font_color[2],
                );
                let c1 = ui.add(egui::Slider::new(&mut r, 0..=255)).changed();
                let c2 = ui.add(egui::Slider::new(&mut g, 0..=255).text("G")).changed();
                let c3 = ui.add(egui::Slider::new(&mut b, 0..=255).text("B")).changed();
                if c1 || c2 || c3 {
                    self.config.font_color = [r, g, b];
                }
                ui.colored_label(egui::Color32::from_rgb(r, g, b), "■■■");
            });

            ui.horizontal(|ui| {
                ui.label("背景颜色  R");
                let (mut r, mut g, mut b) = (
                    self.config.bg_color[0],
                    self.config.bg_color[1],
                    self.config.bg_color[2],
                );
                ui.add(egui::Slider::new(&mut r, 0..=255));
                ui.add(egui::Slider::new(&mut g, 0..=255).text("G"));
                ui.add(egui::Slider::new(&mut b, 0..=255).text("B"));
                self.config.bg_color = [r, g, b];
                ui.colored_label(egui::Color32::from_rgb(r, g, b), "■■■");
            });

            ui.horizontal(|ui| {
                ui.label("背景透明度");
                let mut alpha_pct = (self.config.bg_alpha * 100.0) as i32;
                if ui.add(egui::Slider::new(&mut alpha_pct, 10..=100)).changed() {
                    self.config.bg_alpha = alpha_pct as f32 / 100.0;
                    if let Some(hwnd) = self.hwnd {
                        crate::window::set_alpha(hwnd, self.config.bg_alpha);
                    }
                }
                ui.label(format!("{}%", alpha_pct));
            });

            let prev_auto = self.config.auto_start;
            ui.checkbox(&mut self.config.auto_start, "开机自启");
            if self.config.auto_start != prev_auto {
                let _ = crate::startup::set_auto_start(self.config.auto_start);
            }

            ui.separator();

            ui.horizontal(|ui| {
                if ui.button("恢复默认").clicked() {
                    self.config = AppConfig::default();
                    if let Some(hwnd) = self.hwnd {
                        crate::window::set_alpha(hwnd, self.config.bg_alpha);
                    }
                }
                if ui.button("保存").clicked() {
                    let _ = self.config.save();
                    self.settings_open = false;
                }
                if ui.button("关闭").clicked() {
                    self.settings_open = false;
                }
            });
        });
    }
}

impl eframe::App for FloatingApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // Poll tray events
        {
            let cmds = crate::tray::poll_events(&self.tray_state);
            for cmd in cmds {
                match cmd {
                    TrayCommand::ToggleVisible => {
                        self.visible = !self.visible;
                        if let Some(hwnd) = self.hwnd {
                            crate::window::toggle_visible(hwnd, self.visible);
                        }
                    }
                    TrayCommand::OpenSettings => {
                        self.settings_open = true;
                    }
                    TrayCommand::Quit => {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                        return;
                    }
                }
            }
        }

        // First frame: find and style the window
        if self.hwnd.is_none() {
            if let Some(hwnd) = crate::window::find_window("sys-monitor") {
                crate::window::make_floating(hwnd, self.config.bg_alpha);
                self.hwnd = Some(hwnd);
            }
        }

        self.init_frame += 1;

        if !self.visible {
            return;
        }

        let font_size = self.config.font_size as f32;
        let font = egui::FontId::proportional(font_size);

        let bg = egui::Color32::from_rgba_premultiplied(
            self.config.bg_color[0],
            self.config.bg_color[1],
            self.config.bg_color[2],
            (self.config.bg_alpha * 255.0) as u8,
        );

        let fg = egui::Color32::from_rgb(
            self.config.font_color[0],
            self.config.font_color[1],
            self.config.font_color[2],
        );

        let lines = {
            let snap = self.snapshot.read().unwrap();
            build_metrics_lines(&snap)
        };

        let close_size = font_size + 4.0;
        let sep_text = "  │  ";
        let total_text_width: f32 = {
            let mut w = 0.0f32;
            for (i, line) in lines.iter().enumerate() {
                if i > 0 {
                    w += text_width(ctx, sep_text, font.clone());
                }
                w += text_width(ctx, line, font.clone());
            }
            w
        };
        let margin = 6.0;
        let label_padding = 60.0; // egui label padding + spacing between items
        let desired_w = (total_text_width + close_size + margin * 2.0 + label_padding)
            .max(800.0);
        let desired_h = (font_size + 8.0).max(30.0);
        let desired = egui::vec2(desired_w, desired_h);

        // Set window size once
        if self.last_desired_size != Some(desired) {
            self.last_desired_size = Some(desired);
            ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(desired));
        }

        // Position at bottom-right on frame 2 (after size has been applied)
        if self.init_frame == 3 {
            if let Some(hwnd) = self.hwnd {
                let screen = ctx.available_rect();
                let x = (screen.right() as i32) - (desired_w as i32) - 20;
                let y = (screen.bottom() as i32) - (desired_h as i32) - 20;
                crate::window::set_window_pos(hwnd, x, y);
            }
        }

        // ---- Window dragging via direct pointer tracking ----
        // Read pointer state from egui input
        let pointer_down = ctx.input(|i| i.pointer.primary_down());

        let pointer_just_pressed = ctx.input(|i| i.pointer.primary_pressed());
        let pointer_just_released = ctx.input(|i| i.pointer.primary_released());

        if pointer_just_pressed && !self.dragging {
            // Start tracking potential drag
            if let Some(hwnd) = self.hwnd {
                if let Some(cursor) = crate::window::get_cursor_pos() {
                    if let Some(win_pos) = crate::window::get_window_rect(hwnd) {
                        self.drag_start_cursor = cursor;
                        self.drag_start_window = win_pos;
                    }
                }
            }
        }

        if pointer_down {
            if let (Some(hwnd), Some(cursor)) = (self.hwnd, crate::window::get_cursor_pos()) {
                let dx = cursor.0 - self.drag_start_cursor.0;
                let dy = cursor.1 - self.drag_start_cursor.1;
                // Start dragging only after moving a few pixels
                if !self.dragging && (dx.abs() > 3 || dy.abs() > 3) {
                    self.dragging = true;
                }
                if self.dragging {
                    let new_x = self.drag_start_window.0 + dx;
                    let new_y = self.drag_start_window.1 + dy;
                    crate::window::set_window_pos(hwnd, new_x, new_y);
                }
            }
        } else if pointer_just_released {
            self.dragging = false;
        }

        // ---- Render metrics ----
        egui::CentralPanel::default()
            .frame(egui::Frame::default().fill(bg).inner_margin(egui::Margin::symmetric(6, 2)))
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    for (i, line) in lines.iter().enumerate() {
                        if i > 0 {
                            ui.label(
                                egui::RichText::new("  │  ")
                                    .font(font.clone())
                                    .color(egui::Color32::from_rgb(100, 100, 100)),
                            );
                        }
                        ui.label(
                            egui::RichText::new(line)
                                .font(font.clone())
                                .color(fg),
                        );
                    }
                    ui.add_space(close_size + 8.0);
                });

                let close_rect = egui::Rect::from_min_size(
                    egui::pos2(
                        ui.max_rect().right() - close_size - 4.0,
                        ui.max_rect().center().y - close_size / 2.0,
                    ),
                    egui::vec2(close_size, close_size),
                );
                let close_resp = ui.allocate_rect(close_rect, egui::Sense::click());
                if close_resp.clicked() {
                    self.visible = false;
                    if let Some(hwnd) = self.hwnd {
                        crate::window::toggle_visible(hwnd, false);
                    }
                }
                ui.painter().text(
                    close_rect.center(),
                    egui::Align2::CENTER_CENTER,
                    "✕",
                    egui::FontId::proportional(font_size * 0.8),
                    if close_resp.hovered() {
                        egui::Color32::RED
                    } else {
                        fg
                    },
                );
            });

        // Settings in separate OS window
        if self.settings_open {
            let viewport_id = egui::ViewportId::from_hash_of("sys-monitor-settings");
            ctx.show_viewport_immediate(
                viewport_id,
                egui::ViewportBuilder::default()
                    .with_inner_size([360.0, 420.0])
                    .with_title("sys-monitor 设置")
                    .with_resizable(true),
                |settings_ctx, _cmds| {
                    self.render_settings(settings_ctx);
                },
            );
        }

        ctx.request_repaint();
    }
}

fn text_width(ctx: &egui::Context, text: &str, font: egui::FontId) -> f32 {
    ctx.fonts(|f| f.layout(text.to_string(), font, egui::Color32::WHITE, 10000.0).rect.width())
}

fn build_metrics_lines(snap: &MetricsSnapshot) -> Vec<String> {
    let ram_pct = if snap.ram_total > 0 {
        (snap.ram_used as f32 / snap.ram_total as f32) * 100.0
    } else {
        0.0
    };
    let disk_pct = if snap.disk_total > 0 {
        (snap.disk_used as f32 / snap.disk_total as f32) * 100.0
    } else {
        0.0
    };

    vec![
        format!("CPU {:5.1}% | {:5.1}°C", snap.cpu_usage, snap.cpu_temp),
        format!("GPU {:5.1}% | {:5.1}°C", snap.gpu_usage, snap.gpu_temp),
        format!(
            "RAM {:5.1}% | {} / {}",
            ram_pct,
            bytes_human(snap.ram_used),
            bytes_human(snap.ram_total),
        ),
        format!(
            "磁盘 {:5.1}% | {} / {}",
            disk_pct,
            bytes_human(snap.disk_used),
            bytes_human(snap.disk_total),
        ),
    ]
}

fn bytes_human(bytes: u64) -> String {
    const UNITS: &[&str] = &["B", "KB", "MB", "GB", "TB"];
    let mut size = bytes as f64;
    let mut idx = 0;
    while size >= 1024.0 && idx < UNITS.len() - 1 {
        size /= 1024.0;
        idx += 1;
    }
    if idx == 0 {
        format!("{:.0}{}", size, UNITS[idx])
    } else {
        format!("{:.1}{}", size, UNITS[idx])
    }
}
