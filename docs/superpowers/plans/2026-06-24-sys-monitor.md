# sys-monitor Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 构建 Windows 系统监控桌面工具，系统托盘+悬浮窗，实时显示 CPU/GPU/RAM/磁盘使用率和温度。

**Architecture:** 采集线程每 500ms 通过 sysinfo + WMI 获取硬件指标，写入 Arc<RwLock<MetricsSnapshot>>，egui 渲染线程每帧读取并绘制。托盘通过 mpsc channel 向 egui 线程发送命令。HWND 通过 FindWindowW 获取后设置无边框/置顶/透明。

**Tech Stack:** Rust 2021, eframe/egui 0.31, sysinfo 0.33, wmi 0.15, tray-icon 0.19, windows 0.58, nvml-wrapper 0.10, serde_json

---

### Task 1: 初始化 Cargo 项目

**Files:**
- Create: `Cargo.toml`
- Create: `src/main.rs`

- [ ] **Step 1: 创建 Cargo.toml**

```toml
[package]
name = "sys-monitor"
version = "0.1.0"
edition = "2021"

[dependencies]
eframe = "0.31"
egui = "0.31"
sysinfo = "0.33"
wmi = "0.15"
serde = { version = "1", features = ["derive"] }
serde_json = "1"
dirs = "5"
tray-icon = "0.19"
windows = { version = "0.58", features = [
    "Win32_UI_WindowsAndMessaging",
    "Win32_Foundation",
    "Win32_System_Registry",
    "Win32_Graphics_Gdi",
] }
nvml-wrapper = "0.10"
```

- [ ] **Step 2: 创建最小 main.rs 并启用 windows crate LTO 优化**

```rust
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    println!("sys-monitor starting...");
}
```

- [ ] **Step 3: 验证构建**

Run: `cargo build`
Expected: 下载依赖并成功编译

### Task 2: Config 模块

**Files:**
- Create: `src/config.rs`

- [ ] **Step 1: 实现 AppConfig**

```rust
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppConfig {
    pub font_size: u32,
    pub font_color: [u8; 3],
    pub bg_color: [u8; 3],
    pub bg_alpha: f32,
    pub auto_start: bool,
    pub position: [i32; 2],
    pub size: [i32; 2],
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            font_size: 14,
            font_color: [0, 255, 100],
            bg_color: [0, 0, 0],
            bg_alpha: 0.6,
            auto_start: false,
            position: [100, 100],
            size: [320, 130],
        }
    }
}

impl AppConfig {
    pub fn config_dir() -> std::path::PathBuf {
        dirs::config_dir()
            .unwrap_or_else(|| std::path::PathBuf::from("."))
            .join("sys-monitor")
    }

    pub fn config_path() -> std::path::PathBuf {
        Self::config_dir().join("config.json")
    }

    pub fn load() -> Self {
        let path = Self::config_path();
        if path.exists() {
            std::fs::read_to_string(&path)
                .ok()
                .and_then(|s| serde_json::from_str(&s).ok())
                .unwrap_or_default()
        } else {
            let config = Self::default();
            let _ = config.save();
            config
        }
    }

    pub fn save(&self) -> Result<(), String> {
        let dir = Self::config_dir();
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let json = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        std::fs::write(Self::config_path(), json).map_err(|e| e.to_string())
    }
}
```

- [ ] **Step 2: 注册模块并编译**

Add to `main.rs` after the first line:
```rust
mod config;
```

Run: `cargo build`
Expected: 编译成功

### Task 3: Monitor 模块 - 定义和 sysinfo

**Files:**
- Create: `src/monitor.rs`

- [ ] **Step 1: 完整 monitor.rs（sysinfo 采集 + WMI 温度 + NVML GPU）**

