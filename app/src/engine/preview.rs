//! Vistas previas: aplica la misma edición que la exportación pero a tamaño reducido, y
//! devuelve fotogramas RGBA listos para mostrar en la interfaz.

use super::export::{build_preview_animator, media_visual_filter, ExportRequest, Profile, Visual};
use super::job::{run_ffmpeg_capture, Args, JobControl};
use super::probe::{MediaInfo, MediaKind};
use super::{EngineError, Result, Tools};
use std::path::Path;

/// Límite de fotogramas de una vista previa (memoria acotada).
pub const MAX_PREVIEW_FRAMES: usize = 300;

#[derive(Debug, Clone, Default)]
pub struct PreviewClip {
    pub w: u32,
    pub h: u32,
    /// Fotogramas RGBA.
    pub frames: Vec<Vec<u8>>,
    /// Duración de cada fotograma en segundos.
    pub delays: Vec<f32>,
    /// El lienzo tiene transparencia (se muestra sobre cuadrícula).
    pub alpha: bool,
}

impl PreviewClip {
    pub fn duration(&self) -> f32 {
        self.delays.iter().sum()
    }
    /// Fotograma visible en el instante `t` (segundos, en bucle).
    pub fn index_at(&self, t: f32) -> usize {
        let d = self.duration();
        if self.frames.is_empty() || d <= 0.0 {
            return 0;
        }
        let mut t = t % d;
        for (i, dl) in self.delays.iter().enumerate() {
            if t < *dl {
                return i;
            }
            t -= dl;
        }
        self.frames.len() - 1
    }
}

fn fit_small(w: u32, h: u32, max_side: u32) -> (u32, u32) {
    let s = (max_side as f64 / w.max(h).max(1) as f64).min(1.0);
    let ew = ((w as f64 * s).round() as u32).max(2);
    let eh = ((h as f64 * s).round() as u32).max(2);
    (ew + (ew & 1), eh + (eh & 1))
}

/// Vista previa del resultado del perfil elegido.
pub fn preview(tools: &Tools, req: &ExportRequest, max_side: u32, ctl: &JobControl) -> Result<PreviewClip> {
    let (cw, ch) = req.canvas();
    let canvas = fit_small(cw, ch, max_side);
    let alpha = matches!(req.profile, Profile::StickerWebp | Profile::Gif);
    let mut total = req.visual_duration();
    if req.profile == Profile::StickerWebp {
        total = total.min(crate::whatsapp::STICKER_MAX_DURATION_S);
    }
    match &req.visual {
        Visual::Media(m) => {
            let passthrough = req.passthrough_timing();
            let mut fps = req.default_fps().min(15.0);
            if total * fps > MAX_PREVIEW_FRAMES as f64 {
                fps = (MAX_PREVIEW_FRAMES as f64 / total).max(1.0);
            }
            let mut args = Args::new();
            if m.kind != MediaKind::Gif {
                let (s, d) = req.edit.segment(m.duration);
                if s > 0.0 {
                    args.kv("-ss", format!("{s:.3}"));
                }
                args.kv("-t", format!("{d:.3}"));
            }
            args.a("-i").a(m.path.as_os_str());
            let use_fps = if passthrough && m.frame_delays_ms.len() <= MAX_PREVIEW_FRAMES { None } else { Some(fps) };
            let vf = media_visual_filter(req, m, canvas, use_fps, true);
            args.kv("-vf", format!("{vf},format=rgba"));
            if use_fps.is_none() {
                args.kv("-fps_mode", "passthrough");
            }
            args.a("-an")
                .kv("-t", format!("{total:.3}"))
                .kv("-frames:v", MAX_PREVIEW_FRAMES.to_string())
                .kv("-f", "rawvideo")
                .kv("-pix_fmt", "rgba")
                .a("pipe:1");
            let data = run_ffmpeg_capture(tools, &args.0, Some(ctl))?;
            let fsize = (canvas.0 * canvas.1 * 4) as usize;
            let frames: Vec<Vec<u8>> = data.chunks_exact(fsize).map(|c| c.to_vec()).collect();
            if frames.is_empty() {
                return Err(EngineError::new("No se obtuvieron fotogramas: revisa el recorte de inicio y final."));
            }
            let delays = match use_fps {
                Some(f) => vec![1.0 / f as f32; frames.len()],
                None => {
                    let (s, _) = req.edit.segment(m.duration);
                    // Retardos originales desde el inicio del recorte.
                    let mut acc = 0.0;
                    let mut out = vec![];
                    for d in &m.frame_delays_ms {
                        let ds = *d as f64 / 1000.0;
                        if acc + ds > s + 1e-6 {
                            out.push(ds as f32);
                        }
                        acc += ds;
                    }
                    out.resize(frames.len(), 0.1);
                    out
                }
            };
            Ok(PreviewClip { w: canvas.0, h: canvas.1, frames, delays, alpha })
        }
        Visual::Image { path, .. } => {
            let img = super::export::load_image(path)?;
            let mut fps = 15.0f64;
            if total * fps > MAX_PREVIEW_FRAMES as f64 {
                fps = MAX_PREVIEW_FRAMES as f64 / total;
            }
            let bg = if alpha { None } else { Some(req.edit.background) };
            let animator = build_preview_animator(tools, req, &img, canvas, fps, bg, ctl);
            let n = ((total * fps).round() as usize).clamp(1, MAX_PREVIEW_FRAMES);
            let mut frames = Vec::with_capacity(n);
            for i in 0..n {
                ctl.check()?;
                frames.push(animator.render(i));
            }
            Ok(PreviewClip { w: canvas.0, h: canvas.1, frames, delays: vec![1.0 / fps as f32; n], alpha })
        }
    }
}

