//! Admin password and web login sessions.
//! - Password: PBKDF2-HMAC-SHA256, random 16-byte salt, stored in NVS "auth" (same place and format as the C build).
//! - Sessions: up to 4 random tokens, stored in NVS so a restart does not require logging in again; expire after 30 days of use.
//! - API keys: up to 4, for other controllers (see api.rs); only their SHA-256 is stored.

use std::sync::Mutex;

use esp_idf_svc::sys;
use log::{info, warn};
use zgw_core::store::{self, ApiKey, Session, SESSIONS, TOKEN_LEN};

use crate::nvs::Nvs;
use crate::util::now_us;

const TAG: &str = "AUTH";
const NS: &str = "auth";
const PBKDF2_ITER: u32 = 2000;
const SESSION_TTL_S: u32 = 30 * 24 * 3600;
const LOCK_AFTER: u32 = 5;
const LOCK_SECONDS: i64 = 30;
pub const MIN_PASSWORD: usize = 8;
pub const MAX_PASSWORD: usize = 64;

struct State {
    has_pw: bool,
    salt: [u8; 16],
    hash: [u8; 32],
    sessions: [Session; SESSIONS],
    fails: u32,
    locked_until_us: i64,
    /// Accumulated uptime of previous boots (enough to expire sessions without a real-time clock)
    uptime_base_s: u32,
}

static ST: Mutex<State> = Mutex::new(State {
    has_pw: false,
    salt: [0; 16],
    hash: [0; 32],
    sessions: [const { Session { token: String::new(), last_used_s: 0 } }; SESSIONS],
    fails: 0,
    locked_until_us: 0,
    uptime_base_s: 0,
});

pub enum CheckErr {
    /// After too many wrong attempts, wait this many seconds
    Locked(u32),
    Wrong,
}

fn uptime_total(s: &State) -> u32 {
    s.uptime_base_s.wrapping_add((now_us() / 1_000_000) as u32)
}

fn derive(pw: &str, salt: &[u8; 16]) -> [u8; 32] {
    let mut out = [0u8; 32];
    unsafe {
        sys::mbedtls_pkcs5_pbkdf2_hmac_ext(
            sys::mbedtls_md_type_t_MBEDTLS_MD_SHA256,
            pw.as_ptr(),
            pw.len(),
            salt.as_ptr(),
            salt.len(),
            PBKDF2_ITER,
            32,
            out.as_mut_ptr(),
        )
    };
    out
}

fn ct_equal(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |d, (x, y)| d | (x ^ y)) == 0
}

pub fn random(buf: &mut [u8]) {
    unsafe { sys::esp_fill_random(buf.as_mut_ptr() as *mut _, buf.len()) };
}

fn save_sessions(s: &State) {
    if let Ok(h) = Nvs::open(NS, true) {
        let _ = h.set_blob("sess", &store::encode_sessions(&s.sessions));
        let _ = h.set_u32("uptime", uptime_total(s));
        let _ = h.commit();
    }
}

pub fn init() {
    let mut s = ST.lock().unwrap();
    if let Ok(h) = Nvs::open(NS, false) {
        let salt = h.get_blob("salt");
        let hash = h.get_blob("hash");
        if let (Some(salt), Some(hash)) = (salt, hash) {
            if salt.len() == 16 && hash.len() == 32 {
                s.salt.copy_from_slice(&salt);
                s.hash.copy_from_slice(&hash);
                s.has_pw = true;
            }
        }
        if let Some(sess) = h.get_blob("sess").and_then(|b| store::decode_sessions(&b)) {
            s.sessions = sess;
        }
        s.uptime_base_s = h.get_u32("uptime").unwrap_or(0);
    }
    info!(target: TAG, "Admin password: {}", if s.has_pw { "set" } else { "not set" });
}

pub fn has_password() -> bool {
    ST.lock().unwrap().has_pw
}

pub fn valid_len(pw: &str) -> bool {
    (MIN_PASSWORD..=MAX_PASSWORD).contains(&pw.len())
}

