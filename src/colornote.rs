//! Unofficial client for the ColorNote cloud sync protocol.
//!
//! Reverse-engineered from the ColorNote Android app (4.5.8, updated for 4.9.3):
//!  * JSON-RPC over HTTPS: `POST {server}/api/v2/jsonrpc/{method}`, body = params object,
//!    reply = `{"id":..,"result":..}` or `{"id":..,"error":{code,message,data}}`
//!  * after login every call carries `X-COLORNOTE-DEVICE-ID` and `X-COLORNOTE-TOKEN-V1`
//!  * note title/content are encrypted with the account "nek" key
//!    (AES128_CBC_PKCS5, iv hex, ciphertext base64, sha1 hex of the plaintext)

use crate::store::{Account, Nek, Note, Store};
use crate::util::{hex_decode, hex_encode, ms_to_cn, now_ms, random_bytes, uuid_v4, cn_to_ms, ZERO_TIME};
use aes::cipher::{block_padding::Pkcs7, BlockDecryptMut, BlockEncryptMut, KeyIvInit};
use base64::Engine;
use serde_json::{json, Map, Value};
use sha1::{Digest, Sha1};
use std::sync::{Arc, Mutex};
use std::time::Duration;

pub const SERVERS: [&str; 2] = [
    "https://api-dot-colornote-server.appspot.com",
    "https://api.colornote.com",
];
// ColorNote 4.9.x talks to the v2 endpoint (numeric state/type/space fields)
const RPC_PATH: &str = "/api/v2/jsonrpc/";

// Google OAuth client of the ColorNote app (installed-app flow, custom scheme redirect)
pub const GOOGLE_CLIENT_ID: &str = "908669027715.apps.googleusercontent.com";
const GOOGLE_CLIENT_SECRET: &str = "SNZBS6UfQj4_DJSY1K6S3naw";
pub const GOOGLE_SCHEME: &str = "com.googleusercontent.apps.908669027715";
pub const GOOGLE_REDIRECT: &str = "com.googleusercontent.apps.908669027715:/sync_activity";
const GOOGLE_AUTH_URL: &str = "https://accounts.google.com/o/oauth2/auth";
const GOOGLE_TOKEN_URL: &str = "https://accounts.google.com/o/oauth2/token";

pub const CN_VERSION: &str = "4.9.3-2104930";
pub const USER_AGENT: &str = "ColorNote/4.9.3-2104930 ColorNoteFlavor/googleplayProductionApi21 \
ColorNoteBuildType/release Android-api/34 Android/14 Brand/GrayscaleNote Model/PC Manufacturer/lixkote";

#[derive(Debug)]
pub enum SyncError {
    Net(String),
    Rpc { code: i64, message: String, data: Value },
    Auth(String),
    Other(String),
}

impl std::fmt::Display for SyncError {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            SyncError::Net(s) => write!(f, "Network error: {}", s),
            SyncError::Rpc { code, message, .. } => write!(f, "ColorNote server: {} {}", code, message),
            SyncError::Auth(s) => write!(f, "Login required: {}", s),
            SyncError::Other(s) => write!(f, "{}", s),
        }
    }
}

type R<T> = Result<T, SyncError>;

// ------------------------------------------------------------------ crypto
type Enc128 = cbc::Encryptor<aes::Aes128>;
type Dec128 = cbc::Decryptor<aes::Aes128>;
type Dec256 = cbc::Decryptor<aes::Aes256>;

pub fn encrypt(nek: &Nek, text: &str) -> Value {
    let key = hex_decode(&nek.key128);
    let iv = random_bytes(16);
    let ct = Enc128::new_from_slices(&key, &iv)
        .expect("key128 must be 16 bytes")
        .encrypt_padded_vec_mut::<Pkcs7>(text.as_bytes());
    let b64 = base64::engine::general_purpose::STANDARD.encode(ct);
    // Android side uses iharder Base64 with DO_BREAK_LINES (76 chars per line)
    let mut wrapped = String::with_capacity(b64.len() + b64.len() / 76);
    for (i, ch) in b64.chars().enumerate() {
        if i > 0 && i % 76 == 0 {
            wrapped.push('\n');
        }
        wrapped.push(ch);
    }
    json!({
        "algorithm": "AES128_CBC_PKCS5",
        "iv": hex_encode(&iv),
        "encrypted": wrapped,
        "sha1": hex_encode(&Sha1::digest(text.as_bytes())),
    })
}

