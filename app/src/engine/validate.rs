//! Validación automática después de cada exportación: integridad, códecs, dimensiones,
//! duración, tamaño, pista de audio y compatibilidad con el perfil elegido.

use super::container::{gif_info, webp_info};
use super::export::Profile;
use super::job::{run_ffmpeg_capture, Args};
use super::probe::probe;
use super::Tools;
use crate::files::human_size;
use crate::whatsapp as wa;
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Status {
    Pass,
    Warn,
    Fail,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Check {
    pub label: String,
    pub status: Status,
    pub detail: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ValidationReport {
    pub checks: Vec<Check>,
    /// Información técnica del resultado (clave, valor).
    pub facts: Vec<(String, String)>,
}

impl ValidationReport {
    pub fn ok(&self) -> bool {
        self.checks.iter().all(|c| c.status != Status::Fail)
    }
    pub fn warnings(&self) -> usize {
        self.checks.iter().filter(|c| c.status == Status::Warn).count()
    }
    fn push(&mut self, label: &str, status: Status, detail: impl Into<String>) {
        self.checks.push(Check { label: label.into(), status, detail: detail.into() });
    }
    fn check(&mut self, label: &str, ok: bool, detail: impl Into<String>) {
        self.push(label, if ok { Status::Pass } else { Status::Fail }, detail);
    }
    fn fact(&mut self, k: &str, v: impl Into<String>) {
        self.facts.push((k.into(), v.into()));
    }
}

#[derive(Debug, Clone, Default)]
pub struct Expectations {
    /// Se espera (o no) una pista de audio.
    pub audio: Option<bool>,
    pub duration: Option<f64>,
    pub dims: Option<(u32, u32)>,
    /// El primer fotograma no muestra el sticker completo (entrada animada / fundido).
    pub first_frame_warning: bool,
}

pub fn validate(tools: &Tools, path: &Path, profile: Profile, expect: &Expectations) -> ValidationReport {
    let mut r = ValidationReport::default();
    let size = std::fs::metadata(path).map(|m| m.len()).unwrap_or(0);
    r.fact("Archivo", path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default());
    r.fact("Tamaño", human_size(size));
    r.check("El archivo existe y no está vacío", size > 0, human_size(size));
    if size == 0 {
        return r;
    }
    match profile {
        Profile::StickerWebp => validate_sticker(path, size, expect, &mut r),
        Profile::Gif => validate_gif(path, size, expect, &mut r),
        Profile::VideoMp4 => validate_mp4(tools, path, size, expect, &mut r),
        Profile::StickerSound => validate_sound(tools, path, size, &mut r),
    }
    r
}

fn validate_sticker(path: &Path, size: u64, expect: &Expectations, r: &mut ValidationReport) {
    let bytes = std::fs::read(path).unwrap_or_default();
    let Some(info) = webp_info(&bytes) else {
        r.check("Formato WebP", false, "El archivo no es un WebP válido");
        return;
    };
    r.check("Formato WebP", true, if info.animated { "WebP animado" } else { "WebP estático" });
    r.fact("Formato", if info.animated { "WebP animado" } else { "WebP estático" });
    r.fact("Dimensiones", format!("{}x{}", info.width, info.height));
    r.fact("Fotogramas", info.frames().to_string());
    r.fact("Duración", format!("{:.2} s", info.total_ms() as f64 / 1000.0));
    r.fact("Repeticiones", if info.loop_count == 0 { "Infinitas".to_string() } else { info.loop_count.to_string() });
    r.fact("Transparencia", if info.has_alpha { "Sí" } else { "No" });
    r.fact("Audio", "No (el formato WebP no tiene pistas de audio)");

    // Integridad: decodificar todos los fotogramas.
    let decoded = decode_all_webp(&bytes);
    match decoded {
        Ok(n) => r.check("Integridad (todos los fotogramas se leen)", true, format!("{n} fotogramas decodificados")),
        Err(e) => r.check("Integridad (todos los fotogramas se leen)", false, e),
    }
    r.check(
        "Dimensiones 512x512",
        info.width == wa::STICKER_SIZE && info.height == wa::STICKER_SIZE,
        format!("{}x{}", info.width, info.height),
    );
    let limit = if info.animated { wa::ANIMATED_STICKER_MAX_BYTES } else { wa::STATIC_STICKER_MAX_BYTES };
    r.check(
        &format!("Peso máximo {} KB", limit / 1024),
        size <= limit,
        human_size(size),
    );
    if info.animated {
        let total = info.total_ms() as f64 / 1000.0;
        r.check("Duración máxima 10 s", total <= wa::STICKER_MAX_DURATION_S + 0.01, format!("{total:.2} s"));
        let min = info.frame_durations_ms.iter().copied().min().unwrap_or(0);
        r.check("Fotogramas de al menos 8 ms", min >= wa::STICKER_MIN_FRAME_MS, format!("mínimo {min} ms"));
        if let Some(d) = expect.duration {
            let ok = (total - d).abs() <= 0.25 + d * 0.05;
            r.push("Duración esperada", if ok { Status::Pass } else { Status::Warn }, format!("{total:.2} s de {d:.2} s"));
        }
    }
    r.check("Sin pista de audio", true, "Correcto: un sticker WebP no lleva sonido");
    if expect.first_frame_warning {
        r.push(
            "Primer fotograma completo",
            Status::Warn,
            "La animación empieza vacía o transparente; WhatsApp se detiene en el primer fotograma. Considera quitar la entrada o el fundido inicial.",
        );
    }
    let foreign: Vec<&String> = info.extra_chunks.iter().filter(|c| c.as_str() != "ANIM").collect();
    if !foreign.is_empty() {
        r.push("Sin metadatos extra", Status::Warn, format!("Bloques: {:?}", foreign));
    }
}

fn decode_all_webp(bytes: &[u8]) -> Result<usize, String> {
    use image::AnimationDecoder;
    let dec = image::codecs::webp::WebPDecoder::new(std::io::Cursor::new(bytes)).map_err(|e| e.to_string())?;
    if !dec.has_animation() {
        return Ok(1);
    }
    let mut n = 0;
    for f in dec.into_frames() {
        f.map_err(|e| e.to_string())?;
        n += 1;
    }
    Ok(n)
}

fn validate_gif(path: &Path, size: u64, expect: &Expectations, r: &mut ValidationReport) {
    let bytes = std::fs::read(path).unwrap_or_default();
    let Some(g) = gif_info(&bytes) else {
        r.check("Formato GIF", false, "El archivo no es un GIF válido");
        return;
    };
    let total: f64 = g.delays_ms.iter().map(|d| *d as f64).sum::<f64>() / 1000.0;
    r.check("Formato GIF", true, format!("{} fotogramas", g.delays_ms.len()));
    r.fact("Formato", "GIF animado");
    r.fact("Dimensiones", format!("{}x{}", g.width, g.height));
    r.fact("Fotogramas", g.delays_ms.len().to_string());
    r.fact("Duración", format!("{total:.2} s"));
    r.fact("Repeticiones", match g.loop_count { Some(0) => "Infinitas".into(), Some(n) => format!("{}", n as u32 + 1), None => "1".into() });
    r.fact("Audio", "No (el formato GIF no tiene audio)");
    let decoded = {
        use image::AnimationDecoder;
        image::codecs::gif::GifDecoder::new(std::io::Cursor::new(&bytes))
            .map_err(|e| e.to_string())
            .and_then(|d| d.into_frames().collect_frames().map_err(|e| e.to_string()))
    };
    match decoded {
        Ok(f) => r.check("Integridad (todos los fotogramas se leen)", true, format!("{} fotogramas", f.len())),
        Err(e) => r.check("Integridad (todos los fotogramas se leen)", false, e),
    }
    if let Some(d) = expect.duration {
        let ok = (total - d).abs() <= 0.3 + d * 0.06;
        r.push("Duración esperada", if ok { Status::Pass } else { Status::Warn }, format!("{total:.2} s de {d:.2} s"));
    }
    let warn = size > 8 * 1024 * 1024;
    r.push("Peso razonable", if warn { Status::Warn } else { Status::Pass }, human_size(size));
}

fn decode_test(tools: &Tools, path: &Path) -> Result<(), String> {
    let mut a = Args::new();
    a.kv("-v", "error").a("-i").a(path.as_os_str()).kv("-f", "null").a("-");
    run_ffmpeg_capture(tools, &a.0, None).map(|_| ()).map_err(|e| e.to_string())
}

fn validate_mp4(tools: &Tools, path: &Path, size: u64, expect: &Expectations, r: &mut ValidationReport) {
    let info = match probe(tools, path) {
        Ok(i) => i,
        Err(e) => {
            r.check("Archivo legible", false, e.to_string());
            return;
        }
    };
    r.check("Contenedor MP4", info.format_name.contains("mp4"), info.format_name.clone());
    match decode_test(tools, path) {
        Ok(()) => r.check("Integridad (se decodifica completo)", true, "Sin errores"),
        Err(e) => r.check("Integridad (se decodifica completo)", false, e),
    }
    r.fact("Formato", "MP4");
    r.fact("Duración", format!("{:.2} s", info.duration));
    if let Some(v) = &info.video {
        r.fact("Video", format!("{} {}x{} {:.0} fps {}", v.codec, v.width, v.height, v.fps, v.pix_fmt));
        r.check("Códec de video H.264", v.codec == "h264", v.codec.clone());
        r.check("Píxeles yuv420p (compatibilidad móvil)", v.pix_fmt == "yuv420p", v.pix_fmt.clone());
        r.check("Dimensiones pares", v.width % 2 == 0 && v.height % 2 == 0, format!("{}x{}", v.width, v.height));
        if let Some((w, h)) = expect.dims {
            r.check("Dimensiones elegidas", v.width == w && v.height == h, format!("{}x{} (esperado {w}x{h})", v.width, v.height));
        }
    } else {
        r.check("Pista de video", false, "No hay video");
    }
    match (&info.audio, expect.audio) {
        (Some(a), Some(true)) | (Some(a), None) => {
            r.fact("Audio", format!("{} {} ch {} Hz", a.codec, a.channels, a.sample_rate));
            r.check("Pista de audio presente", true, "Se conservó el audio");
            r.check("Códec de audio AAC", a.codec == "aac", a.codec.clone());
            let drift = (a.duration - info.duration).abs();
            r.push(
                "Sincronía audio / video",
                if drift <= 0.25 { Status::Pass } else { Status::Warn },
                format!("Diferencia de duración {:.2} s", drift),
            );
        }
        (None, Some(true)) => {
            r.fact("Audio", "No");
            r.check("Pista de audio presente", false, "Se esperaba audio y no está");
        }
        (Some(_), Some(false)) => {
            r.check("Sin audio (desactivado)", false, "Se esperaba un video sin audio");
        }
        (None, _) => {
            r.fact("Audio", "No");
            r.push("Pista de audio", Status::Warn, "El video no tiene sonido (origen sin audio o desactivado)");
        }
    }
    if let Some(d) = expect.duration {
        let ok = (info.duration - d).abs() <= 0.3 + d * 0.03;
        r.push("Duración esperada", if ok { Status::Pass } else { Status::Warn }, format!("{:.2} s de {d:.2} s", info.duration));
    }
    r.push(
        "Peso recomendado para enviar (≤ 16 MB)",
        if size <= wa::VIDEO_RECOMMENDED_MAX_BYTES { Status::Pass } else { Status::Warn },
        human_size(size),
    );
}

fn validate_sound(tools: &Tools, path: &Path, size: u64, r: &mut ValidationReport) {
    let info = match probe(tools, path) {
        Ok(i) => i,
        Err(e) => {
            r.check("Archivo legible", false, e.to_string());
            return;
        }
    };
    let ext_ok = path.extension().and_then(|e| e.to_str()).map(|e| e.eq_ignore_ascii_case("opus")).unwrap_or(false);
    r.check("Extensión .opus", ext_ok, path.extension().map(|e| e.to_string_lossy().to_string()).unwrap_or_default());
    r.check("Contenedor Ogg", info.format_name.contains("ogg"), info.format_name.clone());
    match &info.audio {
        Some(a) => {
            r.fact("Audio", format!("{} {} ch {} Hz", a.codec, a.channels, a.sample_rate));
            r.check("Códec Opus", a.codec == "opus", a.codec.clone());
            r.push("Mono (recomendado)", if a.channels == 1 { Status::Pass } else { Status::Warn }, format!("{} canal(es)", a.channels));
        }
        None => r.check("Pista de audio", false, "No hay audio"),
    }
    r.fact("Duración", format!("{:.2} s", info.duration));
    r.check("Duración máxima 10 s", info.duration <= wa::SOUND_MAX_DURATION_S + 0.05, format!("{:.2} s", info.duration));
    r.check("Peso máximo 1 MB", size <= wa::SOUND_MAX_BYTES, human_size(size));
    r.push(
        "Peso recomendado ≤ 100 KB",
        if size <= wa::SOUND_RECOMMENDED_BYTES { Status::Pass } else { Status::Warn },
        human_size(size),
    );
    let name_len = path.file_name().map(|n| n.to_string_lossy().chars().count()).unwrap_or(0);
    r.check("Nombre de hasta 128 caracteres", name_len <= wa::SOUND_MAX_NAME_LEN, format!("{name_len} caracteres"));
    match decode_test(tools, path) {
        Ok(()) => r.check("Integridad (se decodifica completo)", true, "Sin errores"),
        Err(e) => r.check("Integridad (se decodifica completo)", false, e),
    }
}
