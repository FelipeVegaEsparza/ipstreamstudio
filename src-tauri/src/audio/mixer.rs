use parking_lot::Mutex;
use std::sync::Arc;

#[derive(Clone)]
pub struct Mixer {
    pub music_volume: Arc<Mutex<f32>>,
    pub voice_volume: Arc<Mutex<f32>>,
    pub ducking: Arc<Mutex<f32>>,
    pub voice_active: Arc<Mutex<bool>>,
}

impl Mixer {
    pub fn new() -> Self {
        Self {
            music_volume: Arc::new(Mutex::new(1.0)),
            voice_volume: Arc::new(Mutex::new(1.0)),
            ducking: Arc::new(Mutex::new(0.2)),
            voice_active: Arc::new(Mutex::new(false)),
        }
    }

    pub fn mix(&self, music: &[f32], voice: &[f32], output: &mut [f32]) -> usize {
        let mv = *self.music_volume.lock();
        let vv = *self.voice_volume.lock();
        let duck = *self.ducking.lock();
        let active = *self.voice_active.lock();

        let len = output.len().min(music.len());
        if active && !voice.is_empty() {
            let music_gain = mv * duck;
            for i in 0..len {
                let m = music.get(i).copied().unwrap_or(0.0) * music_gain;
                let v = voice.get(i).copied().unwrap_or(0.0) * vv;
                output[i] = (m + v).clamp(-1.0, 1.0);
            }
        } else {
            for i in 0..len {
                output[i] = music.get(i).copied().unwrap_or(0.0) * mv;
            }
        }
        len
    }
}

impl Default for Mixer {
    fn default() -> Self {
        Self::new()
    }
}