pub fn decrypt(nek: &Nek, packet: &Value) -> R<String> {
    if packet.is_null() {
        return Ok(String::new());
    }
    if let Some(s) = packet.as_str() {
        return Ok(s.to_string());
    }
    let alg = packet["algorithm"].as_str().unwrap_or("");
    let iv = hex_decode(packet["iv"].as_str().unwrap_or(""));
    let b64: String = packet["encrypted"].as_str().unwrap_or("").chars().filter(|c| !c.is_whitespace()).collect();
    let ct = base64::engine::general_purpose::STANDARD
        .decode(b64)
        .map_err(|e| SyncError::Other(format!("base64: {}", e)))?;
    let pt = match alg {
        "AES128_CBC_PKCS5" => Dec128::new_from_slices(&hex_decode(&nek.key128), &iv)
            .map_err(|_| SyncError::Other("bad key/iv".into()))?
            .decrypt_padded_vec_mut::<Pkcs7>(&ct),
        "AES256_CBC_PKCS5" => Dec256::new_from_slices(&hex_decode(&nek.key256), &iv)
            .map_err(|_| SyncError::Other("bad key/iv".into()))?
            .decrypt_padded_vec_mut::<Pkcs7>(&ct),
        other => return Err(SyncError::Other(format!("unknown algorithm {}", other))),
    }
    .map_err(|_| SyncError::Other("bad padding (wrong key?)".into()))?;
    let want = packet["sha1"].as_str().unwrap_or("").to_lowercase();
    if hex_encode(&Sha1::digest(&pt)) != want {
        return Err(SyncError::Other("sha1 mismatch".into()));
    }
    String::from_utf8(pt).map_err(|_| SyncError::Other("not utf-8".into()))
}

// ------------------------------------------------------------------ http
fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(60))
        .user_agent(USER_AGENT)
        .build()
}

fn post(url: &str, headers: &[(&str, &str)], body: &str, ctype: &str) -> R<(u16, String, String)> {
    let mut req = agent().post(url).set("Content-Type", ctype);
    for (k, v) in headers {
        req = req.set(k, v);
    }
    let resp = match req.send_string(body) {
        Ok(r) => r,
        Err(ureq::Error::Status(_, r)) => r,
        Err(e) => return Err(SyncError::Net(e.to_string())),
    };
    let st = resp.status();
    let ct = resp.content_type().to_string();
    let text = resp.into_string().map_err(|e| SyncError::Net(e.to_string()))?;
    Ok((st, ct, text))
}

fn urlenc(s: &str) -> String {
    let mut o = String::new();
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => o.push(b as char),
            _ => o.push_str(&format!("%{:02X}", b)),
        }
    }
    o
}