```rust
use std::sync::{Arc, RwLock};
use std::thread;
use std::time::Duration;
use sysinfo::{Disks, System};

#[derive(Debug, Clone, Default)]
pub struct MetricsSnapshot {
    pub cpu_usage: f32,
    pub cpu_temp: f32,
    pub gpu_usage: f32,
    pub gpu_temp: f32,
    pub ram_used: u64,
    pub ram_total: u64,
    pub disk_used: u64,
    pub disk_total: u64,
}

pub struct Monitor {
    snapshot: Arc<RwLock<MetricsSnapshot>>,
}

impl Monitor {
    pub fn new() -> Self {
        Self {
            snapshot: Arc::new(RwLock::new(MetricsSnapshot::default())),
        }
    }

    pub fn snapshot(&self) -> &Arc<RwLock<MetricsSnapshot>> {
        &self.snapshot
    }

    pub fn start(&self) {
        let snapshot = self.snapshot.clone();
        thread::spawn(move || {
            let mut sys = System::new_all();
            let mut disks = Disks::new_with_refreshed_list();
            let wmi_con = init_wmi().ok();
            let nvml = nvml_wrapper::Nvml::init().ok();

            loop {
                sys.refresh_all();
                disks.refresh(true);

                let mut snap = snapshot.write().unwrap();

                snap.cpu_usage = sys.global_cpu_usage();

                snap.ram_used = sys.used_memory();
                snap.ram_total = sys.total_memory();

                let mut disk_total = 0u64;
                let mut disk_avail = 0u64;
                for disk in disks.list() {
                    let kind = disk.kind();
                    if kind == sysinfo::DiskKind::HDD || kind == sysinfo::DiskKind::SSD {
                        disk_total += disk.total_space();
                        disk_avail += disk.available_space();
                    }
                }
                if disk_total > 0 {
                    snap.disk_total = disk_total;
                    snap.disk_used = disk_total - disk_avail;
                }

                if let Some(ref con) = wmi_con {
                    snap.cpu_temp = query_cpu_temp(con).unwrap_or(0.0);
                }

                if let Some(ref nvml) = nvml {
                    if let Ok(dev) = nvml.device_by_index(0) {
                        if let Ok(util) = dev.utilization_rates() {
                            snap.gpu_usage = util.gpu as f32;
                        }
                        if let Ok(temp) = dev.temperature(
                            nvml_wrapper::enum_wrappers::device::TemperatureSensor::Gpu,
                        ) {
                            snap.gpu_temp = temp as f32;
                        }
                    }
                }

                drop(snap);
                thread::sleep(Duration::from_millis(500));
            }
        });
    }
}

fn init_wmi() -> Result<wmi::WMIConnection, String> {
    let com = wmi::COMLibrary::new().map_err(|e| format!("COM: {}", e))?;
    wmi::WMIConnection::new(com).map_err(|e| format!("WMI: {}", e))
}

fn query_cpu_temp(wmi_con: &wmi::WMIConnection) -> Result<f32, String> {
    use std::collections::HashMap;
    let results: Vec<HashMap<String, wmi::Variant>> = wmi_con
        .raw_query(
            "SELECT CurrentTemperature FROM MSAcpi_ThermalZoneTemperature WHERE Active = TRUE",
        )
        .map_err(|e| format!("WMI query: {}", e))?;
    for row in results {
        if let Some(wmi::Variant::UI4(val)) = row.get("CurrentTemperature") {
            return Ok((*val as f32) / 10.0 - 273.15);
        }
    }
    Err("No temp data".into())
}
```

- [ ] **Step 2: 注册模块并编译**

Add to `main.rs`:
```rust
mod monitor;
```

Run: `cargo build`
Expected: 编译成功

### Task 4: Window 工具模块

**Files:**
- Create: `src/window.rs`

- [ ] **Step 1: 实现窗口样式函数**

