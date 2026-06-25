pub mod audio;
pub mod db;
pub mod library;
pub mod logs;
pub mod scheduler;
pub mod security;
pub mod streaming;
pub mod updater;
pub mod weather;

use audio::{AudioEngine, PlayerCommand};
use db::Database;
use scheduler::Scheduler;
use security::SecureStore;
use std::path::PathBuf;
use std::sync::Arc;
use streaming::Streamer;
use tauri::{Emitter, Manager};
use tracing_subscriber::EnvFilter;

const SECURE_PASSWORD: &str = "ipstream-estudio-local-vault";

#[derive(Clone)]
pub struct VoiceConfig {
    pub interval: usize,
    pub gender: String,
    pub folder: String,
}

fn voice_config_for(gender: &str, app_data: &PathBuf) -> VoiceConfig {
    let normalized = match gender.to_lowercase().as_str() {
        "female" | "femenino" | "mujer" => "Female",
        _ => "Male",
    };
    let folder = app_data.join("voices").join(normalized.to_lowercase());
    VoiceConfig {
        interval: 5,
        gender: normalized.to_string(),
        folder: folder.to_string_lossy().to_string(),
    }
}

#[tauri::command]
async fn get_playlists(state: tauri::State<'_, Arc<Database>>) -> Result<Vec<db::Playlist>, String> {
    state.get_playlists().await.map_err(|e| e.to_string())
}