fn urldec(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let Ok(v) = u8::from_str_radix(&s[i + 1..i + 3], 16) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(if b[i] == b'+' { b' ' } else { b[i] });
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

// ------------------------------------------------------------------ Google OAuth
pub fn google_auth_url(state: &str) -> String {
    format!(
        "{}?scope={}&client_id={}&redirect_uri={}&response_type=code&state={}",
        GOOGLE_AUTH_URL,
        urlenc("email profile"),
        urlenc(GOOGLE_CLIENT_ID),
        urlenc(GOOGLE_REDIRECT),
        urlenc(state)
    )
}

/// Accepts the full redirect URL or a bare code. Returns (code, state, error).
pub fn parse_redirect(text: &str) -> (Option<String>, Option<String>, Option<String>) {
    let t = text.trim();
    if !t.contains('=') {
        return if t.is_empty() { (None, None, None) } else { (Some(t.to_string()), None, None) };
    }
    let q = t.splitn(2, '?').last().unwrap_or(t);
    let q = q.split('#').next().unwrap_or(q);
    let (mut code, mut state, mut err) = (None, None, None);
    for kv in q.split('&') {
        let mut it = kv.splitn(2, '=');
        let k = it.next().unwrap_or("");
        let v = urldec(it.next().unwrap_or(""));
        match k {
            "code" => code = Some(v),
            "state" => state = Some(v),
            "error" => err = Some(v),
            _ => {}
        }
    }
    (code, state, err)
}

pub fn google_exchange_code(code: &str) -> R<Value> {
    let body = format!(
        "client_id={}&client_secret={}&code={}&redirect_uri={}&grant_type=authorization_code",
        urlenc(GOOGLE_CLIENT_ID),
        urlenc(GOOGLE_CLIENT_SECRET),
        urlenc(code),
        urlenc(GOOGLE_REDIRECT)
    );
    let (st, _ct, text) = post(GOOGLE_TOKEN_URL, &[], &body, "application/x-www-form-urlencoded")?;
    if st != 200 {
        return Err(SyncError::Other(format!("Google rejected the code ({}): {}", st, truncate(&text, 300))));
    }
    let tok: Value = serde_json::from_str(&text).map_err(|e| SyncError::Other(e.to_string()))?;
    let exp = tok["expires_in"].as_i64().unwrap_or(3600);
    let mut cred = json!({
        "access_token": tok["access_token"].as_str().unwrap_or(""),
        "expires_in": exp,
        "expires_at": ms_to_cn(now_ms() + exp * 1000),
    });
    if let Some(r) = tok["refresh_token"].as_str() {
        cred["refresh_token"] = json!(r);
    }
    Ok(cred)
}

fn truncate(s: &str, n: usize) -> String {
    s.chars().take(n).collect()
}

// ------------------------------------------------------------------ client
pub struct Client {
    pub server: String,
    pub log: Arc<Mutex<Vec<String>>>,
}

impl Client {
    pub fn new(acct: &mut Account) -> Client {
        if acct.device_id.is_empty() {
            let seed = format!("GrayscaleNote:{}:{}", uuid_v4(), now_ms());
            acct.device_id = hex_encode(&Sha1::digest(seed.as_bytes()));
        }
        if acct.client_id.is_empty() {
            acct.client_id = uuid_v4();
        }
        let server = std::env::var("GRAYSCALENOTE_SERVER")
            .ok()
            .or_else(|| if acct.server.is_empty() { None } else { Some(acct.server.clone()) })
            .unwrap_or_else(|| SERVERS[0].to_string());
        Client { server, log: Arc::new(Mutex::new(Vec::new())) }
    }

    fn logln(&self, s: String) {
        if let Ok(mut l) = self.log.lock() {
            if l.len() > 400 {
                l.drain(0..100);
            }
            l.push(s);
        }
    }

    pub fn device(acct: &Account) -> Value {
        json!({
            "id": acct.device_id,
            "info": {
                "platform": "android",
                "type": "tablet-large",
                "colornote_version": CN_VERSION,
                "user_agent": USER_AGENT,
            }
        })
    }

    pub fn rpc(&self, acct: &Account, method: &str, params: &Value, auth: bool) -> R<Value> {
        let url = format!("{}{}{}", self.server, RPC_PATH, method);
        let mut headers: Vec<(&str, &str)> = Vec::new();
        let tok;
        if auth {
            tok = acct.device_token.clone().ok_or_else(|| SyncError::Auth("no device token".into()))?;
            headers.push(("X-COLORNOTE-DEVICE-ID", acct.device_id.as_str()));
            headers.push(("X-COLORNOTE-TOKEN-V1", tok.as_str()));
        }
        self.logln(format!("-> {} {}", method, redact(params)));
        let (st, ct, text) = post(&url, &headers, &params.to_string(), "application/json")?;
        if !ct.to_lowercase().contains("json") {
            self.logln(format!("<- {} {} {}", st, ct, truncate(&text, 300)));
            return Err(SyncError::Other(format!("Server returned {} {}: {}", st, ct, truncate(&text, 200))));
        }
        let resp: Value = serde_json::from_str(&text).map_err(|e| SyncError::Other(e.to_string()))?;
        self.logln(format!("<- {} {}", method, redact(&resp)));
        if let Some(e) = resp.get("error").filter(|e| !e.is_null()) {
            return Err(SyncError::Rpc {
                code: e["code"].as_i64().unwrap_or(0),
                message: e["message"].as_str().unwrap_or("").to_string(),
                data: e["data"].clone(),
            });
        }
        Ok(resp.get("result").cloned().unwrap_or(Value::Null))
    }

    pub fn login(&self, acct: &mut Account, authority: &str, credentials: Value, signup: bool) -> R<()> {
        let params = json!({"authority": authority, "credentials": credentials, "device": Client::device(acct)});
        let res = self.rpc(acct, if signup { "signup" } else { "login" }, &params, false)?;
        let account = &res["account"];
        let device = &res["device"];
        let tok = device["token"]["access_token"]
            .as_str()
            .ok_or_else(|| SyncError::Other(format!("Server returned no device token (state: {})", device["state"])))?;
        let id = account["id"].as_i64().ok_or_else(|| SyncError::Other("no account id".into()))?;
        if acct.account_id != Some(id) {
            acct.revision = 0;
        }
        acct.account_id = Some(id);
        acct.device_token = Some(tok.to_string());
        acct.authority = authority.to_string();
        if let Ok(n) = serde_json::from_value::<Nek>(account["nek"].clone()) {
            acct.nek = Some(n);
        }
        acct.repository_built = account["repository_built"].as_str().unwrap_or(ZERO_TIME).to_string();
        acct.server = self.server.clone();
        acct.identity = identity_label(&account["identities"], authority);
        Ok(())
    }

    pub fn logout(&self, acct: &Account) {
        let p = json!({"account_id": acct.account_id, "device": Client::device(acct)});
        let _ = self.rpc(acct, "logout", &p, true);
    }

    /// Two-way sync. `store` is shared with the UI; it is locked only for short moments.
    pub fn sync(&self, store: &Arc<Mutex<Store>>, motive: &str) -> R<SyncStats> {
        let mut stats = SyncStats::default();
        let session = uuid_v4();
        let mut last_base: Option<i64> = None;
        for _round in 0..500 {
            // ---- build request
            let (acct, dirty) = {
                let s = store.lock().unwrap();
                (s.account.clone(), s.dirty_notes(20))
            };
            let nek = acct.nek.clone().ok_or_else(|| SyncError::Auth("account has no encryption key".into()))?;
            let account_id = acct.account_id.ok_or_else(|| SyncError::Auth("not signed in".into()))?;
            let mut cid_map: Vec<(String, u64)> = Vec::new();
            let mut checkin = Vec::new();
            for (i, n) in dirty.iter().enumerate() {
                let mut rec = note_to_packet(n, &nek);
                rec["cid"] = json!(i + 1);
                checkin.push(rec);
                cid_map.push((n.uuid.clone(), n.dirty));
            }
            let params = json!({
                "apiversion": "1.1",
                "account_id": account_id,
                "device": Client::device(&acct),
                "session_id": session,
                "properties": {"firstcheckout": acct.revision == 0, "sync_motive": motive, "p": false, "vs": true, "lt": "no_token"},
                "client_id": acct.client_id,
                "repository_built": acct.repository_built,
                "checkout": acct.revision,
                "checkin": checkin,
                "identities_etags": {},
            });
            let res = match self.rpc(&acct, "sync", &params, true) {
                Ok(r) => r,
                Err(SyncError::Rpc { code: 447, data, .. }) => {
                    let mut s = store.lock().unwrap();
                    s.account.revision = 0;
                    if let Some(rb) = data["repository_built"].as_str() {
                        s.account.repository_built = rb.to_string();
                    }
                    continue;
                }
                Err(SyncError::Rpc { code: c @ (451 | 550), message, .. }) => {
                    let mut s = store.lock().unwrap();
                    s.account.device_token = None;
                    s.save();
                    return Err(SyncError::Auth(format!("{} {}", c, message)));
                }
                Err(e) => return Err(e),
            };
            let dev_state = res["device"]["state"].as_str().unwrap_or("active");
            if dev_state.starts_with("wipeout") || dev_state == "logout" || dev_state == "deactivated" {
                let mut s = store.lock().unwrap();
                s.account.device_token = None;
                s.save();
                return Err(SyncError::Auth(format!("device was signed out remotely ({})", dev_state)));
            }

            let mut s = store.lock().unwrap();
            if let Ok(n) = serde_json::from_value::<Nek>(res["account"]["nek"].clone()) {
                s.account.nek = Some(n);
            }
            if let Some(rb) = res["account"]["repository_built"].as_str() {
                s.account.repository_built = rb.to_string();
            }
            // ---- 1) results of our checkins
            if let Some(ci) = res["checkin"].as_object() {
                for (cid, r) in ci {
                    let idx: usize = cid.parse().unwrap_or(0);
                    let Some((uuid, seq)) = idx.checked_sub(1).and_then(|i| cid_map.get(i)).cloned() else { continue };
                    match r[0].as_i64().unwrap_or(0) {
                        200 => {
                            s.checkin_ok(&uuid, r[1].as_i64().unwrap_or(0), seq);
                            stats.sent += 1;
                        }
                        409 => {
                            stats.conflicts += 1;
                            match packet_to_note(&r[1], &nek) {
                                Ok(srv) => s.resolve_conflict(&uuid, srv),
                                Err(e) => {
                                    self.logln(format!("conflict decode failed: {}", e));
                                    stats.errors += 1;
                                }
                            }
                        }
                        _ => {
                            self.logln(format!("checkin {} rejected: {}", uuid, r));
                            s.checkin_rejected(&uuid);
                            stats.errors += 1;
                        }
                    }
                }
            }
            // ---- 2) server changes
            if let Some(list) = res["checkout"].as_array() {
                for item in list {
                    if let Some(packets) = item[1].as_array() {
                        for p in packets {
                            match packet_to_note(p, &nek) {
                                Ok(srv) => {
                                    if s.apply_remote(srv) {
                                        stats.received += 1;
                                    }
                                }
                                Err(e) => {
                                    self.logln(format!("note {} undecryptable: {}", p["uuid"], e));
                                    stats.errors += 1;
                                }
                            }
                        }
                    }
                }
            }
            let base = res["BASE"].as_i64().unwrap_or(0);
            let head = res["HEAD"].as_i64().unwrap_or(0);
            s.account.revision = base;
            s.save();
            let more_dirty = !s.dirty_notes(1).is_empty();
            drop(s);
            if !more_dirty && (base >= head || Some(base) == last_base) {
                break;
            }
            last_base = Some(base);
        }
        let mut s = store.lock().unwrap();
        s.account.last_sync = now_ms();
        s.save();
        Ok(stats)
    }
}

#[derive(Default, Debug, Clone)]
pub struct SyncStats {
    pub sent: u32,
    pub received: u32,
    pub conflicts: u32,
    pub errors: u32,
}

// ------------------------------------------------------------------ note <-> packet
pub fn default_reminder() -> Value {
    json!({"type": 0, "when": ZERO_TIME, "base": ZERO_TIME, "last": ZERO_TIME,
           "option": 0, "repeat": 0, "duration": 0, "repeat_end": ZERO_TIME})
}

// ColorNote 4.9 wire values (NoteMinor): state/space/type/locked are integers.
//   state: 0 normal, 16 recycle bin, 32 deleted, 256 hidden; space 16 = archived
//   type: 0 text, 16 checklist, 256 "pref" (app settings note, never shown)
fn state_to_wire(state: &str, space: i64) -> (i64, i64) {
    match state {
        "archived" => (0, 16),
        "recyclebin" => (16, if space == 16 { 0 } else { space }),
        "deleted" => (32, 0),
        "hidden" => (256, space),
        _ => (0, if space == 16 { 0 } else { space }),
    }
}

fn state_from_wire(state: i64, space: i64) -> &'static str {
    match state {
        16 => "recyclebin",
        32 => "deleted",
        256 => "hidden",
        _ if space == 16 => "archived",
        _ => "normal",
    }
}

