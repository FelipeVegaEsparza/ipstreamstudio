use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use parking_lot::Mutex;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

// Wrapper Send+Sync para cpal::Stream. La librería garantiza thread-safety
// en sus implementaciones (ALSA, CoreAudio, WASAPI) pero no expone el impl.
struct SendStream(Option<cpal::Stream>);
unsafe impl Send for SendStream {}
unsafe impl Sync for SendStream {}

pub struct MicCapture {
    pub active: Arc<AtomicBool>,
    pub level: Arc<Mutex<f32>>,
    pub gain: Arc<Mutex<f32>>,
    pub samples: Arc<Mutex<VecDeque<f32>>>,
    /// Sample rate real del dispositivo, seteado cuando se abre el stream.
    /// El productor del stream lo lee para resamplear al rate del main.
    pub sample_rate: Arc<Mutex<Option<u32>>>,
    /// Cantidad de canales del dispositivo. Se setea en `start()`. El
    /// callback downmixa a mono promediando canales para que el buffer
    /// siempre sea mono (1 sample = 1 momento de audio).
    pub channels: Arc<Mutex<u16>>,
    stream: Arc<Mutex<SendStream>>,
}

impl MicCapture {
    pub fn new() -> Self {
        Self::with_samples(Arc::new(Mutex::new(VecDeque::with_capacity(88200))))
    }

    pub fn with_samples(samples: Arc<Mutex<VecDeque<f32>>>) -> Self {
        Self {
            active: Arc::new(AtomicBool::new(false)),
            level: Arc::new(Mutex::new(0.0)),
            gain: Arc::new(Mutex::new(1.0)),
            samples,
            sample_rate: Arc::new(Mutex::new(None)),
            channels: Arc::new(Mutex::new(1)),
            stream: Arc::new(Mutex::new(SendStream(None))),
        }
    }

    /// Devuelve el sample rate del mic si está activo, None si no.
    pub fn current_sample_rate(&self) -> Option<u32> {
        *self.sample_rate.lock()
    }

    /// Devuelve la cantidad de canales del dispositivo activo.
    pub fn current_channels(&self) -> u16 {
        *self.channels.lock()
    }

    pub fn list_devices() -> Vec<String> {
        cpal::default_host()
            .input_devices()
            .map(|devices| devices.filter_map(|d| d.name().ok()).collect())
            .unwrap_or_default()
    }

    pub fn is_active(&self) -> bool {
        self.active.load(Ordering::SeqCst)
    }

    pub fn stop(&self) {
        self.active.store(false, Ordering::SeqCst);
        *self.sample_rate.lock() = None;
        self.stream.lock().0.take();
    }

    pub fn set_gain(&self, g: f32) {
        *self.gain.lock() = g.clamp(0.0, 10.0);
    }

    pub fn start(&self, device_name: &str) -> Result<(), String> {
        self.stop();

        let host = cpal::default_host();
        let device = if device_name.is_empty() {
            host.default_input_device()
        } else {
            host.input_devices()
                .ok()
                .and_then(|mut devs| devs.find(|d| d.name().ok().as_deref() == Some(device_name)))
        };
        let device = device.ok_or_else(|| "Sin dispositivo de entrada".to_string())?;
        let config = device.default_input_config().map_err(|e| e.to_string())?;
        let sr = config.sample_rate().0;
        let ch = config.channels();

        let active = self.active.clone();
        let level = self.level.clone();
        let gain = self.gain.clone();
        let samples = self.samples.clone();
        let err_fn = |e| tracing::warn!("[MIC] {}", e);

        // Capturar `ch` por valor para los closures (no se puede
        // capturar `ch` por referencia en un `move`).
        let channels = ch;

        let stream_result = match config.sample_format() {
            cpal::SampleFormat::F32 => device.build_input_stream::<f32, _, _>(
                &config.into(),
                move |data: &[f32], _| {
                    if !active.load(Ordering::SeqCst) {
                        return;
                    }
                    let g = *gain.lock();
                    let mut peak = 0.0f32;
                    let mut buf = samples.lock();
                    // Downmix a mono: promediar todos los canales de cada
                    // frame. El buffer queda 100% mono (1 sample = 1
                    // momento de audio), independientemente de que el
                    // dispositivo capture 1 o N canales. Sin esto, un
                    // mic estéreo produce [L,R,L,R,...] y el productor
                    // del stream lo lee como si fuera mono, mezclando
                    // canales con offset temporal → distorsión severa y
                    // el server puede matar la conexión por stream
                    // corrupto.
                    for frame in data.chunks_exact(channels as usize) {
                        let sum: f32 = frame.iter().sum();
                        let mono = sum / frame.len() as f32;
                        let s = (mono * g).clamp(-1.0, 1.0);
                        if s.abs() > peak {
                            peak = s.abs();
                        }
                        buf.push_back(s);
                    }
                    if buf.len() > 88200 {
                        let excess = buf.len() - 44100;
                        buf.drain(0..excess);
                    }
                    *level.lock() = peak.min(1.0);
                },
                err_fn,
                None,
            ),
            cpal::SampleFormat::I16 => device.build_input_stream::<i16, _, _>(
                &config.into(),
                move |data: &[i16], _| {
                    if !active.load(Ordering::SeqCst) {
                        return;
                    }
                    let g = *gain.lock();
                    let mut peak = 0.0f32;
                    let mut buf = samples.lock();
                    for frame in data.chunks_exact(channels as usize) {
                        let sum: f32 = frame.iter().map(|&s| s as f32 / 32768.0).sum();
                        let mono = sum / frame.len() as f32;
                        let s = (mono * g).clamp(-1.0, 1.0);
                        if s.abs() > peak {
                            peak = s.abs();
                        }
                        buf.push_back(s);
                    }
                    if buf.len() > 88200 {
                        let excess = buf.len() - 44100;
                        buf.drain(0..excess);
                    }
                    *level.lock() = peak.min(1.0);
                },
                err_fn,
                None,
            ),
            _ => return Err("Formato no soportado".to_string()),
        };
        let stream = stream_result.map_err(|e| e.to_string())?;
        stream.play().map_err(|e| e.to_string())?;

        self.stream.lock().0 = Some(stream);
        self.active.store(true, Ordering::SeqCst);
        *self.sample_rate.lock() = Some(sr as u32);
        *self.channels.lock() = channels;
        tracing::info!(
            "[MIC] {} ({}Hz, {}ch → mono)",
            device.name().unwrap_or_default(),
            sr,
            channels
        );
        Ok(())
    }
}

impl Default for MicCapture {
    fn default() -> Self {
        Self::new()
    }
}
