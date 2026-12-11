//! Animación de una imagen estática (Módulo B). Los fotogramas se generan en Rust y se
//! envían a FFmpeg como video RGBA crudo: control total de zoom, paneo, rebote, cámara,
//! fundidos, entradas/salidas y pulso sincronizado con el volumen del audio.

use super::edit::Fit;
use image::RgbaImage;
use serde::{Deserialize, Serialize};
use std::f32::consts::PI;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Entrance {
    None,
    Fade,
    Pop,
    SlideLeft,
    SlideUp,
}

impl Entrance {
    pub const ALL: [Entrance; 5] = [Entrance::None, Entrance::Fade, Entrance::Pop, Entrance::SlideLeft, Entrance::SlideUp];
    pub fn label(self) -> &'static str {
        match self {
            Entrance::None => "Sin entrada",
            Entrance::Fade => "Aparecer",
            Entrance::Pop => "Saltar al frente",
            Entrance::SlideLeft => "Entrar por la izquierda",
            Entrance::SlideUp => "Subir desde abajo",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Exit {
    None,
    Fade,
    Shrink,
    SlideRight,
    SlideDown,
}

impl Exit {
    pub const ALL: [Exit; 5] = [Exit::None, Exit::Fade, Exit::Shrink, Exit::SlideRight, Exit::SlideDown];
    pub fn label(self) -> &'static str {
        match self {
            Exit::None => "Sin salida",
            Exit::Fade => "Desvanecer",
            Exit::Shrink => "Encoger",
            Exit::SlideRight => "Salir por la derecha",
            Exit::SlideDown => "Bajar y salir",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AnimSettings {
    pub zoom: bool,
    /// -1 izquierda, 0 nada, 1 derecha.
    pub pan_x: i8,
    /// -1 arriba, 0 nada, 1 abajo.
    pub pan_y: i8,
    pub fade_in: bool,
    pub fade_out: bool,
    pub bounce: bool,
    pub camera: bool,
    /// Pulso sincronizado con el volumen del audio.
    pub pulse: bool,
    pub entrance: Entrance,
    pub exit: Exit,
    /// 0.2 a 2.0
    pub intensity: f32,
}

impl Default for AnimSettings {
    fn default() -> Self {
        Self {
            zoom: true,
            pan_x: 0,
            pan_y: 0,
            fade_in: false,
            fade_out: false,
            bounce: false,
            camera: false,
            pulse: true,
            entrance: Entrance::None,
            exit: Exit::None,
            intensity: 1.0,
        }
    }
}

impl AnimSettings {
    /// WhatsApp termina la animación en el primer fotograma: no debe estar vacío.
    pub fn first_frame_incomplete(&self) -> bool {
        self.fade_in || self.entrance != Entrance::None
    }
}

/// Fuente preparada (reducida una vez) para renderizar fotogramas rápido.
pub struct Animator {
    src: RgbaImage,
    pub w: u32,
    pub h: u32,
    fit: Fit,
    settings: AnimSettings,
    total: f32,
    fps: f32,
    envelope: Vec<f32>,
    background: Option<[u8; 3]>,
}

fn ease_out_cubic(q: f32) -> f32 {
    1.0 - (1.0 - q).powi(3)
}

fn ease_out_back(q: f32) -> f32 {
    let c1 = 1.70158;
    let c3 = c1 + 1.0;
    1.0 + c3 * (q - 1.0).powi(3) + c1 * (q - 1.0).powi(2)
}

impl Animator {
    /// `background = None` conserva la transparencia (sticker, GIF);
    /// `Some(color)` compone sobre un color (MP4).
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        image: &RgbaImage,
        w: u32,
        h: u32,
        fit: Fit,
        settings: AnimSettings,
        total_secs: f64,
        fps: f64,
        envelope: Vec<f32>,
        background: Option<[u8; 3]>,
    ) -> Self {
        // Reducir la imagen una vez con buen filtro: el zoom máximo previsto es ~1.6x.
        let (iw, ih) = image.dimensions();
        let s0 = base_scale(fit, iw, ih, w, h);
        let target = (s0 * 1.6).min(1.0);
        let src = if target < 0.98 {
            let nw = ((iw as f32 * target).round() as u32).max(1);
            let nh = ((ih as f32 * target).round() as u32).max(1);
            image::imageops::resize(image, nw, nh, image::imageops::FilterType::Triangle)
        } else {
            image.clone()
        };
        Self {
            src,
            w,
            h,
            fit,
            settings,
            total: total_secs.max(0.05) as f32,
            fps: fps.max(1.0) as f32,
            envelope,
            background,
        }
    }

    pub fn frame_count(&self) -> usize {
        ((self.total * self.fps).round() as usize).max(1)
    }

    /// Transformación en el instante `t`: (zoom, dx, dy, rotación, opacidad).
    fn transform(&self, i: usize) -> (f32, f32, f32, f32, f32) {
        let s = &self.settings;
        let k = s.intensity.clamp(0.2, 2.0);
        let t = i as f32 / self.fps;
        let total = self.total;
        let p = (t / total).clamp(0.0, 1.0);
        let (w, h) = (self.w as f32, self.h as f32);
        let mut z = 1.0f32;
        let (mut dx, mut dy, mut rot, mut a) = (0.0f32, 0.0f32, 0.0f32, 1.0f32);
        if s.zoom {
            z *= 1.0 + 0.25 * k * p;
        }
        if s.pan_x != 0 || s.pan_y != 0 {
            let extra = 0.18 * k;
            z *= 1.0 + extra;
            let room_x = w * extra / 2.0;
            let room_y = h * extra / 2.0;
            dx += s.pan_x as f32 * room_x * (1.0 - 2.0 * p);
            dy += s.pan_y as f32 * room_y * (1.0 - 2.0 * p);
        }
        if s.camera {
            z *= 1.06 + 0.12 * k * p;
            dx += (p - 0.5) * 0.08 * w * k;
            dy += (0.5 - p) * 0.05 * h * k;
            rot += (2.0 * PI * t / total.max(1.0)).sin() * 1.5f32.to_radians() * k;
        }
        if s.bounce {
            let period = 0.7f32;
            let ph = (PI * t / period).sin().abs();
            dy -= ph * 0.07 * h * k;
            // Ligera compresión al tocar el suelo.
            z *= 1.0 + 0.02 * k * (1.0 - ph);
        }
        if s.pulse && !self.envelope.is_empty() {
            let e = self.envelope.get(i).copied().unwrap_or(0.0);
            z *= 1.0 + 0.12 * k * e;
        }
        let edge = 0.6f32.min(total / 3.0);
        if s.fade_in && t < 0.5 {
            a *= (t / 0.5).clamp(0.0, 1.0);
        }
        if s.fade_out && t > total - 0.5 {
            a *= ((total - t) / 0.5).clamp(0.0, 1.0);
        }
        if t < edge {
            let q = (t / edge).clamp(0.0, 1.0);
            let e = ease_out_cubic(q);
            match s.entrance {
                Entrance::None => {}
                Entrance::Fade => a *= q,
                Entrance::Pop => z *= (0.2 + 0.8 * ease_out_back(q)).max(0.01),
                Entrance::SlideLeft => dx -= (1.0 - e) * w,
                Entrance::SlideUp => dy += (1.0 - e) * h,
            }
        }
        let last = 1.0 / self.fps;
        if t > total - edge - last {
            let q = ((t - (total - edge - last)) / edge).clamp(0.0, 1.0);
            let e = q * q * q;
            match s.exit {
                Exit::None => {}
                Exit::Fade => a *= 1.0 - q,
                Exit::Shrink => z *= (1.0 - e).max(0.01),
                Exit::SlideRight => dx += e * w,
                Exit::SlideDown => dy += e * h,
            }
        }
        (z, dx, dy, rot, a)
    }

    /// Fotograma `i` en RGBA (w*h*4 bytes).
    pub fn render(&self, i: usize) -> Vec<u8> {
        let (z, dx, dy, rot, alpha) = self.transform(i);
        let (iw, ih) = self.src.dimensions();
        let (w, h) = (self.w as f32, self.h as f32);
        let s0 = base_scale(self.fit, iw, ih, self.w, self.h);
        let (sx_scale, sy_scale) = match self.fit {
            Fit::Stretch => (w / iw as f32 * z, h / ih as f32 * z),
            _ => (s0 * z, s0 * z),
        };
        let (cos, sin) = (rot.cos(), rot.sin());
        let src = self.src.as_raw();
        let stride = iw as usize * 4;
        let mut out = vec![0u8; (self.w * self.h * 4) as usize];
        let bg = self.background;
        for y in 0..self.h {
            let v0 = y as f32 + 0.5 - h / 2.0 - dy;
            for x in 0..self.w {
                let u0 = x as f32 + 0.5 - w / 2.0 - dx;
                let u = u0 * cos + v0 * sin;
                let v = -u0 * sin + v0 * cos;
                let fx = u / sx_scale + iw as f32 / 2.0 - 0.5;
                let fy = v / sy_scale + ih as f32 / 2.0 - 0.5;
                let mut px = [0f32; 4];
                if fx > -1.0 && fy > -1.0 && fx < iw as f32 && fy < ih as f32 {
                    let x0 = fx.floor();
                    let y0 = fy.floor();
                    let tx = fx - x0;
                    let ty = fy - y0;
                    for (oy, wy) in [(0i32, 1.0 - ty), (1, ty)] {
                        for (ox, wx) in [(0i32, 1.0 - tx), (1, tx)] {
                            let sx = x0 as i32 + ox;
                            let sy = y0 as i32 + oy;
                            if sx < 0 || sy < 0 || sx >= iw as i32 || sy >= ih as i32 {
                                continue;
                            }
                            let wgt = wx * wy;
                            let o = sy as usize * stride + sx as usize * 4;
                            let pa = src[o + 3] as f32 * wgt;
                            // Mezcla con alfa premultiplicado para bordes limpios.
                            px[0] += src[o] as f32 * pa;
                            px[1] += src[o + 1] as f32 * pa;
                            px[2] += src[o + 2] as f32 * pa;
                            px[3] += pa;
                        }
                    }
                }
                let o = ((y * self.w + x) * 4) as usize;
                let a = px[3] * alpha;
                let (r, g, b) = if px[3] > 0.0 {
                    (px[0] / px[3], px[1] / px[3], px[2] / px[3])
                } else {
                    (0.0, 0.0, 0.0)
                };
                match bg {
                    Some(c) => {
                        let af = a / 255.0;
                        out[o] = (r * af + c[0] as f32 * (1.0 - af)).round() as u8;
                        out[o + 1] = (g * af + c[1] as f32 * (1.0 - af)).round() as u8;
                        out[o + 2] = (b * af + c[2] as f32 * (1.0 - af)).round() as u8;
                        out[o + 3] = 255;
                    }
                    None => {
                        out[o] = r.round() as u8;
                        out[o + 1] = g.round() as u8;
                        out[o + 2] = b.round() as u8;
                        out[o + 3] = a.round().min(255.0) as u8;
                    }
                }
            }
        }
        out
    }
}

fn base_scale(fit: Fit, iw: u32, ih: u32, w: u32, h: u32) -> f32 {
    let sx = w as f32 / iw.max(1) as f32;
    let sy = h as f32 / ih.max(1) as f32;
    match fit {
        Fit::Contain => sx.min(sy),
        Fit::Cover => sx.max(sy),
        Fit::Stretch => sx.min(sy),
    }
}

/// Envolvente de volumen (0..1) por fotograma a partir de muestras PCM mono i16.
pub fn envelope_from_pcm(samples: &[i16], sample_rate: u32, fps: f64, frames: usize) -> Vec<f32> {
    let per = (sample_rate as f64 / fps).max(1.0);
    let mut env: Vec<f32> = (0..frames)
        .map(|i| {
            let a = (i as f64 * per) as usize;
            let b = (((i + 1) as f64 * per) as usize).min(samples.len());
            if a >= b {
                return 0.0;
            }
            let sum: f64 = samples[a..b].iter().map(|s| (*s as f64 / 32768.0).powi(2)).sum();
            (sum / (b - a) as f64).sqrt() as f32
        })
        .collect();
    let max = env.iter().cloned().fold(0.0f32, f32::max);
    if max > 1e-4 {
        for v in env.iter_mut() {
            *v /= max;
        }
    }
    // Suavizado (ataque rápido, caída lenta).
    let mut prev = 0.0;
    for v in env.iter_mut() {
        prev = if *v > prev { *v } else { prev * 0.8 + *v * 0.2 };
        *v = prev;
    }
    env
}
