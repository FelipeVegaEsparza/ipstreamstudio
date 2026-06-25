use crate::db::{Database, ScheduleEvent};
use chrono::{Datelike, Local, NaiveDateTime, Timelike};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

pub struct Scheduler {
    running: Arc<AtomicBool>,
}

impl Scheduler {
    pub fn new() -> Self {
        Self {
            running: Arc::new(AtomicBool::new(true)),
        }
    }

    pub fn start(
        &self,
        db: Arc<Database>,
        audio_tx: crossbeam_channel::Sender<crate::audio::PlayerCommand>,
    ) {
        let running = self.running.clone();
        thread::Builder::new()
            .name("scheduler".into())
            .spawn(move || {
                // Creamos un runtime local para poder usar async/await sin
                // depender del runtime global de Tauri.
                let rt = match tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                {
                    Ok(rt) => rt,
                    Err(e) => {
                        tracing::error!("[SCHED] no se pudo crear runtime: {}", e);
                        return;
                    }
                };
                rt.block_on(async move {
                    let mut last_check: Option<(String, String)> = None;
                    while running.load(Ordering::SeqCst) {
                        let now = Local::now();
                        let today = now.date_naive().format("%Y-%m-%d").to_string();
                        let time = now.format("%H:%M").to_string();
                        let now_str = format!(
                            "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}",
                            now.year(),
                            now.month(),
                            now.day(),
                            now.hour(),
                            now.minute(),
                            now.second()
                        );

                        let should_eval = last_check
                            .as_ref()
                            .map(|(d, t)| (d.clone(), t.clone()))
                            != Some((today.clone(), time.clone()));
                        if should_eval {
                            last_check = Some((today.clone(), time.clone()));
                            match db.get_schedule_events().await {
                                Ok(events) => {
                                    for event in events {
                                        if !event.enabled {
                                            continue;
                                        }
                                        if !should_start_now(&event, &today, &time) {
                                            continue;
                                        }
                                        if !within_window(&event, &now_str) {
                                            continue;
                                        }
                                        if event_already_fired(&event, &now_str) {
                                            continue;
                                        }
                                        match dispatch_event(&event, &db, &audio_tx).await {
                                            Ok(()) => {
                                                let _ = db.mark_event_fired(event.id, &now_str).await;
                                                tracing::info!(
                                                    "[SCHED] ejecutado: {} ({})",
                                                    event.name, event.event_type
                                                );
                                            }
                                            Err(e) => {
                                                tracing::error!(
                                                    "[SCHED] evento {} falló: {}",
                                                    event.name, e
                                                );
                                            }
                                        }
                                    }
                                }
                                Err(e) => {
                                    tracing::warn!("[SCHED] error leyendo eventos: {}", e);
                                }
                            }
                        }
                        tokio::time::sleep(Duration::from_millis(500)).await;
                    }
                });
            })
            .expect("no se pudo iniciar el hilo del scheduler");
    }

    pub fn stop(&self) {
        self.running.store(false, Ordering::SeqCst);
    }
}

impl Default for Scheduler {
    fn default() -> Self {
        Self::new()
    }
}

async fn dispatch_event(
    event: &ScheduleEvent,
    db: &Database,
    audio_tx: &crossbeam_channel::Sender<crate::audio::PlayerCommand>,
) -> Result<(), String> {
    let target = event.target_id.ok_or_else(|| "sin target_id".to_string())?;
    let tracks = db.get_playlist_tracks(target).await.map_err(|e| e.to_string())?;
    if tracks.is_empty() {
        return Err("playlist vacía".to_string());
    }
    let on_air_id = db.get_on_air_playlist_id().await.map_err(|e| e.to_string())?;
    match event.event_type.as_str() {
        "playlist" => {
            match event.queue_mode.as_str() {
                "replace" => {
                    db.clear_playlist_tracks(on_air_id).await.map_err(|e| e.to_string())?;
                    let paths: Vec<String> = tracks.iter().map(|t| t.path.clone()).collect();
                    db.append_paths_to_playlist(on_air_id, &paths).await.map_err(|e| e.to_string())?;
                    // Forzar al player a recargar la cola
                    let _ = audio_tx.send(crate::audio::PlayerCommand::ClearQueue);
                    for p in paths {
                        let _ = audio_tx.send(crate::audio::PlayerCommand::AddToQueue(p));
                    }
                }
                _ => {
                    // append (default)
                    for t in tracks {
                        let _ = audio_tx.send(crate::audio::PlayerCommand::AddToQueue(t.path));
                    }
                }
            }
        }
        "ad" | "jingle" | "news" => {
            if let Some(first) = tracks.first() {
                let _ = audio_tx.send(crate::audio::PlayerCommand::AddToQueue(first.path.clone()));
            }
        }
        _ => return Err(format!("tipo desconocido: {}", event.event_type)),
    }
    Ok(())
}

