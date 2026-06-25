use ipstream_estudio_lib::db::Database;

#[tokio::test]
async fn in_memory_db_creates_schema() {
    let db = Database::new_in_memory().expect("db");
    let tracks = db.get_tracks().await.expect("get_tracks");
    assert!(tracks.is_empty());
}

#[tokio::test]
async fn insert_and_get_track() {
    let db = Database::new_in_memory().expect("db");
    let track = ipstream_estudio_lib::db::Track {
        id: 0,
        path: "/tmp/test.mp3".into(),
        title: Some("Test".into()),
        artist: Some("Artist".into()),
        album: None,
        genre: None,
        duration: Some(180.0),
        sample_rate: Some(44100),
        bitrate: Some(128),
        file_size: 1024,
        file_format: "mp3".into(),
        created_at: String::new(),
    };
    db.insert_track(&track).await.expect("insert");
    let tracks = db.get_tracks().await.expect("get");
    assert_eq!(tracks.len(), 1);
    assert_eq!(tracks[0].title.as_deref(), Some("Test"));
}

#[tokio::test]
async fn search_tracks_by_pattern() {
    let db = Database::new_in_memory().expect("db");
    let mut t = ipstream_estudio_lib::db::Track {
        id: 0,
        path: "/tmp/a.mp3".into(),
        title: Some("Symphony No. 9".into()),
        artist: Some("Beethoven".into()),
        album: None, genre: None, duration: None, sample_rate: None, bitrate: None,
        file_size: 0, file_format: "mp3".into(), created_at: String::new(),
    };
    db.insert_track(&t).await.expect("insert");
    t.path = "/tmp/b.mp3".into();
    t.title = Some("Bohemian Rhapsody".into());
    t.artist = Some("Queen".into());
    db.insert_track(&t).await.expect("insert");

    let res = db.search_tracks("Queen").await.expect("search");
    assert_eq!(res.len(), 1);
    assert_eq!(res[0].artist.as_deref(), Some("Queen"));
}

#[tokio::test]
async fn playlist_crud_and_tracks() {
    let db = Database::new_in_memory().expect("db");
    let pid = db.create_playlist("Mix", Some("desc")).await.expect("create");
    let track = ipstream_estudio_lib::db::Track {
        id: 0,
        path: "/tmp/x.mp3".into(),
        title: Some("X".into()),
        artist: None, album: None, genre: None, duration: None, sample_rate: None, bitrate: None,
        file_size: 0, file_format: "mp3".into(), created_at: String::new(),
    };
    db.insert_track(&track).await.expect("insert");
    let tracks = db.get_tracks().await.expect("get");
    let tid = tracks[0].id;
    db.add_track_to_playlist(pid, tid).await.expect("add");
    let pl_tracks = db.get_playlist_tracks(pid).await.expect("pl tracks");
    assert_eq!(pl_tracks.len(), 1);
    db.delete_playlist(pid).await.expect("delete");
    let pls = db.get_playlists().await.expect("pls");
    // AL AIRE siempre existe (sembrada en la migración)
    assert_eq!(pls.len(), 1);
    assert!(pls[0].is_on_air);
}

#[tokio::test]
async fn settings_roundtrip() {
    let db = Database::new_in_memory().expect("db");
    db.set_setting("k", "v").await.expect("set");
    let v = db.get_setting("k").await.expect("get");
    assert_eq!(v.as_deref(), Some("v"));
}

#[tokio::test]
async fn schedule_event_fired_flag() {
    let db = Database::new_in_memory().expect("db");
    let ev = ipstream_estudio_lib::db::ScheduleEvent {
        id: 0,
        name: "Test".into(),
        event_type: "playlist".into(),
        target_id: Some(1),
        start_time: "2026-06-08T12:00:00".into(),
        end_time: None,
        days_of_week: None,
        repeat_type: "none".into(),
        enabled: true,
        queue_mode: "append".into(),
        last_fired_at: None,
    };
    let id = db.create_schedule_event(&ev).await.expect("create");
    db.mark_event_fired(id, "2026-06-08T12:00:00").await.expect("mark");
    let events = db.get_schedule_events().await.expect("get");
    assert_eq!(events[0].last_fired_at.as_deref(), Some("2026-06-08T12:00:00"));
}