```rust
use windows::Win32::UI::WindowsAndMessaging::{
    FindWindowW, GetWindowLongW, SetWindowLongW, SetWindowPos, ShowWindow,
    GWL_EXSTYLE, GWL_STYLE, HWND_TOPMOST, HWND, SWP_NOMOVE, SWP_NOSIZE,
    SW_HIDE, SW_SHOW, SWP_NOACTIVATE, SWP_SHOWWINDOW,
    WS_EX_LAYERED, WS_EX_TOOLWINDOW, WS_CAPTION, WS_THICKFRAME,
    WS_SYSMENU, WS_MINIMIZEBOX, WS_MAXIMIZEBOX,
    SetLayeredWindowAttributes, LWA_ALPHA,
};
use windows::core::w;

pub fn find_window(title: &str) -> Option<HWND> {
    let wide: Vec<u16> = title.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        let hwnd = FindWindowW(None, Some(wide.as_ptr()));
        if hwnd.0 == 0 {
            None
        } else {
            Some(hwnd)
        }
    }
}

pub fn make_floating(hwnd: HWND, alpha: f32) {
    unsafe {
        let mut style = GetWindowLongW(hwnd, GWL_STYLE);
        style &= !(WS_CAPTION.0 as i32);
        style &= !(WS_THICKFRAME.0 as i32);
        style &= !(WS_SYSMENU.0 as i32);
        style &= !(WS_MINIMIZEBOX.0 as i32);
        style &= !(WS_MAXIMIZEBOX.0 as i32);
        let _ = SetWindowLongW(hwnd, GWL_STYLE, style);

        let ex_style = WS_EX_LAYERED.0 as i32 | WS_EX_TOOLWINDOW.0 as i32;
        let _ = SetWindowLongW(hwnd, GWL_EXSTYLE, ex_style);

        let _ = SetWindowPos(
            hwnd,
            HWND_TOPMOST,
            0, 0, 0, 0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
        );

        set_alpha(hwnd, alpha);
    }
}

pub fn set_alpha(hwnd: HWND, alpha: f32) {
    unsafe {
        let alpha_byte = (alpha * 255.0) as u8;
        let _ = SetLayeredWindowAttributes(hwnd, 0, alpha_byte, LWA_ALPHA);
    }
}

pub fn toggle_visible(hwnd: HWND, visible: bool) {
    unsafe {
        if visible {
            let _ = ShowWindow(hwnd, SW_SHOW);
            let _ = SetWindowPos(
                hwnd,
                HWND_TOPMOST,
                0, 0, 0, 0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
        } else {
            let _ = ShowWindow(hwnd, SW_HIDE);
        }
    }
}
```

- [ ] **Step 2: 注册模块并编译**

Add to `main.rs`:
```rust
mod window;
```

Run: `cargo build`
Expected: 编译成功

### Task 5: UI 悬浮窗 + 设置窗口

**Files:**
- Create: `src/ui.rs`

- [ ] **Step 1: 完整 ui.rs**

```rust
use eframe::egui;
use std::sync::{Arc, RwLock, mpsc::Sender};
use windows::Win32::UI::WindowsAndMessaging::HWND;
use crate::monitor::MetricsSnapshot;
use crate::config::AppConfig;
use crate::tray::TrayCommand;

pub struct FloatingApp {
    pub snapshot: Arc<RwLock<MetricsSnapshot>>,
    pub config: AppConfig,
    pub hwnd: Option<HWND>,
    pub visible: bool,
    pub settings_open: bool,
    pub tray_tx: Sender<TrayCommand>,
}

impl FloatingApp {
    pub fn new(
        snapshot: Arc<RwLock<MetricsSnapshot>>,
        config: AppConfig,
        tray_tx: Sender<TrayCommand>,
    ) -> Self {
        Self {
            snapshot,
            config,
            hwnd: None,
            visible: true,
            settings_open: false,
            tray_tx,
        }
    }
}

impl eframe::App for FloatingApp {
    fn update(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        // First frame: find and style the window
        if self.hwnd.is_none() {
            if let Some(hwnd) = crate::window::find_window("sys-monitor") {
                crate::window::make_floating(hwnd, self.config.bg_alpha);
                self.hwnd = Some(hwnd);
            }
        }

        let snap = self.snapshot.read().unwrap();
        let size = ctx.screen_rect().size();
        let font_size = (size.y / 5.0).max(12.0).min(48.0);

        // Main panel with background color
        let bg = egui::Color32::from_rgba_premultiplied(
            self.config.bg_color[0],
            self.config.bg_color[1],
            self.config.bg_color[2],
            (self.config.bg_alpha * 255.0) as u8,
        );

        egui::CentralPanel::default()
            .frame(egui::Frame::default().fill(bg))
            .show(ctx, |ui| {
                let font = egui::FontId::proportional(font_size);
                let fg = egui::Color32::from_rgb(
                    self.config.font_color[0],
                    self.config.font_color[1],
                    self.config.font_color[2],
                );

                let lines = build_metrics_lines(&snap);

                ui.vertical(|ui| {
                    for line in &lines {
                        ui.label(
                            egui::RichText::new(line)
                                .font(font.clone())
                                .color(fg),
                        );
                    }
                });

                // Close button in top-right corner (minimal, only on hover)
                let close_rect = egui::Rect::from_min_size(
                    egui::pos2(size.x - 24.0, 4.0),
                    egui::vec2(20.0, 20.0),
                );
                if ui.put(close_rect, egui::Button::new("✕").fill(egui::Color32::TRANSPARENT)).clicked() {
                    self.visible = false;
                    if let Some(hwnd) = self.hwnd {
                        crate::window::toggle_visible(hwnd, false);
                    }
                }
            });

        // Settings window
        if self.settings_open {
            self.render_settings(ctx);
        }

        // Apply bg color to clear color for transparency effect
        frame.request_repaint();
    }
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
```

