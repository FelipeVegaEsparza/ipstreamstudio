use crate::db::Track;
use lofty::file::{AudioFile, TaggedFileExt};
use lofty::tag::Accessor;
use lofty::read_from_path;
use std::fs;
use std::path::Path;

const AUDIO_EXTENSIONS: &[&str] = &["mp3", "aac", "m4a", "ogg", "flac", "wav"];

pub fn is_audio_file(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|e| AUDIO_EXTENSIONS.contains(&e.to_lowercase().as_str()))
        .unwrap_or(false)
}

fn format_from_extension(path: &Path) -> String {
    path.extension()
        .and_then(|e| e.to_str())
        .unwrap_or("unknown")
        .to_lowercase()
}

pub fn read_metadata(path: &Path) -> Track {
    let file_size = fs::metadata(path).map(|m| m.len() as i64).unwrap_or(0);
    let file_format = format_from_extension(path);

    let mut track = Track {
        id: 0,
        path: path.to_string_lossy().to_string(),
        title: None,
        artist: None,
        album: None,
        genre: None,
        duration: None,
        sample_rate: None,
        bitrate: None,
        file_size,
        file_format,
        created_at: String::new(),
    };

    if let Ok(file) = read_from_path(path) {
        let props = file.properties();
        track.duration = Some(props.duration().as_secs_f64());
        track.sample_rate = props.sample_rate().map(|r| r as i32);
        track.bitrate = props.audio_bitrate().map(|b| b as i32);

        if let Some(tag) = file.tags().first() {
            track.title = tag.title().map(|s| s.to_string());
            track.artist = tag.artist().map(|s| s.to_string());
            track.album = tag.album().map(|s| s.to_string());
            track.genre = tag.genre().map(|s| s.to_string());
        }
    }

    track
}

pub fn get_bitrate(path: &str) -> Option<u32> {
    read_from_path(path).ok().and_then(|f| f.properties().audio_bitrate())
}

pub fn get_duration_seconds(path: &str) -> Option<f64> {
    read_from_path(path)
        .ok()
        .map(|f| f.properties().duration().as_secs_f64())
}
