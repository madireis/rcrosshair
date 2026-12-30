use serde::{Deserialize, Serialize};
use std::fs;
use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;

pub const CANVAS_SIZE: u32 = 256;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Shape {
    Cross,
    TShape,
    Chevron,
    Box,
    DotOnly,
    CircleOnly,
    CustomPng,
}

impl Shape {
    pub const ALL: [Shape; 7] = [
        Shape::Cross,
        Shape::TShape,
        Shape::Chevron,
        Shape::Box,
        Shape::DotOnly,
        Shape::CircleOnly,
        Shape::CustomPng,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Shape::Cross => "Cross / Star",
            Shape::TShape => "T-Shape",
            Shape::Chevron => "Chevron",
            Shape::Box => "Box / Bracket",
            Shape::DotOnly => "Dot Only",
            Shape::CircleOnly => "Circle Only",
            Shape::CustomPng => "Custom PNG",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct CrosshairConfig {
    pub visible: bool,
    pub shape: Shape,
    pub arm_count: u8,
    pub length: f32,
    pub thickness: f32,
    pub gap: f32,
    pub rotation_deg: f32,

    pub center_dot: bool,
    pub dot_radius: f32,

    pub outer_ring: bool,
    pub ring_radius: f32,
    pub ring_thickness: f32,

    pub outline: bool,
    pub outline_thickness: f32,
    pub outline_opacity: f32,

    pub color: [u8; 3],
    pub opacity: f32,

    pub offset_x: i32,
    pub offset_y: i32,

    pub custom_png_path: String,
    pub custom_png_size: u32,
}

impl Default for CrosshairConfig {
    fn default() -> Self {
        Self {
            visible: true,
            shape: Shape::Cross,
            arm_count: 4,
            length: 10.0,
            thickness: 2.0,
            gap: 4.0,
            rotation_deg: 0.0,
            center_dot: true,
            dot_radius: 1.8,
            outer_ring: false,
            ring_radius: 14.0,
            ring_thickness: 1.5,
            outline: true,
            outline_thickness: 1.2,
            outline_opacity: 0.85,
            color: [0, 255, 100],
            opacity: 1.0,
            offset_x: 0,
            offset_y: 0,
            custom_png_path: String::new(),
            custom_png_size: 24,
        }
    }
}

impl CrosshairConfig {
    pub fn config_path() -> PathBuf {
        let base = std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| {
                let home = std::env::var_os("HOME").unwrap_or_default();
                PathBuf::from(home).join(".config")
            });
        base.join("rcrosshair").join("config.json")
    }

    pub fn socket_path() -> PathBuf {
        let runtime = std::env::var_os("XDG_RUNTIME_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("/tmp"));
        runtime.join("rcrosshair.sock")
    }

    pub fn load() -> Self {
        let path = Self::config_path();
        if let Ok(data) = fs::read_to_string(&path)
            && let Ok(cfg) = serde_json::from_str::<Self>(&data)
        {
            return cfg;
        }
        Self::default()
    }

    pub fn save(&self) -> std::io::Result<()> {
        let path = Self::config_path();
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let json = serde_json::to_string_pretty(self)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e))?;
        fs::write(path, json)
    }
}

pub fn send_ipc(cmd: &str) -> Result<String, std::io::Error> {
    let mut stream = UnixStream::connect(CrosshairConfig::socket_path())?;
    stream.write_all(cmd.as_bytes())?;
    stream.shutdown(std::net::Shutdown::Write)?;
    let mut resp = String::new();
    let _ = stream.read_to_string(&mut resp);
    Ok(resp)
}
