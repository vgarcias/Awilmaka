//! Paleta de marca de Awilmaka y estilo visual. Cada tipo de exportación tiene su color para
//! no confundir un sticker (sin audio) con un video con audio.

use awilmaka::engine::export::Profile;
use eframe::egui::{self, Color32, CornerRadius, Stroke, Visuals};

// Paleta de marca (extraída del logo).
/// Azul Maya: acento principal frío.
pub const MAYA: Color32 = Color32::from_rgb(0x26, 0x8B, 0xA6);
/// Coral terracota: acento principal cálido.
pub const CORAL: Color32 = Color32::from_rgb(0xE0, 0x5A, 0x47);
/// Crema / arena cálida: tono de transición.
pub const CREAM: Color32 = Color32::from_rgb(0xF4, 0xD7, 0xA7);
/// Azul marino profundo / carbón: trazo y contraste.
pub const NAVY: Color32 = Color32::from_rgb(0x1D, 0x25, 0x30);
/// Blanco hueso / marfil: fondo.
pub const IVORY: Color32 = Color32::from_rgb(0xFA, 0xF8, 0xF5);

pub const ACCENT: Color32 = MAYA;
/// Sticker (sin audio): azul Maya.
pub const STICKER: Color32 = MAYA;
/// Video con audio: coral terracota.
pub const VIDEO: Color32 = CORAL;
/// GIF: arena tostada (la crema oscurecida para que se lea sobre fondo claro).
pub const GIF: Color32 = Color32::from_rgb(0xC4, 0x8B, 0x3C);
/// Sonido de sticker: azul pizarra derivado del marino.
pub const SOUND: Color32 = Color32::from_rgb(0x6A, 0x7D, 0xA0);
pub const OK: Color32 = Color32::from_rgb(0x2E, 0x9A, 0x6B);
pub const WARN: Color32 = Color32::from_rgb(0xD9, 0x9A, 0x2B);
pub const ERR: Color32 = Color32::from_rgb(0xC8, 0x3E, 0x2E);

#[derive(Clone, Copy)]
pub struct Palette {
    pub bg: Color32,
    pub panel: Color32,
    pub card: Color32,
    pub card_hover: Color32,
    pub border: Color32,
    pub text: Color32,
    pub muted: Color32,
    /// Barra lateral: blanca en modo claro, azul marino en modo oscuro.
    pub side_bg: Color32,
    pub side_hover: Color32,
    pub side_selected: Color32,
    pub side_text: Color32,
    pub side_muted: Color32,
    pub side_accent: Color32,
    /// Cabecera de Inicio.
    pub hero_bg: Color32,
    pub hero_title: Color32,
    pub hero_text: Color32,
    pub hero_kicker: Color32,
}

pub fn palette(dark: bool) -> Palette {
    if dark {
        Palette {
            bg: Color32::from_rgb(0x15, 0x1B, 0x23),
            panel: NAVY,
            card: Color32::from_rgb(0x23, 0x2C, 0x39),
            card_hover: Color32::from_rgb(0x2B, 0x36, 0x46),
            border: Color32::from_rgb(0x36, 0x42, 0x52),
            text: IVORY,
            muted: Color32::from_rgb(0xA9, 0xB1, 0xBC),
            side_bg: Color32::from_rgb(0x11, 0x17, 0x1F),
            side_hover: Color32::from_rgb(0x2A, 0x35, 0x44),
            side_selected: MAYA.gamma_multiply(0.45),
            side_text: IVORY,
            side_muted: Color32::from_rgb(0xB4, 0xBC, 0xC6),
            side_accent: CREAM,
            hero_bg: NAVY,
            hero_title: IVORY,
            hero_text: Color32::from_rgb(0xB4, 0xBC, 0xC6),
            hero_kicker: CREAM,
        }
    } else {
        Palette {
            bg: IVORY,
            panel: Color32::WHITE,
            card: Color32::WHITE,
            card_hover: Color32::from_rgb(0xF4, 0xEF, 0xE6),
            border: Color32::from_rgb(0xE7, 0xDF, 0xD1),
            text: NAVY,
            muted: Color32::from_rgb(0x5E, 0x67, 0x74),
            side_bg: Color32::WHITE,
            side_hover: Color32::from_rgb(0xF4, 0xEF, 0xE6),
            side_selected: MAYA.gamma_multiply(0.16),
            side_text: NAVY,
            side_muted: Color32::from_rgb(0x5E, 0x67, 0x74),
            side_accent: MAYA,
            hero_bg: Color32::from_rgb(0xF4, 0xEC, 0xDC),
            hero_title: NAVY,
            hero_text: Color32::from_rgb(0x5E, 0x67, 0x74),
            hero_kicker: CORAL,
        }
    }
}

