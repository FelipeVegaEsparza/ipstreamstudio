// MP3 encoder via libmp3lame FFI.
//
// Notas históricas:
// - El código original llamaba a `lame_encode_buffer_interleaved` (sin
//   sufijo) que es la versión para `short int` con 2 punteros (L, R
//   separados). Como le pasábamos `*const f32` y un único puntero, la
//   convención de llamadas estaba rota: LAME leía memoria arbitraria
//   como pcm_r y num_samples, y reinterpretaba cada float como 2 shorts
//   con offset incorrecto. Resultado: ruido al aire.
// - El fix usa `lame_encode_buffer_interleaved_ieee_float`, que sí
//   recibe un único buffer interleaved de f32 (LRLRLR...) con 5 params
//   exactos.
//
// Robustez:
// - LAME puede abortar con SIGABRT si el archivo de entrada dispara
//   una assertion en psymodel.c (calc_energy: el >= 0). Instalamos
//   un signal handler que atrapa el SIGABRT y salta de vuelta vía
//   setjmp/longjmp, evitando que el proceso muera.

use libc::{sigaction, sigfillset, SIGABRT};
use std::ffi::c_void;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicPtr, Ordering};

// ── setjmp/longjmp FFI ─────────────────────────────────────────────
// libc crate no expone estas funciones (son builtins del compilador en
// realidad). Las declaramos directamente. jmp_buf en glibc x86_64 mide
// 200 bytes (struct __jmp_buf_tag).

#[repr(C, align(8))]
struct JmpBuf([u8; 200]);

extern "C" {
    fn setjmp(env: *mut JmpBuf) -> i32;
    fn longjmp(env: *mut JmpBuf, val: i32) -> !;
}

// ── Signal handler para sobrevivir a SIGABRT de LAME ──────────────

static JMP_BUF_PTR: AtomicPtr<JmpBuf> = AtomicPtr::new(std::ptr::null_mut());

extern "C" fn handle_sigabrt(_sig: i32) {
    let ptr = JMP_BUF_PTR.load(Ordering::SeqCst);
    if !ptr.is_null() {
        unsafe { longjmp(ptr, 1); }
    }
}

fn install_sigabrt_handler() {
    static INSTALLED: AtomicBool = AtomicBool::new(false);
    if INSTALLED.swap(true, Ordering::SeqCst) {
        return;
    }
    let mut act: sigaction = unsafe { std::mem::zeroed() };
    act.sa_sigaction = handle_sigabrt as *const () as usize;
    unsafe {
        sigfillset(&mut act.sa_mask as *mut _);
        sigaction(SIGABRT, &act as *const _, std::ptr::null_mut());
    }
}

#[link(name = "mp3lame")]
extern "C" {
    fn lame_init() -> *mut c_void;
    fn lame_close(gfp: *mut c_void);
    fn lame_set_in_samplerate(gfp: *mut c_void, sr: i32) -> i32;
    fn lame_set_num_channels(gfp: *mut c_void, ch: i32) -> i32;
    fn lame_set_brate(gfp: *mut c_void, br: i32) -> i32;
    fn lame_set_quality(gfp: *mut c_void, q: i32) -> i32;
    fn lame_set_mode(gfp: *mut c_void, mode: i32) -> i32;
    fn lame_init_params(gfp: *mut c_void) -> i32;
    fn lame_encode_buffer_interleaved_ieee_float(
        gfp: *mut c_void,
        pcm: *const f32,
        num_samples: i32,
        mp3buf: *mut u8,
        mp3buf_size: i32,
    ) -> i32;
    fn lame_encode_flush(gfp: *mut c_void, mp3buf: *mut u8, mp3buf_size: i32) -> i32;
}

pub struct Mp3Encoder {
    lame: Mutex<*mut c_void>,
    buf: Vec<u8>,
    channels: usize,
    bitrate: u32,
    sample_rate: u32,
    crashed: bool,
    jmp_buf: JmpBuf,
}

// Safety: LAME no es thread-safe internamente, pero el `Mutex<*mut c_void>`
// serializa todos los accesos al handle.
unsafe impl Send for Mp3Encoder {}
unsafe impl Sync for Mp3Encoder {}

