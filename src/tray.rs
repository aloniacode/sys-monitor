use tray_icon::{
    menu::{Menu, MenuItem, PredefinedMenuItem},
    TrayIconBuilder, TrayIconEvent,
    menu::MenuEvent,
    Icon, TrayIcon,
};

pub struct TrayState {
    #[allow(dead_code)]
    pub tray: TrayIcon,
    menu_rx: crossbeam_channel::Receiver<MenuEvent>,
    tray_rx: crossbeam_channel::Receiver<TrayIconEvent>,
    toggle_item: MenuItem,
    settings_item: MenuItem,
    quit_item: MenuItem,
}

#[derive(Debug, Clone)]
pub enum TrayCommand {
    ToggleVisible,
    OpenSettings,
    Quit,
}

pub fn create_tray_icon(_auto_start: bool) -> TrayState {
    let icon = Icon::from_rgba(build_icon_rgba(), 32, 32)
        .expect("Failed to create tray icon");

    let toggle_item = MenuItem::new("显示/隐藏", true, None);
    let settings_item = MenuItem::new("设置…", true, None);
    let auto_start_item = MenuItem::new("开机自启", true, None);
    let separator = PredefinedMenuItem::separator();
    let quit_item = MenuItem::new("退出", true, None);

    let menu = Menu::new();
    menu.append_items(&[
        &toggle_item,
        &settings_item,
        &auto_start_item,
        &separator,
        &quit_item,
    ])
    .expect("Failed to build menu");

    let tray = TrayIconBuilder::new()
        .with_menu(Box::new(menu))
        .with_icon(icon)
        .with_tooltip("sys-monitor")
        .build()
        .expect("Failed to build tray icon");

    TrayState {
        tray,
        menu_rx: MenuEvent::receiver().clone(),
        tray_rx: TrayIconEvent::receiver().clone(),
        toggle_item,
        settings_item,
        quit_item,
    }
}

/// Poll tray events (call from eframe update loop, non-blocking)
pub fn poll_events(tray_state: &TrayState) -> Vec<TrayCommand> {
    let mut commands = Vec::new();

    while let Ok(event) = tray_state.menu_rx.try_recv() {
        if event.id == *tray_state.toggle_item.id() {
            commands.push(TrayCommand::ToggleVisible);
        } else if event.id == *tray_state.settings_item.id() {
            commands.push(TrayCommand::OpenSettings);
        } else if event.id == *tray_state.quit_item.id() {
            commands.push(TrayCommand::Quit);
        }
    }

    while let Ok(TrayIconEvent::Click {
        button: tray_icon::MouseButton::Left,
        ..
    }) = tray_state.tray_rx.try_recv()
    {
        commands.push(TrayCommand::ToggleVisible);
    }

    commands
}

fn build_icon_rgba() -> Vec<u8> {
    let s = 32u32;
    let mut rgba = vec![0u8; (s * s * 4) as usize];
    for y in 0..s {
        for x in 0..s {
            let i = ((y * s + x) * 4) as usize;
            rgba[i] = 18;
            rgba[i + 1] = 18;
            rgba[i + 2] = 18;
            rgba[i + 3] = 255;
            if x < 2 || x >= s - 2 || y < 2 || y >= s - 2 {
                rgba[i] = 0;
                rgba[i + 1] = 200;
                rgba[i + 2] = 80;
            }
            let cx = x >= 10 && x < 22;
            let cy = y >= 6 && y < 26;
            if cx && cy {
                let top = y < 10;
                let mid = y >= 14 && y < 18;
                let bot = y >= 22;
                let left = x < 14;
                let right = x >= 18;
                if top || mid || bot {
                    rgba[i] = 200;
                    rgba[i + 1] = 200;
                    rgba[i + 2] = 200;
                }
                if (top && left) || (mid && right) || (bot && right) {
                    rgba[i] = 200;
                    rgba[i + 1] = 200;
                    rgba[i + 2] = 200;
                }
            }
        }
    }
    rgba
}
