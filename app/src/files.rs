//! Gestión de archivos: tipos admitidos, validación de importaciones, apertura en el
//! sistema operativo y limpieza de temporales.

use std::path::{Path, PathBuf};

pub const VIDEO_EXT: &[&str] = &["mp4", "mov", "webm", "mkv", "avi", "m4v", "3gp", "mpg", "mpeg", "wmv", "flv", "ts", "ogv"];
pub const IMAGE_EXT: &[&str] = &["png", "jpg", "jpeg", "webp", "bmp"];
pub const AUDIO_EXT: &[&str] = &["mp3", "wav", "aac", "m4a", "ogg", "opus", "flac", "wma"];
pub const GIF_EXT: &[&str] = &["gif"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileRole {
    Video,
    Image,
    Audio,
    Gif,
}

impl FileRole {
    pub fn extensions(self) -> &'static [&'static str] {
        match self {
            FileRole::Video => VIDEO_EXT,
            FileRole::Image => IMAGE_EXT,
            FileRole::Audio => AUDIO_EXT,
            FileRole::Gif => GIF_EXT,
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            FileRole::Video => "Videos",
            FileRole::Image => "Imágenes",
            FileRole::Audio => "Audio",
            FileRole::Gif => "GIF",
        }
    }
}

pub fn ext_of(path: &Path) -> String {
    path.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase()
}

/// Clasifica un archivo por su extensión.
pub fn role_of(path: &Path) -> Option<FileRole> {
    let e = ext_of(path);
    [FileRole::Gif, FileRole::Video, FileRole::Image, FileRole::Audio]
        .into_iter()
        .find(|r| r.extensions().contains(&e.as_str()))
}

/// Validación básica antes de analizar: existe, no está vacío, es un archivo.
pub fn check_input(path: &Path) -> Result<u64, String> {
    let meta = std::fs::metadata(path).map_err(|_| "No se encontró el archivo.".to_string())?;
    if !meta.is_file() {
        return Err("La ruta no es un archivo.".into());
    }
    if meta.len() == 0 {
        return Err("El archivo está vacío.".into());
    }
    Ok(meta.len())
}

pub fn human_size(bytes: u64) -> String {
    let b = bytes as f64;
    if b >= 1024.0 * 1024.0 * 1024.0 {
        format!("{:.2} GB", b / 1024.0 / 1024.0 / 1024.0)
    } else if b >= 1024.0 * 1024.0 {
        format!("{:.1} MB", b / 1024.0 / 1024.0)
    } else if b >= 1024.0 {
        format!("{:.0} KB", b / 1024.0)
    } else {
        format!("{bytes} B")
    }
}

pub fn fmt_time(secs: f64) -> String {
    let s = secs.max(0.0);
    let m = (s / 60.0).floor() as u64;
    let r = s - m as f64 * 60.0;
    format!("{m}:{r:05.2}")
}

/// Abre la carpeta que contiene el archivo, seleccionándolo cuando el sistema lo permite.
pub fn open_location(path: &Path) -> std::io::Result<()> {
    #[cfg(target_os = "windows")]
    {
        let mut arg = std::ffi::OsString::from("/select,");
        arg.push(path.as_os_str());
        std::process::Command::new("explorer").arg(arg).spawn()?;
        Ok(())
    }
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open").arg("-R").arg(path).spawn()?;
        Ok(())
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let dir = path.parent().unwrap_or(path);
        std::process::Command::new("xdg-open").arg(dir).spawn()?;
        Ok(())
    }
}

/// Abre el archivo con la aplicación predeterminada del sistema (para compartir o ver).
pub fn open_file(path: &Path) -> std::io::Result<()> {
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        std::process::Command::new("cmd")
            .args(["/C", "start", ""])
            .arg(path)
            .creation_flags(0x0800_0000)
            .spawn()?;
        Ok(())
    }
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open").arg(path).spawn()?;
        Ok(())
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        std::process::Command::new("xdg-open").arg(path).spawn()?;
        Ok(())
    }
}

/// Elimina temporales de exportaciones interrumpidas en una carpeta.
pub fn cleanup_temp(dir: &Path) -> usize {
    let Ok(rd) = std::fs::read_dir(dir) else { return 0 };
    let mut n = 0;
    for e in rd.flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        if name.contains(".awilmaka-tmp.") && std::fs::remove_file(e.path()).is_ok() {
            n += 1;
        }
    }
    n
}

/// Carpeta de salida predeterminada.
pub fn default_output_dir() -> PathBuf {
    dirs::video_dir()
        .or_else(dirs::picture_dir)
        .or_else(dirs::document_dir)
        .or_else(dirs::home_dir)
        .unwrap_or_else(std::env::temp_dir)
        .join("Awilmaka")
}