fn int_or(v: &Value, map: &[(&str, i64)], default: i64) -> i64 {
    if let Some(i) = v.as_i64() {
        return i;
    }
    if let Some(s) = v.as_str() {
        for (k, i) in map {
            if *k == s {
                return *i;
            }
        }
    }
    default
}

pub fn note_to_packet(n: &Note, nek: &Nek) -> Value {
    let locked = n.locked != "none";
    let (title, content) = if locked && n.raw_title.is_some() {
        (n.raw_title.clone().unwrap(), n.raw_content.clone().unwrap_or(Value::Null))
    } else {
        (encrypt(nek, &n.title), encrypt(nek, &n.content))
    };
    let reminder = match &n.reminder {
        Some(r) if r.is_object() => r.clone(),
        _ => default_reminder(),
    };
    let (state, space) = state_to_wire(&n.state, n.space);
    let ntype = match n.kind.as_str() {
        "list" => 16,
        "text" => 0,
        _ => n.raw_type,
    };
    json!({
        "uuid": n.uuid,
        "revision": n.revision,
        "space": space,
        "state": state,
        "type": ntype,
        "flags": n.flags,
        "folder": n.folder,
        "importance": n.importance,
        "color": n.color,
        "created": ms_to_cn(n.created),
        "modified_minor": ms_to_cn(if n.modified_minor > 0 { n.modified_minor } else { n.modified }),
        "version": n.version,
        "ext": n.ext,
        "reminder": reminder,
        "title": title,
        "content": content,
        "locked": if locked { n.locked.parse::<i64>().unwrap_or(1) } else { 0 },
        "modified": ms_to_cn(n.modified),
    })
}

