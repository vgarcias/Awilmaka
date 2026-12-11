//! Configuración persistente (JSON en la carpeta de configuración del usuario).
//! No se guarda información personal: sólo preferencias y rutas elegidas.

use crate::engine::edit::QualityPreset;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Carpeta de FFmpeg elegida a mano (si no, se busca automáticamente).
    pub ffmpeg_dir: Option<PathBuf>,
    pub output_dir: PathBuf,
    pub quality: QualityPreset,
    pub dark_mode: bool,
    /// Abrir la carpeta al terminar una exportación.
    pub open_folder_after: bool,
    /// Lado mayor predeterminado de los videos MP4.
    pub video_max_side: u32,
    /// Exportar también el MP4 con audio cuando se crea un sticker de un video con audio.
    pub offer_mp4_with_sticker: bool,
    /// Versión de la paleta aplicada (1 = paleta de marca, fondo marfil por defecto).
    #[serde(default = "zero")]
    pub palette_version: u32,
}

fn zero() -> u32 {
    0
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            ffmpeg_dir: None,
            output_dir: crate::files::default_output_dir(),
            quality: QualityPreset::Balanced,
            // La paleta de marca usa fondo marfil: tema claro por defecto.
            dark_mode: false,
            palette_version: 1,
            open_folder_after: false,
            video_max_side: 720,
            offer_mp4_with_sticker: true,
        }
    }
}

pub fn config_dir() -> PathBuf {
    dirs::config_dir().unwrap_or_else(std::env::temp_dir).join("Awilmaka")
}

impl Settings {
    pub fn path() -> PathBuf {
        config_dir().join("settings.json")
    }
    pub fn load() -> Settings {
        let mut s: Settings = std::fs::read(Self::path())
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        // Al estrenar la paleta de marca se pasa una vez al fondo marfil (tema claro).
        if s.palette_version < 1 {
            s.dark_mode = false;
            s.palette_version = 1;
        }
        s
    }
    pub fn save(&self) -> std::io::Result<()> {
        std::fs::create_dir_all(config_dir())?;
        let json = serde_json::to_vec_pretty(self).map_err(std::io::Error::other)?;
        std::fs::write(Self::path(), json)
    }
}