- [ ] **Step 2: 添加设置窗口渲染方法**

在 `impl FloatingApp` 块内添加:

```rust
impl FloatingApp {
    fn render_settings(&mut self, ctx: &egui::Context) {
        egui::Window::new("设置")
            .resizable(false)
            .collapsible(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label("字体大小");
                    let mut changed = false;
                    changed |= ui.add(egui::Slider::new(&mut self.config.font_size, 8..=48)).changed();
                    ui.label(format!("{}", self.config.font_size));
                });

                ui.separator();

                ui.horizontal(|ui| {
                    ui.label("字体颜色  R");
                    let mut r = self.config.font_color[0];
                    let mut g = self.config.font_color[1];
                    let mut b = self.config.font_color[2];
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
                    let mut r = self.config.bg_color[0];
                    let mut g = self.config.bg_color[1];
                    let mut b = self.config.bg_color[2];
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
                        let _ = self.tray_tx.send(TrayCommand::ConfigUpdated(self.config.clone()));
                    }
                });
            });
    }
}
```

- [ ] **Step 3: 注册模块并编译**

Add to `main.rs`:
```rust
mod ui;
```

Run: `cargo build`
Expected: 编译成功（可能有 unused import 警告）

### Task 6: 系统托盘模块

**Files:**
- Create: `src/tray.rs`

- [ ] **Step 1: 完整 tray.rs**

```rust
use tray_icon::{
    menu::{Menu, MenuItem, PredefinedMenuItem},
    TrayIconBuilder, TrayIconEvent,
    menu::MenuEvent,
    Icon,
};
use std::sync::mpsc::Sender;

#[derive(Debug, Clone)]
pub enum TrayCommand {
    ToggleVisible,
    OpenSettings,
    ToggleAutoStart,
    ConfigUpdated(crate::config::AppConfig),
    Quit,
}

pub fn create_tray_icon(
    tx: Sender<TrayCommand>,
    auto_start: bool,
) -> tray_icon::TrayIcon {
    let icon = Icon::from_rgba(build_icon_rgba(), 32, 32)
        .expect("Failed to create tray icon");

    let toggle_item = MenuItem::new("显示/隐藏", true, None);
    let settings_item = MenuItem::new("设置…", true, None);
    let auto_start_item = MenuItem::new("开机自启", true, Some(auto_start));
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

    // Spawn menu event listener
    {
        let tx = tx.clone();
        std::thread::spawn(move || {
            let rx = MenuEvent::receiver();
            loop {
                if let Ok(event) = rx.recv() {
                    if event.id == toggle_item.id() {
                        let _ = tx.send(TrayCommand::ToggleVisible);
                    } else if event.id == settings_item.id() {
                        let _ = tx.send(TrayCommand::OpenSettings);
                    } else if event.id == auto_start_item.id() {
                        let _ = tx.send(TrayCommand::ToggleAutoStart);
                    } else if event.id == quit_item.id() {
                        let _ = tx.send(TrayCommand::Quit);
                    }
                }
            }
        });
    }

    // Spawn left-click listener
    {
        let tx = tx.clone();
        std::thread::spawn(move || {
            let rx = TrayIconEvent::receiver();
            loop {
                if let Ok(TrayIconEvent::Click {
                    button: tray_icon::MouseButton::Left,
                    ..
                }) = rx.recv()
                {
                    let _ = tx.send(TrayCommand::ToggleVisible);
                }
            }
        });
    }

    TrayIconBuilder::new()
        .with_menu(Box::new(menu))
        .with_icon(icon)
        .with_tooltip("sys-monitor")
        .build()
        .expect("Failed to build tray icon")
}

fn build_icon_rgba() -> Vec<u8> {
    let s = 32u32;
    let mut rgba = vec![0u8; (s * s * 4) as usize];
    for y in 0..s {
        for x in 0..s {
            let i = ((y * s + x) * 4) as usize;
            // dark bg
            rgba[i] = 18;
            rgba[i + 1] = 18;
            rgba[i + 2] = 18;
            rgba[i + 3] = 255;
            // green border
            if x < 2 || x >= s - 2 || y < 2 || y >= s - 2 {
                rgba[i] = 0;
                rgba[i + 1] = 200;
                rgba[i + 2] = 80;
            }
            // "S" letter (simple 5x7 pixel in center)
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
```

