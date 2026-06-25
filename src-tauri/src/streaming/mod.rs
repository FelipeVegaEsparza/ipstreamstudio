use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use std::io::{Read, Write};
use std::net::{Shutdown, TcpStream, ToSocketAddrs};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StreamConfig {
    pub host: String,
    pub port: u16,
    pub username: String,
    #[serde(default)]
    pub password: String,
    pub mountpoint: String,
    pub protocol: StreamProtocol,
    pub bitrate: u32,
    pub format: StreamFormat,
    /// Stream ID para Shoutcast v2 (1-based). Ignorado para Icecast/Shoutcast v1.
    #[serde(default)]
    pub stream_id: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum StreamProtocol {
    Icecast,
    ShoutcastV1,
    ShoutcastV2,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum StreamFormat {
    Mp3,
    Ogg,
    Aac,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum StreamStatus {
    Disconnected,
    Connecting,
    Connected,
    Error(String),
}

#[derive(Debug, Clone)]
pub enum StreamCommand {
    Connect(StreamConfig),
    Disconnect,
}

/// Comandos que el motor de audio envía al productor de streaming.
/// Diseñados para soportar mezcla de voz sobre la música (locución
/// horaria, jingle, sound button) en vez de interrupción.
#[derive(Debug, Clone)]
pub enum ProducerCommand {
    /// Cambia (o inicia) la fuente principal — la canción en curso.
    /// El productor interrumpe el `main` actual y comienza el nuevo.
    Main(String),
    /// Capa una fuente de voz (locución/jingle) sobre el `main` actual.
    /// Se mezcla en PCM; no interrumpe la canción.
    /// Si hay una voz previa aún sonando, se reemplaza.
    Voice(String),
    /// Quita la capa de voz activa (deja que termine naturalmente).
    VoiceClear,
    /// Skip del `main` actual (mantiene la voz si hay una sonando).
    Skip,
}

/// Wrapper sobre el socket que sabe si el protocolo requiere chunked encoding.
pub struct StreamConnection {
    stream: TcpStream,
    chunked: bool,
}

impl StreamConnection {
    fn new(stream: TcpStream, chunked: bool) -> Self {
        Self { stream, chunked }
    }

    /// Escribe un frame de audio. Con chunked, antepone `<hex-len>\r\n` y
    /// sufja `\r\n` (HTTP/1.1 chunked transfer encoding). Sin chunked
    /// (Shoutcast v1), escribe los bytes en crudo.
    fn write_audio(&mut self, data: &[u8]) -> std::io::Result<()> {
        if self.chunked {
            write!(self.stream, "{:x}\r\n", data.len())?;
            self.stream.write_all(data)?;
            self.stream.write_all(b"\r\n")?;
        } else {
            self.stream.write_all(data)?;
        }
        Ok(())
    }

    /// Finaliza el stream. Para conexiones chunked emite el terminador
    /// `0\r\n\r\n`. Best-effort: si la conexión ya está caída no se hace nada.
    fn finish(&mut self) {
        if self.chunked {
            let _ = self.stream.write_all(b"0\r\n\r\n");
        }
    }
}

pub struct Streamer {
    command_tx: crossbeam_channel::Sender<StreamCommand>,
    pub stream: Arc<Mutex<Option<StreamConnection>>>,
    pub last_status: Arc<Mutex<StreamStatus>>,
    pub last_config: Arc<Mutex<Option<StreamConfig>>>,
    pub bitrate: Arc<AtomicU32>,
    pub music_level: Arc<Mutex<f32>>,
    running: Arc<AtomicBool>,
}

impl Streamer {
    pub fn new() -> Self {
        let (command_tx, command_rx) = crossbeam_channel::unbounded();
        let stream: Arc<Mutex<Option<StreamConnection>>> = Arc::new(Mutex::new(None));
        let last_status = Arc::new(Mutex::new(StreamStatus::Disconnected));
        let last_config: Arc<Mutex<Option<StreamConfig>>> = Arc::new(Mutex::new(None));
        let bitrate = Arc::new(AtomicU32::new(128));
        let music_level = Arc::new(Mutex::new(0.0f32));
        let running = Arc::new(AtomicBool::new(true));

        let s = stream.clone();
        let ls = last_status.clone();
        let lc = last_config.clone();
        let br = bitrate.clone();
        let r = running.clone();

        thread::Builder::new()
            .name("stream-conn".into())
            .spawn(move || {
                run_connection_loop(command_rx, s, ls, lc, br, r);
            })
            .expect("no se pudo iniciar el hilo de conexión");

        Streamer {
            command_tx,
            stream,
            last_status,
            last_config,
            bitrate,
            music_level,
            running,
        }
    }

    pub fn send(&self, cmd: StreamCommand) {
        let _ = self.command_tx.send(cmd);
    }

    pub fn is_connected(&self) -> bool {
        self.stream.lock().is_some()
    }

    pub fn running(&self) -> bool {
        self.running.load(Ordering::SeqCst)
    }

    pub fn last_config(&self) -> Option<StreamConfig> {
        self.last_config.lock().clone()
    }

    pub fn current_bitrate(&self) -> Option<u32> {
        let v = self.bitrate.load(Ordering::SeqCst);
        if v == 0 {
            None
        } else {
            Some(v)
        }
    }

    pub fn send_audio(&self, data: &[u8]) -> Result<(), String> {
        let mut guard = self.stream.lock();
        if let Some(conn) = guard.as_mut() {
            if let Err(e) = conn.write_audio(data) {
                let _ = conn.stream.shutdown(Shutdown::Both);
                *guard = None;
                return Err(format!("stream write: {}", e));
            }
        } else {
            return Err("Stream no conectado".to_string());
        }
        Ok(())
    }

    pub fn update_music_level(&self, level: f32) {
        *self.music_level.lock() = level;
    }

    pub fn get_music_level(&self) -> f32 {
        *self.music_level.lock()
    }
}

impl Default for Streamer {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for Streamer {
    fn drop(&mut self) {
        self.running.store(false, Ordering::SeqCst);
    }
}

fn run_connection_loop(
    rx: crossbeam_channel::Receiver<StreamCommand>,
    stream: Arc<Mutex<Option<StreamConnection>>>,
    last_status: Arc<Mutex<StreamStatus>>,
    last_config: Arc<Mutex<Option<StreamConfig>>>,
    bitrate: Arc<AtomicU32>,
    running: Arc<AtomicBool>,
) {
    let mut active_config: Option<StreamConfig> = None;
    let mut retry_delay: u64 = 1;
    let mut attempt: u32 = 0;

    while running.load(Ordering::SeqCst) {
        // 1) Procesar comandos pendientes.
        if let Ok(cmd) = rx.try_recv() {
            match cmd {
                StreamCommand::Connect(cfg) => {
                    bitrate.store(cfg.bitrate, Ordering::SeqCst);
                    *last_config.lock() = Some(cfg.clone());
                    // Si cambia destino o protocolo, cerrar limpiamente.
                    let same_target = active_config
                        .as_ref()
                        .map(|c| c.host == cfg.host && c.port == cfg.port && c.protocol == cfg.protocol)
                        .unwrap_or(false);
                    if !same_target {
                        if let Some(mut conn) = stream.lock().take() {
                            conn.finish();
                        }
                    }
                    active_config = Some(cfg);
                    retry_delay = 1;
                    attempt = 0;
                    *last_status.lock() = StreamStatus::Connecting;
                }
                StreamCommand::Disconnect => {
                    if let Some(mut conn) = stream.lock().take() {
                        conn.finish();
                    }
                    active_config = None;
                    attempt = 0;
                    *last_status.lock() = StreamStatus::Disconnected;
                }
            }
        }

        let cfg = match active_config.as_ref() {
            Some(c) => c,
            None => {
                thread::sleep(Duration::from_millis(200));
                continue;
            }
        };

        if stream.lock().is_none() {
            attempt += 1;
            if attempt == 1 {
                tracing::info!("[STREAMER] conectando a {}:{}", cfg.host, cfg.port);
            } else {
                tracing::info!(
                    "[STREAMER] conectando a {}:{} (reintento {} en {}s)",
                    cfg.host,
                    cfg.port,
                    attempt,
                    retry_delay
                );
            }
            match connect_and_handshake(cfg) {
                Ok(conn) => {
                    *stream.lock() = Some(conn);
                    *last_status.lock() = StreamStatus::Connected;
                    tracing::info!("[STREAMER] conectado a {}:{}", cfg.host, cfg.port);
                    retry_delay = 1;
                    attempt = 0;
                }
                Err(e) => {
                    *last_status.lock() = StreamStatus::Error(e.clone());
                    tracing::warn!("[STREAMER] reconexión fallida: {}", e);
                    thread::sleep(Duration::from_secs(retry_delay));
                    retry_delay = (retry_delay * 2).min(120);
                }
            }
        } else {
            // El productor de bytes detecta errores de write y los propaga
            // vía send_audio(); el siguiente intento de escritura limpiará
            // el socket. Solo dormimos para no busy-loop.
            thread::sleep(Duration::from_secs(2));
        }
    }
}

/// Devuelve true si el código de estado del server representa un error
/// de autenticación/permisos. En ese caso NO tiene sentido hacer fallback
/// a otro método HTTP porque el problema son las credenciales, que se
/// envían igual en todos los métodos.
fn is_auth_error(status: &str) -> bool {
    status.contains("401") || status.contains("403")
}

fn connect_and_handshake(config: &StreamConfig) -> Result<StreamConnection, String> {
    let (stream, _addr, _timeout) = tcp_connect(config)?;
    match config.protocol {
        StreamProtocol::Icecast => {
            // Icecast: SOURCE es el método nativo. Si el server no lo
            // soporta (DNAS 2.x → 500/404/405, Icecast 2 deshabilitado,
            // etc.), caemos a PUT.
            tracing::info!("[STREAMER] negociando: intentando SOURCE (Icecast)");
            match send_icecast_source(&stream, config) {
                Ok(()) => {
                    tracing::info!("[STREAMER] conectado vía SOURCE (Icecast)");
                    return Ok(StreamConnection::new(stream, true));
                }
                Err(e) if is_auth_error(&e) => return Err(e),
                Err(e) => {
                    tracing::info!(
                        "[STREAMER] SOURCE rechazado ({e}), fallback a PUT (Shoutcast v2)"
                    );
                    let (s2, _, _) = tcp_connect(config)?;
                    send_shoutcast_v2(&s2, config)?;
                    tracing::info!("[STREAMER] conectado vía PUT (Shoutcast v2)");
                    return Ok(StreamConnection::new(s2, true));
                }
            }
        }
        StreamProtocol::ShoutcastV1 => {
            // Shoutcast v1 usa HTTP/1.0 GET /admin.cgi?mode=source y no
            // existe en DNAS 2.x (SonicPanel). El server suele responder
            // 500 o 404; en cualquier caso ≠ 2xx caemos a v2.
            tracing::info!("[STREAMER] negociando: intentando v1 (GET admin.cgi)");
            match send_shoutcast_v1(&stream, config) {
                Ok(()) => {
                    tracing::info!("[STREAMER] conectado vía v1 (Shoutcast v1)");
                    return Ok(StreamConnection::new(stream, false));
                }
                Err(e) if is_auth_error(&e) => return Err(e),
                Err(e) => {
                    tracing::info!(
                        "[STREAMER] v1 rechazado ({e}), fallback a PUT (Shoutcast v2)"
                    );
                    let (s2, _, _) = tcp_connect(config)?;
                    send_shoutcast_v2(&s2, config)?;
                    tracing::info!("[STREAMER] conectado vía PUT (Shoutcast v2)");
                    return Ok(StreamConnection::new(s2, true));
                }
            }
        }
        StreamProtocol::ShoutcastV2 => {
            // Shoutcast v2: PUT. Si el server no soporta PUT (Icecast puro)
            // y devuelve 4xx/5xx, caemos a SOURCE.
            tracing::info!("[STREAMER] negociando: intentando PUT (Shoutcast v2)");
            match send_shoutcast_v2(&stream, config) {
                Ok(()) => {
                    tracing::info!("[STREAMER] conectado vía PUT (Shoutcast v2)");
                    return Ok(StreamConnection::new(stream, true));
                }
                Err(e) if is_auth_error(&e) => return Err(e),
                Err(e) => {
                    tracing::info!(
                        "[STREAMER] PUT rechazado ({e}), fallback a SOURCE (Icecast)"
                    );
                    let (s2, _, _) = tcp_connect(config)?;
                    send_icecast_source(&s2, config)?;
                    tracing::info!("[STREAMER] conectado vía SOURCE (Icecast)");
                    return Ok(StreamConnection::new(s2, true));
                }
            }
        }
    }
}

fn tcp_connect(config: &StreamConfig) -> Result<(TcpStream, std::net::SocketAddr, Duration), String> {
    use socket2::{SockRef, TcpKeepalive};

    let addr = format!("{}:{}", config.host, config.port);
    let timeout = Duration::from_secs(10);
    let socket_addr = addr
        .to_socket_addrs()
        .map_err(|e| format!("resolución DNS: {}", e))?
        .next()
        .ok_or_else(|| format!("sin dirección para {}", addr))?;
    let stream = TcpStream::connect_timeout(&socket_addr, timeout)
        .map_err(|e| format!("TCP connect: {}", e))?;

    // SO_KEEPALIVE: detectamos peers muertos en ~60s en vez de las ~2h
    // por defecto de Linux TCP. Crítico para operación 24/7.
    let sock_ref = SockRef::from(&stream);
    let _ = sock_ref.set_tcp_keepalive(
        &TcpKeepalive::new()
            .with_time(Duration::from_secs(60))
            .with_interval(Duration::from_secs(10)),
    );

    stream
        .set_read_timeout(Some(timeout))
        .map_err(|e| e.to_string())?;
    stream
        .set_write_timeout(Some(timeout))
        .map_err(|e| e.to_string())?;
    stream
        .set_nodelay(true)
        .map_err(|e| e.to_string())?;
    Ok((stream, socket_addr, timeout))
}

fn read_status_line(stream: &TcpStream) -> Result<String, String> {
    let mut response = String::new();
    let mut buf = [0u8; 1];
    let mut s = stream;
    loop {
        match s.read(&mut buf) {
            Ok(0) => break,
            Ok(_) => {
                response.push(buf[0] as char);
                if response.ends_with("\r\n") || response.len() > 512 {
                    break;
                }
            }
            Err(_) => break,
        }
    }
    Ok(response.trim().to_string())
}

fn ensure_slash_prefix(s: &str) -> String {
    if s.starts_with('/') {
        s.to_string()
    } else {
        format!("/{}", s)
    }
}

fn send_icecast_source(stream: &TcpStream, config: &StreamConfig) -> Result<(), String> {
    let content_type = match config.format {
        StreamFormat::Mp3 => "audio/mpeg",
        StreamFormat::Ogg => "application/ogg",
        StreamFormat::Aac => "audio/aac",
    };
    let auth = base64_encode(&format!("{}:{}", config.username, config.password));
    let mount = ensure_slash_prefix(&config.mountpoint);
    let req = format!(
        "SOURCE {mount} HTTP/1.1\r\n\
         Host: {host}:{port}\r\n\
         Authorization: Basic {auth}\r\n\
         Content-Type: {ct}\r\n\
         ice-name: Ipstream Estudio\r\n\
         ice-public: 0\r\n\
         ice-bitrate: {br}\r\n\
         User-Agent: Ipstream-Estudio/0.2\r\n\
         Accept: */*\r\n\
         Transfer-Encoding: chunked\r\n\
         Connection: keep-alive\r\n\
         \r\n",
        mount = mount,
        host = config.host,
        port = config.port,
        auth = auth,
        ct = content_type,
        br = config.bitrate,
    );
    let mut s = stream;
    s.write_all(req.as_bytes())
        .map_err(|e| format!("write headers: {}", e))?;
    let status = read_status_line(s)?;
    if status.contains("200") || status.contains("201") {
        Ok(())
    } else {
        Err(status)
    }
}

fn send_shoutcast_v1(stream: &TcpStream, config: &StreamConfig) -> Result<(), String> {
    let content_type = match config.format {
        StreamFormat::Mp3 => "audio/mpeg",
        StreamFormat::Ogg => "application/ogg",
        StreamFormat::Aac => "audio/aac",
    };
    let pass = url_encode(&config.password);
    let req = format!(
        "GET /admin.cgi?pass={}&mode=source HTTP/1.0\r\n\
         Host: {}:{}\r\n\
         User-Agent: Ipstream-Estudio/0.2\r\n\
         Content-Type: {}\r\n\
         Connection: close\r\n\
         \r\n",
        pass, config.host, config.port, content_type
    );
    let mut s = stream;
    s.write_all(req.as_bytes())
        .map_err(|e| format!("write: {}", e))?;
    let status = read_status_line(s)?;
    if status.contains("200") || status.contains("201") {
        Ok(())
    } else {
        Err(status)
    }
}

fn send_shoutcast_v2(stream: &TcpStream, config: &StreamConfig) -> Result<(), String> {
    let auth = base64_encode(&format!("{}:{}", config.username, config.password));
    let content_type = match config.format {
        StreamFormat::Mp3 => "audio/mpeg",
        StreamFormat::Ogg => "application/ogg",
        StreamFormat::Aac => "audio/aac",
    };
    let mount = ensure_slash_prefix(&config.mountpoint);
    let req = format!(
        "PUT {mount} HTTP/1.1\r\n\
         Host: {host}:{port}\r\n\
         Authorization: Basic {auth}\r\n\
         Content-Type: {ct}\r\n\
         ice-bitrate: {br}\r\n\
         User-Agent: Ipstream-Estudio/0.2\r\n\
         Accept: */*\r\n\
         Transfer-Encoding: chunked\r\n\
         Connection: keep-alive\r\n\
         \r\n",
        mount = mount,
        host = config.host,
        port = config.port,
        auth = auth,
        ct = content_type,
        br = config.bitrate,
    );
    let mut s = stream;
    s.write_all(req.as_bytes())
        .map_err(|e| format!("write: {}", e))?;
    let status = read_status_line(s)?;
    if status.contains("200") || status.contains("201") {
        Ok(())
    } else {
        Err(status)
    }
}

pub fn base64_encode(input: &str) -> String {
    const CHARS: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let bytes = input.as_bytes();
    let mut result = String::new();
    for chunk in bytes.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = chunk.get(1).copied().unwrap_or(0) as u32;
        let b2 = chunk.get(2).copied().unwrap_or(0) as u32;
        let triple = (b0 << 16) | (b1 << 8) | b2;
        result.push(CHARS[((triple >> 18) & 0x3F) as usize] as char);
        result.push(CHARS[((triple >> 12) & 0x3F) as usize] as char);
        if chunk.len() > 1 {
            result.push(CHARS[((triple >> 6) & 0x3F) as usize] as char);
        } else {
            result.push('=');
        }
        if chunk.len() > 2 {
            result.push(CHARS[(triple & 0x3F) as usize] as char);
        } else {
            result.push('=');
        }
    }
    result
}

/// URL-encoding estilo RFC 3986 (espacio -> %20, no +).
pub fn url_encode(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            'A'..='Z' | 'a'..='z' | '0'..='9' | '-' | '_' | '.' | '~' => c.to_string(),
            ' ' => "%20".to_string(),
            _ => format!("%{:02X}", c as u8),
        })
        .collect()
}

#[doc(hidden)]
pub fn test_handshake_source(config: &StreamConfig) -> Result<(), String> {
    let (stream, _, _) = tcp_connect(config)?;
    send_icecast_source(&stream, config)?;
    let _ = stream.shutdown(std::net::Shutdown::Both);
    Ok(())
}
