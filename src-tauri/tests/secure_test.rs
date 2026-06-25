use ipstream_estudio_lib::security::SecureStore;
use std::fs;

#[test]
fn set_and_get() {
    let dir = tempdir();
    let store = SecureStore::open(&dir, "test-password").expect("open");
    store.set("icecast_pw", "supersecret123").expect("set");
    let v = store.get("icecast_pw").expect("get");
    assert_eq!(v.as_deref(), Some("supersecret123"));
    fs::remove_dir_all(dir).ok();
}

#[test]
fn delete_removes_key() {
    let dir = tempdir();
    let store = SecureStore::open(&dir, "test-password").expect("open");
    store.set("a", "1").expect("set");
    store.delete("a").expect("delete");
    let v = store.get("a").expect("get");
    assert_eq!(v, None);
    fs::remove_dir_all(dir).ok();
}

#[test]
fn multiple_keys_coexist() {
    let dir = tempdir();
    let store = SecureStore::open(&dir, "test-password").expect("open");
    store.set("a", "1").expect("set");
    store.set("b", "2").expect("set");
    store.set("c", "3").expect("set");
    assert_eq!(store.get("a").unwrap().as_deref(), Some("1"));
    assert_eq!(store.get("b").unwrap().as_deref(), Some("2"));
    assert_eq!(store.get("c").unwrap().as_deref(), Some("3"));
    fs::remove_dir_all(dir).ok();
}

#[test]
fn reopen_preserves_data() {
    let dir = tempdir();
    eprintln!("dir: {:?}", dir);
    let s1 = SecureStore::open(&dir, "pw").expect("open");
    s1.set("k", "v").expect("set");
    eprintln!("vault exists after set: {}", dir.join("vault.bin").exists());
    eprintln!("vault size: {:?}", std::fs::metadata(dir.join("vault.bin")).map(|m| m.len()));
    let raw = std::fs::read(dir.join("vault.bin")).unwrap();
    eprintln!("first 50 bytes: {:?}", &raw[..50.min(raw.len())]);
    drop(s1);
    eprintln!("vault still exists: {}", dir.join("vault.bin").exists());
    let s2 = SecureStore::open(&dir, "pw").expect("reopen");
    let v = s2.get("k").expect("get");
    assert_eq!(v.as_deref(), Some("v"));
    fs::remove_dir_all(dir).ok();
}

fn tempdir() -> std::path::PathBuf {
    use std::sync::atomic::{AtomicU64, Ordering};
    static SEQ: AtomicU64 = AtomicU64::new(0);
    let n = SEQ.fetch_add(1, Ordering::SeqCst);
    let mut p = std::env::temp_dir();
    p.push(format!("ipstream-test-{}-{}", std::process::id(), n));
    std::fs::create_dir_all(&p).expect("mkdir");
    p
}
