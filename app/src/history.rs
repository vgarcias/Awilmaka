//! Historial de conversiones (local, en la carpeta de configuración).

use crate::config::config_dir;
use crate::engine::export::Profile;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

const MAX_ENTRIES: usize = 300;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HistoryEntry {
    pub id: u64,
    pub when_unix: u64,
    pub module: String,
    pub profile: Profile,
    pub source: PathBuf,
    pub output: PathBuf,
    pub size_bytes: u64,
    pub ok: bool,
    pub warnings: usize,
    pub notes: Vec<String>,
    pub facts: Vec<(String, String)>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct History {
    pub entries: Vec<HistoryEntry>,
}

pub fn now_unix() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

impl History {
    pub fn path() -> PathBuf {
        config_dir().join("history.json")
    }
    pub fn load() -> History {
        std::fs::read(Self::path())
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    }
    pub fn save(&self) -> std::io::Result<()> {
        std::fs::create_dir_all(config_dir())?;
        let json = serde_json::to_vec_pretty(self).map_err(std::io::Error::other)?;
        std::fs::write(Self::path(), json)
    }
    pub fn add(&mut self, mut e: HistoryEntry) {
        e.id = self.entries.iter().map(|x| x.id).max().unwrap_or(0) + 1;
        self.entries.insert(0, e);
        self.entries.truncate(MAX_ENTRIES);
    }
    pub fn remove(&mut self, id: u64) {
        self.entries.retain(|e| e.id != id);
    }
}

/// Fecha y hora local aproximada (UTC + desfase del sistema no disponible sin dependencias):
/// se muestra en UTC con formato AAAA-MM-DD HH:MM.
pub fn format_unix(ts: u64) -> String {
    let days = (ts / 86_400) as i64;
    let rem = ts % 86_400;
    let (h, m) = (rem / 3600, (rem % 3600) / 60);
    // Algoritmo de días civiles (Howard Hinnant).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let mo = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if mo <= 2 { y + 1 } else { y };
    format!("{y:04}-{mo:02}-{d:02} {h:02}:{m:02} UTC")
}

#[cfg(test)]
mod tests {
    #[test]
    fn date() {
        assert_eq!(super::format_unix(0), "1970-01-01 00:00 UTC");
        assert_eq!(super::format_unix(1_765_000_000), "2025-12-06 05:46 UTC");
    }
}