pub fn packet_to_note(p: &Value, nek: &Nek) -> R<Note> {
    let locked_i = int_or(&p["locked"], &[("none", 0)], 0);
    let locked = if locked_i == 0 { "none".to_string() } else { locked_i.to_string() };
    let space = p["space"].as_i64().unwrap_or(0);
    let state = if let Some(s) = p["state"].as_str() {
        s.to_string() // legacy string form
    } else {
        state_from_wire(p["state"].as_i64().unwrap_or(0), space).to_string()
    };
    let raw_type = int_or(&p["type"], &[("text", 0), ("list", 16), ("pref", 256), ("none", -1)], 0);
    let kind = match raw_type {
        16 => "list",
        0 => "text",
        _ => "other",
    };
    let mut n = Note {
        uuid: p["uuid"].as_str().unwrap_or("").to_string(),
        revision: p["revision"].as_i64().unwrap_or(0),
        state,
        space,
        kind: kind.into(),
        raw_type,
        flags: p["flags"].as_i64().unwrap_or(0),
        folder: p["folder"].as_i64().unwrap_or(0),
        importance: p["importance"].as_i64().unwrap_or(0),
        color: match p["color"].as_i64().unwrap_or(3) {
            c @ 1..=9 => c,
            _ => 3,
        },
        created: cn_to_ms(p["created"].as_str().unwrap_or("")),
        modified_minor: cn_to_ms(p["modified_minor"].as_str().unwrap_or("")),
        version: p["version"].as_i64().unwrap_or(1),
        ext: p["ext"].as_str().unwrap_or("").to_string(),
        reminder: if p["reminder"].is_object() { Some(p["reminder"].clone()) } else { None },
        ..Default::default()
    };
    n.modified = cn_to_ms(p["modified"].as_str().unwrap_or(""));
    if n.modified == 0 {
        n.modified = n.modified_minor;
    }
    if n.uuid.is_empty() {
        return Err(SyncError::Other("packet without uuid".into()));
    }
    if p.get("title").is_some() || p.get("content").is_some() {
        n.title = decrypt(nek, &p["title"])?;
        n.content = decrypt(nek, &p["content"])?;
        if locked != "none" {
            n.raw_title = Some(p["title"].clone());
            n.raw_content = Some(p["content"].clone());
        }
    } else {
        n.minor_only = true;
    }
    n.locked = locked;
    Ok(n)
}

fn identity_label(ident: &Value, authority: &str) -> String {
    let g = ident.get(authority).or_else(|| ident.as_object().and_then(|m| m.values().next()));
    if let Some(g) = g {
        for k in ["email", "name", "id"] {
            if let Some(v) = g.get(k) {
                if let Some(s) = v.as_str() {
                    return s.to_string();
                }
                if v.is_number() {
                    return v.to_string();
                }
            }
        }
    }
    authority.to_string()
}

fn redact(v: &Value) -> Value {
    match v {
        Value::Object(m) => {
            let mut o = Map::new();
            for (k, x) in m {
                let hide = matches!(k.as_str(), "access_token" | "refresh_token" | "password" | "key128" | "key256" | "encrypted");
                o.insert(k.clone(), if hide { json!("***") } else { redact(x) });
            }
            Value::Object(o)
        }
        Value::Array(a) => Value::Array(a.iter().take(50).map(redact).collect()),
        x => x.clone(),
    }
}
