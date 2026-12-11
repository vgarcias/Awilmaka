//! Componentes visuales reutilizables: tarjetas, insignias, reproductor de vista previa,
//! línea de tiempo con miniaturas y forma de onda.

use super::theme::Palette;
use awilmaka::engine::preview::PreviewClip;
use eframe::egui::{self, pos2, vec2, Color32, CornerRadius, Rect, RichText, Sense, Stroke, TextureHandle, TextureOptions};

pub fn card<R>(ui: &mut egui::Ui, pal: &Palette, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    egui::Frame::new()
        .fill(pal.card)
        .stroke(Stroke::new(1.0, pal.border))
        .corner_radius(CornerRadius::same(12))
        .inner_margin(egui::Margin::same(16))
        .show(ui, add)
        .inner
}

pub fn accent_card<R>(ui: &mut egui::Ui, pal: &Palette, color: Color32, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    egui::Frame::new()
        .fill(color.gamma_multiply(0.08).blend_over(pal.card))
        .stroke(Stroke::new(1.5, color.gamma_multiply(0.7)))
        .corner_radius(CornerRadius::same(12))
        .inner_margin(egui::Margin::same(14))
        .show(ui, add)
        .inner
}

trait Blend {
    fn blend_over(self, base: Color32) -> Color32;
}
impl Blend for Color32 {
    fn blend_over(self, base: Color32) -> Color32 {
        let a = self.a() as f32 / 255.0;
        let mix = |c: u8, b: u8| ((c as f32) + (b as f32) * (1.0 - a)).min(255.0) as u8;
        Color32::from_rgb(mix(self.r(), base.r()), mix(self.g(), base.g()), mix(self.b(), base.b()))
    }
}

pub fn badge(ui: &mut egui::Ui, text: &str, color: Color32) {
    egui::Frame::new()
        .fill(color.gamma_multiply(0.18))
        .corner_radius(CornerRadius::same(6))
        .inner_margin(egui::Margin::symmetric(6, 2))
        .show(ui, |ui| {
            ui.add(egui::Label::new(RichText::new(text).size(11.0).strong().color(color)).extend());
        });
}

pub fn section_title(ui: &mut egui::Ui, pal: &Palette, title: &str, subtitle: &str) {
    ui.label(RichText::new(title).size(16.0).strong().color(pal.text));
    if !subtitle.is_empty() {
        ui.label(RichText::new(subtitle).size(12.5).color(pal.muted));
    }
    ui.add_space(4.0);
}

pub fn muted(ui: &mut egui::Ui, pal: &Palette, text: impl Into<String>) {
    ui.label(RichText::new(text.into()).size(12.5).color(pal.muted));
}

/// Botón principal relleno.
pub fn primary_button(ui: &mut egui::Ui, text: &str, color: Color32, enabled: bool) -> egui::Response {
    let b = egui::Button::new(RichText::new(text).strong().color(Color32::WHITE))
        .fill(if enabled { color } else { color.gamma_multiply(0.35) })
        .corner_radius(CornerRadius::same(8))
        .min_size(vec2(0.0, 34.0));
    ui.add_enabled(enabled, b)
}

/// Logo, versión clara: contorno azul marino, para fondos claros (fondo transparente).
pub const LOGO_LIGHT_PNG: &[u8] = include_bytes!("../../assets/logo_light.png");
/// Logo, versión oscura: borde marfil de recorte tipo sticker, para fondos oscuros.
pub const LOGO_DARK_PNG: &[u8] = include_bytes!("../../assets/logo_dark.png");

/// Textura del logo para el tema indicado, cargada una sola vez.
pub fn logo_texture(ctx: &egui::Context, dark: bool) -> Option<TextureHandle> {
    let id = egui::Id::unique(("awilmaka-logo", dark));
    if let Some(t) = ctx.data(|d| d.get_temp::<TextureHandle>(id)) {
        return Some(t);
    }
    let bytes = if dark { LOGO_DARK_PNG } else { LOGO_LIGHT_PNG };
    let img = image::load_from_memory(bytes).ok()?.to_rgba8();
    let ci = egui::ColorImage::from_rgba_unmultiplied([img.width() as usize, img.height() as usize], img.as_raw());
    let tex = ctx.load_texture(if dark { "awilmaka-logo-dark" } else { "awilmaka-logo-light" }, ci, TextureOptions::LINEAR);
    ctx.data_mut(|d| d.insert_temp(id, tex.clone()));
    Some(tex)
}

/// Logo sobre fondo claro (`dark = false`) u oscuro (`dark = true`).
pub fn logo(ui: &mut egui::Ui, size: f32, dark: bool) {
    let (rect, _) = ui.allocate_exact_size(vec2(size, size), Sense::hover());
    paint_logo(ui, rect, dark);
}

