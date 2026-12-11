//! Awilmaka: motor multimedia independiente de la interfaz.
//!
//! Capas:
//! - [`whatsapp`]: requisitos oficiales de WhatsApp (fuente única de verdad).
//! - [`engine`]: FFmpeg/FFprobe como procesos externos, análisis, edición, exportación,
//!   animación de imagen + audio, validación, cancelación.
//! - [`config`], [`history`], [`files`]: configuración, historial y gestión de archivos.
//! - La interfaz (egui) vive en el binario y sólo usa esta API.

pub mod config;
pub mod engine;
pub mod files;
pub mod history;
pub mod pack;
pub mod whatsapp;
