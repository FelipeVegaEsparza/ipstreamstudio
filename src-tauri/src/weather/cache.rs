//! Cache en memoria con TTL para la temperatura actual por ciudad.
//!
//! El operador puede disparar el anuncio del clima varias veces por
//! hora. Sin cache, le pegaríamos a la API externa en cada click.
//! Con cache de N minutos, la API se consulta solo una vez por
//! ventana.
//!
//! El cache también guarda el resultado de geocoding (lat/lon) por
//! ciudad, ya que las coordenadas no cambian.

use parking_lot::Mutex;
use std::collections::HashMap;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy)]
pub struct CachedTemp {
    pub temp_c: f64,
    pub coords: (f64, f64),
    pub fetched_at: Instant,
}

pub struct WeatherCache {
    /// key = city en lowercase
    inner: Mutex<HashMap<String, CachedTemp>>,
}

impl WeatherCache {
    pub fn new() -> Self {
        Self {
            inner: Mutex::new(HashMap::new()),
        }
    }

    /// Devuelve la temperatura cacheada para `city` si está dentro de
    /// `ttl`. Caso contrario, None.
    pub fn get(&self, city: &str, ttl: Duration) -> Option<CachedTemp> {
        let key = city.to_lowercase();
        let guard = self.inner.lock();
        if let Some(c) = guard.get(&key) {
            if c.fetched_at.elapsed() < ttl {
                return Some(*c);
            }
        }
        None
    }

    /// Guarda la temperatura y coords para `city`.
    pub fn put(&self, city: &str, temp_c: f64, coords: (f64, f64)) {
        let key = city.to_lowercase();
        self.inner.lock().insert(
            key,
            CachedTemp {
                temp_c,
                coords,
                fetched_at: Instant::now(),
            },
        );
    }

    /// Limpia todo el cache (útil para tests o forzar refresh).
    #[allow(dead_code)]
    pub fn clear(&self) {
        self.inner.lock().clear();
    }
}

impl Default for WeatherCache {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn get_miss_when_empty() {
        let cache = WeatherCache::new();
        assert!(cache.get("Santiago", Duration::from_secs(60)).is_none());
    }

    #[test]
    fn put_then_get_within_ttl() {
        let cache = WeatherCache::new();
        cache.put("Santiago", 20.0, (-33.4, -70.6));
        let got = cache.get("Santiago", Duration::from_secs(60)).unwrap();
        assert!((got.temp_c - 20.0).abs() < 0.001);
        assert_eq!(got.coords, (-33.4, -70.6));
    }

    #[test]
    fn get_case_insensitive() {
        let cache = WeatherCache::new();
        cache.put("Santiago", 20.0, (-33.4, -70.6));
        assert!(cache.get("SANTIAGO", Duration::from_secs(60)).is_some());
        assert!(cache.get("santiago", Duration::from_secs(60)).is_some());
    }

    #[test]
    fn get_miss_after_ttl_expires() {
        let cache = WeatherCache::new();
        cache.put("Santiago", 20.0, (-33.4, -70.6));
        // TTL de 0 nanosegundos: cualquier cache está vencido.
        assert!(cache.get("Santiago", Duration::from_nanos(0)).is_none());
    }

    #[test]
    fn clear_empties_cache() {
        let cache = WeatherCache::new();
        cache.put("A", 1.0, (0.0, 0.0));
        cache.put("B", 2.0, (0.0, 0.0));
        cache.clear();
        assert!(cache.get("A", Duration::from_secs(60)).is_none());
        assert!(cache.get("B", Duration::from_secs(60)).is_none());
    }
}
