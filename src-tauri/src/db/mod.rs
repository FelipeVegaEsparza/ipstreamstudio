use rusqlite::{params, Connection, OptionalExtension, Result};
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::sync::Arc;
use tokio::sync::Mutex;

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct Track {
    pub id: i64,
    pub path: String,
    pub title: Option<String>,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub genre: Option<String>,
    pub duration: Option<f64>,
    pub sample_rate: Option<i32>,
    pub bitrate: Option<i32>,
    pub file_size: i64,
    pub file_format: String,
    pub created_at: String,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct Playlist {
    pub id: i64,
    pub name: String,
    pub description: Option<String>,
    pub is_on_air: bool,
    pub created_at: String,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct PlaylistTrack {
    pub id: i64,
    pub playlist_id: i64,
    pub track_id: i64,
    pub position: i32,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct ScheduleEvent {
    pub id: i64,
    pub name: String,
    pub event_type: String,
    pub target_id: Option<i64>,
    pub start_time: String,
    pub end_time: Option<String>,
    pub days_of_week: Option<String>,
    pub repeat_type: String,
    pub enabled: bool,
    pub queue_mode: String,
    pub last_fired_at: Option<String>,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct LogEntry {
    pub id: i64,
    pub level: String,
    pub message: String,
    pub created_at: String,
}

pub struct Database {
    conn: Arc<Mutex<Connection>>,
}

impl Database {
    pub fn new(path: &str) -> Result<Self> {
        let conn = Connection::open(Path::new(path))?;
        Self::from_connection(conn)
    }

    pub fn new_in_memory() -> Result<Self> {
        let conn = Connection::open_in_memory()?;
        Self::from_connection(conn)
    }

    fn from_connection(conn: Connection) -> Result<Self> {
        conn.execute_batch(
            "PRAGMA journal_mode=WAL;
             PRAGMA foreign_keys=ON;
             PRAGMA busy_timeout=5000;
             PRAGMA synchronous=NORMAL;",
        )?;
        Self::apply_migrations(&conn)?;
        let db = Self {
            conn: Arc::new(Mutex::new(conn)),
        };
        Ok(db)
    }

    pub async fn insert_track(&self, track: &Track) -> Result<i64> {
        let conn = self.conn.lock().await;
        conn.execute(
            "INSERT OR IGNORE INTO tracks (path, title, artist, album, genre, duration, sample_rate, bitrate, file_size, file_format)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            params![
                track.path, track.title, track.artist, track.album, track.genre,
                track.duration, track.sample_rate, track.bitrate,
                track.file_size, track.file_format,
            ],
        )?;
        Ok(conn.last_insert_rowid())
    }

    pub async fn get_track_by_id(&self, id: i64) -> Result<Option<Track>> {
        let conn = self.conn.lock().await;
        let mut stmt = conn.prepare(
            "SELECT id, path, title, artist, album, genre, duration, sample_rate, bitrate, file_size, file_format, created_at
             FROM tracks WHERE id = ?1",
        )?;
        let mut rows = stmt.query(params![id])?;
        if let Some(row) = rows.next()? {
            Ok(Some(Track {
                id: row.get(0)?,
                path: row.get(1)?,
                title: row.get(2)?,
                artist: row.get(3)?,
                album: row.get(4)?,
                genre: row.get(5)?,
                duration: row.get(6)?,
                sample_rate: row.get(7)?,
                bitrate: row.get(8)?,
                file_size: row.get(9)?,
                file_format: row.get(10)?,
                created_at: row.get(11)?,
            }))
        } else {
            Ok(None)
        }
    }

    pub async fn update_track_metadata(&self, id: i64, t: &Track) -> Result<()> {
        let conn = self.conn.lock().await;
        conn.execute(
            "UPDATE tracks SET title=?1, artist=?2, album=?3, genre=?4,
             duration=?5, sample_rate=?6, bitrate=?7, file_size=?8
             WHERE id=?9",
            params![
                t.title, t.artist, t.album, t.genre,
                t.duration, t.sample_rate, t.bitrate, t.file_size, id,
            ],
        )?;
        Ok(())
    }

    pub async fn delete_track(&self, id: i64) -> Result<()> {
        let conn = self.conn.lock().await;
        conn.execute("DELETE FROM tracks WHERE id = ?1", params![id])?;
        Ok(())
    }

    pub async fn get_track_count(&self) -> Result<i64> {
        let conn = self.conn.lock().await;
        conn.query_row("SELECT COUNT(*) FROM tracks", [], |row| row.get(0))
    }

    // --- Playlists ---

    pub async fn create_playlist(&self, name: &str, description: Option<&str>) -> Result<i64> {
        let conn = self.conn.lock().await;
        conn.execute(
            "INSERT INTO playlists (name, description, is_on_air) VALUES (?1, ?2, 0)",
            params![name, description],
        )?;
        Ok(conn.last_insert_rowid())
    }

    pub async fn get_playlists(&self) -> Result<Vec<Playlist>> {
        let conn = self.conn.lock().await;
        let mut stmt = conn.prepare(
            "SELECT id, name, description, is_on_air, created_at FROM playlists ORDER BY is_on_air DESC, name",
        )?;
        let rows = stmt
            .query_map([], |row| {
                Ok(Playlist {
                    id: row.get(0)?,
                    name: row.get(1)?,
                    description: row.get(2)?,
                    is_on_air: row.get::<_, i32>(3)? != 0,
                    created_at: row.get(4)?,
                })
            })?
            .collect::<Result<Vec<_>>>()?;
        Ok(rows)
    }

    pub async fn delete_playlist(&self, id: i64) -> Result<()> {
        let conn = self.conn.lock().await;
        conn.execute("DELETE FROM playlists WHERE id = ?1", params![id])?;
        Ok(())
    }

    pub async fn add_track_to_playlist(&self, playlist_id: i64, track_id: i64) -> Result<()> {
        let conn = self.conn.lock().await;
        let max_pos: i32 = conn
            .query_row(
                "SELECT COALESCE(MAX(position), -1) FROM playlist_tracks WHERE playlist_id = ?1",
                params![playlist_id],
                |row| row.get(0),
            )
            .unwrap_or(-1);
        conn.execute(
            "INSERT INTO playlist_tracks (playlist_id, track_id, position) VALUES (?1, ?2, ?3)",
            params![playlist_id, track_id, max_pos + 1],
        )?;
        Ok(())
    }

    pub async fn get_playlist_tracks(&self, playlist_id: i64) -> Result<Vec<Track>> {
        let conn = self.conn.lock().await;
        let mut stmt = conn.prepare(
            "SELECT t.id, t.path, t.title, t.artist, t.album, t.genre, t.duration, t.sample_rate, t.bitrate, t.file_size, t.file_format, t.created_at
             FROM tracks t
             JOIN playlist_tracks pt ON pt.track_id = t.id
             WHERE pt.playlist_id = ?1
             ORDER BY pt.position",
        )?;
        let rows = stmt
            .query_map(params![playlist_id], |row| {
                Ok(Track {
                    id: row.get(0)?,
                    path: row.get(1)?,
                    title: row.get(2)?,
                    artist: row.get(3)?,
                    album: row.get(4)?,
                    genre: row.get(5)?,
                    duration: row.get(6)?,
                    sample_rate: row.get(7)?,
                    bitrate: row.get(8)?,
                    file_size: row.get(9)?,
                    file_format: row.get(10)?,
                    created_at: row.get(11)?,
                })
            })?
            .collect::<Result<Vec<_>>>()?;
        Ok(rows)
    }

    pub async fn reorder_playlist_track(
        &self,
        playlist_id: i64,
        track_id: i64,
        new_position: i32,
    ) -> Result<()> {
        let mut conn = self.conn.lock().await;
        let tx = conn.transaction()?;
        let current: Option<i32> = tx
            .query_row(
                "SELECT position FROM playlist_tracks WHERE playlist_id = ?1 AND track_id = ?2",
                params![playlist_id, track_id],
                |row| row.get(0),
            )
            .optional()?;
        let current = match current {
            Some(c) => c,
            None => return Ok(()),
        };
        if new_position == current {
            return Ok(());
        }
        // El constraint UNIQUE(playlist_id, position) impide que dos filas
        // compartan position. SQLite evalúa los UPDATEs fila por fila y
        // verifica el constraint en cada paso, así que el shift "in-place"
        // colisiona. Solución: una sola pasada que recolecta los (track_id,
        // position) actuales del rango afectado, recalcula el orden final
        // en memoria, y aplica UPDATE con posición temporal única por fila
        // (limbo = rowid + 1_000_000), seguido de un UPDATE final a la
        // posición real. rowid es único por tabla.
        let mut stmt = tx.prepare(
            "SELECT track_id, position FROM playlist_tracks
             WHERE playlist_id = ?1
             ORDER BY position",
        )?;
        let rows: Vec<(i64, i32)> = stmt
            .query_map(params![playlist_id], |row| {
                Ok((row.get::<_, i64>(0)?, row.get::<_, i32>(1)?))
            })?
            .collect::<Result<Vec<_>>>()?;
        drop(stmt);

        // Construir el nuevo orden: quitar el track movido y reinsertarlo en
        // new_position. Si new_position excede el largo, va al final.
        let mut order: Vec<i64> = rows.iter().map(|(tid, _)| *tid).collect();
        let from = order.iter().position(|&t| t == track_id).unwrap();
        order.remove(from);
        let target = (new_position as usize).min(order.len());
        order.insert(target, track_id);

        // Aplicar: cada fila va primero a un limbo único basado en track_id
        // (negativo, único por AUTOINCREMENT), luego a su posición final.
        for &tid in order.iter() {
            // Limbo: -(track_id). Único porque track_id es PK autoincrement.
            tx.execute(
                "UPDATE playlist_tracks SET position = ?1
                 WHERE playlist_id = ?2 AND track_id = ?3",
                params![-(tid as i32), playlist_id, tid],
            )?;
        }
        for (new_pos, &tid) in order.iter().enumerate() {
            tx.execute(
                "UPDATE playlist_tracks SET position = ?1
                 WHERE playlist_id = ?2 AND track_id = ?3",
                params![new_pos as i32, playlist_id, tid],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    pub async fn remove_track_from_playlist(
        &self,
        playlist_id: i64,
        track_id: i64,
    ) -> Result<()> {
        let mut conn = self.conn.lock().await;
        let tx = conn.transaction()?;
        let current: Option<i32> = tx
            .query_row(
                "SELECT position FROM playlist_tracks WHERE playlist_id = ?1 AND track_id = ?2",
                params![playlist_id, track_id],
                |row| row.get(0),
            )
            .optional()?;
        if let Some(pos) = current {
            tx.execute(
                "DELETE FROM playlist_tracks WHERE playlist_id = ?1 AND track_id = ?2",
                params![playlist_id, track_id],
            )?;
            tx.execute(
                "UPDATE playlist_tracks SET position = position - 1
                 WHERE playlist_id = ?1 AND position > ?2",
                params![playlist_id, pos],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    // --- Queue ("AL AIRE") helpers ---

    pub async fn get_on_air_playlist_id(&self) -> Result<i64> {
        let conn = self.conn.lock().await;
        let id: i64 = conn
            .query_row(
                "SELECT id FROM playlists WHERE is_on_air = 1 LIMIT 1",
                [],
                |row| row.get(0),
            )?;
        Ok(id)
    }

    pub async fn clear_playlist_tracks(&self, playlist_id: i64) -> Result<()> {
        let conn = self.conn.lock().await;
        conn.execute(
            "DELETE FROM playlist_tracks WHERE playlist_id = ?1",
            params![playlist_id],
        )?;
        Ok(())
    }

    /// Append track paths to a playlist at the end. Accepts paths that may
    /// not be in the tracks table yet (inserted ad-hoc with minimal metadata).
    pub async fn append_paths_to_playlist(
        &self,
        playlist_id: i64,
        paths: &[String],
    ) -> Result<usize> {
        let mut conn = self.conn.lock().await;
        let tx = conn.transaction()?;
        let mut max_pos: i32 = tx
            .query_row(
                "SELECT COALESCE(MAX(position), -1) FROM playlist_tracks WHERE playlist_id = ?1",
                params![playlist_id],
                |row| row.get(0),
            )
            .unwrap_or(-1);
        let mut added = 0;
        for path in paths {
            // Ensure the track exists. Reuse if it does.
            tx.execute(
                "INSERT OR IGNORE INTO tracks (path, file_format) VALUES (?1, 'unknown')",
                params![path],
            )?;
            let track_id: i64 = tx.query_row(
                "SELECT id FROM tracks WHERE path = ?1",
                params![path],
                |row| row.get(0),
            )?;
            max_pos += 1;
            tx.execute(
                "INSERT INTO playlist_tracks (playlist_id, track_id, position) VALUES (?1, ?2, ?3)",
                params![playlist_id, track_id, max_pos],
            )?;
            added += 1;
        }
        tx.commit()?;
        Ok(added)
    }

    /// Insert a single path at a specific position, shifting later items.
    pub async fn insert_path_at(
        &self,
        playlist_id: i64,
        path: &str,
        position: i32,
    ) -> Result<()> {
        let mut conn = self.conn.lock().await;
        let tx = conn.transaction()?;
        tx.execute(
            "INSERT OR IGNORE INTO tracks (path, file_format) VALUES (?1, 'unknown')",
            params![path],
        )?;
        let track_id: i64 = tx.query_row(
            "SELECT id FROM tracks WHERE path = ?1",
            params![path],
            |row| row.get(0),
        )?;
        tx.execute(
            "UPDATE playlist_tracks SET position = position + 1
             WHERE playlist_id = ?1 AND position >= ?2",
            params![playlist_id, position],
        )?;
        tx.execute(
            "INSERT INTO playlist_tracks (playlist_id, track_id, position) VALUES (?1, ?2, ?3)",
            params![playlist_id, track_id, position],
        )?;
        tx.commit()?;
        Ok(())
    }

    /// Get total track count for a playlist (used for showing "12 items" in the UI).
    pub async fn playlist_track_count(&self, playlist_id: i64) -> Result<i64> {
        let conn = self.conn.lock().await;
        conn.query_row(
            "SELECT COUNT(*) FROM playlist_tracks WHERE playlist_id = ?1",
            params![playlist_id],
            |row| row.get(0),
        )
    }

    // --- Schedule events ---

    pub async fn create_schedule_event(&self, event: &ScheduleEvent) -> Result<i64> {
        let conn = self.conn.lock().await;
        conn.execute(
            "INSERT INTO schedule_events (name, event_type, target_id, start_time, end_time, days_of_week, repeat_type, enabled, queue_mode, last_fired_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            params![
                event.name, event.event_type, event.target_id, event.start_time,
                event.end_time, event.days_of_week, event.repeat_type,
                event.enabled as i32, event.queue_mode, event.last_fired_at,
            ],
        )?;
        Ok(conn.last_insert_rowid())
    }

    pub async fn get_schedule_events(&self) -> Result<Vec<ScheduleEvent>> {
        let conn = self.conn.lock().await;
        let mut stmt = conn.prepare(
            "SELECT id, name, event_type, target_id, start_time, end_time, days_of_week, repeat_type, enabled, queue_mode, last_fired_at
             FROM schedule_events ORDER BY start_time",
        )?;
        let rows = stmt
            .query_map([], |row| {
                Ok(ScheduleEvent {
                    id: row.get(0)?,
                    name: row.get(1)?,
                    event_type: row.get(2)?,
                    target_id: row.get(3)?,
                    start_time: row.get(4)?,
                    end_time: row.get(5)?,
                    days_of_week: row.get(6)?,
                    repeat_type: row.get(7)?,
                    enabled: row.get::<_, i32>(8)? != 0,
                    queue_mode: row.get(9)?,
                    last_fired_at: row.get(10)?,
                })
            })?
            .collect::<Result<Vec<_>>>()?;
        Ok(rows)
    }

    pub async fn delete_schedule_event(&self, id: i64) -> Result<()> {
        let conn = self.conn.lock().await;
        conn.execute("DELETE FROM schedule_events WHERE id = ?1", params![id])?;
        Ok(())
    }

    pub async fn mark_event_fired(&self, id: i64, at: &str) -> Result<()> {
        let conn = self.conn.lock().await;
        conn.execute(
            "UPDATE schedule_events SET last_fired_at = ?1 WHERE id = ?2",
            params![at, id],
        )?;
        Ok(())
    }

    // --- Logs ---

    pub async fn add_log(&self, level: &str, message: &str) -> Result<()> {
        let conn = self.conn.lock().await;
        conn.execute(
            "INSERT INTO logs (level, message) VALUES (?1, ?2)",
            params![level, message],
        )?;
        Ok(())
    }

    pub async fn get_logs(&self, limit: i64) -> Result<Vec<LogEntry>> {
        let conn = self.conn.lock().await;
        let mut stmt = conn.prepare(
            "SELECT id, level, message, created_at FROM logs ORDER BY created_at DESC LIMIT ?1",
        )?;
        let rows = stmt
            .query_map(params![limit], |row| {
                Ok(LogEntry {
                    id: row.get(0)?,
                    level: row.get(1)?,
                    message: row.get(2)?,
                    created_at: row.get(3)?,
                })
            })?
            .collect::<Result<Vec<_>>>()?;
        Ok(rows)
    }

    // --- Settings ---

    pub async fn set_setting(&self, key: &str, value: &str) -> Result<()> {
        let conn = self.conn.lock().await;
        conn.execute(
            "INSERT OR REPLACE INTO settings (key, value) VALUES (?1, ?2)",
            params![key, value],
        )?;
        Ok(())
    }

    pub async fn get_setting(&self, key: &str) -> Result<Option<String>> {
        let conn = self.conn.lock().await;
        let result = conn.query_row(
            "SELECT value FROM settings WHERE key = ?1",
            params![key],
            |row| row.get(0),
        );
        match result {
            Ok(val) => Ok(Some(val)),
            Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
            Err(e) => Err(e),
        }
    }

    // --- Migrations ---

    fn apply_migrations(conn: &Connection) -> Result<()> {
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS tracks (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                path TEXT NOT NULL UNIQUE,
                title TEXT, artist TEXT, album TEXT, genre TEXT,
                duration REAL, sample_rate INTEGER, bitrate INTEGER,
                file_size INTEGER NOT NULL DEFAULT 0,
                file_format TEXT NOT NULL DEFAULT 'unknown',
                created_at TEXT NOT NULL DEFAULT (datetime('now'))
            );
            CREATE INDEX IF NOT EXISTS idx_tracks_artist ON tracks(artist);
            CREATE INDEX IF NOT EXISTS idx_tracks_title ON tracks(title);
            CREATE INDEX IF NOT EXISTS idx_tracks_genre ON tracks(genre);

            CREATE TABLE IF NOT EXISTS playlists (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                name TEXT NOT NULL,
                description TEXT,
                is_on_air INTEGER NOT NULL DEFAULT 0,
                created_at TEXT NOT NULL DEFAULT (datetime('now'))
            );
            CREATE UNIQUE INDEX IF NOT EXISTS idx_playlists_on_air_singleton
                ON playlists(is_on_air) WHERE is_on_air = 1;

            CREATE TABLE IF NOT EXISTS playlist_tracks (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                playlist_id INTEGER NOT NULL REFERENCES playlists(id) ON DELETE CASCADE,
                track_id INTEGER NOT NULL REFERENCES tracks(id) ON DELETE CASCADE,
                position INTEGER NOT NULL DEFAULT 0,
                UNIQUE(playlist_id, position)
            );
            CREATE INDEX IF NOT EXISTS idx_playlist_tracks_playlist ON playlist_tracks(playlist_id);
            CREATE INDEX IF NOT EXISTS idx_playlist_tracks_position ON playlist_tracks(playlist_id, position);

            CREATE TABLE IF NOT EXISTS schedule_events (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                name TEXT NOT NULL,
                event_type TEXT NOT NULL DEFAULT 'playlist',
                target_id INTEGER,
                start_time TEXT NOT NULL,
                end_time TEXT,
                days_of_week TEXT,
                repeat_type TEXT NOT NULL DEFAULT 'none',
                enabled INTEGER NOT NULL DEFAULT 1,
                queue_mode TEXT NOT NULL DEFAULT 'append',
                last_fired_at TEXT,
                created_at TEXT NOT NULL DEFAULT (datetime('now'))
            );
            CREATE INDEX IF NOT EXISTS idx_schedule_events_start ON schedule_events(start_time);
            CREATE INDEX IF NOT EXISTS idx_schedule_events_enabled ON schedule_events(enabled);

            CREATE TABLE IF NOT EXISTS logs (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                level TEXT NOT NULL DEFAULT 'info',
                message TEXT NOT NULL,
                created_at TEXT NOT NULL DEFAULT (datetime('now'))
            );
            CREATE INDEX IF NOT EXISTS idx_logs_created ON logs(created_at);

            CREATE TABLE IF NOT EXISTS settings (
                key TEXT PRIMARY KEY,
                value TEXT NOT NULL
            );",
        )?;

        // Aditiva: añadir last_fired_at si falta (migración desde versiones anteriores)
        let has_last_fired: i32 = conn
            .query_row(
                "SELECT COUNT(*) FROM pragma_table_info('schedule_events') WHERE name = 'last_fired_at'",
                [],
                |row| row.get(0),
            )
            .unwrap_or(0);
        if has_last_fired == 0 {
            conn.execute("ALTER TABLE schedule_events ADD COLUMN last_fired_at TEXT", [])?;
        }

        // Aditiva: añadir is_on_air a playlists
        let has_on_air: i32 = conn
            .query_row(
                "SELECT COUNT(*) FROM pragma_table_info('playlists') WHERE name = 'is_on_air'",
                [],
                |row| row.get(0),
            )
            .unwrap_or(0);
        if has_on_air == 0 {
            conn.execute("ALTER TABLE playlists ADD COLUMN is_on_air INTEGER NOT NULL DEFAULT 0", [])?;
        }

        // Aditiva: añadir queue_mode a schedule_events
        let has_qmode: i32 = conn
            .query_row(
                "SELECT COUNT(*) FROM pragma_table_info('schedule_events') WHERE name = 'queue_mode'",
                [],
                |row| row.get(0),
            )
            .unwrap_or(0);
        if has_qmode == 0 {
            conn.execute("ALTER TABLE schedule_events ADD COLUMN queue_mode TEXT NOT NULL DEFAULT 'append'", [])?;
        }

        // Sembrar la cola "AL AIRE" si no existe
        let on_air_count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM playlists WHERE is_on_air = 1",
                [],
                |row| row.get(0),
            )
            .unwrap_or(0);
        if on_air_count == 0 {
            conn.execute(
                "INSERT INTO playlists (name, description, is_on_air) VALUES ('AL AIRE', 'Cola de reproducción actual', 1)",
                [],
            )?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Track;

    /// Helper: crea DB en memoria, una playlist vacía y 3 tracks anexados.
    async fn setup() -> (Database, i64, Vec<i64>) {
        let db = Database::new_in_memory().unwrap();
        let pid = db
            .create_playlist("test", None)
            .await
            .unwrap();
        let paths = vec!["/a.mp3".to_string(), "/b.mp3".to_string(), "/c.mp3".to_string()];
        db.append_paths_to_playlist(pid, &paths).await.unwrap();
        let tracks = db.get_playlist_tracks(pid).await.unwrap();
        let ids: Vec<i64> = tracks.iter().map(|t| t.id).collect();
        (db, pid, ids)
    }

    #[tokio::test]
    async fn reorder_moves_track_forward() {
        let (db, pid, ids) = setup().await;
        // Mover el primer track (idx 0) a la posición 2 (último).
        db.reorder_playlist_track(pid, ids[0], 2).await.unwrap();
        let after = db.get_playlist_tracks(pid).await.unwrap();
        let order: Vec<i64> = after.iter().map(|t| t.id).collect();
        assert_eq!(order, vec![ids[1], ids[2], ids[0]]);
    }

    #[tokio::test]
    async fn reorder_moves_track_backward() {
        let (db, pid, ids) = setup().await;
        eprintln!("ids = {:?}", ids);
        let before = db.get_playlist_tracks(pid).await.unwrap();
        eprintln!("before: {:?}", before.iter().map(|t| (t.id, t.path.as_str())).collect::<Vec<_>>());
        // Mover el último track (idx 2) a la posición 0.
        db.reorder_playlist_track(pid, ids[2], 0).await.unwrap();
        let after = db.get_playlist_tracks(pid).await.unwrap();
        eprintln!("after: {:?}", after.iter().map(|t| (t.id, t.path.as_str())).collect::<Vec<_>>());
        let order: Vec<i64> = after.iter().map(|t| t.id).collect();
        assert_eq!(order, vec![ids[2], ids[0], ids[1]]);
    }

    #[tokio::test]
    async fn reorder_persists_across_reload() {
        let (db, pid, ids) = setup().await;
        db.reorder_playlist_track(pid, ids[0], 2).await.unwrap();
        // Releer desde cero: una segunda DB leyendo el mismo archivo, pero
        // como es in-memory, simulamos releyendo con un get fresco.
        let after = db.get_playlist_tracks(pid).await.unwrap();
        let order: Vec<i64> = after.iter().map(|t| t.id).collect();
        assert_eq!(order, vec![ids[1], ids[2], ids[0]]);
    }

    #[tokio::test]
    async fn reorder_to_same_position_is_noop() {
        let (db, pid, ids) = setup().await;
        db.reorder_playlist_track(pid, ids[0], 0).await.unwrap();
        let after = db.get_playlist_tracks(pid).await.unwrap();
        let order: Vec<i64> = after.iter().map(|t| t.id).collect();
        assert_eq!(order, vec![ids[0], ids[1], ids[2]]);
    }

    /// Mover a una posición intermedia (no extremo). Cubre el caso típico
    /// del UI: arrastrar una fila al medio de la lista.
    #[tokio::test]
    async fn reorder_moves_track_to_middle() {
        let (db, pid, ids) = setup().await;
        // [A, B, C] -> mover C (último) a la posición 1 (entre A y B).
        db.reorder_playlist_track(pid, ids[2], 1).await.unwrap();
        let after = db.get_playlist_tracks(pid).await.unwrap();
        let order: Vec<i64> = after.iter().map(|t| t.id).collect();
        assert_eq!(order, vec![ids[0], ids[2], ids[1]]);
    }

    /// Varios reorders consecutivos deben componer el resultado final.
    #[tokio::test]
    async fn multiple_consecutive_reorders() {
        let (db, pid, ids) = setup().await;
        // [A, B, C] -> mover A a la posición 2 -> [B, C, A]
        db.reorder_playlist_track(pid, ids[0], 2).await.unwrap();
        // [B, C, A] -> mover A (ahora en 2) a la posición 0 -> [A, B, C]
        db.reorder_playlist_track(pid, ids[0], 0).await.unwrap();
        let after = db.get_playlist_tracks(pid).await.unwrap();
        let order: Vec<i64> = after.iter().map(|t| t.id).collect();
        assert_eq!(order, vec![ids[0], ids[1], ids[2]]);
    }

    /// 5 tracks con reorders variados.
    #[tokio::test]
    async fn reorder_five_tracks_various_moves() {
        let db = Database::new_in_memory().unwrap();
        let pid = db.create_playlist("t", None).await.unwrap();
        let paths: Vec<String> = (1..=5).map(|i| format!("/t{}.mp3", i)).collect();
        db.append_paths_to_playlist(pid, &paths).await.unwrap();
        let tracks = db.get_playlist_tracks(pid).await.unwrap();
        let ids: Vec<i64> = tracks.iter().map(|t| t.id).collect();
        // Mover el track 5 (último) a la posición 0
        db.reorder_playlist_track(pid, ids[4], 0).await.unwrap();
        let after = db.get_playlist_tracks(pid).await.unwrap();
        let order: Vec<i64> = after.iter().map(|t| t.id).collect();
        assert_eq!(order, vec![ids[4], ids[0], ids[1], ids[2], ids[3]]);
    }
}
