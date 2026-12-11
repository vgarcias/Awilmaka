//! Exportación con perfiles independientes:
//!
//! | Perfil            | Uso                         | Audio |
//! |-------------------|-----------------------------|-------|
//! | `StickerWebp`     | Sticker animado de WhatsApp | No    |
//! | `VideoMp4`        | Video H.264/AAC para chat   | Sí    |
//! | `Gif`             | Animación general           | No    |
//! | `StickerSound`    | Sonido aparte para paquetes | Sí    |
//!
//! Cada exportación escribe primero un archivo temporal en la carpeta de destino, nunca
//! sobrescribe sin autorización y se valida automáticamente al terminar.

use super::animate::{envelope_from_pcm, AnimSettings, Animator};
use super::edit::{atempo_chain, geometry_filter, EditSettings};
use super::job::{run_ffmpeg, run_ffmpeg_capture, run_ffmpeg_with_frames, Args, JobControl, Span};
use super::probe::{MediaInfo, MediaKind};
use super::validate::{validate, Expectations, ValidationReport};
use super::{EngineError, Result, Tools};
use crate::whatsapp as wa;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Profile {
    StickerWebp,
    VideoMp4,
    Gif,
    StickerSound,
}

impl Profile {
    pub const ALL: [Profile; 4] = [Profile::StickerWebp, Profile::VideoMp4, Profile::Gif, Profile::StickerSound];
    pub fn label(self) -> &'static str {
        match self {
            Profile::StickerWebp => "Sticker animado",
            Profile::VideoMp4 => "Video con audio",
            Profile::Gif => "GIF animado",
            Profile::StickerSound => "Sonido de sticker",
        }
    }
    pub fn format_label(self) -> &'static str {
        match self {
            Profile::StickerWebp => "WebP animado · 512x512 · sin audio",
            Profile::VideoMp4 => "MP4 · H.264 + AAC · con audio",
            Profile::Gif => "GIF · sin audio",
            Profile::StickerSound => "Opus (.opus) · mono · para paquetes",
        }
    }
    pub fn usage(self) -> &'static str {
        match self {
            Profile::StickerWebp => "Para paquetes de stickers de WhatsApp. El WebP no puede llevar sonido.",
            Profile::VideoMp4 => "Para enviar como video en un chat. Conserva el audio. No es un sticker.",
            Profile::Gif => "Animación general para otras apps. No lleva audio.",
            Profile::StickerSound => "Archivo aparte que suena al tocar el sticker en un paquete (WhatsApp Android 2.26.48.10+).",
        }
    }
    pub fn extension(self) -> &'static str {
        match self {
            Profile::StickerWebp => "webp",
            Profile::VideoMp4 => "mp4",
            Profile::Gif => "gif",
            Profile::StickerSound => "opus",
        }
    }
    pub fn carries_audio(self) -> bool {
        matches!(self, Profile::VideoMp4 | Profile::StickerSound)
    }
    pub fn suffix(self) -> &'static str {
        match self {
            Profile::StickerWebp => "_sticker",
            Profile::VideoMp4 => "_video",
            Profile::Gif => "_anim",
            Profile::StickerSound => "_sonido",
        }
    }
}

#[derive(Debug, Clone)]
pub enum Visual {
    /// Video o GIF analizado.
    Media(MediaInfo),
    /// Imagen estática que se anima.
    Image { path: PathBuf, anim: AnimSettings },
}

#[derive(Debug, Clone)]
pub struct ExportRequest {
    pub visual: Visual,
    /// Audio externo (imagen + audio, o audio añadido a un GIF/video).
    /// Si es `None` se usa el audio propio del video.
    pub audio: Option<MediaInfo>,
    pub edit: EditSettings,
    pub profile: Profile,
    pub output: PathBuf,
    /// Autorización explícita para reemplazar un archivo existente.
    pub overwrite: bool,
}

#[derive(Debug, Clone)]
pub struct ExportResult {
    pub output: PathBuf,
    pub profile: Profile,
    pub size_bytes: u64,
    pub notes: Vec<String>,
    pub report: ValidationReport,
}