pub fn paint_logo(ui: &egui::Ui, rect: Rect, dark: bool) {
    if let Some(tex) = logo_texture(ui.ctx(), dark) {
        ui.painter_at(rect.expand(2.0)).image(
            tex.id(),
            rect,
            Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
            Color32::WHITE,
        );
    }
}

pub fn checkerboard(painter: &egui::Painter, rect: Rect, dark: bool) {
    let (a, b) = if dark {
        (Color32::from_gray(38), Color32::from_gray(52))
    } else {
        (Color32::from_gray(225), Color32::from_gray(245))
    };
    painter.rect_filled(rect, 0.0, a);
    let s = 12.0;
    let cols = (rect.width() / s).ceil() as i32;
    let rows = (rect.height() / s).ceil() as i32;
    for y in 0..rows {
        for x in 0..cols {
            if (x + y) % 2 == 0 {
                let r = Rect::from_min_size(pos2(rect.left() + x as f32 * s, rect.top() + y as f32 * s), vec2(s, s)).intersect(rect);
                painter.rect_filled(r, 0.0, b);
            }
        }
    }
}

/// Clip de vista previa ya subido a la GPU.
pub struct PreviewView {
    pub textures: Vec<TextureHandle>,
    pub delays: Vec<f32>,
    pub w: u32,
    pub h: u32,
    pub alpha: bool,
    pub playing: bool,
    pub t: f32,
}

impl PreviewView {
    pub fn from_clip(ctx: &egui::Context, name: &str, clip: PreviewClip) -> Self {
        let textures = clip
            .frames
            .iter()
            .enumerate()
            .map(|(i, f)| {
                let img = egui::ColorImage::from_rgba_unmultiplied([clip.w as usize, clip.h as usize], f);
                ctx.load_texture(format!("{name}-{i}"), img, TextureOptions::LINEAR)
            })
            .collect();
        Self { textures, delays: clip.delays.clone(), w: clip.w, h: clip.h, alpha: clip.alpha, playing: true, t: 0.0 }
    }
    pub fn duration(&self) -> f32 {
        self.delays.iter().sum()
    }
    pub fn index(&self) -> usize {
        let d = self.duration();
        if self.textures.is_empty() || d <= 0.0 {
            return 0;
        }
        let mut t = self.t % d;
        for (i, dl) in self.delays.iter().enumerate() {
            if t < *dl {
                return i.min(self.textures.len() - 1);
            }
            t -= dl;
        }
        self.textures.len() - 1
    }
    pub fn advance(&mut self, dt: f32) {
        if self.playing {
            self.t += dt;
            let d = self.duration();
            if d > 0.0 && self.t > d * 1000.0 {
                self.t %= d;
            }
        }
    }
}

