//! Lectores propios (sin decodificar píxeles) de GIF y WebP: fotogramas, tiempos,
//! bucles, dimensiones y transparencia. Sirven para respetar los tiempos originales de un
//! GIF y para validar el sticker WebP resultante sin depender de la versión de FFmpeg.

#[derive(Debug, Clone, Default)]
pub struct GifInfo {
    pub width: u16,
    pub height: u16,
    pub delays_ms: Vec<u32>,
    /// 0 = infinito; None = el GIF no declara bucle (se reproduce una vez).
    pub loop_count: Option<u16>,
}

fn skip_sub_blocks(b: &[u8], mut i: usize) -> Option<usize> {
    loop {
        let n = *b.get(i)? as usize;
        i += 1;
        if n == 0 {
            return Some(i);
        }
        i += n;
    }
}

pub fn gif_info(b: &[u8]) -> Option<GifInfo> {
    if b.len() < 13 || !(b.starts_with(b"GIF87a") || b.starts_with(b"GIF89a")) {
        return None;
    }
    let mut info = GifInfo {
        width: u16::from_le_bytes([b[6], b[7]]),
        height: u16::from_le_bytes([b[8], b[9]]),
        ..Default::default()
    };
    let flags = b[10];
    let mut i = 13;
    if flags & 0x80 != 0 {
        i += 3 * (1usize << ((flags & 0x07) + 1));
    }
    let mut pending_delay: Option<u32> = None;
    loop {
        match *b.get(i)? {
            0x21 => {
                let label = *b.get(i + 1)?;
                if label == 0xF9 && *b.get(i + 2)? == 4 {
                    let d = u16::from_le_bytes([*b.get(i + 4)?, *b.get(i + 5)?]) as u32;
                    pending_delay = Some(d * 10);
                } else if label == 0xFF && b.get(i + 3..i + 14) == Some(b"NETSCAPE2.0") {
                    if b.get(i + 14) == Some(&3) && b.get(i + 15) == Some(&1) {
                        info.loop_count = Some(u16::from_le_bytes([*b.get(i + 16)?, *b.get(i + 17)?]));
                    }
                }
                i = skip_sub_blocks(b, i + 2)?;
            }
            0x2C => {
                let pf = *b.get(i + 9)?;
                i += 10;
                if pf & 0x80 != 0 {
                    i += 3 * (1usize << ((pf & 0x07) + 1));
                }
                i += 1; // tamaño mínimo de código LZW
                i = skip_sub_blocks(b, i)?;
                // Los navegadores y FFmpeg tratan retardos < 20 ms como 100 ms.
                let d = pending_delay.take().unwrap_or(0);
                info.delays_ms.push(if d < 20 { 100 } else { d });
            }
            0x3B => break,
            _ => {
                // Archivo truncado o basura al final: conservar lo leído si hay fotogramas.
                if info.delays_ms.is_empty() {
                    return None;
                }
                break;
            }
        }
    }
    if info.delays_ms.is_empty() {
        return None;
    }
    Some(info)
}

#[derive(Debug, Clone, Default)]
pub struct WebpInfo {
    pub width: u32,
    pub height: u32,
    pub animated: bool,
    pub has_alpha: bool,
    pub loop_count: u16,
    pub frame_durations_ms: Vec<u32>,
    /// Hay bloques de datos que no son imagen (EXIF/XMP/otros). WebP nunca lleva audio.
    pub extra_chunks: Vec<String>,
}

impl WebpInfo {
    pub fn total_ms(&self) -> u64 {
        self.frame_durations_ms.iter().map(|d| *d as u64).sum()
    }
    pub fn frames(&self) -> usize {
        if self.animated { self.frame_durations_ms.len() } else { 1 }
    }
}

fn u24(b: &[u8]) -> u32 {
    b[0] as u32 | (b[1] as u32) << 8 | (b[2] as u32) << 16
}

pub fn webp_info(b: &[u8]) -> Option<WebpInfo> {
    if b.len() < 20 || &b[0..4] != b"RIFF" || &b[8..12] != b"WEBP" {
        return None;
    }
    let riff_len = u32::from_le_bytes([b[4], b[5], b[6], b[7]]) as usize + 8;
    let end = riff_len.min(b.len());
    let mut info = WebpInfo::default();
    let mut i = 12;
    while i + 8 <= end {
        let tag = &b[i..i + 4];
        let size = u32::from_le_bytes([b[i + 4], b[i + 5], b[i + 6], b[i + 7]]) as usize;
        let data = b.get(i + 8..(i + 8 + size).min(b.len()))?;
        match tag {
            b"VP8X" if data.len() >= 10 => {
                let f = data[0];
                info.has_alpha = f & 0x10 != 0;
                info.animated = f & 0x02 != 0;
                info.width = u24(&data[4..7]) + 1;
                info.height = u24(&data[7..10]) + 1;
            }
            b"ANIM" if data.len() >= 6 => {
                info.loop_count = u16::from_le_bytes([data[4], data[5]]);
            }
            b"ANMF" if data.len() >= 16 => {
                info.frame_durations_ms.push(u24(&data[12..15]));
            }
            b"VP8 " if data.len() >= 10 && info.width == 0 => {
                info.width = (u16::from_le_bytes([data[6], data[7]]) & 0x3FFF) as u32;
                info.height = (u16::from_le_bytes([data[8], data[9]]) & 0x3FFF) as u32;
            }
            b"VP8L" if data.len() >= 5 && info.width == 0 => {
                let v = u32::from_le_bytes([data[1], data[2], data[3], data[4]]);
                info.width = (v & 0x3FFF) + 1;
                info.height = ((v >> 14) & 0x3FFF) + 1;
                info.has_alpha = (v >> 28) & 1 == 1;
            }
            b"ALPH" => info.has_alpha = true,
            b"VP8 " | b"VP8L" => {}
            other => info.extra_chunks.push(String::from_utf8_lossy(other).trim().to_string()),
        }
        i += 8 + size + (size & 1);
    }
    if info.width == 0 {
        return None;
    }
    Some(info)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_garbage() {
        assert!(gif_info(b"hello world, not a gif").is_none());
        assert!(webp_info(b"RIFF\x00\x00\x00\x00WEBPjunk").is_none());
    }
}