pub fn profile_color(p: Profile) -> Color32 {
    match p {
        Profile::StickerWebp => STICKER,
        Profile::VideoMp4 => VIDEO,
        Profile::Gif => GIF,
        Profile::StickerSound => SOUND,
    }
}

pub fn profile_icon(p: Profile) -> &'static str {
    match p {
        Profile::StickerWebp => "🖼",
        Profile::VideoMp4 => "🎬",
        Profile::Gif => "🎞",
        Profile::StickerSound => "🔊",
    }
}

pub fn audio_badge(p: Profile) -> (&'static str, Color32) {
    if p.carries_audio() { ("CON AUDIO", VIDEO) } else { ("SIN AUDIO", Color32::from_rgb(0x7A, 0x84, 0x92)) }
}

pub fn apply(ctx: &egui::Context, dark: bool) {
    let p = palette(dark);
    let mut v = if dark { Visuals::dark() } else { Visuals::light() };
    v.panel_fill = p.panel;
    v.window_fill = p.panel;
    v.extreme_bg_color = if dark { Color32::from_rgb(0x0F, 0x14, 0x1B) } else { Color32::from_rgb(0xF1, 0xEC, 0xE3) };
    v.faint_bg_color = p.card;
    v.selection.bg_fill = ACCENT.gamma_multiply(0.55);
    v.selection.stroke = Stroke::new(1.0, ACCENT);
    v.hyperlink_color = ACCENT;
    v.window_corner_radius = CornerRadius::same(12);
    v.menu_corner_radius = CornerRadius::same(8);
    v.window_stroke = Stroke::new(1.0, p.border);
    for w in [
        &mut v.widgets.noninteractive,
        &mut v.widgets.inactive,
        &mut v.widgets.hovered,
        &mut v.widgets.active,
        &mut v.widgets.open,
    ] {
        w.corner_radius = CornerRadius::same(8);
    }
    v.widgets.inactive.bg_fill = p.card_hover;
    v.widgets.inactive.weak_bg_fill = p.card_hover;
    v.widgets.hovered.weak_bg_fill = CREAM.gamma_multiply(if dark { 0.25 } else { 0.55 });
    v.widgets.hovered.bg_stroke = Stroke::new(1.0, MAYA);
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, p.border);
    v.widgets.noninteractive.fg_stroke = Stroke::new(1.0, p.text);
    v.widgets.inactive.fg_stroke = Stroke::new(1.0, p.text);
    v.slider_trailing_fill = true;
    ctx.set_visuals(v);
    ctx.all_styles_mut(|s| {
        s.spacing.item_spacing = egui::vec2(8.0, 8.0);
        s.spacing.button_padding = egui::vec2(12.0, 6.0);
        s.spacing.slider_width = 200.0;
        s.spacing.interact_size.y = 26.0;
        use egui::{FontFamily, FontId, TextStyle};
        s.text_styles.insert(TextStyle::Body, FontId::new(14.0, FontFamily::Proportional));
        s.text_styles.insert(TextStyle::Button, FontId::new(14.0, FontFamily::Proportional));
        s.text_styles.insert(TextStyle::Heading, FontId::new(22.0, FontFamily::Proportional));
        s.text_styles.insert(TextStyle::Small, FontId::new(12.0, FontFamily::Proportional));
    });
}