#[tauri::command]
async fn create_playlist(
    state: tauri::State<'_, Arc<Database>>,
    name: String,
    description: Option<String>,
) -> Result<i64, String> {
    state
        .create_playlist(&name, description.as_deref())
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn get_playlist_tracks(
    state: tauri::State<'_, Arc<Database>>,
    playlist_id: i64,
) -> Result<Vec<db::Track>, String> {
    state
        .get_playlist_tracks(playlist_id)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn get_track_count(state: tauri::State<'_, Arc<Database>>) -> Result<i64, String> {
    state.get_track_count().await.map_err(|e| e.to_string())
}

#[tauri::command]
fn get_logs(buffer: tauri::State<'_, logs::LogBuffer>) -> Vec<String> {
    buffer.snapshot()
}

#[tauri::command]
fn clear_logs(buffer: tauri::State<'_, logs::LogBuffer>) {
    buffer.clear();
}

#[tauri::command]
fn push_frontend_log(buffer: tauri::State<'_, logs::LogBuffer>, level: String, message: String) {
    let line = format!("[{}] {}", level.to_uppercase(), message);
    buffer.push(line);
}

#[tauri::command]
fn set_loop_queue(audio: tauri::State<'_, Arc<AudioEngine>>, enabled: bool) {
    audio.send(PlayerCommand::SetLoopQueue(enabled));
}

#[tauri::command]
fn play(audio: tauri::State<'_, Arc<AudioEngine>>, path: String) {
    audio.send(PlayerCommand::Play(path));
}

#[tauri::command]
fn play_index(audio: tauri::State<'_, Arc<AudioEngine>>, index: usize) {
    audio.send(PlayerCommand::PlayIndex(index));
}

/// Extrae metadatos del archivo en `track.path` con lofty, actualiza la fila
/// en la DB y emite el evento `track-updated` con el Track completo. Si el
/// archivo no existe o lofty falla, devuelve un error silencioso (la UI sigue
/// mostrando el filename y "—").
#[tauri::command]
async fn hydrate_track(
    app_handle: tauri::AppHandle,
    state: tauri::State<'_, Arc<Database>>,
    track_id: i64,
) -> Result<db::Track, String> {
    let track = state
        .get_track_by_id(track_id)
        .await
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "track no encontrado".to_string())?;
    let path = std::path::Path::new(&track.path);
    if !path.exists() {
        return Err("archivo no encontrado".into());
    }
    let mut updated = crate::library::read_metadata(path);
    updated.id = track.id;
    updated.file_format = track.file_format;
    updated.created_at = track.created_at.clone();
    state
        .update_track_metadata(track_id, &updated)
        .await
        .map_err(|e| e.to_string())?;
    let _ = app_handle.emit("track-updated", &updated);
    Ok(updated)
}

/// Hidrata en background todos los tracks sin metadatos de una playlist.
/// La UI escucha `track-updated` para refrescar las filas correspondientes.
#[tauri::command]
async fn hydrate_playlist_tracks(
    app_handle: tauri::AppHandle,
    state: tauri::State<'_, Arc<Database>>,
    playlist_id: i64,
) -> Result<usize, String> {
    let tracks = state
        .get_playlist_tracks(playlist_id)
        .await
        .map_err(|e| e.to_string())?;
    let mut count = 0;
    for t in tracks {
        if t.title.is_some() {
            continue;
        }
        let path = std::path::Path::new(&t.path);
        if !path.exists() {
            continue;
        }
        let mut updated = crate::library::read_metadata(path);
        updated.id = t.id;
        updated.file_format = t.file_format.clone();
        updated.created_at = t.created_at.clone();
        if let Err(e) = state.update_track_metadata(t.id, &updated).await {
            tracing::warn!("hydrate track {}: {}", t.id, e);
            continue;
        }
        let _ = app_handle.emit("track-updated", &updated);
        count += 1;
    }
    Ok(count)
}

#[tauri::command]
fn pause(audio: tauri::State<'_, Arc<AudioEngine>>) {
    audio.send(PlayerCommand::Pause);
}

#[tauri::command]
fn resume(audio: tauri::State<'_, Arc<AudioEngine>>) {
    audio.send(PlayerCommand::Resume);
}

#[tauri::command]
fn stop_playback(audio: tauri::State<'_, Arc<AudioEngine>>) {
    audio.send(PlayerCommand::Stop);
}

#[tauri::command]
fn next_track(audio: tauri::State<'_, Arc<AudioEngine>>) {
    audio.send(PlayerCommand::Next);
}

#[tauri::command]
fn previous_track(audio: tauri::State<'_, Arc<AudioEngine>>) {
    audio.send(PlayerCommand::Previous);
}

#[tauri::command]
fn set_volume(audio: tauri::State<'_, Arc<AudioEngine>>, volume: f32) {
    audio.send(PlayerCommand::SetVolume(volume));
}

#[tauri::command]
fn add_to_queue(audio: tauri::State<'_, Arc<AudioEngine>>, path: String) {
    audio.send(PlayerCommand::AddToQueue(path));
}

#[tauri::command]
fn set_queue(audio: tauri::State<'_, Arc<AudioEngine>>, paths: Vec<String>) {
    audio.send(PlayerCommand::SetQueue(paths));
}

#[tauri::command]
fn clear_queue(audio: tauri::State<'_, Arc<AudioEngine>>) {
    audio.send(PlayerCommand::ClearQueue);
}

#[tauri::command]
fn get_engine_snapshot(audio: tauri::State<'_, Arc<AudioEngine>>) -> audio::EngineSnapshot {
    audio.snapshot.lock().clone()
}

#[tauri::command]
fn get_vu(audio: tauri::State<'_, Arc<AudioEngine>>) -> audio::VUData {
    audio::VUData {
        bands: audio.snapshot.lock().vu.bands.clone(),
    }
}

#[tauri::command]
fn get_music_level(audio: tauri::State<'_, Arc<AudioEngine>>) -> f32 {
    audio.snapshot.lock().music_level
}

#[tauri::command]
fn get_vu_level(audio: tauri::State<'_, Arc<AudioEngine>>) -> f32 {
    audio.snapshot.lock().vu_level
}

#[tauri::command]
fn get_position(audio: tauri::State<'_, Arc<AudioEngine>>) -> f64 {
    audio.snapshot.lock().position
}

#[tauri::command]
fn get_queue(audio: tauri::State<'_, Arc<AudioEngine>>) -> (Vec<String>, usize) {
    let s = audio.snapshot.lock();
    (s.queue.clone(), s.queue_index)
}

#[tauri::command]
async fn get_schedule_events(
    state: tauri::State<'_, Arc<Database>>,
) -> Result<Vec<db::ScheduleEvent>, String> {
    state.get_schedule_events().await.map_err(|e| e.to_string())
}

#[tauri::command]
async fn add_track_to_playlist(
    state: tauri::State<'_, Arc<Database>>,
    playlist_id: i64,
    track_id: i64,
) -> Result<(), String> {
    state
        .add_track_to_playlist(playlist_id, track_id)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn append_paths_to_playlist(
    state: tauri::State<'_, Arc<Database>>,
    playlist_id: i64,
    paths: Vec<String>,
) -> Result<usize, String> {
    state
        .append_paths_to_playlist(playlist_id, &paths)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn remove_track_from_playlist(
    state: tauri::State<'_, Arc<Database>>,
    playlist_id: i64,
    track_id: i64,
) -> Result<(), String> {
    state
        .remove_track_from_playlist(playlist_id, track_id)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn reorder_playlist_track(
    state: tauri::State<'_, Arc<Database>>,
    playlist_id: i64,
    track_id: i64,
    new_position: i32,
) -> Result<(), String> {
    state
        .reorder_playlist_track(playlist_id, track_id, new_position)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn delete_playlist(state: tauri::State<'_, Arc<Database>>, id: i64) -> Result<(), String> {
    state.delete_playlist(id).await.map_err(|e| e.to_string())
}

#[tauri::command]
async fn delete_track(state: tauri::State<'_, Arc<Database>>, id: i64) -> Result<(), String> {
    state.delete_track(id).await.map_err(|e| e.to_string())
}

#[tauri::command]
async fn get_on_air_playlist_id(state: tauri::State<'_, Arc<Database>>) -> Result<i64, String> {
    state.get_on_air_playlist_id().await.map_err(|e| e.to_string())
}

#[tauri::command]
async fn get_on_air_tracks(state: tauri::State<'_, Arc<Database>>) -> Result<Vec<db::Track>, String> {
    let pid = state.get_on_air_playlist_id().await.map_err(|e| e.to_string())?;
    state.get_playlist_tracks(pid).await.map_err(|e| e.to_string())
}

#[tauri::command]
async fn append_to_on_air(
    state: tauri::State<'_, Arc<Database>>,
    audio: tauri::State<'_, Arc<AudioEngine>>,
    paths: Vec<String>,
) -> Result<usize, String> {
    let pid = state.get_on_air_playlist_id().await.map_err(|e| e.to_string())?;
    let added = state
        .append_paths_to_playlist(pid, &paths)
        .await
        .map_err(|e| e.to_string())?;
    sync_on_air_queue(&state, &audio).await;
    Ok(added)
}

/// Re-lee la playlist on_air de la DB y empuja la lista de paths al
/// AudioEngine para que `advance_to_next` recorra toda la cola. Llamado
/// después de cualquier mutación de on_air (append/insert/remove/reorder/clear/load).
async fn sync_on_air_queue(
    state: &tauri::State<'_, Arc<Database>>,
    audio: &tauri::State<'_, Arc<AudioEngine>>,
) {
    let pid = match state.get_on_air_playlist_id().await {
        Ok(p) => p,
        Err(_) => return,
    };
    let tracks = match state.get_playlist_tracks(pid).await {
        Ok(t) => t,
        Err(_) => return,
    };
    let paths: Vec<String> = tracks.into_iter().map(|t| t.path).collect();
    audio.send(PlayerCommand::SetQueue(paths));
}

#[tauri::command]
async fn insert_on_air_at(
    state: tauri::State<'_, Arc<Database>>,
    audio: tauri::State<'_, Arc<AudioEngine>>,
    path: String,
    position: i32,
) -> Result<(), String> {
    let pid = state.get_on_air_playlist_id().await.map_err(|e| e.to_string())?;
    state
        .insert_path_at(pid, &path, position)
        .await
        .map_err(|e| e.to_string())?;
    sync_on_air_queue(&state, &audio).await;
    Ok(())
}

#[tauri::command]
async fn remove_from_on_air(
    state: tauri::State<'_, Arc<Database>>,
    audio: tauri::State<'_, Arc<AudioEngine>>,
    track_id: i64,
) -> Result<(), String> {
    let pid = state.get_on_air_playlist_id().await.map_err(|e| e.to_string())?;
    state
        .remove_track_from_playlist(pid, track_id)
        .await
        .map_err(|e| e.to_string())?;
    sync_on_air_queue(&state, &audio).await;
    Ok(())
}

#[tauri::command]
async fn reorder_on_air(
    state: tauri::State<'_, Arc<Database>>,
    audio: tauri::State<'_, Arc<AudioEngine>>,
    track_id: i64,
    new_position: i32,
) -> Result<(), String> {
    let pid = state.get_on_air_playlist_id().await.map_err(|e| e.to_string())?;
    state
        .reorder_playlist_track(pid, track_id, new_position)
        .await
        .map_err(|e| e.to_string())?;
    sync_on_air_queue(&state, &audio).await;
    Ok(())
}

#[tauri::command]
async fn clear_on_air(
    state: tauri::State<'_, Arc<Database>>,
    audio: tauri::State<'_, Arc<AudioEngine>>,
) -> Result<(), String> {
    let pid = state.get_on_air_playlist_id().await.map_err(|e| e.to_string())?;
    state
        .clear_playlist_tracks(pid)
        .await
        .map_err(|e| e.to_string())?;
    sync_on_air_queue(&state, &audio).await;
    Ok(())
}

#[tauri::command]
async fn load_playlist_into_on_air(
    state: tauri::State<'_, Arc<Database>>,
    audio: tauri::State<'_, Arc<AudioEngine>>,
    playlist_id: i64,
) -> Result<usize, String> {
    let pid = state.get_on_air_playlist_id().await.map_err(|e| e.to_string())?;
    let tracks = state
        .get_playlist_tracks(playlist_id)
        .await
        .map_err(|e| e.to_string())?;
    let paths: Vec<String> = tracks.iter().map(|t| t.path.clone()).collect();
    let added = state
        .append_paths_to_playlist(pid, &paths)
        .await
        .map_err(|e| e.to_string())?;
    sync_on_air_queue(&state, &audio).await;
    Ok(added)
}

#[tauri::command]
async fn replace_on_air_with_playlist(
    state: tauri::State<'_, Arc<Database>>,
    audio: tauri::State<'_, Arc<AudioEngine>>,
    playlist_id: i64,
) -> Result<usize, String> {
    let pid = state.get_on_air_playlist_id().await.map_err(|e| e.to_string())?;
    let tracks = state
        .get_playlist_tracks(playlist_id)
        .await
        .map_err(|e| e.to_string())?;
    let paths: Vec<String> = tracks.iter().map(|t| t.path.clone()).collect();
    state
        .clear_playlist_tracks(pid)
        .await
        .map_err(|e| e.to_string())?;
    let added = state
        .append_paths_to_playlist(pid, &paths)
        .await
        .map_err(|e| e.to_string())?;
    sync_on_air_queue(&state, &audio).await;
    Ok(added)
}

#[tauri::command]
async fn save_on_air_as_playlist(
    state: tauri::State<'_, Arc<Database>>,
    name: String,
    description: Option<String>,
) -> Result<i64, String> {
    let pid = state.get_on_air_playlist_id().await.map_err(|e| e.to_string())?;
    let on_air_tracks = state
        .get_playlist_tracks(pid)
        .await
        .map_err(|e| e.to_string())?;
    let new_id = state
        .create_playlist(&name, description.as_deref())
        .await
        .map_err(|e| e.to_string())?;
    let paths: Vec<String> = on_air_tracks.iter().map(|t| t.path.clone()).collect();
    if !paths.is_empty() {
        state
            .append_paths_to_playlist(new_id, &paths)
            .await
            .map_err(|e| e.to_string())?;
    }
    Ok(new_id)
}

#[tauri::command]
async fn create_schedule_event(
    state: tauri::State<'_, Arc<Database>>,
    name: String,
    event_type: String,
    target_id: Option<i64>,
    start_time: String,
    end_time: Option<String>,
    days_of_week: Option<String>,
    repeat_type: String,
    enabled: bool,
    queue_mode: Option<String>,
) -> Result<i64, String> {
    let event = db::ScheduleEvent {
        id: 0,
        name,
        event_type,
        target_id,
        start_time,
        end_time,
        days_of_week,
        repeat_type,
        enabled,
        queue_mode: queue_mode.unwrap_or_else(|| "append".to_string()),
        last_fired_at: None,
    };
    state
        .create_schedule_event(&event)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn delete_schedule_event(
    state: tauri::State<'_, Arc<Database>>,
    id: i64,
) -> Result<(), String> {
    state
        .delete_schedule_event(id)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn toggle_schedule_event(
    state: tauri::State<'_, Arc<Database>>,
    id: i64,
    enabled: bool,
) -> Result<(), String> {
    let event = db::ScheduleEvent {
        id,
        name: String::new(),
        event_type: String::new(),
        target_id: None,
        start_time: String::new(),
        end_time: None,
        days_of_week: None,
        repeat_type: String::new(),
        enabled,
        queue_mode: String::new(),
        last_fired_at: None,
    };
    let _ = event;
    state
        .set_setting("schedule_event_toggle", &format!("{}:{}", id, enabled as i32))
        .await
        .map_err(|e| e.to_string())
}

#[derive(serde::Serialize, Clone, Debug)]
struct DirEntry {
    name: String,
    path: String,
    is_dir: bool,
    is_audio: bool,
}

fn is_audio_file(name: &str) -> bool {
    let exts = ["mp3", "aac", "m4a", "ogg", "flac", "wav"];
    // Un dotfile como ".mp3" no es un archivo de audio válido.
    if name.starts_with('.') {
        return false;
    }
    std::path::Path::new(name)
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| exts.contains(&e.to_lowercase().as_str()))
        .unwrap_or(false)
}

#[tauri::command]
async fn play_time_announcement(
    app_handle: tauri::AppHandle,
    audio: tauri::State<'_, Arc<AudioEngine>>,
    db: tauri::State<'_, Arc<Database>>,
) -> Result<String, String> {
    tracing::info!("[TIME] play_time_announcement: comando recibido");
    let now = chrono::Local::now();
    let hour = now.format("%H").to_string();
    let minute = now.format("%M").to_string();

    let gender = match db.get_setting("voice_config").await {
        Ok(Some(s)) => serde_json::from_str::<serde_json::Value>(&s)
            .ok()
            .and_then(|v| v.get("gender").and_then(|g| g.as_str().map(String::from)))
            .unwrap_or_else(|| "Male".to_string()),
        _ => "Male".to_string(),
    };
    let normalized = if gender.to_lowercase().starts_with('f') {
        "Female"
    } else {
        "Male"
    };
    let app_dir = app_handle
        .path()
        .app_data_dir()
        .map_err(|e| e.to_string())?;
    let vf = voice_config_for(normalized, &app_dir).folder;
    let vf_path = std::path::PathBuf::from(&vf);
    let hrs_file = vf_path.join(format!("HRS{}.mp3", hour));
    let min_file = vf_path.join(format!("MIN{}.mp3", minute));

    tracing::info!(
        "[TIME] local {}:{} gender={} hrs={} min={}",
        hour, minute, normalized, hrs_file.exists(), min_file.exists()
    );

    let mut played = Vec::new();
    if hrs_file.exists() {
        audio.send(PlayerCommand::DuckVoice(hrs_file.to_string_lossy().to_string()));
        played.push(format!("HRS{}", hour));
    }
    if min_file.exists() {
        audio.send(PlayerCommand::DuckVoice(min_file.to_string_lossy().to_string()));
        played.push(format!("MIN{}", minute));
    }
    if played.is_empty() {
        return Err(format!(
            "no hay voces para {}:{} en {:?}",
            hour, minute, vf_path
        ));
    }
    Ok(format!("{}:{} {}", hour, minute, played.join(" + ")))
}

/// Reproduce el audio pregrabado del clima actual (intro opcional +
/// temperatura) sobre la música. Devuelve la frase descriptiva o un
/// error.
#[tauri::command]
async fn play_weather_announcement(
    app_handle: tauri::AppHandle,
    audio: tauri::State<'_, Arc<AudioEngine>>,
    weather: tauri::State<'_, Arc<weather::WeatherService>>,
    db: tauri::State<'_, Arc<Database>>,
) -> Result<String, String> {
    let cfg = match db.get_setting("weather_config").await {
        Ok(Some(s)) => serde_json::from_str::<weather::WeatherConfig>(&s)
            .map_err(|e| format!("config de clima inválida: {e}"))?,
        Ok(None) => return Err("anuncio del clima no configurado".into()),
        Err(e) => return Err(format!("leyendo config: {e}")),
    };

    let app_data_dir = app_handle
        .path()
        .app_data_dir()
        .map_err(|e| format!("app_data_dir: {e}"))?;
    let (paths, phrase) = weather.announce(&cfg, &app_data_dir).await?;

    for path in paths {
        audio.send(PlayerCommand::DuckVoice(
            path.to_string_lossy().to_string(),
        ));
    }

    Ok(phrase)
}

#[tauri::command]
async fn get_weather_config(
    db: tauri::State<'_, Arc<Database>>,
) -> Result<Option<weather::WeatherConfig>, String> {
    let raw = db
        .get_setting("weather_config")
        .await
        .map_err(|e| e.to_string())?;
    match raw {
        Some(s) => serde_json::from_str(&s)
            .map(Some)
            .map_err(|e| format!("parse weather_config: {e}")),
        None => Ok(None),
    }
}

#[tauri::command]
async fn set_weather_config(
    db: tauri::State<'_, Arc<Database>>,
    config: weather::WeatherConfig,
) -> Result<(), String> {
    let json = serde_json::to_string(&config).map_err(|e| e.to_string())?;
    db.set_setting("weather_config", &json)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn get_weather_preview(
    app_handle: tauri::AppHandle,
    db: tauri::State<'_, Arc<Database>>,
) -> Result<String, String> {
    let raw = db
        .get_setting("weather_config")
        .await
        .map_err(|e| e.to_string())?;
    let cfg: weather::WeatherConfig = match raw {
        Some(s) => serde_json::from_str(&s)
            .map_err(|e| format!("parse: {e}"))?,
        None => return Err("no hay config de clima".into()),
    };
    let app_data_dir = app_handle
        .path()
        .app_data_dir()
        .map_err(|e| format!("app_data_dir: {e}"))?;
    let voices_dir = weather::WeatherService::voices_dir(&app_data_dir);
    Ok(format!(
        "Ciudad: {} (cache {}s, auto cada {} canciones). Audios en: {}",
        cfg.city,
        cfg.cache_ttl_secs,
        cfg.auto_interval,
        voices_dir.display()
    ))
}

/// Devuelve la temperatura actual (cacheada si está fresca) sin
/// reproducir audio. Útil para mostrar en el panel del Operador.
#[tauri::command]
async fn get_weather_current_temp(
    weather: tauri::State<'_, Arc<weather::WeatherService>>,
    db: tauri::State<'_, Arc<Database>>,
) -> Result<f64, String> {
    let cfg = match db.get_setting("weather_config").await {
        Ok(Some(s)) => serde_json::from_str::<weather::WeatherConfig>(&s)
            .map_err(|e| format!("config de clima inválida: {e}"))?,
        Ok(None) => return Err("anuncio del clima no configurado".into()),
        Err(e) => return Err(format!("leyendo config: {e}")),
    };
    weather.current_temp(&cfg).await
}

/// Abre la carpeta de voces del clima en el explorador de archivos
/// nativo (`xdg-open`, `open` o `explorer` según SO).
#[tauri::command]
fn open_weather_voices_folder(
    app_handle: tauri::AppHandle,
) -> Result<String, String> {
    let app_data_dir = app_handle
        .path()
        .app_data_dir()
        .map_err(|e| format!("app_data_dir: {e}"))?;
    let dir = weather::WeatherService::voices_dir(&app_data_dir);
    std::fs::create_dir_all(&dir)
        .map_err(|e| format!("creando {}: {}", dir.display(), e))?;
    let path_str = dir.to_string_lossy().to_string();

    #[cfg(target_os = "linux")]
    let cmd = "xdg-open";
    #[cfg(target_os = "macos")]
    let cmd = "open";
    #[cfg(target_os = "windows")]
    let cmd = "explorer";

    std::process::Command::new(cmd)
        .arg(&dir)
        .spawn()
        .map_err(|e| format!("ejecutando `{}`: {}", cmd, e))?;
    Ok(path_str)
}

#[tauri::command]
fn list_mic_devices() -> Vec<String> {
    audio::mic::MicCapture::list_devices()
}

#[tauri::command]
fn mic_start(
    state: tauri::State<'_, Arc<audio::mic::MicCapture>>,
    mixer: tauri::State<'_, Arc<audio::mixer::Mixer>>,
    device: String,
) -> Result<(), String> {
    state.start(&device)?;
    *mixer.voice_active.lock() = true;
    Ok(())
}

#[tauri::command]
fn mic_stop(
    state: tauri::State<'_, Arc<audio::mic::MicCapture>>,
    mixer: tauri::State<'_, Arc<audio::mixer::Mixer>>,
) {
    state.stop();
    *mixer.voice_active.lock() = false;
}

#[tauri::command]
fn mic_set_gain(state: tauri::State<'_, Arc<audio::mic::MicCapture>>, gain: f32) {
    state.set_gain(gain);
}

#[tauri::command]
fn mic_get_level(state: tauri::State<'_, Arc<audio::mic::MicCapture>>) -> f32 {
    *state.level.lock()
}

#[tauri::command]
fn set_voice_active(mixer: tauri::State<'_, Arc<audio::mixer::Mixer>>, active: bool) {
    *mixer.voice_active.lock() = active;
}

#[tauri::command]
fn set_ducking(mixer: tauri::State<'_, Arc<audio::mixer::Mixer>>, level: f32) {
    *mixer.ducking.lock() = level.clamp(0.0, 1.0);
}

#[tauri::command]
fn get_ducking(mixer: tauri::State<'_, Arc<audio::mixer::Mixer>>) -> f32 {
    *mixer.ducking.lock()
}

#[tauri::command]
fn play_sound_button(audio: tauri::State<'_, Arc<AudioEngine>>, path: String) {
    audio.send(PlayerCommand::DuckVoice(path));
}

#[tauri::command]
async fn set_voice_config(
    app_handle: tauri::AppHandle,
    audio: tauri::State<'_, Arc<AudioEngine>>,
    db: tauri::State<'_, Arc<Database>>,
    interval: usize,
    gender: String,
) -> Result<(), String> {
    let app_dir = app_handle
        .path()
        .app_data_dir()
        .map_err(|e| e.to_string())?;
    let cfg = voice_config_for(&gender, &app_dir);
    let cfg_json = serde_json::json!({
        "interval": interval,
        "gender": cfg.gender,
    })
    .to_string();
    db.set_setting("voice_config", &cfg_json)
        .await
        .map_err(|e| e.to_string())?;
    audio.send(PlayerCommand::SetVoiceConfig(interval, cfg.folder));
    Ok(())
}

#[tauri::command]
async fn set_setting(
    state: tauri::State<'_, Arc<Database>>,
    key: String,
    value: String,
) -> Result<(), String> {
    state.set_setting(&key, &value).await.map_err(|e| e.to_string())
}

#[tauri::command]
async fn get_setting(
    state: tauri::State<'_, Arc<Database>>,
    key: String,
) -> Result<Option<String>, String> {
    state.get_setting(&key).await.map_err(|e| e.to_string())
}

#[tauri::command]
fn stream_connect(streamer: tauri::State<'_, Arc<Streamer>>, config: streaming::StreamConfig) {
    streamer.send(streaming::StreamCommand::Connect(config));
}

#[tauri::command]
fn stream_disconnect(streamer: tauri::State<'_, Arc<Streamer>>) {
    streamer.send(streaming::StreamCommand::Disconnect);
}

#[tauri::command]
fn list_directory(path: String) -> Result<Vec<DirEntry>, String> {
    let dir = std::path::Path::new(&path);
    if !dir.is_dir() {
        return Err("no es un directorio".into());
    }
    let mut entries: Vec<DirEntry> = Vec::new();
    for entry in std::fs::read_dir(dir).map_err(|e| e.to_string())? {
        let entry = entry.map_err(|e| e.to_string())?;
        let name = entry.file_name().to_string_lossy().to_string();
        if name.starts_with('.') {
            continue;
        }
        let path = entry.path().to_string_lossy().to_string();
        let is_dir = entry.file_type().map(|t| t.is_dir()).unwrap_or(false);
        let is_audio = !is_dir && is_audio_file(&name);
        // El FileBrowser solo lista audio + carpetas; los archivos no-audio
        // se ocultan para mantener la vista enfocada en contenido reproducible.
        // Los directorios siempre se listan para permitir la navegación.
        if !is_dir && !is_audio {
            continue;
        }
        entries.push(DirEntry {
            name,
            path,
            is_dir,
            is_audio,
        });
    }
    entries.sort_by(|a, b| b.is_dir.cmp(&a.is_dir).then(a.name.cmp(&b.name)));
    Ok(entries)
}

#[tauri::command]
fn list_audio_files(path: String) -> Result<Vec<String>, String> {
    let dir = std::path::Path::new(&path);
    if !dir.is_dir() {
        return Err("no es un directorio".to_string());
    }
    let mut files: Vec<String> = Vec::new();
    for entry in std::fs::read_dir(dir).map_err(|e| e.to_string())? {
        let entry = entry.map_err(|e| e.to_string())?;
        let name = entry.file_name().to_string_lossy().to_string();
        if is_audio_file(&name) {
            files.push(entry.path().to_string_lossy().to_string());
        }
    }
    files.sort();
    Ok(files)
}

#[tauri::command]
async fn secure_get(
    state: tauri::State<'_, Arc<SecureStore>>,
    key: String,
) -> Result<Option<String>, String> {
    state.get(&key).map_err(|e| e.to_string())
}

#[tauri::command]
fn secure_set(
    state: tauri::State<'_, Arc<SecureStore>>,
    key: String,
    value: String,
) -> Result<(), String> {
    state.set(&key, &value).map_err(|e| e.to_string())
}

#[tauri::command]
fn secure_delete(state: tauri::State<'_, Arc<SecureStore>>, key: String) -> Result<(), String> {
    state.delete(&key).map_err(|e| e.to_string())
}

/// Loop async que escucha el canal `weather_rx` y dispara el anuncio
/// del clima cuando se le pide. Usado para el auto-disparo desde el
/// run loop del audio engine.
///
/// Errors se loguean pero NO se devuelven al run loop (no hay UI que
/// mostrar para el auto-disparo).
async fn weather_worker_loop(
    audio: Arc<AudioEngine>,
    weather: Arc<weather::WeatherService>,
    db: Arc<Database>,
    app_handle: tauri::AppHandle,
    weather_rx: crossbeam_channel::Receiver<()>,
) {
    while let Ok(()) = weather_rx.recv() {
        // Leer config
        let cfg = match db.get_setting("weather_config").await {
            Ok(Some(s)) => match serde_json::from_str::<weather::WeatherConfig>(&s) {
                Ok(c) => c,
                Err(e) => {
                    tracing::error!("[WEATHER-AUTO] config inválida: {}", e);
                    continue;
                }
            },
            Ok(None) => {
                tracing::warn!("[WEATHER-AUTO] sin config, skip");
                continue;
            }
            Err(e) => {
                tracing::error!("[WEATHER-AUTO] leyendo config: {}", e);
                continue;
            }
        };

        if !cfg.enabled || cfg.auto_interval == 0 {
            continue;
        }

        let app_data_dir = match app_handle.path().app_data_dir() {
            Ok(p) => p,
            Err(e) => {
                tracing::error!("[WEATHER-AUTO] app_data_dir: {}", e);
                continue;
            }
        };

        match weather.announce(&cfg, &app_data_dir).await {
            Ok((paths, phrase)) => {
                for path in paths {
                    audio.send(PlayerCommand::DuckVoice(
                        path.to_string_lossy().to_string(),
                    ));
                }
                tracing::info!("[WEATHER-AUTO] {}", phrase);
            }
            Err(e) => {
                tracing::error!("[WEATHER-AUTO] {}", e);
            }
        }
    }
}

pub fn run() {
    let log_buffer = logs::LogBuffer::new();
    init_tracing(log_buffer.clone());

    tauri::Builder::default()
        .plugin(tauri_plugin_shell::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_fs::init())
        .plugin(tauri_plugin_process::init())
        .plugin(tauri_plugin_notification::init())
        .setup(move |app| {
            let app_dir = app
                .path()
                .app_data_dir()
                .map_err(|e| format!("resolviendo app_data_dir: {}", e))?;
            std::fs::create_dir_all(&app_dir).ok();

            let db_path = app_dir.join("ipstream.db");
            let database = Arc::new(
                Database::new(db_path.to_str().ok_or("ruta db inválida")?)
                    .map_err(|e| format!("iniciando db: {}", e))?,
            );

            init_voices(&app_dir, &database);

            let secure = Arc::new(
                SecureStore::open(&app_dir, SECURE_PASSWORD)
                    .map_err(|e| format!("iniciando vault: {}", e))?,
            );

            let streamer = Arc::new(Streamer::new());
            let mic_capture = Arc::new(audio::mic::MicCapture::new());
            let mic_samples = mic_capture.samples.clone();
            // Leer config de clima de DB para saber el auto_interval
            // antes de construir el engine.
            let weather_interval: usize = tauri::async_runtime::block_on(async {
                match database.get_setting("weather_config").await {
                    Ok(Some(s)) => serde_json::from_str::<weather::WeatherConfig>(&s)
                        .map(|c| c.auto_interval)
                        .unwrap_or(0),
                    _ => 0,
                }
            });
            // Crear el channel del clima ANTES de construir el engine,
            // para poder pasárselo.
            let (weather_tx, weather_rx) = crossbeam_channel::unbounded::<()>();
            let (engine, worker) = AudioEngine::with_mic(
                streamer.clone(),
                mic_samples.clone(),
                mic_capture.clone(),
                weather_tx.clone(),
                weather_interval,
            );
            let audio_engine = Arc::new(engine);
            std::thread::Builder::new()
                .name("audio-engine".into())
                .spawn(move || worker.run())
                .ok();

            // WeatherService: trae temperatura de Open-Meteo y busca
            // el audio pregrabado en `voices/weather/`.
            let weather_service = Arc::new(weather::WeatherService::new());
            tracing::info!("[INIT] weather service listo");

            // Worker async que escucha "auto-disparar clima" desde
            // el run loop del audio engine. Genera el audio y lo
            // inyecta vía DuckVoice.
            {
                let audio_for_weather = audio_engine.clone();
                let weather_for_worker = weather_service.clone();
                let db_for_weather = database.clone();
                let app_handle_for_weather = app.handle().clone();
                tauri::async_runtime::spawn(async move {
                    weather_worker_loop(
                        audio_for_weather,
                        weather_for_worker,
                        db_for_weather,
                        app_handle_for_weather,
                        weather_rx,
                    )
                    .await;
                });
            }

            {
                let db_for_stream = database.clone();
                let secure_for_stream = secure.clone();
                tauri::async_runtime::block_on(async move {
                    match db_for_stream.get_setting("stream_config").await {
                        Ok(Some(json)) => {
                            match serde_json::from_str::<streaming::StreamConfig>(&json) {
                                Ok(mut cfg) => {
                                    if let Ok(Some(pw)) =
                                        secure_for_stream.get("icecast_password")
                                    {
                                        cfg.password = pw;
                                    }
                                    if cfg.password.is_empty() {
                                        tracing::warn!(
                                            "[INIT] stream config cargada sin password en vault; el botón 'Conectar transmisión' va a pedir configurarla en Settings"
                                        );
                                    } else {
                                        tracing::info!(
                                            "[INIT] stream config lista para {}:{}; esperando que el operador presione 'Conectar transmisión' en el dashboard",
                                            cfg.host,
                                            cfg.port
                                        );
                                    }
                                }
                                Err(e) => {
                                    tracing::warn!(
                                        "[INIT] stream_config en DB es inválida: {}",
                                        e
                                    );
                                }
                            }
                        }
                        Ok(None) => {
                            tracing::info!(
                                "[INIT] sin stream_config guardada; el botón 'Conectar transmisión' no va a funcionar hasta configurarla en Settings"
                            );
                        }
                        Err(e) => {
                            tracing::warn!("[INIT] error leyendo stream_config: {}", e);
                        }
                    }
                });
            }

            // Restaurar la cola AL AIRE desde la DB y persistir cambios de
            // posición a medida que el operador interactúa. El motor arranca
            // siempre en estado Stopped: la reproducción es decisión del
            // operador al volver.
            let db_for_restore = database.clone();
            let engine_for_restore = audio_engine.clone();
            tauri::async_runtime::block_on(async move {
                if let Ok(pid) = db_for_restore.get_on_air_playlist_id().await {
                    if let Ok(tracks) = db_for_restore.get_playlist_tracks(pid).await {
                        let paths: Vec<String> = tracks.into_iter().map(|t| t.path).collect();
                        if !paths.is_empty() {
                            let saved_idx = db_for_restore
                                .get_setting("on_air_current_index")
                                .await
                                .ok()
                                .flatten()
                                .and_then(|s| s.parse::<usize>().ok())
                                .unwrap_or(0)
                                .min(paths.len().saturating_sub(1));
                            engine_for_restore.send(PlayerCommand::SetQueue(paths));
                            if saved_idx > 0 {
                                engine_for_restore.send(PlayerCommand::SetCurrentIndex(saved_idx));
                            }
                        }
                    }
                }
            });

            // Hilo de eventos para el frontend.
            let engine_for_events = audio_engine.clone();
            let streamer_for_events = streamer.clone();
            let app_handle = app.handle().clone();

            std::thread::Builder::new()
                .name("event-emitter".into())
                .spawn(move || {
                    let mut last_track: Option<audio::TrackInfo> = None;
                    while engine_for_events.is_running() {
                        let snap = engine_for_events.snapshot.lock().clone();
                        if let Err(e) = app_handle.emit("engine-snapshot", &snap) {
                            tracing::warn!("emit engine-snapshot: {}", e);
                        }
                        if !tracks_equal(&snap.track, &last_track) {
                            last_track = snap.track.clone();
                            let _ = app_handle.emit("track-changed", &snap.track);
                        }
                        let status = streamer_for_events.last_status.lock().clone();
                        let _ = app_handle.emit("stream-status", &status);
                        std::thread::sleep(Duration::from_millis(250));
                    }
                })
                .ok();

            // Scheduler.
            let scheduler = Scheduler::new();
            scheduler.start(database.clone(), audio_engine.command_tx());

            let audio_mixer = audio_engine.mixer.clone();

            app.manage(database);
            app.manage(audio_engine.clone());
            app.manage(streamer.clone());
            app.manage(scheduler);
            app.manage(mic_capture);
            app.manage(audio_mixer);
            app.manage(secure);
            app.manage(weather_service);
            app.manage(weather_tx);
            app.manage(log_buffer.clone());

            // Handler de shutdown limpio: detener scheduler, audio, stream.
            let streamer_for_shutdown = streamer.clone();
            let engine_for_shutdown = audio_engine.clone();
            std::thread::Builder::new()
                .name("shutdown-watcher".into())
                .spawn(move || {
                    wait_for_shutdown();
                    tracing::info!("apagado: deteniendo audio y stream");
                    engine_for_shutdown.send(PlayerCommand::Stop);
                    streamer_for_shutdown.send(streaming::StreamCommand::Disconnect);
                })
                .ok();

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_playlists,
            create_playlist,
            get_playlist_tracks,
            get_track_count,
            get_logs,
            clear_logs,
            push_frontend_log,
            set_loop_queue,
            play,
            play_index,
            hydrate_track,
            hydrate_playlist_tracks,
            pause,
            resume,
            stop_playback,
            next_track,
            previous_track,
            set_volume,
            set_voice_config,
            play_sound_button,
            play_time_announcement,
            play_weather_announcement,
            get_weather_config,
            set_weather_config,
            get_weather_preview,
            get_weather_current_temp,
            open_weather_voices_folder,
            list_mic_devices,
            mic_start,
            mic_stop,
            mic_set_gain,
            mic_get_level,
            set_ducking,
            get_ducking,
            set_voice_active,
            add_to_queue,
            set_queue,
            clear_queue,
            get_engine_snapshot,
            get_position,
            get_queue,
            get_vu,
            get_music_level,
            get_vu_level,
            get_schedule_events,
            create_schedule_event,
            delete_schedule_event,
            toggle_schedule_event,
            get_on_air_playlist_id,
            get_on_air_tracks,
            append_to_on_air,
            insert_on_air_at,
            remove_from_on_air,
            reorder_on_air,
            clear_on_air,
            load_playlist_into_on_air,
            replace_on_air_with_playlist,
            save_on_air_as_playlist,
            add_track_to_playlist,
            append_paths_to_playlist,
            remove_track_from_playlist,
            reorder_playlist_track,
            delete_playlist,
            delete_track,
            set_setting,
            get_setting,
            list_directory,
            list_audio_files,
            stream_connect,
            stream_disconnect,
            secure_get,
            secure_set,
            secure_delete,
        ])
        .run(tauri::generate_context!())
        .expect("error mientras corría tauri");
}

fn wait_for_shutdown() {
    use std::sync::atomic::{AtomicBool, Ordering};
    static DONE: AtomicBool = AtomicBool::new(false);
    if DONE.swap(true, Ordering::SeqCst) {
        return;
    }
    let _ = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map(|rt| {
            rt.block_on(async {
                let ctrl_c = tokio::signal::ctrl_c();
                #[cfg(unix)]
                let term = async {
                    let mut sig = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
                        .expect("signal handler");
                    sig.recv().await;
                };
                #[cfg(not(unix))]
                let term = std::future::pending::<()>();
                tokio::select! {
                    _ = ctrl_c => {}
                    _ = term => {}
                }
            });
        });
}

fn init_tracing(buffer: logs::LogBuffer) {
    let filter = EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| EnvFilter::new("info,ipstream_estudio_lib=debug"));
    let _ = tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_writer(buffer)
        .with_ansi(false)
        .try_init();
}

fn tracks_equal(a: &Option<audio::TrackInfo>, b: &Option<audio::TrackInfo>) -> bool {
    match (a, b) {
        (Some(x), Some(y)) => x.path == y.path,
        (None, None) => true,
        _ => false,
    }
}

use std::time::Duration;

fn init_voices(app_dir: &std::path::Path, database: &Arc<Database>) {
    let voices_target = app_dir.join("voices");
    if let Some(resource_dir_os) = std::env::var_os("RESOURCE_DIR") {
        let voices_source =
            std::path::PathBuf::from(resource_dir_os).join("resources/voices");
        if voices_source.exists() {
            let _ = std::fs::create_dir_all(&voices_target);
            if let Ok(entries) = std::fs::read_dir(&voices_source) {
                for entry in entries.flatten() {
                    let name = entry.file_name();
                    let src = entry.path();
                    let dst = voices_target.join(&name);
                    if entry.file_type().map(|t| t.is_dir()).unwrap_or(false) {
                        // Copia la subcarpeta entera (male/, female/,
                        // weather/). Si ya existe, no hace nada
                        // (preserva archivos que el usuario haya
                        // agregado a mano, p.ej. intro.mp3).
                        let _ = copy_dir_recursive(&src, &dst);
                    } else {
                        if !dst.exists() {
                            let _ = std::fs::copy(&src, &dst);
                        }
                    }
                }
            }
            tracing::info!("voces inicializadas en {:?}", voices_target);
        }
    }
    let male_dir = voices_target.join("male");
    if male_dir.exists() {
        let cfg = serde_json::json!({"interval": 5, "gender": "Male"}).to_string();
        let db_clone = database.clone();
        std::thread::spawn(move || {
            let rt = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build();
            if let Ok(rt) = rt {
                rt.block_on(async move {
                    let _ = db_clone.set_setting("voice_config", &cfg).await;
                });
            }
        });
    }
}

fn copy_dir_recursive(src: &std::path::Path, dst: &std::path::Path) -> std::io::Result<()> {
    if dst.exists() {
        return Ok(());
    }
    std::fs::create_dir_all(dst)?;
    for entry in std::fs::read_dir(src)? {
        let entry = entry?;
        let file_type = entry.file_type()?;
        let name = entry.file_name();
        let src_path = entry.path();
        let dst_path = dst.join(&name);
        if file_type.is_dir() {
            copy_dir_recursive(&src_path, &dst_path)?;
        } else {
            std::fs::copy(&src_path, &dst_path)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{is_audio_file, list_directory};
    use std::fs;

    /// Test principal: list_directory solo devuelve audio + directorios;
    /// oculta archivos no-audio (.txt, .jpg, etc.).
    #[test]
    fn list_directory_filters_non_audio_files() {
        let tmp = std::env::temp_dir().join(format!("ipstream_fb_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();

        // Mezcla de tipos: debe entrar a la lista | debe ocultarse
        fs::write(tmp.join("song.mp3"), b"fake").unwrap();      // audio: keep
        fs::write(tmp.join("track.flac"), b"fake").unwrap();    // audio: keep
        fs::write(tmp.join("notes.txt"), b"x").unwrap();        // texto: hide
        fs::write(tmp.join("cover.jpg"), b"x").unwrap();        // imagen: hide
        fs::create_dir(tmp.join("subdir")).unwrap();            // dir: keep
        fs::write(tmp.join("subdir/inner.ogg"), b"fake").unwrap();
        fs::write(tmp.join(".hidden.mp3"), b"fake").unwrap();  // dotfile: hide

        let entries = list_directory(tmp.to_string_lossy().to_string()).unwrap();
        let names: Vec<&str> = entries.iter().map(|e| e.name.as_str()).collect();

        // Audio + directorios sí aparecen
        assert!(names.contains(&"song.mp3"), "should keep song.mp3, got {:?}", names);
        assert!(names.contains(&"track.flac"), "should keep track.flac, got {:?}", names);
        assert!(names.contains(&"subdir"), "should keep subdir, got {:?}", names);

        // No-audio se oculta
        assert!(!names.contains(&"notes.txt"), "should hide notes.txt, got {:?}", names);
        assert!(!names.contains(&"cover.jpg"), "should hide cover.jpg, got {:?}", names);

        // Dotfiles siempre se ocultan
        assert!(!names.contains(&".hidden.mp3"), "should hide dotfile, got {:?}", names);

        // Ningún archivo listado es no-audio
        for e in &entries {
            assert!(e.is_dir || e.is_audio, "non-audio leaked: {:?}", e);
        }

        fs::remove_dir_all(&tmp).ok();
    }

    /// Subdirectorios se listan recursivamente solo en una capa (read_dir no
    /// es recursivo por sí mismo). Verificamos que el contenido de un
    /// subdirectorio listado no aparece en el nivel padre.
    #[test]
    fn list_directory_does_not_recurse() {
        let tmp = std::env::temp_dir().join(format!("ipstream_fb2_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();
        fs::create_dir(tmp.join("sub")).unwrap();
        fs::write(tmp.join("sub/nested.mp3"), b"x").unwrap();
        fs::write(tmp.join("top.wav"), b"x").unwrap();

        let entries = list_directory(tmp.to_string_lossy().to_string()).unwrap();
        let names: Vec<&str> = entries.iter().map(|e| e.name.as_str()).collect();

        assert!(names.contains(&"top.wav"));
        assert!(names.contains(&"sub"));
        assert!(!names.contains(&"nested.mp3"), "should not recurse, got {:?}", names);

        fs::remove_dir_all(&tmp).ok();
    }

    #[test]
    fn is_audio_recognizes_supported_extensions() {
        for ok in ["song.mp3", "track.MP3", "a.flac", "x.WAV", "y.ogg", "z.m4a", "q.aac"] {
            assert!(is_audio_file(ok), "should be audio: {ok}");
        }
        for bad in ["notes.txt", "cover.jpg", "video.mp4", "data.json", "noext", ".mp3"] {
            assert!(!is_audio_file(bad), "should NOT be audio: {bad}");
        }
    }
}
