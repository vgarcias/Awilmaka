//! Ajustes de edición compartidos por los tres módulos y construcción de filtros FFmpeg.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Fit {
    /// Encajar completo (márgenes transparentes en stickers, de color en video).
    Contain,
    /// Rellenar y recortar el centro.
    Cover,
    /// Estirar.
    Stretch,
}

impl Fit {
    pub const ALL: [Fit; 3] = [Fit::Contain, Fit::Cover, Fit::Stretch];
    pub fn label(self) -> &'static str {
        match self {
            Fit::Contain => "Encajar completo",
            Fit::Cover => "Rellenar y recortar",
            Fit::Stretch => "Estirar",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Aspect {
    Original,
    Square,
    Portrait916,
    Landscape169,
    Portrait45,
}

impl Aspect {
    pub const ALL: [Aspect; 5] = [Aspect::Original, Aspect::Square, Aspect::Portrait916, Aspect::Landscape169, Aspect::Portrait45];
    pub fn label(self) -> &'static str {
        match self {
            Aspect::Original => "Original",
            Aspect::Square => "1:1 cuadrado",
            Aspect::Portrait916 => "9:16 vertical",
            Aspect::Landscape169 => "16:9 horizontal",
            Aspect::Portrait45 => "4:5 retrato",
        }
    }
    pub fn ratio(self, src_w: u32, src_h: u32) -> f64 {
        match self {
            Aspect::Original if src_w > 0 && src_h > 0 => src_w as f64 / src_h as f64,
            Aspect::Original | Aspect::Square => 1.0,
            Aspect::Portrait916 => 9.0 / 16.0,
            Aspect::Landscape169 => 16.0 / 9.0,
            Aspect::Portrait45 => 4.0 / 5.0,
        }
    }
}

/// Perfiles de optimización: equilibrio entre calidad visual y peso.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum QualityPreset {
    Max,
    Balanced,
    Light,
}

