//! Motor multimedia. FFmpeg y FFprobe se ejecutan como procesos externos:
//! - sin enlazado nativo (compila igual en Windows, macOS y Linux, sin cabeceras de FFmpeg);
//! - la licencia (LGPL/GPL) de FFmpeg queda separada del programa;
//! - un fallo de FFmpeg no tumba la aplicación y la cancelación es matar el proceso.

pub mod animate;
pub mod container;
pub mod edit;
pub mod export;
pub mod job;
pub mod preview;
pub mod probe;
pub mod validate;

use std::fmt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// Error comprensible para la persona, con detalle técnico opcional.
#[derive(Debug, Clone)]
pub struct EngineError {
    pub message: String,
    pub detail: String,
    pub cancelled: bool,
}

impl EngineError {
    pub fn new(message: impl Into<String>) -> Self {
        Self { message: message.into(), detail: String::new(), cancelled: false }
    }
    pub fn with_detail(message: impl Into<String>, detail: impl Into<String>) -> Self {
        Self { message: message.into(), detail: detail.into(), cancelled: false }
    }
    pub fn cancelled() -> Self {
        Self { message: "Operación cancelada.".into(), detail: String::new(), cancelled: true }
    }
}

impl fmt::Display for EngineError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.detail.is_empty() {
            write!(f, "{}", self.message)
        } else {
            write!(f, "{} ({})", self.message, self.detail)
        }
    }
}

impl std::error::Error for EngineError {}

impl From<std::io::Error> for EngineError {
    fn from(e: std::io::Error) -> Self {
        EngineError::with_detail("Error de lectura o escritura de archivos.", e.to_string())
    }
}

pub type Result<T> = std::result::Result<T, EngineError>;

/// Rutas a los ejecutables de FFmpeg y capacidades detectadas.
#[derive(Debug, Clone, Default)]
pub struct Tools {
    pub ffmpeg: PathBuf,
    pub ffprobe: PathBuf,
    pub ffplay: Option<PathBuf>,
    pub version: String,
    pub encoders: Vec<String>,
}

impl Tools {
    /// Busca FFmpeg: carpeta configurada, junto al ejecutable, carpeta `ffmpeg/bin` junto al
    /// ejecutable y finalmente el PATH del sistema.
    pub fn locate(custom_dir: Option<&Path>) -> Result<Tools> {
        let exe = |name: &str| -> String {
            if cfg!(windows) { format!("{name}.exe") } else { name.to_string() }
        };
        let mut dirs: Vec<PathBuf> = Vec::new();
        if let Some(d) = custom_dir {
            dirs.push(d.to_path_buf());
            dirs.push(d.join("bin"));
        }
        if let Ok(me) = std::env::current_exe() {
            if let Some(d) = me.parent() {
                dirs.push(d.to_path_buf());
                dirs.push(d.join("ffmpeg").join("bin"));
                dirs.push(d.join("ffmpeg"));
            }
        }
        if let Some(path) = std::env::var_os("PATH") {
            dirs.extend(std::env::split_paths(&path));
        }
        if cfg!(target_os = "macos") {
            dirs.push("/opt/homebrew/bin".into());
            dirs.push("/usr/local/bin".into());
        }
        let find = |name: &str| dirs.iter().map(|d| d.join(exe(name))).find(|p| p.is_file());
        let ffmpeg = find("ffmpeg").ok_or_else(|| {
            EngineError::new("No se encontró FFmpeg. Instálalo o indica su carpeta en Configuración.")
        })?;
        let ffprobe = find("ffprobe").ok_or_else(|| {
            EngineError::new("No se encontró FFprobe (viene junto con FFmpeg). Indica su carpeta en Configuración.")
        })?;
        let ffplay = find("ffplay");
        let mut tools = Tools { ffmpeg, ffprobe, ffplay, ..Default::default() };
        let out = tools.command_ffmpeg().arg("-hide_banner").arg("-version").output()?;
        let text = String::from_utf8_lossy(&out.stdout);
        tools.version = text.lines().next().unwrap_or("").replace("ffmpeg version ", "");
        if let Some(v) = tools.version.split_whitespace().next() {
            tools.version = v.to_string();
        }
        let enc = tools.command_ffmpeg().args(["-hide_banner", "-encoders"]).output()?;
        tools.encoders = String::from_utf8_lossy(&enc.stdout)
            .lines()
            .filter_map(|l| {
                let mut parts = l.split_whitespace();
                let flags = parts.next()?;
                let name = parts.next()?;
                let ok = flags.len() == 6 && name != "=" && flags.chars().all(|c| "VASFXBD.".contains(c));
                if ok { Some(name.to_string()) } else { None }
            })
            .collect();
        Ok(tools)
    }

    pub fn has_encoder(&self, name: &str) -> bool {
        self.encoders.iter().any(|e| e == name)
    }

    /// Mejor codificador H.264 disponible.
    pub fn h264_encoder(&self) -> Option<&'static str> {
        ["libx264", "h264_videotoolbox", "h264_mf", "h264_nvenc", "h264_qsv", "h264_amf", "libopenh264"]
            .into_iter()
            .find(|e| self.has_encoder(e))
    }

    pub fn command_ffmpeg(&self) -> Command {
        hidden_command(&self.ffmpeg)
    }

    pub fn command_ffprobe(&self) -> Command {
        hidden_command(&self.ffprobe)
    }

    /// Resumen de capacidades para la pantalla de configuración.
    pub fn capabilities(&self) -> Vec<(String, bool)> {
        vec![
            ("WebP animado (libwebp)".into(), self.has_encoder("libwebp_anim") || self.has_encoder("libwebp")),
            (format!("Video H.264 ({})", self.h264_encoder().unwrap_or("no disponible")), self.h264_encoder().is_some()),
            ("Audio AAC".into(), self.has_encoder("aac")),
            ("Sonido de sticker Opus (libopus)".into(), self.has_encoder("libopus") || self.has_encoder("opus")),
            ("GIF".into(), self.has_encoder("gif")),
            ("Reproductor de audio (ffplay)".into(), self.ffplay.is_some()),
        ]
    }
}

/// Crea un `Command` que en Windows no abre una ventana de consola.
pub fn hidden_command(program: &Path) -> Command {
    let mut cmd = Command::new(program);
    cmd.stdin(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd
}

/// Último fragmento útil de la salida de error de FFmpeg.
pub fn tail_lines(text: &str, n: usize) -> String {
    let lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
    lines[lines.len().saturating_sub(n)..].join("\n")
}

/// Traduce errores frecuentes de FFmpeg a mensajes comprensibles.
pub fn explain_ffmpeg_error(stderr: &str) -> String {
    let s = stderr.to_lowercase();
    if s.contains("invalid data found") || s.contains("moov atom not found") || s.contains("could not find codec parameters") {
        "El archivo está dañado o no es un formato multimedia válido.".into()
    } else if s.contains("no such file") {
        "No se encontró el archivo de origen.".into()
    } else if s.contains("permission denied") {
        "No hay permiso para leer o escribir en esa ubicación.".into()
    } else if s.contains("unknown encoder") || s.contains("encoder not found") {
        "Tu versión de FFmpeg no incluye el codificador necesario. Revisa Configuración.".into()
    } else if s.contains("no space left") {
        "No queda espacio en el disco.".into()
    } else if s.contains("does not contain any stream") || s.contains("output file is empty") {
        "El resultado quedó vacío: revisa el recorte de inicio y final.".into()
    } else {
        "FFmpeg no pudo completar la conversión.".into()
    }
}