/// Origen del audio que se usará (ruta, inicio, duración, aplicar velocidad).
#[derive(Debug, Clone)]
pub struct AudioPlan {
    pub path: PathBuf,
    pub start: f64,
    pub dur: f64,
    pub speed: f64,
}

impl ExportRequest {
    pub fn is_image(&self) -> bool {
        matches!(self.visual, Visual::Image { .. })
    }

    /// Duración de una reproducción del contenido visual (sin repeticiones).
    pub fn visual_duration(&self) -> f64 {
        match &self.visual {
            Visual::Media(m) => self.edit.out_duration(m.duration),
            Visual::Image { .. } => match (&self.audio, self.edit.audio_enabled) {
                (Some(a), _) => self.edit.segment(a.duration).1,
                _ => self.edit.duration.clamp(0.2, 600.0),
            },
        }
    }

    /// Audio que se conservará en formatos que lo admiten.
    pub fn audio_plan(&self) -> Option<AudioPlan> {
        if !self.edit.audio_enabled {
            return None;
        }
        match (&self.visual, &self.audio) {
            (Visual::Image { .. }, Some(a)) => {
                let (start, dur) = self.edit.segment(a.duration);
                Some(AudioPlan { path: a.path.clone(), start, dur, speed: 1.0 })
            }
            (Visual::Media(_), Some(a)) => {
                Some(AudioPlan { path: a.path.clone(), start: 0.0, dur: a.duration, speed: 1.0 })
            }
            (Visual::Media(m), None) if m.has_audio() => {
                let (start, dur) = self.edit.segment(m.duration);
                Some(AudioPlan { path: m.path.clone(), start, dur, speed: self.edit.speed })
            }
            _ => None,
        }
    }

    /// El origen tiene audio que el sticker WebP/GIF no podrá conservar.
    pub fn source_has_audio(&self) -> bool {
        self.audio.is_some()
            || matches!(&self.visual, Visual::Media(m) if m.has_audio())
    }

    fn src_dims(&self) -> (u32, u32) {
        match &self.visual {
            Visual::Media(m) => m.dims(),
            Visual::Image { path, .. } => image::image_dimensions(path).unwrap_or((1024, 1024)),
        }
    }

    fn src_fps(&self) -> f64 {
        match &self.visual {
            Visual::Media(m) => m.video.as_ref().map(|v| v.fps).filter(|f| *f > 0.0).unwrap_or(30.0),
            Visual::Image { .. } => 30.0,
        }
    }

    /// Lienzo de salida del perfil.
    pub fn canvas(&self) -> (u32, u32) {
        let (w, h) = self.src_dims();
        match self.profile {
            Profile::StickerWebp => (wa::STICKER_SIZE, wa::STICKER_SIZE),
            Profile::Gif => {
                let mut e = self.edit.clone();
                e.max_side = e.max_side.min(640);
                e.canvas(w, h, self.is_image())
            }
            _ => self.edit.canvas(w, h, self.is_image()),
        }
    }

    pub fn default_fps(&self) -> f64 {
        let src = self.src_fps();
        let user = self.edit.fps;
        match self.profile {
            Profile::StickerWebp => if user > 0.0 { user.min(30.0) } else { 15.0f64.min(src.max(1.0)) },
            Profile::Gif => if user > 0.0 { user.min(30.0) } else { 15.0f64.min(src.max(1.0)) },
            _ => if user > 0.0 { user.min(60.0) } else { src.clamp(10.0, 30.0) },
        }
    }

    /// Los tiempos originales de un GIF se pueden mantener tal cual.
    pub fn passthrough_timing(&self) -> bool {
        matches!(&self.visual, Visual::Media(m) if m.kind == MediaKind::Gif)
            && self.edit.keep_timing
            && (self.edit.speed - 1.0).abs() < 1e-6
            && self.edit.fps <= 0.0
    }
}

