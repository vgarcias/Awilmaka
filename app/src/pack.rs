//! Preparación de paquetes de stickers con la estructura de la app de ejemplo oficial
//! (contents.json + stickers WebP + icono de bandeja + sonidos opcionales).
//! El paquete se incorpora a una app de stickers (Android/iOS) para añadirlo a WhatsApp.

use crate::engine::container::webp_info;
use crate::whatsapp as wa;
use serde_json::json;
use std::path::{Path, PathBuf};

pub struct PackItem {
    pub sticker: PathBuf,
    pub sound: Option<PathBuf>,
}

pub struct PackResult {
    pub folder: PathBuf,
    pub warnings: Vec<String>,
}

fn slug(s: &str) -> String {
    let t: String = s
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '_' })
        .collect();
    let t = t.trim_matches('_').to_string();
    if t.is_empty() { "paquete".into() } else { t.chars().take(40).collect() }
}

/// Crea `<dest>/<identificador>/` con los archivos del paquete.
pub fn create_pack(name: &str, publisher: &str, items: &[PackItem], dest: &Path) -> Result<PackResult, String> {
    if items.len() < wa::PACK_MIN_STICKERS || items.len() > wa::PACK_MAX_STICKERS {
        return Err(format!(
            "Un paquete necesita entre {} y {} stickers (elegiste {}).",
            wa::PACK_MIN_STICKERS,
            wa::PACK_MAX_STICKERS,
            items.len()
        ));
    }
    let mut warnings = vec![];
    let mut kinds = vec![];
    for it in items {
        let bytes = std::fs::read(&it.sticker).map_err(|e| format!("No se pudo leer {}: {e}", it.sticker.display()))?;
        let info = webp_info(&bytes).ok_or_else(|| format!("{} no es un WebP válido.", it.sticker.display()))?;
        if info.width != wa::STICKER_SIZE || info.height != wa::STICKER_SIZE {
            return Err(format!("{} no mide 512x512.", it.sticker.display()));
        }
        let limit = if info.animated { wa::ANIMATED_STICKER_MAX_BYTES } else { wa::STATIC_STICKER_MAX_BYTES };
        if bytes.len() as u64 > limit {
            return Err(format!("{} supera el peso permitido.", it.sticker.display()));
        }
        kinds.push(info.animated);
    }
    if kinds.iter().any(|k| *k != kinds[0]) {
        return Err("No se pueden mezclar stickers animados y estáticos en un paquete.".into());
    }
    let animated = kinds[0];
    let id = slug(name);
    let folder = dest.join(&id);
    if folder.exists() {
        return Err(format!("Ya existe la carpeta {}. Elige otro nombre.", folder.display()));
    }
    std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;

    let mut stickers = vec![];
    for (i, it) in items.iter().enumerate() {
        let file = format!("{:02}.webp", i + 1);
        std::fs::copy(&it.sticker, folder.join(&file)).map_err(|e| e.to_string())?;
        let mut entry = json!({ "image_file": file, "emojis": ["😀"], "accessibility_text": "" });
        if let Some(s) = &it.sound {
            let ext = s.extension().and_then(|e| e.to_str()).unwrap_or("opus").to_lowercase();
            let sfile = format!("{:02}_sonido.{ext}", i + 1);
            std::fs::copy(s, folder.join(&sfile)).map_err(|e| e.to_string())?;
            entry["sound_file"] = json!(sfile);
        }
        stickers.push(entry);
    }
    if items.iter().any(|i| i.sound.is_some()) {
        warnings.push(format!(
            "Los sonidos de sticker requieren WhatsApp Android {} o superior; versiones anteriores los ignoran.",
            wa::SOUND_MIN_WHATSAPP_ANDROID
        ));
    }

    // Icono de bandeja 96x96 a partir del primer fotograma del primer sticker.
    let tray = "tray.png";
    let first = image::open(&items[0].sticker).map_err(|e| format!("No se pudo crear el icono: {e}"))?;
    let icon = first.resize_exact(wa::TRAY_ICON_SIZE, wa::TRAY_ICON_SIZE, image::imageops::FilterType::Lanczos3);
    icon.save(folder.join(tray)).map_err(|e| e.to_string())?;
    let tray_size = std::fs::metadata(folder.join(tray)).map(|m| m.len()).unwrap_or(0);
    if tray_size > wa::TRAY_ICON_MAX_BYTES {
        warnings.push("El icono de bandeja supera 50 KB.".into());
    }

    let contents = json!({
        "android_play_store_link": "",
        "ios_app_store_link": "",
        "sticker_packs": [{
            "identifier": id,
            "name": name,
            "publisher": publisher,
            "tray_image_file": tray,
            "image_data_version": "1",
            "avoid_cache": false,
            "publisher_email": "",
            "publisher_website": "",
            "privacy_policy_website": "",
            "license_agreement_website": "",
            "animated_sticker_pack": animated,
            "stickers": stickers,
        }]
    });
    std::fs::write(
        folder.join("contents.json"),
        serde_json::to_vec_pretty(&contents).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    std::fs::write(
        folder.join("LEEME.txt"),
        "Paquete preparado por Awilmaka.\n\n\
         Estructura compatible con la app de ejemplo oficial de WhatsApp (github.com/WhatsApp/stickers):\n\
         copia esta carpeta dentro de app/src/main/assets/ (Android) y ajusta contents.json\n\
         (emojis de cada sticker, enlaces y datos del editor). WhatsApp no permite añadir\n\
         paquetes de terceros sin una app de stickers.\n",
    )
    .map_err(|e| e.to_string())?;
    Ok(PackResult { folder, warnings })
}
