use std::io::Read;
use std::net::TcpListener;
use std::thread;

#[test]
fn base64_encode_known_vector() {
    let out = ipstream_estudio_lib::streaming::base64_encode("source:hackme");
    assert_eq!(out, "c291cmNlOmhhY2ttZQ==");
}

#[test]
fn base64_encode_short() {
    let out = ipstream_estudio_lib::streaming::base64_encode("a");
    assert_eq!(out, "YQ==");
}

#[test]
fn base64_encode_long() {
    let out = ipstream_estudio_lib::streaming::base64_encode("foobar");
    assert_eq!(out, "Zm9vYmFy");
}

#[test]
fn icecast_source_handshake() {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
    let port = listener.local_addr().expect("addr").port();
    let handle = thread::spawn(move || {
        let (mut s, _) = listener.accept().expect("accept");
        let mut buf = [0u8; 4096];
        let _ = s.set_read_timeout(Some(std::time::Duration::from_secs(2)));
        let n = s.read(&mut buf).expect("read");
        let req = String::from_utf8_lossy(&buf[..n]).to_string();
        assert!(req.starts_with("SOURCE /live HTTP/1.1"));
        assert!(req.contains("Authorization: Basic "));
        assert!(req.contains("ice-bitrate: 128"));
        std::io::Write::write_all(&mut s, b"HTTP/1.0 200 OK\r\n\r\n").ok();
    });
    let cfg = ipstream_estudio_lib::streaming::StreamConfig {
        host: "127.0.0.1".into(),
        port,
        username: "source".into(),
        password: "hackme".into(),
        mountpoint: "/live".into(),
        protocol: ipstream_estudio_lib::streaming::StreamProtocol::Icecast,
        bitrate: 128,
        format: ipstream_estudio_lib::streaming::StreamFormat::Mp3,
    };
    let result = ipstream_estudio_lib::streaming::test_handshake_source(&cfg);
    assert!(result.is_ok(), "handshake failed: {:?}", result.err());
    handle.join().ok();
}

#[test]
fn stream_config_deserializes_without_password() {
    let json = r#"{
        "host": "stream.example.com",
        "port": 8000,
        "username": "source",
        "mountpoint": "/live",
        "protocol": "Icecast",
        "bitrate": 128,
        "format": "Mp3"
    }"#;
    let cfg: ipstream_estudio_lib::streaming::StreamConfig =
        serde_json::from_str(json).expect("debe deserializar sin password");
    assert_eq!(cfg.host, "stream.example.com");
    assert_eq!(cfg.port, 8000);
    assert_eq!(cfg.password, "");
    assert_eq!(cfg.stream_id, 0);
}