/// Dibuja la vista previa con controles de reproducción. Devuelve true si se pidió reproducir con sonido.
pub fn preview_player(ui: &mut egui::Ui, pal: &Palette, dark: bool, view: &mut PreviewView, max: egui::Vec2, with_sound: bool) -> bool {
    let mut want_sound = false;
    let aspect = view.w as f32 / view.h.max(1) as f32;
    let mut size = vec2(max.x, max.x / aspect);
    if size.y > max.y {
        size = vec2(max.y * aspect, max.y);
    }
    ui.vertical_centered(|ui| {
        let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
        let painter = ui.painter_at(rect);
        if view.alpha {
            checkerboard(&painter, rect, dark);
        } else {
            painter.rect_filled(rect, 0.0, Color32::BLACK);
        }
        if let Some(tex) = view.textures.get(view.index()) {
            painter.image(tex.id(), rect, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
        }
        painter.rect_stroke(rect, 4.0, Stroke::new(1.0, pal.border), egui::StrokeKind::Outside);
        if resp.clicked() {
            view.playing = !view.playing;
        }
    });
    ui.horizontal(|ui| {
        let d = view.duration();
        if ui.button(if view.playing { "⏸ Pausa" } else { "▶ Reproducir" }).clicked() {
            view.playing = !view.playing;
        }
        if ui.button("⏮").on_hover_text("Volver al inicio").clicked() {
            view.t = 0.0;
        }
        if with_sound && ui.button("🔊 Con sonido").on_hover_text("Reproduce la vista previa junto con el audio").clicked() {
            want_sound = true;
        }
        let mut pos = if d > 0.0 { view.t % d } else { 0.0 };
        let w = (ui.available_width() - 110.0).max(60.0);
        ui.spacing_mut().slider_width = w;
        if ui.add(egui::Slider::new(&mut pos, 0.0..=d.max(0.01)).show_value(false)).changed() {
            view.t = pos;
            view.playing = false;
        }
        ui.label(RichText::new(format!("{:.2} / {:.2} s", pos, d)).monospace().size(12.0).color(pal.muted));
    });
    want_sound
}

/// Línea de tiempo con miniaturas o forma de onda y asas de inicio/final.
#[allow(clippy::too_many_arguments)]
pub fn timeline(
    ui: &mut egui::Ui,
    pal: &Palette,
    duration: f64,
    start: &mut f64,
    end: &mut f64,
    thumbs: &[TextureHandle],
    wave: &[f32],
    playhead: Option<f64>,
    color: Color32,
) -> bool {
    let mut changed = false;
    let dur = duration.max(0.01);
    let h = 70.0;
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), h + 18.0), Sense::click_and_drag());
    let bar = Rect::from_min_size(rect.min, vec2(rect.width(), h));
    let p = ui.painter_at(rect);
    p.rect_filled(bar, 8.0, pal.bg);
    if !thumbs.is_empty() {
        let tw = bar.width() / thumbs.len() as f32;
        for (i, t) in thumbs.iter().enumerate() {
            let r = Rect::from_min_size(pos2(bar.left() + i as f32 * tw, bar.top()), vec2(tw + 0.5, h));
            p.image(t.id(), r, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
        }
    }
    if !wave.is_empty() {
        let n = wave.len();
        let bw = bar.width() / n as f32;
        for (i, v) in wave.iter().enumerate() {
            let x = bar.left() + (i as f32 + 0.5) * bw;
            let hh = (v * (h - 10.0)).max(1.0);
            let col = if thumbs.is_empty() { color.gamma_multiply(0.85) } else { Color32::from_white_alpha(120) };
            let y_mid = if thumbs.is_empty() { bar.center().y } else { bar.bottom() - hh / 2.0 - 3.0 };
            p.line_segment([pos2(x, y_mid - hh / 2.0), pos2(x, y_mid + hh / 2.0)], Stroke::new(bw.max(1.0) * 0.7, col));
        }
    }
    let eff_end = if *end <= 0.0 || *end > dur { dur } else { *end };
    let x_of = |t: f64| bar.left() + (t / dur) as f32 * bar.width();
    let t_of = |x: f32| (((x - bar.left()) / bar.width()).clamp(0.0, 1.0) as f64) * dur;
    let xs = x_of(*start);
    let xe = x_of(eff_end);
    let shade = Color32::from_black_alpha(160);
    p.rect_filled(Rect::from_min_max(bar.min, pos2(xs, bar.bottom())), 0.0, shade);
    p.rect_filled(Rect::from_min_max(pos2(xe, bar.top()), bar.max), 0.0, shade);
    p.rect_stroke(Rect::from_min_max(pos2(xs, bar.top()), pos2(xe, bar.bottom())), 4.0, Stroke::new(2.5, color), egui::StrokeKind::Inside);
    for x in [xs, xe] {
        let hr = Rect::from_center_size(pos2(x, bar.center().y), vec2(10.0, h * 0.6));
        p.rect_filled(hr, 4.0, color);
        p.line_segment([pos2(x, hr.top() + 8.0), pos2(x, hr.bottom() - 8.0)], Stroke::new(1.5, Color32::WHITE));
    }
    if let Some(ph) = playhead {
        let x = x_of(ph.clamp(0.0, dur));
        p.line_segment([pos2(x, bar.top()), pos2(x, bar.bottom())], Stroke::new(2.0, Color32::WHITE));
    }
    // Escala de tiempo.
    let steps = 6;
    for i in 0..=steps {
        let t = dur * i as f64 / steps as f64;
        let x = x_of(t);
        let anchor = if i == 0 { egui::Align2::LEFT_TOP } else if i == steps { egui::Align2::RIGHT_TOP } else { egui::Align2::CENTER_TOP };
        p.text(pos2(x, bar.bottom() + 3.0), anchor, format!("{:.1}s", t), egui::FontId::proportional(10.5), pal.muted);
    }
    let id = resp.id.with("which");
    if resp.drag_started() || resp.clicked() {
        if let Some(pt) = resp.interact_pointer_pos() {
            let which: u8 = if (pt.x - xs).abs() <= (pt.x - xe).abs() { 0 } else { 1 };
            ui.data_mut(|d| d.insert_temp(id, which));
        }
    }
    if resp.dragged() || resp.clicked() {
        if let Some(pt) = resp.interact_pointer_pos() {
            let which: u8 = ui.data(|d| d.get_temp(id)).unwrap_or(0);
            let t = t_of(pt.x);
            if which == 0 {
                *start = t.min(eff_end - 0.1).max(0.0);
            } else {
                *end = t.max(*start + 0.1).min(dur);
            }
            changed = true;
        }
    }
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
    }
    changed
}