/// Set a new password and remove all old sessions.
pub fn set_password(pw: &str) -> Result<(), ()> {
    if !valid_len(pw) {
        return Err(());
    }
    let mut salt = [0u8; 16];
    random(&mut salt);
    let hash = derive(pw, &salt);
    let h = Nvs::open(NS, true).map_err(|_| ())?;
    h.set_blob("salt", &salt).and_then(|_| h.set_blob("hash", &hash)).and_then(|_| h.commit()).map_err(|_| ())?;
    drop(h);

    let mut s = ST.lock().unwrap();
    s.salt = salt;
    s.hash = hash;
    s.has_pw = true;
    s.sessions = Default::default();
    save_sessions(&s);
    info!(target: TAG, "New admin password set");
    Ok(())
}

pub fn check_password(pw: Option<&str>) -> Result<(), CheckErr> {
    let now = now_us();
    let (has_pw, salt, hash) = {
        let s = ST.lock().unwrap();
        if now < s.locked_until_us {
            return Err(CheckErr::Locked(((s.locked_until_us - now) / 1_000_000) as u32 + 1));
        }
        (s.has_pw, s.salt, s.hash)
    };
    let Some(pw) = pw.filter(|_| has_pw) else { return Err(CheckErr::Wrong) };
    // Compute PBKDF2 outside the lock (takes ~100 ms)
    let ok = ct_equal(&derive(pw, &salt), &hash);
    let mut s = ST.lock().unwrap();
    if ok {
        s.fails = 0;
        return Ok(());
    }
    s.fails += 1;
    if s.fails >= LOCK_AFTER {
        s.fails = 0;
        s.locked_until_us = now + LOCK_SECONDS * 1_000_000;
        warn!(target: TAG, "Wrong password entered {LOCK_AFTER} times, login locked for {LOCK_SECONDS} seconds");
    }
    Err(CheckErr::Wrong)
}

pub fn session_create() -> String {
    let mut rnd = [0u8; TOKEN_LEN / 2];
    random(&mut rnd);
    let token: String = rnd.iter().map(|b| format!("{b:02x}")).collect();
    let mut s = ST.lock().unwrap();
    // Replace an empty or the least recently used session
    let mut slot = 0;
    for i in 0..SESSIONS {
        if s.sessions[i].token.is_empty() {
            slot = i;
            break;
        }
        if s.sessions[i].last_used_s < s.sessions[slot].last_used_s {
            slot = i;
        }
    }
    let now = uptime_total(&s);
    s.sessions[slot] = Session { token: token.clone(), last_used_s: now };
    save_sessions(&s);
    token
}

pub fn session_valid(token: &str) -> bool {
    if token.len() != TOKEN_LEN {
        return false;
    }
    let mut s = ST.lock().unwrap();
    let now = uptime_total(&s);
    let Some(i) = s.sessions.iter().position(|x| !x.token.is_empty() && ct_equal(x.token.as_bytes(), token.as_bytes()))
    else {
        return false;
    };
    let age = now.wrapping_sub(s.sessions[i].last_used_s);
    if age > SESSION_TTL_S {
        s.sessions[i] = Session::default();
        save_sessions(&s);
        return false;
    }
    // Save the last-used timestamp at most once an hour to reduce flash writes
    if age > 3600 {
        s.sessions[i].last_used_s = now;
        save_sessions(&s);
    }
    true
}

pub fn session_delete(token: &str) {
    let mut s = ST.lock().unwrap();
    let mut changed = false;
    for x in s.sessions.iter_mut().filter(|x| !x.token.is_empty() && x.token == token) {
        *x = Session::default();
        changed = true;
    }
    if changed {
        save_sessions(&s);
    }
}

// ---------- API keys (other controllers) ----------
// A key is "zgw_" + 64 hex digits (32 random bytes). Only its SHA-256 is stored, under "auth"/"keys". Keys survive
// a password change; `web_reset` on the console clears them together with the password.