/// Miniaturas repartidas a lo largo de un video/GIF para la línea de tiempo.
pub fn thumbnails(tools: &Tools, media: &MediaInfo, count: usize, height: u32) -> Result<PreviewClip> {
    let (w, h) = media.dims();
    if w == 0 || h == 0 {
        return Err(EngineError::new("Sin imagen"));
    }
    let tw = (((w as f64 / h as f64) * height as f64).round() as u32).max(2);
    let tw = tw + (tw & 1);
    let dur = media.duration.max(0.1);
    let mut args = Args::new();
    args.a("-i").a(media.path.as_os_str());
    args.kv("-vf", format!("fps={count}/{dur:.3},scale={tw}:{height}:flags=bilinear,format=rgba"))
        .kv("-frames:v", count.to_string())
        .a("-an")
        .kv("-f", "rawvideo")
        .a("pipe:1");
    let data = run_ffmpeg_capture(tools, &args.0, None)?;
    let fsize = (tw * height * 4) as usize;
    let frames: Vec<Vec<u8>> = data.chunks_exact(fsize).map(|c| c.to_vec()).collect();
    let n = frames.len();
    Ok(PreviewClip { w: tw, h: height, frames, delays: vec![1.0; n], alpha: false })
}

/// Decodifica un resultado (WebP, GIF o MP4) para verlo dentro de la aplicación.
pub fn decode_result(tools: &Tools, path: &Path, max_side: u32) -> Result<PreviewClip> {
    use image::AnimationDecoder;
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
    let frames_to_clip = |frames: Vec<image::Frame>| -> Result<PreviewClip> {
        let mut clip = PreviewClip { alpha: true, ..Default::default() };
        for f in frames.into_iter().take(MAX_PREVIEW_FRAMES) {
            let (n, d) = f.delay().numer_denom_ms();
            let delay = if d == 0 { 0.1 } else { n as f32 / d as f32 / 1000.0 };
            let buf = f.into_buffer();
            let (w, h) = buf.dimensions();
            let (tw, th) = fit_small(w, h, max_side);
            let small = image::imageops::resize(&buf, tw, th, image::imageops::FilterType::Triangle);
            clip.w = tw;
            clip.h = th;
            clip.frames.push(small.into_raw());
            clip.delays.push(delay.max(0.01));
        }
        if clip.frames.is_empty() {
            return Err(EngineError::new("El archivo no tiene fotogramas"));
        }
        Ok(clip)
    };
    let bytes = std::fs::read(path)?;
    match ext.as_str() {
        "webp" => {
            let dec = image::codecs::webp::WebPDecoder::new(std::io::Cursor::new(&bytes))
                .map_err(|e| EngineError::with_detail("WebP ilegible", e.to_string()))?;
            if dec.has_animation() {
                let frames = dec.into_frames().collect_frames().map_err(|e| EngineError::with_detail("WebP ilegible", e.to_string()))?;
                frames_to_clip(frames)
            } else {
                let img = image::load_from_memory(&bytes).map_err(|e| EngineError::with_detail("WebP ilegible", e.to_string()))?;
                frames_to_clip(vec![image::Frame::new(img.to_rgba8())])
            }
        }
        "gif" => {
            let dec = image::codecs::gif::GifDecoder::new(std::io::Cursor::new(&bytes))
                .map_err(|e| EngineError::with_detail("GIF ilegible", e.to_string()))?;
            let frames = dec.into_frames().collect_frames().map_err(|e| EngineError::with_detail("GIF ilegible", e.to_string()))?;
            frames_to_clip(frames)
        }
        _ => {
            let info = super::probe::probe(tools, path)?;
            let (w, h) = info.dims();
            if w == 0 {
                return Err(EngineError::new("Sin imagen"));
            }
            let (tw, th) = fit_small(w, h, max_side);
            let fps = 12.0f64.min((MAX_PREVIEW_FRAMES as f64 / info.duration.max(0.1)).max(1.0));
            let mut args = Args::new();
            args.a("-i").a(path.as_os_str());
            args.kv("-vf", format!("fps={fps:.3},scale={tw}:{th},format=rgba"))
                .kv("-frames:v", MAX_PREVIEW_FRAMES.to_string())
                .a("-an")
                .kv("-f", "rawvideo")
                .a("pipe:1");
            let data = run_ffmpeg_capture(tools, &args.0, None)?;
            let fsize = (tw * th * 4) as usize;
            let frames: Vec<Vec<u8>> = data.chunks_exact(fsize).map(|c| c.to_vec()).collect();
            let n = frames.len();
            Ok(PreviewClip { w: tw, h: th, frames, delays: vec![1.0 / fps as f32; n], alpha: false })
        }
    }
}
