use symphonia::core::audio::AudioBuffer;
use symphonia::core::codecs::{Decoder, DecoderOptions};
use symphonia::core::formats::{FormatOptions, FormatReader};
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;
use symphonia::core::probe::Hint;

/// Una fuente de audio decodificable. Usada tanto para el `main` (canción)
/// como para el `voice` (locución/jingle) del productor de streaming.
/// Mantiene su propio decoder y un buffer PCM interleaved que se va
/// llenando a demanda (`pump`) y se consume en frames (`drain_frame`).
pub struct StreamSource {
    #[allow(dead_code)]
    path: String,
    probed: Box<dyn FormatReader>,
    decoder: Box<dyn Decoder>,
    track_id: u32,
    pub sample_rate: u32,
    pub channels: u16,
    /// PCM interleaved (LRLRLR…) acumulado por `pump`.
    pub pcm_buf: Vec<f32>,
    /// true cuando el decoder ya consumió todos los packets del archivo.
    pub finished: bool,
}

impl StreamSource {
    pub fn open(path: &str) -> Result<Self, String> {
        let file = std::fs::File::open(path).map_err(|e| format!("open {}: {}", path, e))?;
        let mss = MediaSourceStream::new(Box::new(file), Default::default());
        let hint = Hint::new();
        let probed = symphonia::default::get_probe()
            .format(
                &hint,
                mss,
                &FormatOptions::default(),
                &MetadataOptions::default(),
            )
            .map_err(|e| format!("probe: {:?}", e))?;
        let track = probed
            .format
            .tracks()
            .first()
            .ok_or_else(|| "no tracks".to_string())?;
        let codec_params = &track.codec_params;
        let track_id = track.id;
        let decoder = symphonia::default::get_codecs()
            .make(codec_params, &DecoderOptions::default())
            .map_err(|e| format!("decoder: {:?}", e))?;
        let sample_rate = codec_params.sample_rate.unwrap_or(44_100);
        let channels = codec_params.channels.map(|c| c.count()).unwrap_or(2);
        if sample_rate == 0 || channels == 0 {
            return Err(format!(
                "parámetros inválidos: sr={} ch={}",
                sample_rate, channels
            ));
        }
        // `probed.format` ya es Box<dyn FormatReader>, idem el decoder.
        Ok(Self {
            path: path.to_string(),
            probed: probed.format,
            decoder,
            track_id,
            sample_rate,
            channels: channels as u16,
            pcm_buf: Vec::new(),
            finished: false,
        })
    }

    /// Lee packets y decodifica hasta acumular al menos
    /// `min_samples_per_channel` samples por canal en `pcm_buf`, o hasta
    /// que el archivo termine.
    pub fn pump(&mut self, min_samples_per_channel: usize) {
        let min_pcm = min_samples_per_channel * self.channels as usize;
        while self.pcm_buf.len() < min_pcm && !self.finished {
            match self.probed.next_packet() {
                Ok(packet) => {
                    if packet.track_id() != self.track_id {
                        continue;
                    }
                    match self.decoder.decode(&packet) {
                        Ok(decoded) => {
                            let mut pcm_dest = decoded.make_equivalent::<f32>();
                            decoded.convert(&mut pcm_dest);
                            append_interleaved(&mut self.pcm_buf, &pcm_dest);
                        }
                        Err(e) => {
                            tracing::warn!("[PIPELINE] decode: {:?}", e);
                        }
                    }
                }
                Err(_) => {
                    self.finished = true;
                }
            }
        }
    }

    /// Devuelve hasta `frame_size` samples (interleaved) del buffer PCM,
    /// rellenando con silencio si no hay suficientes. El consumer debe
    /// llamar a `pump` periódicamente para mantener el buffer lleno.
    pub fn drain_frame(&mut self, frame_size: usize) -> Vec<f32> {
        let take = self.pcm_buf.len().min(frame_size);
        let mut frame: Vec<f32> = self.pcm_buf.drain(..take).collect();
        if frame.len() < frame_size {
            frame.resize(frame_size, 0.0);
        }
        frame
    }

    /// Drena un frame convertido al formato del main: resamplea (lineal)
    /// al `target_sample_rate` y convierte a `target_channels`. El
    /// resultado tiene exactamente `target_frame_size` samples interleaved.
    ///
    /// Esto permite que un voice mono a 22050Hz se mezcle con un main
    /// estéreo a 44100Hz sin descartarlo.
    pub fn drain_frame_for_main(
        &mut self,
        target_sample_rate: u32,
        target_channels: u16,
        target_frame_size: usize,
    ) -> Vec<f32> {
        // Cuántos samples del SOURCE necesitamos para producir un frame
        // del tamaño objetivo, contemplando el cambio de rate.
        let main_frames = target_frame_size / target_channels as usize;
        let source_frames_needed_f =
            main_frames as f64 * (self.sample_rate as f64 / target_sample_rate as f64);
        let source_samples_needed =
            (source_frames_needed_f * self.channels as f64).ceil() as usize + 4;

        let take = self.pcm_buf.len().min(source_samples_needed);
        let mut frame: Vec<f32> = self.pcm_buf.drain(..take).collect();

        // Resamplear (lineal) si los sample rates difieren.
        if self.sample_rate != target_sample_rate && !frame.is_empty() {
            frame = resample_linear(&frame, self.sample_rate, target_sample_rate, self.channels);
        }

        // Convertir canales (upmix mono→stereo o downmix stereo→mono).
        if self.channels != target_channels {
            frame = convert_channels(frame, self.channels, target_channels);
        }

        // Ajustar tamaño al target.
        if frame.len() < target_frame_size {
            frame.resize(target_frame_size, 0.0);
        } else if frame.len() > target_frame_size {
            frame.truncate(target_frame_size);
        }
        frame
    }

