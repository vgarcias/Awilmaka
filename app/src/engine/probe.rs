//! Análisis de archivos con FFprobe (y lectores propios para GIF y WebP).

use super::{container, tail_lines, EngineError, Result, Tools};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MediaKind {
    Video,
    Gif,
    Image,
    Audio,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VideoStream {
    pub codec: String,
    pub width: u32,
    pub height: u32,
    pub fps: f64,
    pub frames: Option<u64>,
    pub pix_fmt: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AudioStream {
    pub codec: String,
    pub channels: u32,
    pub sample_rate: u32,
    pub duration: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MediaInfo {
    pub path: PathBuf,
    pub kind: MediaKind,
    pub format_name: String,
    pub duration: f64,
    pub size_bytes: u64,
    pub video: Option<VideoStream>,
    pub audio: Option<AudioStream>,
    /// Sólo GIF/WebP: duración de cada fotograma en ms (leída del archivo).
    pub frame_delays_ms: Vec<u32>,
    /// Sólo GIF/WebP: repeticiones (0 = infinito, None = sin bloque de bucle).
    pub loop_count: Option<u16>,
}

impl MediaInfo {
    pub fn has_audio(&self) -> bool {
        self.audio.is_some()
    }
    pub fn dims(&self) -> (u32, u32) {
        self.video.as_ref().map(|v| (v.width, v.height)).unwrap_or((0, 0))
    }
    pub fn summary(&self) -> String {
        let mut parts = vec![];
        if let Some(v) = &self.video {
            parts.push(format!("{}x{}", v.width, v.height));
            if self.kind != MediaKind::Image {
                if v.fps > 0.0 {
                    parts.push(format!("{:.0} fps", v.fps));
                }
                parts.push(format!("{:.2} s", self.duration));
            }
            parts.push(v.codec.clone());
        } else if self.duration > 0.0 {
            parts.push(format!("{:.2} s", self.duration));
        }
        if let Some(a) = &self.audio {
            parts.push(format!("audio {} {} ch {} Hz", a.codec, a.channels, a.sample_rate));
        } else if self.kind != MediaKind::Image {
            parts.push("sin audio".into());
        }
        parts.push(crate::files::human_size(self.size_bytes));
        parts.join(" · ")
    }
}

#[derive(Deserialize)]
struct ProbeJson {
    #[serde(default)]
    streams: Vec<ProbeStream>,
    format: Option<ProbeFormat>,
}

#[derive(Deserialize)]
struct ProbeStream {
    codec_type: Option<String>,
    codec_name: Option<String>,
    width: Option<u32>,
    height: Option<u32>,
    avg_frame_rate: Option<String>,
    r_frame_rate: Option<String>,
    nb_frames: Option<String>,
    pix_fmt: Option<String>,
    channels: Option<u32>,
    sample_rate: Option<String>,
    duration: Option<String>,
    #[serde(default)]
    tags: serde_json::Value,
    #[serde(default)]
    side_data_list: Vec<serde_json::Value>,
    #[serde(default)]
    disposition: serde_json::Value,
}

#[derive(Deserialize)]
struct ProbeFormat {
    format_name: Option<String>,
    duration: Option<String>,
    size: Option<String>,
}

fn parse_rate(r: &Option<String>) -> f64 {
    let Some(r) = r else { return 0.0 };
    let mut it = r.split('/');
    let n: f64 = it.next().and_then(|x| x.parse().ok()).unwrap_or(0.0);
    let d: f64 = it.next().and_then(|x| x.parse().ok()).unwrap_or(1.0);
    if d == 0.0 { 0.0 } else { n / d }
}

fn num(s: &Option<String>) -> Option<f64> {
    s.as_ref().and_then(|x| x.parse::<f64>().ok())
}

fn rotation(st: &ProbeStream) -> i64 {
    if let Some(r) = st.tags.get("rotate").and_then(|v| v.as_str()).and_then(|v| v.parse::<i64>().ok()) {
        return r;
    }
    for sd in &st.side_data_list {
        if let Some(r) = sd.get("rotation").and_then(|v| v.as_i64()) {
            return r;
        }
    }
    0
}

/// Analiza un archivo multimedia. Devuelve un error comprensible si está dañado.
pub fn probe(tools: &Tools, path: &Path) -> Result<MediaInfo> {
    let meta = std::fs::metadata(path)
        .map_err(|e| EngineError::with_detail("No se puede abrir el archivo.", e.to_string()))?;
    if meta.len() == 0 {
        return Err(EngineError::new("El archivo está vacío."));
    }
    let out = tools
        .command_ffprobe()
        .args(["-v", "error", "-print_format", "json", "-show_format", "-show_streams"])
        .arg(path)
        .output()?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        return Err(EngineError::with_detail(
            "El archivo está dañado o no es un formato multimedia compatible.",
            tail_lines(&err, 3),
        ));
    }
    let json: ProbeJson = serde_json::from_slice(&out.stdout)
        .map_err(|e| EngineError::with_detail("No se pudo interpretar el análisis del archivo.", e.to_string()))?;
    let format = json.format.unwrap_or(ProbeFormat { format_name: None, duration: None, size: None });
    let format_name = format.format_name.clone().unwrap_or_default();
    let mut duration = num(&format.duration).unwrap_or(0.0);
    let size_bytes = num(&format.size).map(|v| v as u64).unwrap_or(meta.len());

    let mut video = None;
    let mut audio = None;
    for st in &json.streams {
        match st.codec_type.as_deref() {
            Some("video") if video.is_none() => {
                // Las carátulas (attached_pic) de un MP3 no cuentan como video.
                let attached = st.disposition.get("attached_pic").and_then(|v| v.as_i64()).unwrap_or(0) == 1;
                if attached {
                    continue;
                }
                let (mut w, mut h) = (st.width.unwrap_or(0), st.height.unwrap_or(0));
                if rotation(st).abs() % 180 == 90 {
                    std::mem::swap(&mut w, &mut h);
                }
                let mut fps = parse_rate(&st.avg_frame_rate);
                if fps <= 0.0 || fps > 240.0 {
                    fps = parse_rate(&st.r_frame_rate);
                }
                video = Some(VideoStream {
                    codec: st.codec_name.clone().unwrap_or_default(),
                    width: w,
                    height: h,
                    fps,
                    frames: st.nb_frames.as_ref().and_then(|n| n.parse().ok()),
                    pix_fmt: st.pix_fmt.clone().unwrap_or_default(),
                });
            }
            Some("audio") if audio.is_none() => {
                audio = Some(AudioStream {
                    codec: st.codec_name.clone().unwrap_or_default(),
                    channels: st.channels.unwrap_or(0),
                    sample_rate: st.sample_rate.as_ref().and_then(|s| s.parse().ok()).unwrap_or(0),
                    duration: num(&st.duration).unwrap_or(duration),
                });
            }
            _ => {}
        }
    }
    if video.is_none() && audio.is_none() {
        return Err(EngineError::new("El archivo no contiene video, imagen ni audio."));
    }

    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
    let mut frame_delays_ms = vec![];
    let mut loop_count = None;
    let is_gif = format_name.contains("gif") || ext == "gif";
    let kind = if is_gif {
        MediaKind::Gif
    } else if video.is_none() {
        MediaKind::Audio
    } else if format_name.contains("image2")
        || format_name.contains("_pipe")
        || matches!(ext.as_str(), "png" | "jpg" | "jpeg" | "webp" | "bmp")
    {
        MediaKind::Image
    } else {
        MediaKind::Video
    };

    if is_gif {
        let bytes = std::fs::read(path)?;
        let g = container::gif_info(&bytes)
            .ok_or_else(|| EngineError::new("El GIF está dañado o incompleto."))?;
        duration = g.delays_ms.iter().map(|d| *d as f64).sum::<f64>() / 1000.0;
        if let Some(v) = video.as_mut() {
            v.frames = Some(g.delays_ms.len() as u64);
            if duration > 0.0 {
                v.fps = g.delays_ms.len() as f64 / duration;
            }
            v.width = g.width as u32;
            v.height = g.height as u32;
        }
        frame_delays_ms = g.delays_ms;
        loop_count = g.loop_count;
    } else if ext == "webp" {
        if let Ok(bytes) = std::fs::read(path) {
            if let Some(w) = container::webp_info(&bytes) {
                if w.animated {
                    frame_delays_ms = w.frame_durations_ms.clone();
                    loop_count = Some(w.loop_count);
                    duration = w.total_ms() as f64 / 1000.0;
                }
                if let Some(v) = video.as_mut() {
                    if v.width == 0 {
                        v.width = w.width;
                        v.height = w.height;
                    }
                }
            }
        }
    }

    Ok(MediaInfo {
        path: path.to_path_buf(),
        kind,
        format_name,
        duration,
        size_bytes,
        video,
        audio,
        frame_delays_ms,
        loop_count,
    })
}
