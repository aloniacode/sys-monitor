#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod config;
mod monitor;
mod startup;
mod tray;
mod ui;
mod window;

fn load_cjk_font(ctx: &egui::Context) {
    // Try TTF fonts first (better egui compatibility), then fall back to TTC
    let cjk_font_paths = [
        "C:\\Windows\\Fonts\\simhei.ttf",
        "C:\\Windows\\Fonts\\simkai.ttf",
        "C:\\Windows\\Fonts\\Deng.ttf",
        "C:\\Windows\\Fonts\\msyh.ttc",
        "C:\\Windows\\Fonts\\simsun.ttc",
    ];

    for path in &cjk_font_paths {
        if let Ok(data) = std::fs::read(path) {
            let mut fonts = egui::FontDefinitions::default();
            fonts.font_data.insert(
                "cjk".to_owned(),
                std::sync::Arc::new(egui::FontData::from_owned(data).tweak(egui::FontTweak {
                    scale: 1.0,
                    ..Default::default()
                })),
            );
            fonts
                .families
                .get_mut(&egui::FontFamily::Proportional)
                .unwrap()
                .insert(0, "cjk".to_owned());
            ctx.set_fonts(fonts);
            return;
        }
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let config = config::AppConfig::load();
    let _ = startup::set_auto_start(config.auto_start);

    let monitor = monitor::Monitor::new();
    let snapshot = monitor.snapshot().clone();
    monitor.start();

    let tray_state = tray::create_tray_icon(config.auto_start);

    let native_options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([config.size[0] as f32, config.size[1] as f32])
            .with_position([config.position[0] as f32, config.position[1] as f32])
            .with_decorations(false)
            .with_transparent(true)
            .with_always_on_top(),
        ..Default::default()
    };

    eframe::run_native(
        "sys-monitor",
        native_options,
        Box::new(move |cc| {
            load_cjk_font(&cc.egui_ctx);
            let app = ui::FloatingApp::new(
                snapshot.clone(),
                config.clone(),
                tray_state,
            );
            Ok(Box::new(app))
        }),
    )?;

    Ok(())
}