impl QualityPreset {
    pub const ALL: [QualityPreset; 3] = [QualityPreset::Max, QualityPreset::Balanced, QualityPreset::Light];
    pub fn label(self) -> &'static str {
        match self {
            QualityPreset::Max => "Máxima calidad",
            QualityPreset::Balanced => "Equilibrado",
            QualityPreset::Light => "Ligero",
        }
    }
    pub fn crf(self) -> u32 {
        match self {
            QualityPreset::Max => 19,
            QualityPreset::Balanced => 23,
            QualityPreset::Light => 28,
        }
    }
    pub fn audio_bitrate(self) -> &'static str {
        match self {
            QualityPreset::Max => "192k",
            QualityPreset::Balanced => "128k",
            QualityPreset::Light => "96k",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EditSettings {
    /// Inicio y final en segundos del origen (para imagen + audio: del audio).
    pub start: f64,
    pub end: f64,
    /// Velocidad (0.25 a 4).
    pub speed: f64,
    pub fit: Fit,
    /// Relación de aspecto para MP4 y GIF (el sticker siempre es 512x512).
    pub aspect: Aspect,
    /// Lado mayor para MP4/GIF.
    pub max_side: u32,
    /// Fotogramas por segundo (0 = automático).
    pub fps: f64,
    /// GIF: conservar los tiempos originales de cada fotograma.
    pub keep_timing: bool,
    pub audio_enabled: bool,
    /// 0.0 a 2.0 (1.0 = original).
    pub volume: f64,
    /// Repeticiones: 0 = infinito (sticker/GIF). En MP4, número de veces que se reproduce.
    pub loops: u32,
    pub quality: QualityPreset,
    /// Color de fondo para formatos sin transparencia (MP4).
    pub background: [u8; 3],
    /// Imagen + audio sin audio: duración elegida en segundos.
    pub duration: f64,
}

impl Default for EditSettings {
    fn default() -> Self {
        Self {
            start: 0.0,
            end: 0.0,
            speed: 1.0,
            fit: Fit::Contain,
            aspect: Aspect::Original,
            max_side: 720,
            fps: 0.0,
            keep_timing: true,
            audio_enabled: true,
            volume: 1.0,
            loops: 0,
            quality: QualityPreset::Balanced,
            background: [0, 0, 0],
            duration: 4.0,
        }
    }
}

impl EditSettings {
    /// Fragmento (inicio, duración) dentro de un origen de `src_dur` segundos.
    pub fn segment(&self, src_dur: f64) -> (f64, f64) {
        let src_dur = if src_dur > 0.0 { src_dur } else { self.duration.max(0.1) };
        let start = self.start.clamp(0.0, (src_dur - 0.05).max(0.0));
        let end = if self.end <= 0.0 || self.end > src_dur { src_dur } else { self.end };
        let end = end.max(start + 0.05);
        (start, end - start)
    }

    /// Duración resultante de una reproducción tras aplicar la velocidad.
    pub fn out_duration(&self, src_dur: f64) -> f64 {
        self.segment(src_dur).1 / self.speed.clamp(0.25, 4.0)
    }

    /// Lienzo para MP4/GIF respetando relación de aspecto y lado mayor (dimensiones pares).
    pub fn canvas(&self, src_w: u32, src_h: u32, allow_upscale: bool) -> (u32, u32) {
        let r = self.aspect.ratio(src_w, src_h);
        let mut long = self.max_side.max(64) as f64;
        if !allow_upscale && src_w > 0 && src_h > 0 {
            let src_long = if r >= 1.0 { src_w as f64 } else { src_h as f64 };
            let src_long = if self.aspect == Aspect::Original { src_long } else { src_w.max(src_h) as f64 };
            long = long.min(src_long.max(64.0));
        }
        let (w, h) = if r >= 1.0 { (long, long / r) } else { (long * r, long) };
        (even(w), even(h))
    }
}

pub fn even(v: f64) -> u32 {
    let v = v.round().max(2.0) as u32;
    v + (v & 1)
}

/// Cadena `atempo` para cambiar la velocidad del audio (cada etapa entre 0.5 y 2.0).
pub fn atempo_chain(speed: f64) -> Vec<String> {
    let mut s = speed.clamp(0.25, 4.0);
    let mut out = vec![];
    while s > 2.0 {
        out.push("atempo=2.0".to_string());
        s /= 2.0;
    }
    while s < 0.5 {
        out.push("atempo=0.5".to_string());
        s /= 0.5;
    }
    if (s - 1.0).abs() > 1e-6 {
        out.push(format!("atempo={s:.5}"));
    }
    out
}

/// Filtro de encuadre en un lienzo `w`x`h`.
/// `alpha = true` produce márgenes transparentes (stickers, GIF).
pub fn geometry_filter(fit: Fit, w: u32, h: u32, alpha: bool, bg: [u8; 3]) -> String {
    let pad_color = if alpha {
        "black@0.0".to_string()
    } else {
        format!("0x{:02X}{:02X}{:02X}", bg[0], bg[1], bg[2])
    };
    let fmt = if alpha { "format=rgba," } else { "" };
    match fit {
        Fit::Contain => format!(
            "{fmt}scale={w}:{h}:force_original_aspect_ratio=decrease:flags=lanczos,pad={w}:{h}:(ow-iw)/2:(oh-ih)/2:color={pad_color},setsar=1"
        ),
        Fit::Cover => format!(
            "{fmt}scale={w}:{h}:force_original_aspect_ratio=increase:flags=lanczos,crop={w}:{h},setsar=1"
        ),
        Fit::Stretch => format!("{fmt}scale={w}:{h}:flags=lanczos,setsar=1"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn atempo_ranges() {
        assert!(atempo_chain(1.0).is_empty());
        assert_eq!(atempo_chain(4.0), vec!["atempo=2.0", "atempo=2.00000"]);
        assert_eq!(atempo_chain(0.25).len(), 2);
    }

    #[test]
    fn segment_clamps() {
        let e = EditSettings { start: 2.0, end: 50.0, ..Default::default() };
        let (s, d) = e.segment(10.0);
        assert_eq!(s, 2.0);
        assert!((d - 8.0).abs() < 1e-9);
    }

    #[test]
    fn canvas_even() {
        let e = EditSettings { aspect: Aspect::Portrait916, max_side: 720, ..Default::default() };
        let (w, h) = e.canvas(1920, 1080, false);
        assert_eq!((w % 2, h % 2), (0, 0));
        assert_eq!(h, 720);
    }
}