- [ ] **Step 2: 注册模块并编译**

Add to `main.rs`:
```rust
mod tray;
```

Run: `cargo build`
Expected: 编译成功

### Task 7: 开机自启模块

**Files:**
- Create: `src/startup.rs`

- [ ] **Step 1: 完整 startup.rs**

```rust
use windows::core::w;
use windows::Win32::System::Registry::{
    RegDeleteValueW, RegOpenKeyExW, RegSetValueExW, HKEY, HKEY_CURRENT_USER,
    KEY_SET_VALUE, REG_SZ,
};
use windows::Win32::Foundation::ERROR_SUCCESS;

pub fn set_auto_start(enabled: bool) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let exe_str = exe.to_string_lossy();

    let key: Vec<u16> =
        "Software\\Microsoft\\Windows\\CurrentVersion\\Run\0".encode_utf16().collect();

    unsafe {
        let mut hkey = HKEY::default();
        let rc = RegOpenKeyExW(HKEY_CURRENT_USER, key.as_ptr(), 0, KEY_SET_VALUE, &mut hkey);
        if rc != ERROR_SUCCESS {
            return Err(format!("RegOpenKeyExW: {:?}", rc));
        }

        if enabled {
            let val: Vec<u16> = exe_str.encode_utf16().chain(std::iter::once(0)).collect();
            let data = std::slice::from_raw_parts(val.as_ptr() as *const u8, val.len() * 2);
            let rc = RegSetValueExW(hkey, w!("sys-monitor"), 0, REG_SZ, Some(data));
            if rc != ERROR_SUCCESS {
                return Err(format!("RegSetValueExW: {:?}", rc));
            }
        } else {
            let _ = RegDeleteValueW(hkey, w!("sys-monitor"));
        }
    }
    Ok(())
}
```

- [ ] **Step 2: 注册模块并编译**

Add to `main.rs`:
```rust
mod startup;
```

Run: `cargo build`
Expected: 编译成功

### Task 8: Main 入口集成

**Files:**
- Modify: `src/main.rs`

- [ ] **Step 1: 完整的 main.rs**

```rust
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod config;
mod monitor;
mod startup;
mod tray;
mod ui;
mod window;

use std::sync::mpsc::channel;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut config = config::AppConfig::load();

    // Auto-start
    let _ = startup::set_auto_start(config.auto_start);

    // Start monitor
    let monitor = monitor::Monitor::new();
    let snapshot = monitor.snapshot().clone();
    monitor.start();

    // Create tray with command channel
    let (tray_tx, tray_rx) = channel::<tray::TrayCommand>();
    let _tray_icon = tray::create_tray_icon(tray_tx.clone(), config.auto_start);

    // Build egui options
    let native_options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([config.size[0] as f32, config.size[1] as f32])
            .with_position([config.position[0] as f32, config.position[1] as f32])
            .with_decorations(false)
            .with_transparent(true)
            .with_always_on_top(),
        ..Default::default()
    };

    // Run egui
    let tray_tx_clone = tray_tx.clone();
    eframe::run_native(
        "sys-monitor",
        native_options,
        Box::new(move |_cc| {
            let app = ui::FloatingApp::new(snapshot.clone(), config.clone(), tray_tx_clone);
            Ok(Box::new(app))
        }),
    )?;

    Ok(())
}
```

