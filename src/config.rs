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
            size: [700, 36],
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
