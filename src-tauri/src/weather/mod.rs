//! Anuncio del clima: trae la temperatura actual de Open-Meteo y
//! reproduce un audio pregrabado de `voices/weather/` (mismo patrón
//! que las locuciones de hora en `voices/male/HRSxx.mp3`).
//!
//! Convención de archivos:
//!   - `temp_NN.mp3` con NN = entero con signo, zero-padded.
//!     Ejemplos: `temp_-05.mp3`, `temp_00.mp3`, `temp_+20.mp3`.
//!   - `intro.mp3` (opcional): se reproduce antes de la temperatura.
//!     Si no existe, se salta.
//!
//! Los archivos se copian del bundle (`resources/voices/weather/`) a
//! `~/.local/share/com.simplecast.studio/voices/weather/` en el
//! primer arranque vía `init_voices`. El usuario puede agregar,
//! reemplazar o borrar archivos en cualquier momento.

pub mod cache;
pub mod numbers;
pub mod open_meteo;

use cache::{CachedTemp, WeatherCache};
use open_meteo::OpenMeteoClient;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WeatherConfig {
    pub enabled: bool,
    pub city: String,
    /// TTL del cache de temperatura, en segundos. Default: 300 (5 min).
    #[serde(default = "default_cache_ttl")]
    pub cache_ttl_secs: u64,
    /// Cada cuántas canciones se auto-anuncia el clima. 0 = deshabilitado.
    #[serde(default)]
    pub auto_interval: usize,
}

fn default_cache_ttl() -> u64 {
    300
}

impl Default for WeatherConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            city: String::new(),
            cache_ttl_secs: default_cache_ttl(),
            auto_interval: 0,
        }
    }
}

/// Servicio principal de clima. Maneja cache + fetch + lookup de audio.
pub struct WeatherService {
    cache: Arc<WeatherCache>,
    open_meteo: OpenMeteoClient,
}

impl WeatherService {
    pub fn new() -> Self {
        Self {
            cache: Arc::new(WeatherCache::new()),
            open_meteo: OpenMeteoClient::new(),
        }
    }

    /// Path al directorio de voces del clima dentro de `app_data_dir`.
    pub fn voices_dir(app_data_dir: &Path) -> PathBuf {
        app_data_dir.join("voices").join("weather")
    }

    /// Devuelve la temperatura actual (cache o fetch) sin generar audio.
    /// Útil para mostrar en la UI.
    pub async fn current_temp(&self, cfg: &WeatherConfig) -> Result<f64, String> {
        self.temp_with_cache(cfg).await.map(|c| c.temp_c)
    }

    /// Devuelve la temperatura con coords (cache o fetch).
    async fn temp_with_cache(&self, cfg: &WeatherConfig) -> Result<CachedTemp, String> {
        if cfg.city.trim().is_empty() {
            return Err("ciudad no configurada".into());
        }
        let ttl = Duration::from_secs(cfg.cache_ttl_secs);
        if let Some(c) = self.cache.get(&cfg.city, ttl) {
            return Ok(c);
        }
        let (temp, lat, lon) = self
            .open_meteo
            .current_temp_for_city(&cfg.city)
            .await
            .map_err(|e| format!("{e}"))?;
        self.cache.put(&cfg.city, temp, (lat, lon));
        Ok(CachedTemp {
            temp_c: temp,
            coords: (lat, lon),
            fetched_at: std::time::Instant::now(),
        })
    }

    /// Construye la lista de archivos a reproducir para anunciar el
    /// clima de la ciudad configurada. Si existe `intro.mp3` en la
    /// carpeta de voces del clima, se incluye primero. Después, el
    /// archivo de la temperatura actual.
    ///
    /// Devuelve `(paths, frase_descriptiva)`. `paths` puede tener 1 o
    /// 2 elementos. Si la temperatura está fuera de [-50, 50] devuelve
    /// el número como string decimal en el nombre (`temp_85.mp3`,
    /// etc.).
    ///
    /// Si el archivo de temperatura no existe, devuelve error (el
    /// `intro.mp3` faltante se ignora silenciosamente).
    pub async fn announce(
        &self,
        cfg: &WeatherConfig,
        app_data_dir: &Path,
    ) -> Result<(Vec<PathBuf>, String), String> {
        if !cfg.enabled {
            return Err("anuncio del clima deshabilitado en configuración".into());
        }
        let temp = self.temp_with_cache(cfg).await?;
        let rounded = temp.temp_c.round() as i32;
        let voices = Self::voices_dir(app_data_dir);

        // Intro opcional
        let mut paths = Vec::new();
        let intro = voices.join("intro.mp3");
        if intro.exists() {
            paths.push(intro);
        }

        // Temperatura
        let temp_filename = format!("temp_{:>+03}.mp3", rounded);
        let temp_path = voices.join(&temp_filename);
        if !temp_path.exists() {
            return Err(format!(
                "no hay audio para {}°C. Grabá `{}` en {}",
                rounded,
                temp_filename,
                voices.display()
            ));
        }
        paths.push(temp_path);

        let phrase = if paths.len() == 2 {
            format!("intro + {} grados", numbers::spellout(rounded))
        } else {
            format!("{} grados", numbers::spellout(rounded))
        };

        tracing::info!(
            "[WEATHER] {}: temp {:.0}°C → '{}' ({} archivos)",
            cfg.city,
            temp.temp_c,
            phrase,
            paths.len()
        );
        Ok((paths, phrase))
    }
}

impl Default for WeatherService {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_default() {
        let c = WeatherConfig::default();
        assert!(!c.enabled);
        assert_eq!(c.city, "");
        assert_eq!(c.cache_ttl_secs, 300);
        assert_eq!(c.auto_interval, 0);
    }

    #[test]
    fn config_serialize_roundtrip() {
        let c = WeatherConfig {
            enabled: true,
            city: "Santiago".into(),
            cache_ttl_secs: 600,
            auto_interval: 5,
        };
        let json = serde_json::to_string(&c).unwrap();
        let back: WeatherConfig = serde_json::from_str(&json).unwrap();
        assert_eq!(back.city, "Santiago");
        assert_eq!(back.auto_interval, 5);
    }

    #[test]
    fn voices_dir_path() {
        let p = WeatherService::voices_dir(&PathBuf::from("/data"));
        assert_eq!(p, PathBuf::from("/data/voices/weather"));
    }
}