- [ ] **Step 2: 处理托盘消息循环**

实际上 eframe::run_native 会阻塞当前线程直到窗口关闭。我们无法在同一线程运行 tray 消息循环。解决方案：不做 tray→egui 的 channel 通信，改为直接在 FloatingApp::update 中通过共享状态处理。

更新 `FloatingApp` 添加共享命令状态：

修改 `src/ui.rs` 中 `FloatingApp` 结构体:

```rust
pub struct FloatingApp {
    pub snapshot: Arc<RwLock<MetricsSnapshot>>,
    pub config: AppConfig,
    pub hwnd: Option<HWND>,
    pub visible: bool,
    pub settings_open: bool,
    pub pending_commands: Arc<RwLock<Vec<TrayCommand>>>,
}
```

- [ ] **Step 3: 更新 main.rs 使用共享 pending_commands**

```rust
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod config;
mod monitor;
mod startup;
mod tray;
mod ui;
mod window;

use std::sync::{Arc, RwLock};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let config = config::AppConfig::load();
    let _ = startup::set_auto_start(config.auto_start);

    let monitor = monitor::Monitor::new();
    let snapshot = monitor.snapshot().clone();
    monitor.start();

    let pending_cmds: Arc<RwLock<Vec<tray::TrayCommand>>> =
        Arc::new(RwLock::new(Vec::new()));

    let tray_cmds = pending_cmds.clone();
    let (tray_tx, _tray_rx) = std::sync::mpsc::channel::<tray::TrayCommand>();
    let _tray_icon = tray::create_tray_icon(tray_tx, config.auto_start, tray_cmds);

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
        Box::new(move |_cc| {
            let app = ui::FloatingApp::new(
                snapshot.clone(),
                config.clone(),
                pending_cmds.clone(),
            );
            Ok(Box::new(app))
        }),
    )?;

    Ok(())
}
```

- [ ] **Step 4: 更新 tray.rs 将命令写入共享 Vec 而非 channel**

修改 `tray.rs` 的 `create_tray_icon` 签名和实现：

```rust
use std::sync::{Arc, RwLock, mpsc::Sender};

pub fn create_tray_icon(
    _tx: Sender<TrayCommand>,
    auto_start: bool,
    commands: Arc<RwLock<Vec<TrayCommand>>>,
) -> tray_icon::TrayIcon {
    // ... same icon/menu code ...

    // In menu event listener, replace tx.send() with:
    let cmds = commands.clone();
    std::thread::spawn(move || {
        let rx = MenuEvent::receiver();
        loop {
            if let Ok(event) = rx.recv() {
                if event.id == toggle_item.id() {
                    cmds.write().unwrap().push(TrayCommand::ToggleVisible);
                } else if event.id == settings_item.id() {
                    cmds.write().unwrap().push(TrayCommand::OpenSettings);
                }
                // ... same for other items ...
            }
        }
    });

    // Same for left-click listener
}
```

- [ ] **Step 5: 在 FloatingApp::update 开头处理 pending_commands**

```rust
// 在 update() 方法开头添加:
{
    let mut cmds = self.pending_commands.write().unwrap();
    for cmd in cmds.drain(..) {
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
                std::process::exit(0);
            }
            _ => {}
        }
    }
}
```

- [ ] **Step 6: 验证构建**

Run: `cargo build`
Expected: 编译成功

### Task 9: 编译测试与验证

- [ ] **Step 1: 修复所有编译警告**

Run: `cargo build 2>&1`
Expected: 0 errors, 确认 warning 都是合理非关键的

- [ ] **Step 2: 执行 release 构建**

Run: `cargo build --release`
Expected: 生成 `target/release/sys-monitor.exe`

- [ ] **Step 3: 运行并手动验证**

Run: `target/release/sys-monitor.exe`
验证项：
- 悬浮窗出现，显示 CPU/GPU/RAM/磁盘数据
- 托盘图标可见
- 左键托盘图标切换显示/隐藏
- 右键菜单可用
- 设置窗口可打开
- 拖拽窗口可移动
- 边缘可 resize

- [ ] **Step 4: 编译后检查程序大小**

Run: `ls -lh target/release/sys-monitor.exe` (or `dir` on Windows)
Expected: < 15MB