impl Mp3Encoder {
    pub fn new(sample_rate: u32, channels: u16, bitrate: u32) -> Option<Self> {
        if sample_rate == 0 || channels == 0 || bitrate == 0 {
            tracing::error!(
                "[ENCODER] parámetros inválidos: sr={} ch={} br={}",
                sample_rate,
                channels,
                bitrate
            );
            return None;
        }
        if channels > 2 {
            tracing::error!(
                "[ENCODER] MP3 estándar solo soporta 1 o 2 canales, recibido {}",
                channels
            );
            return None;
        }

        install_sigabrt_handler();

        let lame = unsafe { lame_init() };
        if lame.is_null() {
            tracing::error!("[ENCODER] lame_init devolvió null");
            return None;
        }

        let ch = channels as i32;
        let result = unsafe {
            lame_set_in_samplerate(lame, sample_rate as i32);
            lame_set_num_channels(lame, ch);
            lame_set_brate(lame, bitrate as i32);
            lame_set_quality(lame, 9);
            lame_set_mode(lame, if ch > 1 { 1 } else { 3 });
            lame_init_params(lame)
        };
        if result < 0 {
            tracing::error!("[ENCODER] lame_init_params falló: {}", result);
            unsafe { lame_close(lame) };
            return None;
        }

        Some(Self {
            lame: Mutex::new(lame),
            buf: vec![0u8; 32768],
            channels: channels as usize,
            bitrate,
            sample_rate,
            crashed: false,
            jmp_buf: JmpBuf([0u8; 200]),
        })
    }

    pub fn bitrate(&self) -> u32 {
        self.bitrate
    }

    pub fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    pub fn channels(&self) -> usize {
        self.channels
    }

    pub fn encode(&mut self, input: &[f32]) -> Vec<u8> {
        if self.crashed {
            tracing::info!("[ENCODER] recreando handle después de crash");
            *self.lame.get_mut().unwrap() = Self::create_handle(self.sample_rate, self.channels as u16, self.bitrate);
            self.crashed = false;
            if self.lame.lock().unwrap().is_null() {
                tracing::error!("[ENCODER] no se pudo recrear handle");
                return Vec::new();
            }
        }

        let num_samples = input.len() / self.channels;
        if num_samples == 0 {
            return Vec::new();
        }
        if input.len() % self.channels != 0 {
            tracing::warn!(
                "[ENCODER] input no es múltiplo de channels ({} % {} != 0)",
                input.len(),
                self.channels
            );
            return Vec::new();
        }

        let clean: Vec<f32> = if input.iter().any(|&s| !s.is_finite()) {
            tracing::warn!("[ENCODER] NaN/Inf en PCM, sanitizando");
            input.iter().map(|&s| if s.is_finite() { s } else { 0.0 }).collect()
        } else {
            input.to_vec()
        };

        let lame = self.lame.lock().unwrap();
        if lame.is_null() {
            return Vec::new();
        }

        let jmp_buf_ptr: *mut JmpBuf = &mut self.jmp_buf;
        JMP_BUF_PTR.store(jmp_buf_ptr, Ordering::SeqCst);

        let aborted = unsafe { setjmp(jmp_buf_ptr) };
        if aborted == 0 {
            let written = unsafe {
                lame_encode_buffer_interleaved_ieee_float(
                    *lame,
                    clean.as_ptr(),
                    num_samples as i32,
                    self.buf.as_mut_ptr(),
                    self.buf.len() as i32,
                )
            };
            JMP_BUF_PTR.store(std::ptr::null_mut(), Ordering::SeqCst);
            if written > 0 {
                self.buf[..written as usize].to_vec()
            } else if written < 0 {
                tracing::warn!("[ENCODER] encode error: {}", written);
                Vec::new()
            } else {
                Vec::new()
            }
        } else {
            JMP_BUF_PTR.store(std::ptr::null_mut(), Ordering::SeqCst);
            tracing::error!("[ENCODER] LAME abortó (assert en psymodel), marcando handle para recrear");
            self.crashed = true;
            Vec::new()
        }
    }

    pub fn flush(&mut self) -> Vec<u8> {
        if self.crashed {
            return Vec::new();
        }
        let lame = self.lame.lock().unwrap();
        if lame.is_null() {
            return Vec::new();
        }
        let written = unsafe {
            lame_encode_flush(*lame, self.buf.as_mut_ptr(), self.buf.len() as i32)
        };
        if written > 0 {
            self.buf[..written as usize].to_vec()
        } else if written < 0 {
            tracing::warn!("[ENCODER] flush error: {}", written);
            Vec::new()
        } else {
            Vec::new()
        }
    }

    fn create_handle(sample_rate: u32, channels: u16, bitrate: u32) -> *mut c_void {
        let lame = unsafe { lame_init() };
        if lame.is_null() {
            return std::ptr::null_mut();
        }
        let ch = channels as i32;
        unsafe {
            lame_set_in_samplerate(lame, sample_rate as i32);
            lame_set_num_channels(lame, ch);
            lame_set_brate(lame, bitrate as i32);
            lame_set_quality(lame, 9);
            lame_set_mode(lame, if ch > 1 { 1 } else { 3 });
            if lame_init_params(lame) < 0 {
                lame_close(lame);
                return std::ptr::null_mut();
            }
        }
        lame
    }
}

impl Drop for Mp3Encoder {
    fn drop(&mut self) {
        let lame = self.lame.lock().unwrap();
        if !lame.is_null() && !self.crashed {
            unsafe { lame_close(*lame) };
        }
    }
}
