export interface Track {
  id: number;
  path: string;
  title: string | null;
  artist: string | null;
  album: string | null;
  genre: string | null;
  duration: number | null;
  sample_rate: number | null;
  bitrate: number | null;
  file_size: number;
  file_format: string;
  created_at: string;
}

/** Sentinel que identifica un item virtual de "locución de hora" en la cola. */
export const TIME_ANNOUNCEMENT_SENTINEL = "__TIME_ANNOUNCEMENT__";

/** Tipo discriminado de item en la cola: track de audio o locución de hora. */
export type QueueItem = Track; // por ahora mismo shape; el path marca el kind

export function isTimeAnnouncement(track: Track): boolean {
  return track.path === TIME_ANNOUNCEMENT_SENTINEL;
}

export interface Playlist {
  id: number;
  name: string;
  description: string | null;
  is_on_air: boolean;
  created_at: string;
}

export type ScheduleEventType = "playlist" | "ad" | "jingle" | "news";
export type QueueMode = "append" | "replace";

export interface ScheduleEvent {
  id: number;
  name: string;
  event_type: ScheduleEventType;
  target_id: number | null;
  start_time: string;
  end_time: string | null;
  days_of_week: string | null;
  repeat_type: "none" | "daily" | "weekly" | "monthly";
  enabled: boolean;
  queue_mode: QueueMode;
  last_fired_at: string | null;
}

export interface LogEntry {
  id: number;
  level: string;
  message: string;
  created_at: string;
}

export interface DirEntry {
  name: string;
  path: string;
  is_dir: boolean;
  is_audio: boolean;
}

export type PlayerState = "Stopped" | "Playing" | "Paused";

export interface TrackInfo {
  path: string;
  title: string;
  duration: number;
  position: number;
}

export interface VUData {
  bands: number[];
}

export interface EngineSnapshot {
  state: PlayerState;
  track: TrackInfo | null;
  position: number;
  queue: string[];
  queue_index: number;
  vu: VUData;
  vu_level: number;
  music_level: number;
  mic_level: number;
  loop_queue: boolean;
}

export type StreamStatus =
  | "Disconnected"
  | "Connecting"
  | "Connected"
  | { Error: string };

export interface StreamConfig {
  host: string;
  port: number;
  username: string;
  password: string;
  mountpoint: string;
  protocol: "Icecast" | "ShoutcastV1" | "ShoutcastV2";
  bitrate: number;
  format: "Mp3" | "Ogg" | "Aac";
}

export interface WeatherConfig {
  enabled: boolean;
  city: string;
  cache_ttl_secs: number;
  auto_interval: number;
}

export interface SoundButton {
  label: string;
  path: string;
  shortcut: number; // 0 = sin atajo, 1-9 = tecla de acceso rápido
}

export interface VoiceConfig {
  interval: number;
  gender: "Male" | "Female";
}