/// Construye la cadena de filtros visual para una entrada de video/GIF.
/// `fps = None` conserva los tiempos originales.
pub fn media_visual_filter(
    req: &ExportRequest,
    media: &MediaInfo,
    canvas: (u32, u32),
    fps: Option<f64>,
    alpha: bool,
) -> String {
    let mut parts: Vec<String> = vec![];
    if media.kind == MediaKind::Gif {
        let (s, d) = req.edit.segment(media.duration);
        if s > 0.0 || d + 1e-3 < media.duration {
            parts.push(format!("trim=start={s:.3}:duration={d:.3}"));
            parts.push("setpts=PTS-STARTPTS".into());
        }
    }
    let speed = req.edit.speed.clamp(0.25, 4.0);
    if (speed - 1.0).abs() > 1e-6 {
        parts.push(format!("setpts=PTS/{speed:.5}"));
    }
    if let Some(f) = fps {
        parts.push(format!("fps={f:.3}"));
    }
    parts.push(geometry_filter(req.edit.fit, canvas.0, canvas.1, alpha, req.edit.background));
    parts.join(",")
}

/// Argumentos de entrada visual (video con recorte rápido en la entrada).
fn media_input(args: &mut Args, req: &ExportRequest, media: &MediaInfo, loop_input: bool) {
    if media.kind != MediaKind::Gif {
        let (s, d) = req.edit.segment(media.duration);
        if s > 0.0 {
            args.kv("-ss", format!("{s:.3}"));
        }
        args.kv("-t", format!("{d:.3}"));
    }
    if loop_input && media.kind == MediaKind::Gif {
        args.kv("-ignore_loop", "1");
    }
    args.a("-i").a(media.path.as_os_str());
}

fn audio_filter(plan: &AudioPlan, edit: &EditSettings, repeats: u32, fade: Option<(bool, bool, f64)>) -> String {
    let mut parts = atempo_chain(plan.speed);
    parts.push(format!("volume={:.3}", edit.volume.clamp(0.0, 2.0)));
    parts.push("aresample=48000".into());
    if let Some((fin, fout, total)) = fade {
        if fin {
            parts.push("afade=t=in:d=0.5".into());
        }
        if fout && total > 1.0 {
            parts.push(format!("afade=t=out:st={:.3}:d=0.5", total - 0.5));
        }
    }
    if repeats > 1 {
        let samples = ((plan.dur / plan.speed.max(0.01)) * 48000.0).ceil() as u64 + 1;
        parts.push(format!("aloop=loop={}:size={samples}", repeats - 1));
    }
    parts.join(",")
}

fn audio_input(args: &mut Args, plan: &AudioPlan) {
    if plan.start > 0.0 {
        args.kv("-ss", format!("{:.3}", plan.start));
    }
    args.kv("-t", format!("{:.3}", plan.dur));
    args.a("-i").a(plan.path.as_os_str());
}

fn webp_codec(tools: &Tools) -> Result<&'static str> {
    if tools.has_encoder("libwebp_anim") {
        Ok("libwebp_anim")
    } else if tools.has_encoder("libwebp") {
        Ok("libwebp")
    } else {
        Err(EngineError::new("Tu FFmpeg no incluye libwebp: no puede crear stickers WebP. Instala una versión completa de FFmpeg."))
    }
}

fn h264_args(tools: &Tools, args: &mut Args, edit: &EditSettings, canvas: (u32, u32)) -> Result<String> {
    let enc = tools
        .h264_encoder()
        .ok_or_else(|| EngineError::new("Tu FFmpeg no incluye un codificador H.264. Instala una versión completa de FFmpeg."))?;
    args.kv("-c:v", enc);
    if enc == "libx264" {
        args.kv("-preset", "medium").kv("-crf", edit.quality.crf().to_string()).kv("-profile:v", "main");
    } else {
        let px = (canvas.0 * canvas.1) as f64;
        let factor = match edit.quality {
            super::edit::QualityPreset::Max => 6.0,
            super::edit::QualityPreset::Balanced => 4.0,
            super::edit::QualityPreset::Light => 2.5,
        };
        args.kv("-b:v", format!("{}k", (px * factor / 1000.0).round().max(300.0)));
    }
    args.kv("-pix_fmt", "yuv420p").kv("-movflags", "+faststart");
    Ok(enc.to_string())
}

fn gif_palette(vf: &str, quality: super::edit::QualityPreset) -> String {
    let colors = match quality {
        super::edit::QualityPreset::Max => 256,
        super::edit::QualityPreset::Balanced => 192,
        super::edit::QualityPreset::Light => 96,
    };
    format!(
        "{vf},split[a][b];[a]palettegen=max_colors={colors}:stats_mode=diff:reserve_transparent=1[p];[b][p]paletteuse=dither=bayer:bayer_scale=4:diff_mode=rectangle:alpha_threshold=128"
    )
}