static KEYS: Mutex<Option<Vec<ApiKey>>> = Mutex::new(None);
const KEY_PREFIX: &str = "zgw_";

fn sha256(data: &[u8]) -> [u8; 32] {
    let mut out = [0u8; 32];
    unsafe { sys::mbedtls_sha256(data.as_ptr(), data.len(), out.as_mut_ptr(), 0) };
    out
}

fn keys_lock() -> std::sync::MutexGuard<'static, Option<Vec<ApiKey>>> {
    let mut g = KEYS.lock().unwrap();
    if g.is_none() {
        let loaded = Nvs::open(NS, false).ok().and_then(|h| h.get_blob("keys")).and_then(|b| store::decode_keys(&b));
        *g = Some(loaded.unwrap_or_default());
    }
    g
}

fn save_keys(keys: &[ApiKey]) -> Result<(), ()> {
    let h = Nvs::open(NS, true).map_err(|_| ())?;
    h.set_blob("keys", &store::encode_keys(keys)).and_then(|_| h.commit()).map_err(|_| ())
}

pub fn uptime_now() -> u32 {
    uptime_total(&ST.lock().unwrap())
}

pub fn keys() -> Vec<ApiKey> {
    keys_lock().clone().unwrap_or_default()
}

pub enum KeyErr {
    Full,
    Save,
}

/// Create a key. Returns (id, full key); the full key cannot be read back later.
pub fn key_create(label: &str) -> Result<(String, String), KeyErr> {
    let mut rnd = [0u8; 32];
    random(&mut rnd);
    let key = format!("{KEY_PREFIX}{}", rnd.iter().map(|b| format!("{b:02x}")).collect::<String>());
    let now = uptime_now();
    let mut g = keys_lock();
    let keys = g.as_mut().unwrap();
    if keys.len() >= store::KEYS_MAX {
        return Err(KeyErr::Full);
    }
    let k = ApiKey { label: label.to_string(), hash: sha256(key.as_bytes()), created_s: now, used_s: 0 };
    let id = k.id();
    keys.push(k);
    if save_keys(keys).is_err() {
        keys.pop();
        return Err(KeyErr::Save);
    }
    info!(target: TAG, "API key {id} created ({label})");
    Ok((id, key))
}

/// Delete a key by id. false: no such key.
pub fn key_delete(id: &str) -> bool {
    let mut g = keys_lock();
    let keys = g.as_mut().unwrap();
    let before = keys.len();
    keys.retain(|k| k.id() != id);
    if keys.len() == before {
        return false;
    }
    let _ = save_keys(keys);
    info!(target: TAG, "API key {id} deleted");
    true
}

/// Check a key sent by another controller. Returns its id.
pub fn key_check(key: &str) -> Option<String> {
    if !key.starts_with(KEY_PREFIX) || key.len() != KEY_PREFIX.len() + 64 {
        return None;
    }
    let h = sha256(key.as_bytes());
    let now = uptime_now();
    let mut g = keys_lock();
    let keys = g.as_mut().unwrap();
    let k = keys.iter_mut().find(|k| ct_equal(&k.hash, &h))?;
    // Save the last-used time at most once an hour to spare the flash
    let save = now.wrapping_sub(k.used_s) > 3600 || k.used_s == 0;
    k.used_s = now;
    let id = k.id();
    if save {
        let _ = save_keys(keys);
    }
    Some(id)
}

/// Clear the password (forgotten password, command typed over the serial port).
pub fn reset() {
    if let Ok(h) = Nvs::open(NS, true) {
        let _ = h.erase_all();
        let _ = h.commit();
    }
    let mut s = ST.lock().unwrap();
    s.has_pw = false;
    s.sessions = Default::default();
    drop(s);
    *KEYS.lock().unwrap() = Some(Vec::new());
    warn!(target: TAG, "Admin password and API keys cleared, open the web page to set a new password");
}
