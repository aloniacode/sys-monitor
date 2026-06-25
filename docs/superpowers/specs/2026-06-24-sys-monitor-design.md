# sys-monitor Design Spec

## Overview

Windows 桌面系统监控工具。系统托盘 + 悬浮窗形式，实时显示 CPU / GPU / RAM / 磁盘使用率及 CPU / GPU 核心温度。纯 Rust 实现，egui 渲染 UI，极致轻量。

## Architecture

```
采集线程 (500ms) ──▶ MetricsSnapshot (Arc<RwLock<>>) ──▶ egui UI 线程
```

### Modules

| Module | Responsibility |
|--------|---------------|
| `monitor` | 定时采集硬件数据，产出 `MetricsSnapshot` |
| `ui` | egui 悬浮窗 + 设置窗口渲染 |
| `tray` | 系统托盘图标和右键菜单 |
| `config` | JSON 配置文件读写 |
| `startup` | 注册表操作，开机自启开关 |

## Crate Dependencies

| Crate | Purpose |
|-------|---------|
| `eframe` (egui + winit + wgpu) | GUI 框架和渲染 |
| `sysinfo` | CPU / RAM / 磁盘使用率 |
| `wmi` | GPU 使用率、CPU/GPU 温度 (Windows WMI) |
| `tray-icon` | 系统托盘 |
| `windows` | Win32 API：无边框窗口、置顶、透明度 |
| `serde` + `serde_json` | 配置文件序列化 |
| `dirs` | 获取系统标准目录 (APPDATA) |

## Data Flow

1. 采集线程每 500ms 运行一次，从 `sysinfo` 和 `wmi` 读取硬件指标
2. 结果写入 `Arc<RwLock<MetricsSnapshot>>`
3. egui 渲染循环每帧读取 snapshot，实时绘制

```rust
struct MetricsSnapshot {
    cpu_usage: f32,          // 0.0 ~ 100.0
    cpu_temp: f32,           // °C
    gpu_usage: f32,
    gpu_temp: f32,
    ram_used: u64,           // bytes
    ram_total: u64,
    disk_used: u64,
    disk_total: u64,
}
```

## UI Design

### Floating Window

紧凑单行/多行文本布局，最小屏幕占用：

```
CPU 35% │ 72°C
GPU 42% │ 65°C
RAM 68% │ 16GB / 32GB
磁盘 45% │ 1002GB / 2000GB
```

- 无边框 (`WS_EX_TOOLWINDOW`)，始终置顶 (`HWND_TOPMOST`)
- 半透明背景 (`SetLayeredWindowAttributes`)
- 鼠标任意位置拖拽移动
- 窗口边缘 + 四角可 resize，字体随窗口等比缩放
- 不显示在任务栏

### System Tray

- 图标：运行时动态绘制 [S][M] 文字图标 (32x32, 白色字 on 深色底)
- 左键：切换悬浮窗 显示/隐藏
- 右键菜单：
  - 显示/隐藏
  - 设置…
  - 开机自启 (checked)
  - ──────
  - 退出

### Settings Window

独立窗口，eGUI 实现：

- 字体大小：滑块 (8 ~ 48)，实时预览
- 字体颜色：R/G/B 三滑块 或 简易取色，预览色块
- 背景颜色：同字体颜色
- 背景透明度：滑块 (10% ~ 100%)
- 开机自启：复选框，即时生效
- 恢复默认 / 保存 按钮
- 保存写入 `%APPDATA%/sys-monitor/config.json`

## Configuration

```json
{
  "font_size": 14,
  "font_color": [0, 255, 100],
  "bg_color": [0, 0, 0],
  "bg_alpha": 0.6,
  "auto_start": false,
  "position": [100, 100],
  "size": [400, 120]
}
```

- 路径：`%APPDATA%/sys-monitor/config.json`
- 首次运行自动以默认值生成
- 设置界面保存时写入，启动时读取

## Auto-start

- 启用：写注册表 `HKCU\Software\Microsoft\Windows\CurrentVersion\Run\sys-monitor` = 可执行文件路径
- 禁用：删除该键值
- 设置界面的复选框直接触发注册表操作

## Build & Distribution

- `cargo build --release` 生成单文件 .exe
- 目标体积：< 10MB
- 目标内存占用：< 20MB
- 无需额外运行时或 DLL