fn should_start_now(event: &ScheduleEvent, today: &str, time: &str) -> bool {
    let event_time = match parse_hhmm(&event.start_time) {
        Some(t) => t,
        None => return false,
    };
    if event_time != *time {
        return false;
    }
    match event.repeat_type.as_str() {
        "none" => {
            event.start_time.starts_with(today)
        }
        "daily" => true,
        "weekly" => match &event.days_of_week {
            Some(days) => {
                let today_dow = weekday_number(today);
                days.split(',')
                    .any(|d| d.trim().parse::<u8>().ok() == Some(today_dow))
            }
            None => false,
        },
        "monthly" => {
            let event_day = &event.start_time[8..10];
            let today_day = &today[8..10];
            event_day == today_day
        }
        _ => false,
    }
}

fn within_window(event: &ScheduleEvent, now_str: &str) -> bool {
    match &event.end_time {
        None => true,
        Some(end) => {
            if end == "00:00:00" {
                let upper = format!("{}T23:59:59", &now_str[..10]);
                return now_str <= upper.as_str();
            }
            let now_hm = &now_str[11..16];
            let end_hm = end.get(..5).unwrap_or("23:59");
            now_hm < end_hm
        }
    }
}

fn event_already_fired(event: &ScheduleEvent, now_str: &str) -> bool {
    match &event.last_fired_at {
        None => false,
        Some(last) => match (parse_dt(last), parse_dt(now_str)) {
            (Some(l), Some(n)) => {
                if event.repeat_type == "none" {
                    l.date() == n.date()
                } else {
                    // Para repetidos, sólo bloquea si se disparó en el mismo minuto exacto.
                    last == now_str
                }
            }
            _ => false,
        },
    }
}

fn parse_hhmm(s: &str) -> Option<String> {
    if s.len() < 16 {
        return None;
    }
    Some(s[11..16].to_string())
}

fn parse_dt(s: &str) -> Option<NaiveDateTime> {
    NaiveDateTime::parse_from_str(s, "%Y-%m-%dT%H:%M:%S").ok()
}

fn weekday_number(date: &str) -> u8 {
    if date.len() < 10 {
        return 0;
    }
    let y: i32 = date[..4].parse().unwrap_or(1970);
    let m: u32 = date[5..7].parse().unwrap_or(1);
    let d: u32 = date[8..10].parse().unwrap_or(1);
    match NaiveDate::from_ymd_opt(y, m, d) {
        Some(d) => d.weekday().number_from_monday() as u8,
        None => 0,
    }
}

use chrono::NaiveDate;

#[cfg(test)]
mod tests {
    use super::*;

    fn ev(repeat: &str, start: &str, days: Option<&str>) -> ScheduleEvent {
        ScheduleEvent {
            id: 1,
            name: "t".into(),
            event_type: "playlist".into(),
            target_id: Some(1),
            start_time: start.into(),
            end_time: None,
            days_of_week: days.map(|s| s.into()),
            repeat_type: repeat.into(),
            enabled: true,
            queue_mode: "append".into(),
            last_fired_at: None,
        }
    }

    #[test]
    fn weekday_monday() {
        assert_eq!(weekday_number("2026-06-08"), 1);
    }

    #[test]
    fn weekday_sunday() {
        assert_eq!(weekday_number("2026-06-14"), 7);
    }

    #[test]
    fn daily_fires_every_day() {
        let e = ev("daily", "2026-06-08T05:30:00", None);
        assert!(should_start_now(&e, "2026-06-09", "05:30"));
    }

    #[test]
    fn none_fires_only_on_its_day() {
        let e = ev("none", "2026-06-08T05:30:00", None);
        assert!(should_start_now(&e, "2026-06-08", "05:30"));
        assert!(!should_start_now(&e, "2026-06-09", "05:30"));
    }

    #[test]
    fn weekly_filters_by_day() {
        let e = ev("weekly", "2026-06-08T05:30:00", Some("1,3,5"));
        assert!(should_start_now(&e, "2026-06-08", "05:30"));
        assert!(!should_start_now(&e, "2026-06-09", "05:30"));
    }

    #[test]
    fn monthly_fires_same_day_of_month() {
        let e = ev("monthly", "2026-06-08T05:30:00", None);
        assert!(should_start_now(&e, "2026-07-08", "05:30"));
        assert!(!should_start_now(&e, "2026-07-09", "05:30"));
    }

    #[test]
    fn already_fired_blocks_today_for_none() {
        let mut e = ev("none", "2026-06-08T05:30:00", None);
        e.last_fired_at = Some("2026-06-08T05:30:00".into());
        assert!(event_already_fired(&e, "2026-06-08T05:30:00"));
    }

    #[test]
    fn end_time_window() {
        let mut e = ev("daily", "2026-06-08T05:30:00", None);
        e.end_time = Some("06:30:00".into());
        assert!(within_window(&e, "2026-06-08T05:30:00"));
        assert!(within_window(&e, "2026-06-08T06:29:00"));
        assert!(!within_window(&e, "2026-06-08T06:30:00"));
    }
}