/// Ruta temporal junto al destino (misma unidad: el renombrado final es atómico).
fn temp_path(output: &Path) -> PathBuf {
    let dir = output.parent().map(Path::to_path_buf).unwrap_or_default();
    let stem = output.file_stem().and_then(|s| s.to_str()).unwrap_or("salida");
    let ext = output.extension().and_then(|s| s.to_str()).unwrap_or("tmp");
    dir.join(format!(".{stem}.{}.awilmaka-tmp.{ext}", std::process::id()))
}

struct TempGuard(PathBuf);
impl Drop for TempGuard {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// Carga la envolvente de volumen del audio para sincronizar la animación.
pub fn audio_envelope(tools: &Tools, plan: &AudioPlan, fps: f64, frames: usize, ctl: Option<&JobControl>) -> Vec<f32> {
    let mut args = Args::new();
    audio_input(&mut args, plan);
    args.a("-vn");
    args.kv("-ac", "1").kv("-ar", "8000").kv("-f", "s16le").a("pipe:1");
    match run_ffmpeg_capture(tools, &args.0, ctl) {
        Ok(bytes) => {
            let pcm: Vec<i16> = bytes.chunks_exact(2).map(|c| i16::from_le_bytes([c[0], c[1]])).collect();
            envelope_from_pcm(&pcm, 8000, fps, frames)
        }
        Err(_) => vec![],
    }
}

/// Picos de audio para dibujar la forma de onda (0..1).
pub fn waveform(tools: &Tools, path: &Path, bins: usize) -> Vec<f32> {
    let mut args = Args::new();
    args.a("-i").a(path.as_os_str()).a("-vn").kv("-ac", "1").kv("-ar", "4000").kv("-f", "s16le").a("pipe:1");
    let Ok(bytes) = run_ffmpeg_capture(tools, &args.0, None) else { return vec![] };
    let pcm: Vec<i16> = bytes.chunks_exact(2).map(|c| i16::from_le_bytes([c[0], c[1]])).collect();
    if pcm.is_empty() {
        return vec![];
    }
    let per = (pcm.len() as f64 / bins as f64).max(1.0);
    let mut out: Vec<f32> = (0..bins)
        .map(|i| {
            let a = (i as f64 * per) as usize;
            let b = (((i + 1) as f64 * per) as usize).min(pcm.len());
            pcm.get(a..b).map(|s| s.iter().map(|v| v.unsigned_abs()).max().unwrap_or(0)).unwrap_or(0) as f32 / 32768.0
        })
        .collect();
    let max = out.iter().cloned().fold(0.0f32, f32::max);
    if max > 0.0 {
        out.iter_mut().for_each(|v| *v /= max);
    }
    out
}

pub fn load_image(path: &Path) -> Result<image::RgbaImage> {
    let img = image::open(path)
        .map_err(|e| EngineError::with_detail("No se pudo abrir la imagen (¿está dañada o es de otro formato?).", e.to_string()))?;
    Ok(img.to_rgba8())
}

fn build_animator(req: &ExportRequest, img: &image::RgbaImage, anim: &AnimSettings, canvas: (u32, u32), fps: f64, bg: Option<[u8; 3]>, tools: &Tools, ctl: &JobControl) -> Animator {
    let total = req.visual_duration();
    let frames = ((total * fps).round() as usize).max(1);
    let env = if anim.pulse {
        match req.audio.as_ref() {
            Some(a) => {
                let (start, dur) = req.edit.segment(a.duration);
                let plan = AudioPlan { path: a.path.clone(), start, dur, speed: 1.0 };
                audio_envelope(tools, &plan, fps, frames, Some(ctl))
            }
            None => vec![],
        }
    } else {
        vec![]
    };
    Animator::new(img, canvas.0, canvas.1, req.edit.fit, anim.clone(), total, fps, env, bg)
}

fn raw_input(args: &mut Args, canvas: (u32, u32), fps: f64) {
    args.kv("-f", "rawvideo")
        .kv("-pix_fmt", "rgba")
        .kv("-s", format!("{}x{}", canvas.0, canvas.1))
        .kv("-framerate", format!("{fps:.3}"))
        .kv("-i", "pipe:0");
}

/// Exporta según el perfil y valida el resultado.
pub fn export(tools: &Tools, req: &ExportRequest, ctl: &JobControl) -> Result<ExportResult> {
    let out = &req.output;
    if out.as_os_str().is_empty() {
        return Err(EngineError::new("Falta el nombre del archivo de salida."));
    }
    if out.exists() && !req.overwrite {
        return Err(EngineError::new("Ya existe un archivo con ese nombre. Confirma si quieres reemplazarlo."));
    }
    if let Some(dir) = out.parent() {
        if !dir.as_os_str().is_empty() && !dir.exists() {
            std::fs::create_dir_all(dir)?;
        }
    }
    if let Visual::Media(m) = &req.visual {
        if m.video.is_none() {
            return Err(EngineError::new("El archivo no tiene imagen de video."));
        }
    }
    let tmp = temp_path(out);
    let guard = TempGuard(tmp.clone());
    let mut notes = vec![];
    let mut expect = Expectations::default();

    match req.profile {
        Profile::StickerWebp => export_sticker(tools, req, &tmp, ctl, &mut notes, &mut expect)?,
        Profile::VideoMp4 => export_mp4(tools, req, &tmp, ctl, &mut notes, &mut expect)?,
        Profile::Gif => export_gif(tools, req, &tmp, ctl, &mut notes, &mut expect)?,
        Profile::StickerSound => export_sound(tools, req, &tmp, ctl, &mut notes, &mut expect)?,
    }
    ctl.check()?;
    ctl.set(0.93, "Verificando el resultado…");
    if out.exists() {
        std::fs::remove_file(out)?;
    }
    std::fs::rename(&tmp, out)?;
    drop(guard);
    let report = validate(tools, out, req.profile, &expect);
    let size_bytes = std::fs::metadata(out).map(|m| m.len()).unwrap_or(0);
    ctl.set(1.0, "Listo");
    Ok(ExportResult { output: out.clone(), profile: req.profile, size_bytes, notes, report })
}

/// Intentos de calidad / fps para entrar en el límite de 500 KB de WhatsApp.
const LADDER: [(u32, f64); 10] = [
    (90, 20.0),
    (80, 20.0),
    (75, 15.0),
    (65, 15.0),
    (55, 15.0),
    (45, 12.0),
    (38, 12.0),
    (30, 10.0),
    (22, 10.0),
    (15, 8.0),
];

fn export_sticker(tools: &Tools, req: &ExportRequest, tmp: &Path, ctl: &JobControl, notes: &mut Vec<String>, expect: &mut Expectations) -> Result<()> {
    let codec = webp_codec(tools)?;
    let canvas = (wa::STICKER_SIZE, wa::STICKER_SIZE);
    let one = req.visual_duration();
    let total = one.min(wa::STICKER_MAX_DURATION_S);
    if one > wa::STICKER_MAX_DURATION_S + 1e-3 {
        notes.push(format!("Recortado a {} s (límite de WhatsApp para stickers).", wa::STICKER_MAX_DURATION_S));
    }
    if req.source_has_audio() {
        notes.push("El audio no se incluye: los stickers WebP no admiten sonido.".into());
    }
    let start = match req.edit.quality {
        super::edit::QualityPreset::Max => 0,
        super::edit::QualityPreset::Balanced => 2,
        super::edit::QualityPreset::Light => 4,
    };
    let fps_cap = req.default_fps();
    let mut attempts: Vec<(u32, Option<f64>)> = vec![];
    if req.passthrough_timing() {
        for (q, _) in LADDER.iter().skip(start).take(3) {
            attempts.push((*q, None));
        }
    }
    for (q, f) in LADDER.iter().skip(start) {
        let f = if req.edit.fps > 0.0 { f.min(fps_cap) } else { *f };
        let f = if matches!(req.visual, Visual::Media(_)) { f.min(req.src_fps().max(1.0)) } else { f };
        if !attempts.contains(&(*q, Some(f))) {
            attempts.push((*q, Some(f)));
        }
    }
    let loops = req.edit.loops.min(65535);
    let image = match &req.visual {
        Visual::Image { path, .. } => Some(load_image(path)?),
        _ => None,
    };
    let n = attempts.len();
    let mut last_size = 0;
    for (i, (q, fps)) in attempts.iter().enumerate() {
        ctl.check()?;
        let fps_txt = fps.map(|f| format!("{f:.0} fps")).unwrap_or_else(|| "tiempos originales".into());
        ctl.set(0.0, format!("Creando sticker (intento {} de {n}: calidad {q}, {fps_txt})…", i + 1));
        let span = Span(0.0, 0.9);
        let mut args = Args::new();
        let enc_tail = |args: &mut Args| {
            args.a("-an").kv("-c:v", codec).kv("-lossless", "0").kv("-q:v", q.to_string())
                .kv("-compression_level", "6").kv("-loop", loops.to_string())
                .kv("-t", format!("{total:.3}")).kv("-f", "webp").a("-y").a(tmp.as_os_str());
        };
        match (&req.visual, &image) {
            (Visual::Media(m), _) => {
                media_input(&mut args, req, m, false);
                let vf = media_visual_filter(req, m, canvas, *fps, true);
                args.kv("-vf", vf);
                if fps.is_none() {
                    args.kv("-fps_mode", "passthrough");
                }
                enc_tail(&mut args);
                run_ffmpeg(tools, &args.0, total, ctl, span)?;
            }
            (Visual::Image { anim, .. }, Some(img)) => {
                let f = fps.unwrap_or(15.0);
                let animator = build_animator(req, img, anim, canvas, f, None, tools, ctl);
                let frames = ((total * f).round() as usize).max(1);
                raw_input(&mut args, canvas, f);
                enc_tail(&mut args);
                run_ffmpeg_with_frames(tools, &args.0, frames, |k| animator.render(k), ctl, span)?;
                if anim.first_frame_incomplete() {
                    expect.first_frame_warning = true;
                }
            }
            _ => unreachable!(),
        }
        last_size = std::fs::metadata(tmp).map(|m| m.len()).unwrap_or(0);
        if last_size > 0 && last_size <= wa::ANIMATED_STICKER_MAX_BYTES {
            notes.push(format!("Calidad {q}, {fps_txt}, {} intento(s).", i + 1));
            expect.duration = Some(total);
            return Ok(());
        }
    }
    Err(EngineError::with_detail(
        "No fue posible dejar el sticker por debajo de 500 KB. Acorta la duración o usa el perfil Ligero.",
        format!("Último tamaño: {}", crate::files::human_size(last_size)),
    ))
}

fn export_mp4(tools: &Tools, req: &ExportRequest, tmp: &Path, ctl: &JobControl, notes: &mut Vec<String>, expect: &mut Expectations) -> Result<()> {
    let canvas = req.canvas();
    let fps = req.default_fps();
    let plan = req.audio_plan();
    let repeats = req.edit.loops.max(1);
    let one = req.visual_duration();
    let mut total = one * repeats as f64;
    let mut args = Args::new();
    let mut vf_tail = String::new();
    let external_audio_on_media = matches!(req.visual, Visual::Media(_)) && req.audio.is_some();
    if external_audio_on_media {
        if let Some(p) = &plan {
            // El video/GIF se repite hasta cubrir el audio añadido.
            total = p.dur;
            vf_tail = ",loop=loop=-1:size=32767:start=0".into();
            notes.push("La animación se repite durante todo el audio.".into());
        }
    } else if repeats > 1 {
        let frames = (one * fps).ceil() as u64 + 2;
        vf_tail = format!(",loop=loop={}:size={}:start=0", repeats - 1, frames.min(32767));
    }
    let image = match &req.visual {
        Visual::Image { path, .. } => Some(load_image(path)?),
        _ => None,
    };
    match &req.visual {
        Visual::Media(m) => {
            media_input(&mut args, req, m, false);
            if let Some(p) = &plan {
                if req.audio.is_some() {
                    audio_input(&mut args, p);
                }
            }
            let vf = media_visual_filter(req, m, canvas, Some(fps), false);
            args.kv("-vf", format!("{vf}{vf_tail},format=yuv420p"));
            args.kv("-map", "0:v:0");
            if let Some(p) = &plan {
                let ai = if req.audio.is_some() { "1:a:0" } else { "0:a:0" };
                args.kv("-map", ai);
                let r = if external_audio_on_media { 1 } else { repeats };
                args.kv("-af", audio_filter(p, &req.edit, r, None));
            }
        }
        Visual::Image { .. } => {
            raw_input(&mut args, canvas, fps);
            if let Some(p) = &plan {
                audio_input(&mut args, p);
            }
            args.kv("-map", "0:v:0");
            if !vf_tail.is_empty() {
                args.kv("-vf", vf_tail.trim_start_matches(','));
            }
            if let Some(p) = &plan {
                let (fin, fout) = match &req.visual {
                    Visual::Image { anim, .. } => (anim.fade_in, anim.fade_out),
                    _ => (false, false),
                };
                args.kv("-map", "1:a:0").kv("-af", audio_filter(p, &req.edit, repeats, Some((fin, fout, one))));
            }
        }
    }
    let enc = h264_args(tools, &mut args, &req.edit, canvas)?;
    if plan.is_some() {
        args.kv("-c:a", "aac").kv("-b:a", req.edit.quality.audio_bitrate()).kv("-ac", "2");
    } else {
        args.a("-an");
    }
    args.kv("-t", format!("{total:.3}")).kv("-f", "mp4").a("-y").a(tmp.as_os_str());
    ctl.set(0.0, "Creando video MP4 con audio…");
    let span = Span(0.0, 0.9);
    match (&req.visual, &image) {
        (Visual::Image { anim, .. }, Some(img)) => {
            let animator = build_animator(req, img, anim, canvas, fps, Some(req.edit.background), tools, ctl);
            let frames = ((one * fps).round() as usize).max(1);
            run_ffmpeg_with_frames(tools, &args.0, frames, |k| animator.render(k), ctl, span)?;
        }
        _ => run_ffmpeg(tools, &args.0, total, ctl, span)?,
    }
    notes.push(format!("{}x{} · {fps:.0} fps · {enc}", canvas.0, canvas.1));
    if plan.is_none() {
        notes.push("Sin pista de audio (el origen no tiene audio o se desactivó).".into());
    }
    expect.audio = Some(plan.is_some());
    expect.duration = Some(total);
    expect.dims = Some(canvas);
    Ok(())
}

fn export_gif(tools: &Tools, req: &ExportRequest, tmp: &Path, ctl: &JobControl, notes: &mut Vec<String>, expect: &mut Expectations) -> Result<()> {
    let canvas = req.canvas();
    let passthrough = req.passthrough_timing();
    let fps = req.default_fps();
    let total = req.visual_duration();
    // GIF: 0 = infinito, -1 = sin repetición, N = repeticiones extra.
    let gif_loop: i64 = match req.edit.loops {
        0 => 0,
        1 => -1,
        n => n as i64 - 1,
    };
    let mut args = Args::new();
    if req.source_has_audio() {
        notes.push("El GIF no admite audio: se exporta sin sonido.".into());
    }
    ctl.set(0.0, "Creando GIF…");
    let span = Span(0.0, 0.9);
    match &req.visual {
        Visual::Media(m) => {
            media_input(&mut args, req, m, false);
            let vf = media_visual_filter(req, m, canvas, if passthrough { None } else { Some(fps) }, true);
            args.kv("-vf", gif_palette(&vf, req.edit.quality));
            if passthrough {
                args.kv("-fps_mode", "passthrough");
            }
            args.a("-an").kv("-loop", gif_loop.to_string()).kv("-f", "gif").a("-y").a(tmp.as_os_str());
            run_ffmpeg(tools, &args.0, total, ctl, span)?;
        }
        Visual::Image { path, anim } => {
            let img = load_image(path)?;
            let animator = build_animator(req, &img, anim, canvas, fps, None, tools, ctl);
            raw_input(&mut args, canvas, fps);
            args.kv("-vf", gif_palette("format=rgba", req.edit.quality));
            args.kv("-loop", gif_loop.to_string()).kv("-f", "gif").a("-y").a(tmp.as_os_str());
            let frames = ((total * fps).round() as usize).max(1);
            run_ffmpeg_with_frames(tools, &args.0, frames, |k| animator.render(k), ctl, span)?;
        }
    }
    notes.push(format!(
        "{}x{} · {}",
        canvas.0,
        canvas.1,
        if passthrough { "tiempos originales".to_string() } else { format!("{fps:.0} fps") }
    ));
    expect.duration = Some(total);
    Ok(())
}

fn export_sound(tools: &Tools, req: &ExportRequest, tmp: &Path, ctl: &JobControl, notes: &mut Vec<String>, expect: &mut Expectations) -> Result<()> {
    let plan = req
        .audio_plan()
        .ok_or_else(|| EngineError::new("No hay audio para crear el sonido del sticker (el origen no tiene audio o está desactivado)."))?;
    let out_dur = (plan.dur / plan.speed.max(0.01)).min(wa::SOUND_MAX_DURATION_S);
    if plan.dur / plan.speed.max(0.01) > wa::SOUND_MAX_DURATION_S + 1e-3 {
        notes.push("Recortado a 10 s (límite de WhatsApp para sonidos de sticker).".into());
    }
    let name_len = req.output.file_name().map(|n| n.to_string_lossy().chars().count()).unwrap_or(0);
    if name_len > wa::SOUND_MAX_NAME_LEN {
        return Err(EngineError::new("El nombre del sonido supera los 128 caracteres que admite WhatsApp."));
    }
    let (codec, extra): (&str, &[&str]) = if tools.has_encoder("libopus") {
        ("libopus", &[])
    } else if tools.has_encoder("opus") {
        ("opus", &["-strict", "-2"])
    } else {
        return Err(EngineError::new("Tu FFmpeg no incluye el codificador Opus."));
    };
    let mut args = Args::new();
    audio_input(&mut args, &plan);
    let mut af = atempo_chain(plan.speed);
    af.push(format!("volume={:.3}", req.edit.volume.clamp(0.0, 2.0)));
    af.push("loudnorm".into());
    args.a("-vn").kv("-af", af.join(","))
        .kv("-ac", "1").kv("-ar", "48000").kv("-c:a", codec).kv("-b:a", "32k");
    for e in extra {
        args.a(*e);
    }
    args.kv("-map_metadata", "-1").kv("-t", format!("{out_dur:.3}")).kv("-f", "ogg").a("-y").a(tmp.as_os_str());
    ctl.set(0.0, "Creando sonido de sticker (.opus)…");
    run_ffmpeg(tools, &args.0, out_dur, ctl, Span(0.0, 0.9))?;
    notes.push("Opus mono 32 kbps, volumen normalizado. Se usa junto al sticker dentro de un paquete.".into());
    expect.audio = Some(true);
    expect.duration = Some(out_dur);
    Ok(())
}

/// Nombre sugerido: `<origen><sufijo>.<ext>` en la carpeta indicada, sin pisar archivos.
pub fn suggest_output(dir: &Path, source: &Path, profile: Profile) -> PathBuf {
    let stem = source.file_stem().and_then(|s| s.to_str()).unwrap_or("awilmaka");
    let clean: String = stem.chars().map(|c| if c.is_alphanumeric() || c == '-' || c == '_' { c } else { '_' }).collect();
    let clean: String = clean.chars().take(80).collect();
    let mut p = dir.join(format!("{clean}{}.{}", profile.suffix(), profile.extension()));
    let mut n = 2;
    while p.exists() {
        p = dir.join(format!("{clean}{}_{n}.{}", profile.suffix(), profile.extension()));
        n += 1;
    }
    p
}

/// Animador para vistas previas de imagen + audio.
pub fn build_preview_animator(
    tools: &Tools,
    req: &ExportRequest,
    img: &image::RgbaImage,
    canvas: (u32, u32),
    fps: f64,
    bg: Option<[u8; 3]>,
    ctl: &JobControl,
) -> Animator {
    let anim = match &req.visual {
        Visual::Image { anim, .. } => anim.clone(),
        _ => AnimSettings::default(),
    };
    build_animator(req, img, &anim, canvas, fps, bg, tools, ctl)
}