    /// ¿La fuente terminó y se vació el buffer?
    pub fn is_drained(&self) -> bool {
        self.finished && self.pcm_buf.is_empty()
    }
}

/// Symphonia entrega el PCM en formato planar (un slice por canal:
/// LLLLL...RRRRR...). LAME (vía `lame_encode_buffer_interleaved_ieee_float`)
/// espera formato interleaved (LRLRLR...). Esta función reordena el
/// buffer a interleaved. Si los datos van planos al encoder, los canales
/// se cruzan y se genera aliasing — el stream suena a ruido.
fn append_interleaved(buf: &mut Vec<f32>, audio: &AudioBuffer<f32>) {
    let planes_ref = audio.planes();
    let planes = planes_ref.planes();
    let num_channels = planes.len();
    if num_channels == 0 {
        return;
    }
    let num_frames = planes[0].len();
    if num_frames == 0 {
        return;
    }
    // Validar que todos los canales tienen la misma cantidad de frames.
    // Si no, no podemos interleavear de forma consistente.
    for ch in 0..num_channels {
        if planes[ch].len() != num_frames {
            tracing::warn!(
                "[PIPELINE] canales con distinta cantidad de frames (ch0={} ch{}={})",
                num_frames,
                ch,
                planes[ch].len()
            );
            return;
        }
    }
    let needed = buf.len() + num_frames * num_channels;
    if needed > buf.capacity() {
        buf.reserve(needed - buf.capacity());
    }
    for frame_idx in 0..num_frames {
        for ch_idx in 0..num_channels {
            buf.push(planes[ch_idx][frame_idx]);
        }
    }
}

pub fn compute_level(samples: &[f32]) -> f32 {
    if samples.is_empty() {
        return 0.0;
    }
    let mut sum_sq = 0.0f64;
    for s in samples {
        sum_sq += (*s as f64) * (*s as f64);
    }
    let rms = (sum_sq / samples.len() as f64).sqrt();
    let linear = rms.clamp(0.0, 1.0) as f32;
    // Escala perceptual: sumar 15% piso + curva tipo VU.
    (0.15 + linear * 1.4).min(1.0)
}

/// Resamplea PCM interleaved de `from_rate` a `to_rate` por canal usando
/// interpolación lineal. Calidad aceptable para pequeños cambios de
/// ratio (e.g., 44100↔48000); aliasing esperable para ratios grandes.
///
/// `channels` debe coincidir con el layout del buffer de entrada. El
/// buffer de salida también es interleaved.
pub fn resample_linear(samples: &[f32], from_rate: u32, to_rate: u32, channels: u16) -> Vec<f32> {
    if from_rate == to_rate || samples.is_empty() || channels == 0 {
        return samples.to_vec();
    }
    let ch = channels as usize;
    let in_frames = samples.len() / ch;
    if in_frames == 0 {
        return samples.to_vec();
    }
    let ratio = to_rate as f64 / from_rate as f64;
    let out_frames = ((in_frames as f64) * ratio).ceil() as usize;
    let mut out = Vec::with_capacity(out_frames * ch);
    for i in 0..out_frames {
        let src_pos = i as f64 / ratio;
        let src_idx_f = src_pos.floor();
        let frac = (src_pos - src_idx_f) as f32;
        let idx0 = (src_idx_f as usize).min(in_frames.saturating_sub(1));
        let idx1 = (idx0 + 1).min(in_frames - 1);
        for c in 0..ch {
            let s0 = samples[idx0 * ch + c];
            let s1 = samples[idx1 * ch + c];
            out.push(s0 * (1.0 - frac) + s1 * frac);
        }
    }
    out
}

/// Convierte entre layouts mono↔estéreo.
/// - mono → estéreo: duplica cada sample en L y R.
/// - estéreo → mono: promedia L y R.
/// - otros layouts: retorna sin cambios.
pub fn convert_channels(samples: Vec<f32>, from: u16, to: u16) -> Vec<f32> {
    if from == to || samples.is_empty() {
        return samples;
    }
    if from == 1 && to == 2 {
        // Upmix mono → estéreo: duplicar cada sample
        let mut out = Vec::with_capacity(samples.len() * 2);
        for s in samples {
            out.push(s);
            out.push(s);
        }
        out
    } else if from == 2 && to == 1 {
        // Downmix estéreo → mono: (L + R) / 2
        let mut out = Vec::with_capacity(samples.len() / 2);
        for i in (0..samples.len()).step_by(2) {
            let l = samples[i];
            let r = samples.get(i + 1).copied().unwrap_or(0.0);
            out.push((l + r) * 0.5);
        }
        out
    } else {
        // Otros casos (3+ canales) no soportados
        samples
    }
}
