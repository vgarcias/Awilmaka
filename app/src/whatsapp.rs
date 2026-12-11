//! Requisitos de WhatsApp verificados en la documentación oficial
//! (github.com/WhatsApp/stickers, README de Android e iOS, consultado 2026-12-11).
//!
//! Hechos clave:
//! - Un sticker es una imagen WebP de 512x512. Los stickers animados son WebP animado.
//!   **El formato WebP no tiene pista de audio**: un sticker nunca "suena" por sí mismo.
//! - Animado: <= 500 KB, fotogramas de al menos 8 ms, duración total <= 10 s.
//!   WhatsApp termina la animación en el primer fotograma: debe mostrar la imagen completa.
//! - Estático: <= 100 KB. Icono de bandeja: PNG 96x96 <= 50 KB.
//! - Paquete: 3 a 30 stickers, todos animados o todos estáticos.
//! - Sonido de sticker (opcional, WhatsApp Android >= 2.26.48.10): archivo APARTE dentro
//!   del paquete, Opus en Ogg (.opus, recomendado) o AAC en MP4 (.m4a sin edit list),
//!   <= 1 MB, <= 10 s, mono recomendado, nombre <= 128 caracteres.
//! - Video con audio: se comparte como video normal (MP4 H.264 + AAC), no como sticker.

pub const STICKER_SIZE: u32 = 512;
pub const ANIMATED_STICKER_MAX_BYTES: u64 = 500 * 1024;
pub const STATIC_STICKER_MAX_BYTES: u64 = 100 * 1024;
pub const STICKER_MAX_DURATION_S: f64 = 10.0;
pub const STICKER_MIN_FRAME_MS: u32 = 8;
pub const TRAY_ICON_SIZE: u32 = 96;
pub const TRAY_ICON_MAX_BYTES: u64 = 50 * 1024;
pub const PACK_MIN_STICKERS: usize = 3;
pub const PACK_MAX_STICKERS: usize = 30;
pub const SOUND_MAX_BYTES: u64 = 1024 * 1024;
pub const SOUND_RECOMMENDED_BYTES: u64 = 100 * 1024;
pub const SOUND_MAX_DURATION_S: f64 = 10.0;
pub const SOUND_MAX_NAME_LEN: usize = 128;
pub const SOUND_MIN_WHATSAPP_ANDROID: &str = "2.26.48.10";

/// Objetivo práctico para videos compartidos en el chat. WhatsApp no publica un límite
/// técnico único para videos (depende de la versión y plataforma); 16 MB es el límite
/// histórico más conservador para envío como video. Se usa como advertencia, no como error.
pub const VIDEO_RECOMMENDED_MAX_BYTES: u64 = 16 * 1024 * 1024;

pub const SOURCE_URL: &str = "https://github.com/WhatsApp/stickers";

/// Texto corto que la interfaz muestra para explicar la diferencia sticker / video.
pub const AUDIO_NOTICE: &str = "Los stickers de WhatsApp son imágenes WebP y no pueden contener audio. \
El sticker se exportará sin sonido. Para conservar el audio, exporta también el video MP4 \
(H.264 + AAC) o un sonido de sticker (.opus) para un paquete.";

/// Resumen de requisitos para mostrar en la interfaz.
pub fn requirement_lines() -> Vec<(&'static str, String)> {
    vec![
        ("Formato del sticker", "WebP animado (sin audio)".into()),
        ("Dimensiones", format!("{0} x {0} px exactos", STICKER_SIZE)),
        ("Peso máximo animado", format!("{} KB", ANIMATED_STICKER_MAX_BYTES / 1024)),
        ("Peso máximo estático", format!("{} KB", STATIC_STICKER_MAX_BYTES / 1024)),
        ("Duración máxima", format!("{} s", STICKER_MAX_DURATION_S)),
        ("Duración mínima por fotograma", format!("{} ms", STICKER_MIN_FRAME_MS)),
        ("Transparencia", "Admitida (fondo transparente recomendado)".into()),
        ("Primer fotograma", "Debe mostrar el sticker completo".into()),
        ("Paquete", format!("{} a {} stickers, sin mezclar animados y estáticos", PACK_MIN_STICKERS, PACK_MAX_STICKERS)),
        ("Icono de bandeja", format!("PNG {0}x{0}, máx. {1} KB", TRAY_ICON_SIZE, TRAY_ICON_MAX_BYTES / 1024)),
        ("Sonido de sticker", format!(".opus o .m4a aparte, máx. 1 MB y {} s (Android {}+)", SOUND_MAX_DURATION_S, SOUND_MIN_WHATSAPP_ANDROID)),
        ("Video con audio", "MP4 H.264 + AAC, se envía como video, no como sticker".into()),
    ]
}
