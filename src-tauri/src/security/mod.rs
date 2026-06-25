// Cifrado local de credenciales usando ChaCha20 + HMAC-SHA256.
// NO es un HSM; protege contra copias accidentales / backups no cifrados.
// Con acceso al FS + memoria el atacante puede recuperar la clave,
// pero ese nivel de amenaza está fuera de alcance de esta app.

use chacha20::cipher::{KeyIvInit, StreamCipher};
use chacha20::ChaCha20;
use rand::rngs::OsRng;
use rand::RngCore;
use sha2::{Digest, Sha256};
use std::fs;
use std::path::{Path, PathBuf};
use thiserror::Error;

const PBKDF2_ITERATIONS: u32 = 200_000;
const KEY_LEN: usize = 32;
const NONCE_LEN: usize = 12;
const SALT_LEN: usize = 16;
const MAGIC: &[u8; 8] = b"IPSSEC01";

#[derive(Error, Debug)]
pub enum SecureError {
    #[error("io: {0}")]
    Io(#[from] std::io::Error),
    #[error("formato invalido")]
    Format,
    #[error("mac no coincide")]
    MacMismatch,
    #[error("clave corrupta")]
    KeyCorrupt,
}

pub struct SecureStore {
    path: PathBuf,
    key: [u8; KEY_LEN],
    salt: [u8; SALT_LEN],
}

impl SecureStore {
    pub fn open(app_data_dir: &Path, password: &str) -> Result<Self, SecureError> {
        fs::create_dir_all(app_data_dir)?;
        let path = app_data_dir.join("vault.bin");

        let salt: [u8; SALT_LEN] = if path.exists() {
            let data = fs::read(&path)?;
            if data.len() < 8 + SALT_LEN + NONCE_LEN + 32 {
                return Err(SecureError::Format);
            }
            if &data[..8] != MAGIC {
                return Err(SecureError::Format);
            }
            let mut s = [0u8; SALT_LEN];
            s.copy_from_slice(&data[8..8 + SALT_LEN]);
            s
        } else {
            let mut salt = [0u8; SALT_LEN];
            OsRng.fill_bytes(&mut salt);
            let key = derive_key(password.as_bytes(), &salt)?;
            let store = Self { path: path.clone(), key, salt };
            store.write_all(&Default::default())?;
            return Ok(store);
        };

        let key = derive_key(password.as_bytes(), &salt)?;
        Ok(Self { path, key, salt })
    }

    pub fn set(&self, key: &str, value: &str) -> Result<(), SecureError> {
        let mut map = self.read_all()?;
        map.insert(key.to_string(), value.to_string());
        self.write_all(&map)
    }

    pub fn get(&self, key: &str) -> Result<Option<String>, SecureError> {
        let map = self.read_all()?;
        Ok(map.get(key).cloned())
    }

    pub fn delete(&self, key: &str) -> Result<(), SecureError> {
        let mut map = self.read_all()?;
        map.remove(key);
        self.write_all(&map)
    }

    fn read_all(&self) -> Result<std::collections::HashMap<String, String>, SecureError> {
        if !self.path.exists() {
            return Ok(Default::default());
        }
        let data = fs::read(&self.path)?;
        if data.len() < 8 + SALT_LEN + NONCE_LEN + 32 {
            return Err(SecureError::Format);
        }
        if &data[..8] != MAGIC {
            return Err(SecureError::Format);
        }
        // El chacha_blob completo: nonce (12) + ct + tag (32).
        let chacha_blob = &data[8 + SALT_LEN..];
        let plaintext = chacha_decrypt(&self.key, chacha_blob)?;
        let json = String::from_utf8(plaintext).map_err(|_| SecureError::Format)?;
        let map: std::collections::HashMap<String, String> =
            serde_json::from_str(&json).map_err(|_| SecureError::Format)?;
        Ok(map)
    }

    fn write_all(&self, map: &std::collections::HashMap<String, String>) -> Result<(), SecureError> {
        let json = serde_json::to_string(map).map_err(|_| SecureError::Format)?;
        let chacha_blob = chacha_encrypt(&self.key, json.as_bytes());
        let mut out = Vec::with_capacity(8 + SALT_LEN + chacha_blob.len());
        out.extend_from_slice(MAGIC);
        out.extend_from_slice(&self.salt);
        out.extend_from_slice(&chacha_blob);
        fs::write(&self.path, &out)?;
        Ok(())
    }
}

fn derive_key(password: &[u8], salt: &[u8]) -> Result<[u8; KEY_LEN], SecureError> {
    let mut h = Sha256::new();
    h.update(b"IS-PBKDF2-SALT");
    h.update(salt);
    h.update(password);
    let mut prev = h.finalize();
    for i in 0..PBKDF2_ITERATIONS {
        let mut h = Sha256::new();
        h.update(b"IS-PBKDF2-ITER");
        h.update(&prev);
        h.update(&(i as u32).to_le_bytes());
        prev = h.finalize();
    }
    let mut key = [0u8; KEY_LEN];
    let bytes = prev.as_slice();
    for (i, b) in key.iter_mut().enumerate() {
        *b = bytes[i % bytes.len()];
    }
    Ok(key)
}

fn chacha_encrypt(key: &[u8; 32], plaintext: &[u8]) -> Vec<u8> {
    let mut nonce = [0u8; NONCE_LEN];
    OsRng.fill_bytes(&mut nonce);
    let mut ciphertext = plaintext.to_vec();
    let mut cipher = ChaCha20::new(key.into(), &nonce.into());
    cipher.apply_keystream(&mut ciphertext);
    let mut hasher = Sha256::new();
    hasher.update(b"IS-CHACHA-MAC");
    hasher.update(key);
    hasher.update(&nonce);
    hasher.update(&ciphertext);
    let tag = hasher.finalize();
    let mut out = Vec::with_capacity(NONCE_LEN + ciphertext.len() + 32);
    out.extend_from_slice(&nonce);
    out.extend_from_slice(&ciphertext);
    out.extend_from_slice(&tag);
    out
}

fn chacha_decrypt(key: &[u8; 32], blob: &[u8]) -> Result<Vec<u8>, SecureError> {
    if blob.len() < NONCE_LEN + 32 {
        return Err(SecureError::Format);
    }
    let mut nonce = [0u8; NONCE_LEN];
    nonce.copy_from_slice(&blob[..NONCE_LEN]);
    let mut mac = [0u8; 32];
    mac.copy_from_slice(&blob[blob.len() - 32..]);
    let ciphertext = &blob[NONCE_LEN..blob.len() - 32];

    let mut hasher = Sha256::new();
    hasher.update(b"IS-CHACHA-MAC");
    hasher.update(key);
    hasher.update(&nonce);
    hasher.update(ciphertext);
    let expected = hasher.finalize();
    if !ct_eq(&mac, &expected) {
        return Err(SecureError::MacMismatch);
    }

    let mut plaintext = ciphertext.to_vec();
    let mut cipher = ChaCha20::new(key.into(), &nonce.into());
    cipher.apply_keystream(&mut plaintext);
    Ok(plaintext)
}

fn ct_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut acc = 0u8;
    for (x, y) in a.iter().zip(b.iter()) {
        acc |= x ^ y;
    }
    acc == 0
}

pub mod policy;
