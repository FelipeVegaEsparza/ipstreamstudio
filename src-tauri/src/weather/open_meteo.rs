//! Cliente HTTP para Open-Meteo (https://open-meteo.com).
//!
//! Open-Meteo es una API meteorológica gratuita sin necesidad de API
//! key. Ofrece:
//!   - Geocoding: nombre de ciudad → lat/lon
//!   - Current weather: lat/lon → temperatura actual
//!
//! Docs:
//!   - https://open-meteo.com/en/docs
//!   - https://open-meteo.com/en/docs/geocoding-api

use serde::Deserialize;
use std::time::Duration;

pub struct OpenMeteoClient {
    http: reqwest::Client,
}

impl OpenMeteoClient {
    pub fn new() -> Self {
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(10))
            .user_agent("ipstream-estudio/0.2")
            .build()
            .expect("reqwest client debe construirse");
        Self { http }
    }

    /// Resuelve un nombre de ciudad a coordenadas (lat, lon).
    /// Si la API devuelve múltiples resultados, toma el primero
    /// (mejor match según el ranking de Open-Meteo).
    pub async fn geocode(&self, city: &str) -> Result<(f64, f64), String> {
        let url = "https://geocoding-api.open-meteo.com/v1/search";
        let resp = self
            .http
            .get(url)
            .query(&[
                ("name", city),
                ("count", "1"),
                ("language", "es"),
                ("format", "json"),
            ])
            .send()
            .await
            .map_err(|e| format!("Open-Meteo geocoding: {e}"))?;

        if !resp.status().is_success() {
            return Err(format!(
                "Open-Meteo geocoding devolvió HTTP {}",
                resp.status()
            ));
        }

        let body: GeoResponse = resp
            .json()
            .await
            .map_err(|e| format!("Open-Meteo geocoding JSON: {e}"))?;

        match body.results.into_iter().next() {
            Some(r) => Ok((r.latitude, r.longitude)),
            None => Err(format!("Open-Meteo no encontró la ciudad '{city}'")),
        }
    }

    /// Obtiene la temperatura actual en Celsius para (lat, lon).
    pub async fn current_temp(&self, lat: f64, lon: f64) -> Result<f64, String> {
        let url = "https://api.open-meteo.com/v1/forecast";
        let resp = self
            .http
            .get(url)
            .query(&[
                ("latitude", lat.to_string()),
                ("longitude", lon.to_string()),
                ("current", "temperature_2m".to_string()),
                ("timezone", "auto".to_string()),
            ])
            .send()
            .await
            .map_err(|e| format!("Open-Meteo forecast: {e}"))?;

        if !resp.status().is_success() {
            return Err(format!(
                "Open-Meteo forecast devolvió HTTP {}",
                resp.status()
            ));
        }

        let body: ForecastResponse = resp
            .json()
            .await
            .map_err(|e| format!("Open-Meteo forecast JSON: {e}"))?;

        body.current
            .map(|c| c.temperature_2m)
            .ok_or_else(|| "Open-Meteo no devolvió 'current'".to_string())
    }

    /// Helper: temperatura actual con geocoding automático.
    pub async fn current_temp_for_city(&self, city: &str) -> Result<(f64, f64, f64), String> {
        let (lat, lon) = self.geocode(city).await?;
        let temp = self.current_temp(lat, lon).await?;
        Ok((temp, lat, lon))
    }
}

#[derive(Debug, Deserialize)]
struct GeoResponse {
    #[serde(default)]
    results: Vec<GeoResult>,
}

#[derive(Debug, Deserialize)]
struct GeoResult {
    latitude: f64,
    longitude: f64,
}

#[derive(Debug, Deserialize)]
struct ForecastResponse {
    current: Option<Current>,
}

#[derive(Debug, Deserialize)]
struct Current {
    temperature_2m: f64,
}

#[cfg(test)]
mod tests {
    use super::*;

    // Tests de integración con la API real — se ejecutan solo si
    // OPEN_METEO_TEST=1 está seteado. Sin red en CI.
    #[tokio::test]
    #[ignore = "requiere red; correr manualmente con OPEN_METEO_TEST=1"]
    async fn live_geocode_santiago() {
        if std::env::var("OPEN_METEO_TEST").is_err() {
            return;
        }
        let c = OpenMeteoClient::new();
        let (lat, lon) = c.geocode("Santiago").await.unwrap();
        assert!((lat - (-33.45)).abs() < 1.0);
        assert!((lon - (-70.66)).abs() < 1.0);
    }

    #[tokio::test]
    #[ignore = "requiere red"]
    async fn live_current_temp() {
        if std::env::var("OPEN_METEO_TEST").is_err() {
            return;
        }
        let c = OpenMeteoClient::new();
        let temp = c.current_temp(-33.45, -70.66).await.unwrap();
        assert!(temp > -50.0 && temp < 60.0);
    }
}
