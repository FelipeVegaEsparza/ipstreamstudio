pub mod encoder;
pub mod mic;
pub mod mixer;
pub mod pipeline;

use crate::audio::encoder::Mp3Encoder;
use crate::streaming::{ProducerCommand, StreamCommand, Streamer};
use crossbeam_channel::{Receiver, Sender};
use parking_lot::Mutex as PMutex;
use std::net::ToSocketAddrs;
use rodio::{Decoder, OutputStream, Sink};
use std::collections::VecDeque;
use std::fs::File;
use std::io::BufReader;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct VUData {
    pub bands: Vec<f32>,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum PlayerState {
    Stopped,
    Playing,
    Paused,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct TrackInfo {
    pub path: String,
    pub title: String,
    pub duration: f64,
    pub position: f64,
}

#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub struct EngineSnapshot {
    pub state: PlayerState,
    pub track: Option<TrackInfo>,
    pub position: f64,
    pub queue: Vec<String>,
    pub queue_index: usize,
    pub vu: VUData,
    pub vu_level: f32,
    pub music_level: f32,
    pub mic_level: f32,
    pub loop_queue: bool,
}

impl Default for EngineSnapshot {
    fn default() -> Self {
        Self {
            state: PlayerState::Stopped,
            track: None,
            position: 0.0,
            queue: Vec::new(),
            queue_index: 0,
            vu: VUData { bands: Vec::new() },
            vu_level: 0.0,
            music_level: 0.0,
            mic_level: 0.0,
            loop_queue: false,
        }
    }
}

#[derive(Debug, Clone)]
pub enum PlayerCommand {
    Play(String),
    PlayIndex(usize),
    Pause,
    Resume,
    Stop,
    Next,
    Previous,
    SetVolume(f32),
    AddToQueue(String),
    SetQueue(Vec<String>),
    SetCurrentIndex(usize),
    ClearQueue,
    SetVoiceConfig(usize, String),
    DuckVoice(String),
    StopStream,
    SetLoopQueue(bool),
}

/// Path virtual que el frontend inserta en la cola como marcador de
/// "aquí va una locución horaria". El backend lo trata como un ítem
/// sin audio: setea el estado y avanza. La locución real se dispara
/// vía `maybe_duck_time_announcement` cuando termina la canción.
pub const TIME_ANNOUNCEMENT_SENTINEL: &str = "__TIME_ANNOUNCEMENT__";

pub struct AudioEngine {
    command_tx: Sender<PlayerCommand>,
    pub snapshot: Arc<PMutex<EngineSnapshot>>,
    pub running: Arc<AtomicBool>,
    pub mixer: Arc<mixer::Mixer>,
    pub mic_samples: Arc<PMutex<VecDeque<f32>>>,
}

impl AudioEngine {
    pub fn new(
        streamer: Arc<Streamer>,
        mic_capture: Arc<mic::MicCapture>,
        weather_tx: Sender<()>,
        weather_interval: usize,
    ) -> (Self, AudioWorker) {
        let mic_samples: Arc<PMutex<VecDeque<f32>>> =
            Arc::new(PMutex::new(VecDeque::with_capacity(88200)));
        Self::with_mic(streamer, mic_samples, mic_capture, weather_tx, weather_interval)
    }

    /// Construye el engine + el worker. El worker contiene !Send
    /// (rodio::Sink), por lo que se devuelve separado y debe ser spawneado
    /// o ejecutado por el caller en su propio thread.
    pub fn with_mic(
        streamer: Arc<Streamer>,
        mic_samples: Arc<PMutex<VecDeque<f32>>>,
        mic_capture: Arc<mic::MicCapture>,
        weather_tx: Sender<()>,
        weather_interval: usize,
    ) -> (Self, AudioWorker) {
        let (command_tx, command_rx) = crossbeam_channel::unbounded();
        let snapshot = Arc::new(PMutex::new(EngineSnapshot::default()));
        let mixer = Arc::new(mixer::Mixer::new());
        let running = Arc::new(AtomicBool::new(true));

        let worker = AudioWorker::new(
            command_rx,
            snapshot.clone(),
            streamer,
            mixer.clone(),
            mic_samples.clone(),
            mic_capture.clone(),
            weather_tx,
            weather_interval,
            running.clone(),
        );

        let engine = Self {
            command_tx,
            snapshot,
            running,
            mixer,
            mic_samples,
        };
        (engine, worker)
    }

    pub fn send(&self, cmd: PlayerCommand) {
        if let Err(e) = self.command_tx.send(cmd) {
            tracing::error!("[AUDIO] no se pudo enviar comando: {}", e);
        }
    }

    pub fn command_tx(&self) -> Sender<PlayerCommand> {
        self.command_tx.clone()
    }

    pub fn is_running(&self) -> bool {
        self.running.load(Ordering::SeqCst)
    }
}

impl Drop for AudioEngine {
    fn drop(&mut self) {
        self.running.store(false, Ordering::SeqCst);
    }
}

pub struct AudioWorker {
    command_rx: Receiver<PlayerCommand>,
    snapshot: Arc<PMutex<EngineSnapshot>>,
    queue: Vec<String>,
    current_index: usize,
    volume: f32,
    is_ducking: bool,
    state: PlayerState,
    current_path: Option<String>,
    last_played_path: Option<String>,
    consecutive_empty_cycles: u32,
    streamer: Arc<Streamer>,
    mixer: Arc<mixer::Mixer>,
    mic_samples: Arc<PMutex<VecDeque<f32>>>,
    voice_counter: usize,
    voice_interval: usize,
    /// Auto-disparo del clima: 1 vez cada `weather_interval`
    /// canciones (0 = deshabilitado). Seteado al startup desde la
    /// config de DB; el operador puede reiniciar la app para
    /// aplicar cambios.
    weather_counter: usize,
    weather_interval: usize,
    voice_folder: String,
    mic_capture: Arc<mic::MicCapture>,
    /// Canal para señalar al worker async del clima que debe
    /// generar un anuncio y enviarlo vía DuckVoice. Se usa desde
    /// el run loop para el auto-trigger cada N canciones.
    weather_tx: Sender<()>,
    stream_producer_tx: Sender<ProducerCommand>,
    stream_skip: Arc<AtomicBool>,
    running: Arc<AtomicBool>,
    sink: Option<Sink>,
    duck_sink: Option<Sink>,
    loop_queue: bool,
    _output_stream: Option<SendOutputStream>,
    _output_handle: Option<rodio::OutputStreamHandle>,
}

// Wrapper Send+Sync para rodio::OutputStream. La API thread-safe del
// OutputStreamHandle garantiza que se puede acceder desde otros threads
// (es lo que usa Sink internamente). El OutputStream solo se accede
// desde el thread del worker.
struct SendOutputStream(Option<OutputStream>);
unsafe impl Send for SendOutputStream {}
unsafe impl Sync for SendOutputStream {}

impl AudioWorker {
    fn new(
        command_rx: Receiver<PlayerCommand>,
        snapshot: Arc<PMutex<EngineSnapshot>>,
        streamer: Arc<Streamer>,
        mixer: Arc<mixer::Mixer>,
        mic_samples: Arc<PMutex<VecDeque<f32>>>,
        mic_capture: Arc<mic::MicCapture>,
        weather_tx: Sender<()>,
        weather_interval: usize,
        running: Arc<AtomicBool>,
    ) -> Self {
        let stream_skip = Arc::new(AtomicBool::new(false));
        let (stream_producer_tx, stream_producer_rx) =
            crossbeam_channel::unbounded::<ProducerCommand>();

        // Streaming worker: productor único de bytes al servidor Icecast.
        // Maneja el main (canción) y un voice overlay (locución/jingle)
        // en paralelo, mezclándolos en PCM antes de encodear.
        let s = streamer.clone();
        let m = mixer.clone();
        let mic = mic_samples.clone();
        let mic_cap = mic_capture.clone();
        let skip = stream_skip.clone();
        thread::Builder::new()
            .name("stream-producer".into())
            .spawn(move || {
                run_stream_producer(s, m, mic, mic_cap, skip, stream_producer_rx);
            })
            .expect("no se pudo iniciar el hilo de stream");

        Self {
            command_rx,
            snapshot,
            queue: Vec::new(),
            current_index: 0,
            volume: 1.0,
            is_ducking: false,
            state: PlayerState::Stopped,
            current_path: None,
            last_played_path: None,
            consecutive_empty_cycles: 0,
            streamer,
            mixer,
            mic_samples,
            voice_counter: 0,
            voice_interval: 5,
            weather_counter: 0,
            weather_interval,
            voice_folder: String::new(),
            mic_capture,
            weather_tx,
            stream_producer_tx,
            stream_skip,
            running,
            sink: None,
            duck_sink: None,
            loop_queue: false,
            _output_stream: None,
            _output_handle: None,
        }
    }

    fn publish_snapshot(&self) {
        let pos = self
            .sink
            .as_ref()
            .map(|k| k.get_pos().as_secs_f64())
            .unwrap_or(0.0);
        let raw = self.streamer.get_music_level();
        let music_level = if self.state == PlayerState::Playing { raw } else { 0.0 };
        let mut s = self.snapshot.lock();
        s.state = self.state.clone();
        s.position = pos;
        s.queue = self.queue.clone();
        s.queue_index = self.current_index;
        s.music_level = music_level;
        s.vu_level = music_level;
        s.loop_queue = self.loop_queue;
        s.mic_level = *self.mic_capture.level.lock();
    }

    fn ensure_output(&mut self) -> bool {
        if self.sink.is_some() && self.duck_sink.is_some() {
            return true;
        }
        tracing::info!("[AUDIO] ensure_output: creando OutputStream + Sinks");
        let (output_stream, handle) = match OutputStream::try_default() {
            Ok(v) => v,
            Err(e) => {
                tracing::error!("[AUDIO] no hay dispositivo de salida: {}", e);
                return false;
            }
        };
        let main = Sink::try_new(&handle);
        let duck = Sink::try_new(&handle);
        match (main, duck) {
            (Ok(m), Ok(d)) => {
                self.sink = Some(m);
                self.duck_sink = Some(d);
                self._output_stream = Some(SendOutputStream(Some(output_stream)));
                self._output_handle = Some(handle);
                tracing::info!("[AUDIO] ensure_output OK: main_sink + duck_sink listos");
                true
            }
            (Err(em), Ok(_)) => {
                tracing::error!("[AUDIO] main sink falló: {}", em);
                false
            }
            (Ok(_), Err(ed)) => {
                tracing::error!("[AUDIO] duck sink falló: {}", ed);
                false
            }
            (Err(em), Err(ed)) => {
                tracing::error!("[AUDIO] main+duck sinks fallaron: main={} duck={}", em, ed);
                false
            }
        }
    }

    fn set_state(&mut self, s: PlayerState) {
        self.state = s;
    }

    pub fn run(mut self) {
        // Loop principal: procesa comandos y eventos del sink.
        while self.running.load(Ordering::SeqCst) {
            // 1) Detectar si el duck_sink quedó vacío y limpiar is_ducking.
            //    El cálculo del target del volumen va justo después.
            if self.is_ducking {
                let duck_empty = self
                    .duck_sink
                    .as_ref()
                    .map(|s| s.empty())
                    .unwrap_or(true);
                if duck_empty {
                    self.is_ducking = false;
                    tracing::info!(
                        "[DUCK] duck_sink vacío → is_ducking=false"
                    );
                }
            }

            // 2) Calcular el target del main sink en UN SOLO lugar.
            //    Prioridad: voice overlay sonando > mic activo > sin duck.
            //    Antes este cálculo estaba en dos bloques que se pisaban:
            //    el "restaurar volumen" pisaba el duck, y el "ducking
            //    continuo por mic" pisaba el duck del voice. Ahora el
            //    target se decide centralizadamente cada 100ms.
            let mic_active = *self.mixer.voice_active.lock();
            let duck_factor = *self.mixer.ducking.lock();
            let target = if self.is_ducking {
                // Voice overlay sonando: duck fuerte.
                self.volume * duck_factor
            } else if mic_active {
                // Solo mic activo (sin voice): duck más suave.
                self.volume * 0.3
            } else {
                // Sin nada: volumen completo.
                self.volume
            };
            if let Some(ref s) = self.sink {
                if (s.volume() - target).abs() > 0.01 {
                    s.set_volume(target);
                }
            }

            // 3) Procesar comandos sin bloquear.
            if let Ok(cmd) = self.command_rx.try_recv() {
                self.handle_command(cmd);
            }

            // 4) Auto-advance cuando termina la pista actual.
            //    Usamos un contador de ciclos vacíos para evitar disparar
            //    el advance en frames espurios (rodio reporta empty() un
            //    instante antes de que el sample final suene).
            if self.state == PlayerState::Playing {
                let empty = self.sink.as_ref().map(|s| s.empty()).unwrap_or(false);
                if empty {
                    self.consecutive_empty_cycles = self.consecutive_empty_cycles.saturating_add(1);
                } else {
                    self.consecutive_empty_cycles = 0;
                }
                if self.consecutive_empty_cycles >= 5 {
                    if let Some(path) = self.current_path.clone() {
                        // No reproducir la misma pista dos veces seguidas.
                        if Some(&path) == self.last_played_path.as_ref() {
                            // Misma pista: marcar como reproducida y avanzar.
                            self.last_played_path = Some(path.clone());
                        }
                        let is_voice = !self.voice_folder.is_empty()
                            && std::path::Path::new(&path).starts_with(std::path::Path::new(&self.voice_folder));
                        if !is_voice {
                            self.voice_counter += 1;
                        }
                        if !is_voice
                            && self.voice_counter >= self.voice_interval
                            && self.voice_counter > 0
                            && !self.voice_folder.is_empty()
                        {
                            self.voice_counter = 0;
                            self.maybe_duck_time_announcement();
                        }
                        // Auto-trigger del clima: enviar señal al
                        // weather worker async. El worker decide si
                        // dispara basándose en la config (enabled,
                        // auto_interval). El weather_counter es
                        // independiente del voice_counter.
                        if !is_voice && self.weather_interval > 0 {
                            self.weather_counter += 1;
                            if self.weather_counter >= self.weather_interval {
                                self.weather_counter = 0;
                                let _ = self.weather_tx.send(());
                                tracing::info!("[WEATHER-AUTO] señal enviada al worker");
                            }
                        }
                        self.advance_to_next();
                        self.consecutive_empty_cycles = 0;
                    }
                }
            }

            // 5) Publicar snapshot para el frontend.
            self.publish_snapshot();

            thread::sleep(Duration::from_millis(100));
        }
    }

    fn handle_command(&mut self, cmd: PlayerCommand) {
        match cmd {
            PlayerCommand::Play(path) => {
                self.queue.clear();
                self.queue.push(path.clone());
                self.current_index = 0;
                self.current_path = Some(path);
                if self.play_current() {
                    self.set_state(PlayerState::Playing);
                } else {
                    self.set_state(PlayerState::Stopped);
                    self.current_path = None;
                }
            }
            PlayerCommand::PlayIndex(idx) => {
                if idx < self.queue.len() {
                    self.current_index = idx;
                    let p = self.queue[idx].clone();
                    self.current_path = Some(p);
                    if self.play_current() {
                        self.set_state(PlayerState::Playing);
                    } else {
                        self.set_state(PlayerState::Stopped);
                        self.current_path = None;
                    }
                }
            }
            PlayerCommand::Pause => {
                if let Some(ref s) = self.sink {
                    if !s.is_paused() {
                        s.pause();
                    }
                }
                self.set_state(PlayerState::Paused);
            }
            PlayerCommand::Resume => {
                if let Some(ref s) = self.sink {
                    if s.is_paused() {
                        s.play();
                    }
                }
                self.set_state(PlayerState::Playing);
            }
            PlayerCommand::Stop => {
                if let Some(ref s) = self.sink {
                    s.stop();
                }
                self.queue.clear();
                self.current_path = None;
                self.set_state(PlayerState::Stopped);
                self.streamer.update_music_level(0.0);
            }
            PlayerCommand::Next => {
                while self.current_index + 1 < self.queue.len() {
                    self.current_index += 1;
                    let p = self.queue[self.current_index].clone();
                    self.current_path = Some(p);
                    if self.play_current() {
                        self.set_state(PlayerState::Playing);
                        break;
                    }
                }
                if self.state != PlayerState::Playing {
                    self.set_state(PlayerState::Stopped);
                    self.current_path = None;
                }
            }
            PlayerCommand::Previous => {
                while self.current_index > 0 {
                    self.current_index -= 1;
                    let p = self.queue[self.current_index].clone();
                    self.current_path = Some(p);
                    if self.play_current() {
                        self.set_state(PlayerState::Playing);
                        break;
                    }
                }
                if self.state != PlayerState::Playing {
                    self.set_state(PlayerState::Stopped);
                    self.current_path = None;
                }
            }
            PlayerCommand::AddToQueue(path) => {
                if self.queue.is_empty() {
                    self.queue.push(path);
                    self.current_index = 0;
                    self.current_path = Some(self.queue[0].clone());
                    if self.play_current() {
                        self.set_state(PlayerState::Playing);
                    } else {
                        self.set_state(PlayerState::Stopped);
                        self.current_path = None;
                    }
                } else {
                    self.queue.push(path);
                }
            }
            PlayerCommand::SetQueue(paths) => {
                // Reemplaza la cola del engine con la lista recibida (sincronización
                // desde la playlist on_air de la DB). No inicia la reproducción —
                // el frontend debe enviar PlayIndex/Play después si quiere arrancar.
                self.queue = paths;
                if self.current_index >= self.queue.len() {
                    self.current_index = 0;
                }
                // Si el path que estaba sonando ya no está en la nueva cola,
                // limpiamos current_path para que el snapshot sea coherente.
                if let Some(ref cp) = self.current_path {
                    if !self.queue.iter().any(|p| p == cp) {
                        self.current_path = None;
                        self.set_state(PlayerState::Stopped);
                    }
                }
            }
            PlayerCommand::SetCurrentIndex(idx) => {
                // Usado al restaurar la cola en el boot. Solo actualiza el
                // índice; no inicia reproducción. El estado debe quedar
                // Stopped para que el operador decida cuándo reanudar.
                if idx < self.queue.len() {
                    self.current_index = idx;
                    self.current_path = Some(self.queue[idx].clone());
                    self.set_state(PlayerState::Stopped);
                }
            }
            PlayerCommand::ClearQueue => {
                if let Some(ref s) = self.sink {
                    s.stop();
                }
                self.queue.clear();
                self.current_path = None;
                self.set_state(PlayerState::Stopped);
                self.streamer.update_music_level(0.0);
            }
            PlayerCommand::SetVolume(v) => {
                self.volume = v.clamp(0.0, 1.0);
                if let Some(ref s) = self.sink {
                    s.set_volume(self.volume);
                }
            }
            PlayerCommand::SetVoiceConfig(interval, folder) => {
                self.voice_interval = interval.max(1);
                self.voice_folder = folder;
                self.voice_counter = 0;
                tracing::info!(
                    "[VOICE] interval={} folder={:?} exists={}",
                    self.voice_interval,
                    self.voice_folder,
                    std::path::Path::new(&self.voice_folder).exists()
                );
            }
            PlayerCommand::DuckVoice(path) => {
                self.append_duck(&path);
            }
            PlayerCommand::StopStream => {
                self.stream_skip.store(true, Ordering::SeqCst);
                let _ = self.stream_producer_tx.send(ProducerCommand::VoiceClear);
            }
            PlayerCommand::SetLoopQueue(enabled) => {
                self.loop_queue = enabled;
                tracing::info!("[LOOP] loop_queue={}", enabled);
            }
        }
    }

    fn advance_to_next(&mut self) {
        if self.queue.is_empty() {
            return self.stop_playback();
        }
        // Avanzar al siguiente; si llegamos al final, según loop_queue
        loop {
            let next = self.current_index + 1;
            if next >= self.queue.len() {
                if !self.loop_queue {
                    return self.stop_playback_and_stream();
                }
                self.current_index = 0;
            } else {
                self.current_index = next;
            }
            let p = self.queue[self.current_index].clone();
            self.current_path = Some(p);
            if self.play_current() {
                return;
            }
            // Si todos los temas fallan, salir
            if self.current_index == 0 {
                break;
            }
        }
        self.stop_playback();
    }

    fn stop_playback(&mut self) {
        self.set_state(PlayerState::Stopped);
        self.current_path = None;
        self.streamer.update_music_level(0.0);
    }

    fn stop_playback_and_stream(&mut self) {
        self.stop_playback();
        self.streamer.send(StreamCommand::Disconnect);
        tracing::info!("[LOOP] cola terminada, loop_queue=off → stream desconectado");
    }

    fn play_current(&mut self) -> bool {
        let path = match &self.current_path {
            Some(p) => p.clone(),
            None => return false,
        };
        // Si es un item de locución de hora (sentinel), el audio local
        // no tiene nada que reproducir — la locución real se dispara via
        // play_time_announcement (que internamente usa el duck_sink).
        // Solo marcamos el estado como Playing y avanzamos después.
        if path == TIME_ANNOUNCEMENT_SENTINEL {
            tracing::info!("[VOICE] locución de hora encolada");
            self.set_state(PlayerState::Playing);
            return true;
        }
        if !self.ensure_output() {
            return false;
        }
        // Marcar como última pista reproducida para que el auto-advance
        // pueda detectar duplicación.
        if self.last_played_path.as_deref() != Some(path.as_str()) {
            self.last_played_path = Some(path.clone());
        }
        let file = match File::open(&path) {
            Ok(f) => f,
            Err(e) => {
                tracing::error!("[AUDIO] no se pudo abrir {}: {}", path, e);
                return false;
            }
        };
        let source = match catch_unwind(AssertUnwindSafe(|| Decoder::new(BufReader::new(file)))) {
            Ok(Ok(s)) => s,
            Ok(Err(e)) => {
                tracing::error!("[AUDIO] no se pudo decodificar {}: {}", path, e);
                return false;
            }
            Err(_panic) => {
                tracing::error!(
                    "[AUDIO] panic decodificando {} — archivo corrupto o incompatible",
                    path
                );
                return false;
            }
        };
        let title = std::path::Path::new(&path)
            .file_stem()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_default();
        let duration = crate::library::get_duration_seconds(&path).unwrap_or(0.0);
        let is_voice = !self.voice_folder.is_empty()
            && std::path::Path::new(&path).starts_with(std::path::Path::new(&self.voice_folder));

        // Publicar track en snapshot antes de empezar.
        {
            let mut s = self.snapshot.lock();
            s.track = Some(TrackInfo {
                path: path.clone(),
                title: title.clone(),
                duration,
                position: 0.0,
            });
        }

        if is_voice {
            if let (Some(ref main), Some(ref duck)) = (self.sink.as_ref(), self.duck_sink.as_ref()) {
                main.set_volume(self.volume * 0.2);
                duck.stop();
                duck.append(source);
                duck.set_volume(1.0);
            }
            self.is_ducking = true;
            tracing::info!("[VOICE] {}", title);
        } else {
            if let Some(ref main) = self.sink {
                main.stop();
                main.set_volume(self.volume);
                main.append(source);
            }
            tracing::info!("[PLAY] {}", title);
        }

        self.stream_skip.store(true, Ordering::SeqCst);
        let _ = self
            .stream_producer_tx
            .send(ProducerCommand::Main(path.clone()));
        true
    }

    fn append_duck(&mut self, path: &str) {
        tracing::info!("[DUCK] append_duck: {}", path);
        if !self.ensure_output() {
            tracing::error!("[DUCK] sinks no inicializados (ALSA o dispositivo no disponible)");
            return;
        }
        let file = match File::open(path) {
            Ok(f) => f,
            Err(e) => {
                tracing::error!("[DUCK] no se pudo abrir {}: {}", path, e);
                return;
            }
        };
        let source = match catch_unwind(AssertUnwindSafe(|| Decoder::new(BufReader::new(file)))) {
            Ok(Ok(s)) => s,
            Ok(Err(e)) => {
                tracing::error!("[DUCK] no se pudo decodificar {}: {}", path, e);
                return;
            }
            Err(_panic) => {
                tracing::error!(
                    "[DUCK] panic decodificando {} — archivo corrupto o incompatible",
                    path
                );
                return;
            }
        };
        if !self.is_ducking {
            if let Some(ref main) = self.sink {
                main.set_volume(self.volume * 0.2);
                tracing::info!("[DUCK] main sink → volumen {} * 0.2 = {}", self.volume, self.volume * 0.2);
            }
            self.is_ducking = true;
        }
        if let Some(ref duck) = self.duck_sink {
            duck.append(source);
            tracing::info!("[DUCK] duck_sink append OK, is_empty={}", duck.empty());
        }
        let _ = self
            .stream_producer_tx
            .send(ProducerCommand::Voice(path.to_string()));
    }

    fn maybe_duck_time_announcement(&mut self) {
        let vf = std::path::Path::new(&self.voice_folder);
        if !vf.exists() {
            return;
        }
        let now = chrono::Local::now();
        let hour = now.format("%H").to_string();
        let minute = now.format("%M").to_string();
        let hrs = vf.join(format!("HRS{}.mp3", hour));
        let min = vf.join(format!("MIN{}.mp3", minute));
        for path in [&hrs, &min] {
            if path.exists() {
                self.append_duck(&path.to_string_lossy());
            }
        }
    }
}

fn run_stream_producer(
    streamer: Arc<Streamer>,
    mixer: Arc<mixer::Mixer>,
    mic_samples: Arc<PMutex<VecDeque<f32>>>,
    mic_capture: Arc<crate::audio::mic::MicCapture>,
    skip_flag: Arc<AtomicBool>,
    rx: Receiver<ProducerCommand>,
) {
    // Estado del productor: dos decoders en paralelo, un solo encoder.
    let mut main_src: Option<pipeline::StreamSource> = None;
    let mut voice_src: Option<pipeline::StreamSource> = None;
    // Cola de voces pendientes. Cuando llega un Voice command y ya hay
    // un voice_src activo (p.ej. locución "HRS" sonando y llega
    // "MIN"), encolamos en vez de reemplazar — así no se corta la
    // primera. Localmente el duck_sink de rodio también apila las
    // fuentes, así que audio local y stream quedan en sync.
    let mut voice_queue: VecDeque<String> = VecDeque::new();
    let mut encoder: Option<Mp3Encoder> = None;
    let mut frame_size: usize = 0;
    const SILENCE_THRESHOLD: f32 = 0.17;
    let mut last_audio_time: Option<std::time::Instant> = None;

    while streamer.running() {
        // 1) Procesar comandos pendientes.
        while let Ok(cmd) = rx.try_recv() {
            match cmd {
                ProducerCommand::Main(path) => {
                    match pipeline::StreamSource::open(&path) {
                        Ok(s) => {
                            skip_flag.store(true, Ordering::SeqCst);
                            main_src = Some(s);
                            // El encoder se re-crea con los params del nuevo
                            // main en el siguiente ciclo. Mientras tanto,
                            // descartamos el anterior.
                            encoder = None;
                            // Al cambiar el main, descartamos el voice
                            // activo y cualquier voice encolado (eran
                            // para la canción anterior).
                            voice_src = None;
                            voice_queue.clear();
                            let song_name =
                                std::path::Path::new(&path)
                                    .file_stem()
                                    .map(|s| s.to_string_lossy().to_string())
                                    .unwrap_or_default();
                            update_icecast_metadata(&streamer, &song_name);
                        }
                        Err(e) => {
                            tracing::error!(
                                "[STREAM] no se pudo abrir main {}: {}",
                                path,
                                e
                            );
                        }
                    }
                }
                ProducerCommand::Voice(path) => {
                    if main_src.is_none() {
                        tracing::warn!(
                            "[STREAM] voice {} sin main activo; descartado",
                            path
                        );
                        continue;
                    }
                    if voice_src.is_some() {
                        // Ya hay un voice sonando; encolar en vez de
                        // reemplazar para no cortar la locución actual.
                        // (p.ej. hora = HRS + MIN, las dos deben sonar)
                        voice_queue.push_back(path);
                        tracing::info!(
                            "[STREAM] voice encolado ({} pendientes)",
                            voice_queue.len()
                        );
                    } else {
                        match pipeline::StreamSource::open(&path) {
                            Ok(s) => {
                                let sr = s.sample_rate;
                                let ch = s.channels;
                                voice_src = Some(s);
                                tracing::info!(
                                    "[STREAM] voice overlay: {} (sr={} ch={})",
                                    path,
                                    sr,
                                    ch
                                );
                            }
                            Err(e) => {
                                tracing::error!(
                                    "[STREAM] no se pudo abrir voice {}: {}",
                                    path,
                                    e
                                );
                            }
                        }
                    }
                }
                ProducerCommand::VoiceClear => {
                    voice_src = None;
                    voice_queue.clear();
                }
                ProducerCommand::Skip => {
                    skip_flag.store(true, Ordering::SeqCst);
                }
            }
        }

        // 2) Si no hay main, dormir y seguir esperando.
        let main_ref = match main_src.as_mut() {
            Some(m) => m,
            None => {
                if streamer.is_connected() {
                    let now = std::time::Instant::now();
                    let last = last_audio_time.get_or_insert(now);
                    if now.duration_since(*last) > std::time::Duration::from_secs(5) {
                        tracing::info!("[STREAM] sin reproducción por >5s — desconectando");
                        streamer.send(StreamCommand::Disconnect);
                    }
                }
                thread::sleep(Duration::from_millis(100));
                continue;
            }
        };

        // 3) Crear el encoder con los params del main solo si hay
        //    conexión de streaming activa. Si no, igual decodificamos
        //    y computamos VU abajo.
        if streamer.is_connected() {
            if encoder.is_none() {
                let bitrate = streamer.current_bitrate().unwrap_or(128);
                match Mp3Encoder::new(
                    main_ref.sample_rate,
                    main_ref.channels,
                    bitrate,
                ) {
                    Some(e) => {
                        frame_size =
                            (main_ref.sample_rate as usize / 10) * main_ref.channels as usize;
                        encoder = Some(e);
                    }
                    None => {
                        tracing::error!(
                            "[STREAM] no se pudo crear el encoder (sr={} ch={} br={})",
                            main_ref.sample_rate,
                            main_ref.channels,
                            bitrate
                        );
                        thread::sleep(Duration::from_millis(500));
                        continue;
                    }
                }
            }
        } else if encoder.is_some() {
            // Sin conexión: liberar el encoder para no retener recursos.
            encoder = None;
        }

        // Si hay encoder, tenemos frame_size definido. Si no, calcular
        // un frame_size por defecto para poder decodificar igual.
        if frame_size == 0 {
            frame_size =
                (main_ref.sample_rate as usize / 10) * main_ref.channels as usize;
        }

        // 4) Decodificar el suficiente PCM para procesar un frame.
        let samples_per_frame = frame_size / main_ref.channels as usize;
        main_ref.pump(samples_per_frame);
        if let Some(v) = voice_src.as_mut() {
            v.pump(samples_per_frame);
        }

        // 5) Procesar frames mientras haya suficiente PCM del main.
        while main_ref.pcm_buf.len() >= frame_size {
            if skip_flag.load(Ordering::SeqCst) {
                skip_flag.store(false, Ordering::SeqCst);
                break;
            }

            let main_sample_rate = main_ref.sample_rate;
            let main_channels = main_ref.channels as usize;

            // Frame del main (interleaved, ya en el formato del encoder).
            let main_frame: Vec<f32> =
                main_ref.pcm_buf.drain(..frame_size).collect();

            // Frame del voice overlay. Si los sample rates o channels
            // difieren, se resamplean/upmixen automáticamente al formato
            // del main.
            let voice_frame: Vec<f32> = match voice_src.as_mut() {
                Some(v) => v.drain_frame_for_main(
                    main_sample_rate,
                    main_ref.channels,
                    frame_size,
                ),
                None => vec![0.0; frame_size],
            };

            // === MEZCLA ===
            // Fuentes: music (main_frame) + voice overlay (voice_frame) + mic.
            // Ganancias: music * mv, voice * vv, mic * vv.
            // Si hay CUALQUIER voz activa (mic o voice overlay), ducking
            // a la música.
            let mut mixed = main_frame;
            let mv = *mixer.music_volume.lock();
            let vv = *mixer.voice_volume.lock();
            let duck = *mixer.ducking.lock();
            let mic_on = *mixer.voice_active.lock();
            let has_voice_overlay = voice_src.is_some();
            let any_voice = mic_on || has_voice_overlay;
            let main_frames = frame_size / main_channels;

            // Pre-procesar el mic: si está activo, leer y resamplear al
            // sample rate del main. Resultado: `mic_resampled` tiene
            // `main_frames` samples, uno por frame del main, listo para
            // aplicarse a cada canal.
            let mic_resampled: Vec<f32> = if mic_on {
                let mic_sr = mic_capture.current_sample_rate().unwrap_or(main_sample_rate);
                let needed = ((main_frames as f64) * (mic_sr as f64 / main_sample_rate as f64))
                    .ceil() as usize
                    + 4;
                let mut raw: Vec<f32> = Vec::with_capacity(needed);
                {
                    let mut g = mic_samples.lock();
                    for _ in 0..needed {
                        raw.push(g.pop_front().unwrap_or(0.0));
                    }
                }
                if mic_sr == main_sample_rate {
                    raw.resize(main_frames, 0.0);
                    raw
                } else {
                    let mut r = pipeline::resample_linear(&raw, mic_sr, main_sample_rate, 1);
                    r.resize(main_frames, 0.0);
                    r
                }
            } else {
                Vec::new()
            };

            if any_voice {
                let music_gain = mv * duck;
                for frame_idx in 0..main_frames {
                    let m_sample = if mic_on {
                        mic_resampled
                            .get(frame_idx)
                            .copied()
                            .unwrap_or(0.0)
                    } else {
                        0.0
                    };
                    for ch in 0..main_channels {
                        let idx = frame_idx * main_channels + ch;
                        let music = mixed[idx] * music_gain;
                        let voice = voice_frame[idx] * vv;
                        let mic = m_sample * vv;
                        mixed[idx] = (music + voice + mic).clamp(-1.0, 1.0);
                    }
                }
            } else {
                for s in mixed.iter_mut() {
                    *s *= mv;
                }
            }

            // Nivel para el VU (siempre computar, independiente del streaming).
            let level = pipeline::compute_level(&mixed);
            streamer.update_music_level(level);

            // Detección de silencio: si el nivel está por debajo del umbral
            // durante 5 segundos consecutivos y hay streaming activo,
            // se desconecta automáticamente.
            if streamer.is_connected() {
                if level >= SILENCE_THRESHOLD {
                    // Hay audio: resetear contador de silencio
                    last_audio_time = Some(std::time::Instant::now());
                } else if let Some(t) = last_audio_time {
                    if t.elapsed() > std::time::Duration::from_secs(5) {
                        tracing::info!(
                            "[STREAM] silencio >5s (level={:.3}) — desconectando",
                            level
                        );
                        streamer.send(StreamCommand::Disconnect);
                    }
                }
            }

            // Encode + envío (solo si hay conexión de streaming activa).
            if let Some(enc) = encoder.as_mut() {
                // clamp no atrapa NaN — sanitizar rápido
                for s in mixed.iter_mut() {
                    if !s.is_finite() { *s = 0.0; }
                }
                let mp3_data = enc.encode(&mixed);
                if !mp3_data.is_empty() {
                    if let Err(e) = streamer.send_audio(&mp3_data) {
                        tracing::warn!("[STREAM] send: {}", e);
                    }
                }
            }

            // Pacing realtime: 100ms por frame.
            thread::sleep(Duration::from_millis(100));
        }

        // 7) Si la voz se terminó y se vació su buffer, limpiarla
        //    y procesar la siguiente de la cola (si hay).
        if let Some(v) = voice_src.as_ref() {
            if v.is_drained() {
                voice_src = None;
                if let Some(next_path) = voice_queue.pop_front() {
                    match pipeline::StreamSource::open(&next_path) {
                        Ok(s) => {
                            let sr = s.sample_rate;
                            let ch = s.channels;
                            voice_src = Some(s);
                            tracing::info!(
                                "[STREAM] voice de la cola: {} (sr={} ch={}, {} restantes)",
                                next_path,
                                sr,
                                ch,
                                voice_queue.len()
                            );
                        }
                        Err(e) => {
                            tracing::error!(
                                "[STREAM] error abriendo voice de la cola {}: {}",
                                next_path,
                                e
                            );
                        }
                    }
                }
            }
        }

        // 8) Si el main terminó y se vació su buffer, flushear encoder
        //    y dejarlo listo para el próximo Main command.
        if main_ref.is_drained() {
            if let Some(enc) = encoder.as_mut() {
                let mp3_data = enc.flush();
                if !mp3_data.is_empty() {
                    let _ = streamer.send_audio(&mp3_data);
                }
            }
            // Mantenemos el main_src pero marcamos finished; el próximo
            // Main command lo reemplazará. Liberamos el encoder.
            encoder = None;

            // Silencio por fin de la pista actual.
            if streamer.is_connected() {
                let now = std::time::Instant::now();
                let last = last_audio_time.get_or_insert(now);
                if now.duration_since(*last) > std::time::Duration::from_secs(5) {
                    tracing::info!(
                        "[STREAM] sin reproducción por >5s — desconectando"
                    );
                    streamer.send(StreamCommand::Disconnect);
                }
            }

            thread::sleep(Duration::from_millis(50));
        }
    }
}

fn update_icecast_metadata(streamer: &Streamer, song: &str) {
    if song.is_empty() {
        return;
    }
    let cfg = match streamer.last_config() {
        Some(c) => c,
        None => return,
    };
    let song = song.to_string();
    let cfg_clone = cfg.clone();
    let _ = streamer;
    thread::Builder::new()
        .name("metadata".into())
        .spawn(move || send_metadata_request(&cfg_clone, &song))
        .ok();
}

fn send_metadata_request(cfg: &crate::streaming::StreamConfig, song: &str) {
    use std::io::Write;
    use std::net::TcpStream;
    use std::time::Duration;

    let addr = match format!("{}:{}", cfg.host, cfg.port).parse::<std::net::SocketAddr>() {
        Ok(a) => a,
        Err(_) => {
            if let Ok(mut iter) = format!("{}:{}", cfg.host, cfg.port).to_socket_addrs() {
                match iter.next() {
                    Some(a) => a,
                    None => return,
                }
            } else {
                return;
            }
        }
    };
    let mut sock = match TcpStream::connect_timeout(&addr, Duration::from_secs(3)) {
        Ok(s) => s,
        Err(e) => {
            tracing::warn!("[METADATA] connect: {}", e);
            return;
        }
    };
    let _ = sock.set_read_timeout(Some(Duration::from_secs(3)));
    let _ = sock.set_write_timeout(Some(Duration::from_secs(3)));
    let song_enc = url_encode(song);
    let mount = if cfg.mountpoint.starts_with('/') {
        cfg.mountpoint.clone()
    } else {
        format!("/{}", cfg.mountpoint)
    };

    // El endpoint de metadatos depende del protocolo. Icecast 2 usa
    // /admin/metadata con Basic auth. Shoutcast v1 y v2 usan /admin.cgi
    // con password en query string (v2 requiere además sid).
    let req = match cfg.protocol {
        crate::streaming::StreamProtocol::Icecast => {
            let auth = crate::streaming::base64_encode(&format!("{}:{}", cfg.username, cfg.password));
            format!(
                "GET /admin/metadata?mount={mount}&mode=updinfo&song={song} HTTP/1.0\r\n\
                 Host: {host}:{port}\r\n\
                 Authorization: Basic {auth}\r\n\
                 User-Agent: Ipstream-Estudio/0.2\r\n\
                 \r\n",
                mount = mount,
                song = song_enc,
                host = cfg.host,
                port = cfg.port,
                auth = auth
            )
        }
        crate::streaming::StreamProtocol::ShoutcastV1 => {
            let pass = crate::streaming::url_encode(&cfg.password);
            format!(
                "GET /admin.cgi?pass={pass}&mode=updinfo&song={song} HTTP/1.0\r\n\
                 Host: {host}:{port}\r\n\
                 User-Agent: Ipstream-Estudio/0.2\r\n\
                 \r\n",
                pass = pass,
                song = song_enc,
                host = cfg.host,
                port = cfg.port
            )
        }
        crate::streaming::StreamProtocol::ShoutcastV2 => {
            let pass = crate::streaming::url_encode(&cfg.password);
            let sid = if cfg.stream_id == 0 { 1 } else { cfg.stream_id };
            format!(
                "GET /admin.cgi?sid={sid}&pass={pass}&mode=updinfo&song={song} HTTP/1.0\r\n\
                 Host: {host}:{port}\r\n\
                 User-Agent: Ipstream-Estudio/0.2\r\n\
                 \r\n",
                sid = sid,
                pass = pass,
                song = song_enc,
                host = cfg.host,
                port = cfg.port
            )
        }
    };
    if let Err(e) = sock.write_all(req.as_bytes()) {
        tracing::warn!("[METADATA] write: {}", e);
    } else {
        tracing::info!("[METADATA] sent: {}", song);
    }
}

fn url_encode(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            'A'..='Z' | 'a'..='z' | '0'..='9' | '-' | '_' | '.' | '~' => c.to_string(),
            ' ' => "+".to_string(),
            _ => format!("%{:02X}", c as u8),
        })
        .collect()
}
