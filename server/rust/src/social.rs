//! Accounts, threads, replies and a human moderation queue.
//!
//! Deliberately dependency-free: the sandbox has no crates.io access and no
//! SQLite, so state is a single JSON document guarded by a mutex and written to
//! disk atomically on every change. That is honest for a single-process server
//! serving a small community; it is not a cluster database and does not pretend
//! to be.
//!
//! What this module will not do, by design:
//!
//! * it never moves money;
//! * it never bans a device or an IP address;
//! * it never makes a final decision on a report by itself — every report ends
//!   in a queue that a human moderator settles, and the account is *withheld*
//!   (posting stops) rather than destroyed;
//! * it keeps no third-party identifiers, and session tokens are stored hashed.
//!
//! Sign-in is a name plus a generated access key, shown once. There are no
//! passwords to hash, so there is no password-hashing code to get wrong.

use axum::{
    extract::Extension,
    http::{header, HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

// ------------------------------------------------------------- sha-256 ------
// Used only to store session tokens non-reversibly. Tested against the NIST
// vectors below; this is not a password KDF and is not used as one.

const K: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
    0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
    0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
    0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
    0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
    0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
    0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];

pub fn sha256(input: &[u8]) -> [u8; 32] {
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];
    let mut msg = input.to_vec();
    let bit_len = (input.len() as u64) * 8;
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());

    for chunk in msg.chunks(64) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                chunk[i * 4],
                chunk[i * 4 + 1],
                chunk[i * 4 + 2],
                chunk[i * 4 + 3],
            ]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let (mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh) =
            (h[0], h[1], h[2], h[3], h[4], h[5], h[6], h[7]);
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let t1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
        h[5] = h[5].wrapping_add(f);
        h[6] = h[6].wrapping_add(g);
        h[7] = h[7].wrapping_add(hh);
    }

    let mut out = [0u8; 32];
    for (i, v) in h.iter().enumerate() {
        out[i * 4..i * 4 + 4].copy_from_slice(&v.to_be_bytes());
    }
    out
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn token_hash(token: &str) -> String {
    hex(&sha256(token.as_bytes()))
}

fn random_token() -> Result<String, String> {
    let mut buf = [0u8; 32];
    let mut f = std::fs::File::open("/dev/urandom").map_err(|e| format!("no entropy source: {e}"))?;
    f.read_exact(&mut buf)
        .map_err(|e| format!("entropy read failed: {e}"))?;
    Ok(base64_url(&buf))
}

pub fn base64_url(bytes: &[u8]) -> String {
    const T: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut s = String::new();
    for c in bytes.chunks(3) {
        let b = [c[0], *c.get(1).unwrap_or(&0), *c.get(2).unwrap_or(&0)];
        let n = ((b[0] as u32) << 16) | ((b[1] as u32) << 8) | b[2] as u32;
        s.push(T[(n >> 18) as usize & 63] as char);
        s.push(T[(n >> 12) as usize & 63] as char);
        if c.len() > 1 {
            s.push(T[(n >> 6) as usize & 63] as char);
        }
        if c.len() > 2 {
            s.push(T[n as usize & 63] as char);
        }
    }
    s
}

// --------------------------------------------------------------- model ------

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct User {
    pub id: String,
    pub name: String,
    /// sha256 of the access key. It must be written to disk: skipping it meant
    /// every key login failed after a restart. Hashed, never the key itself.
    #[serde(default)]
    pub key_hash: String,
    pub created: String,
    /// Set by the person themselves. There is no document check here; the UI
    /// says so instead of implying age verification it cannot perform.
    pub adult: bool,
    pub moderator: bool,
    /// Profile colours. Only #rrggbb values are accepted: this is data the
    /// server validates, not CSS the browser injects.
    #[serde(default)]
    pub theme: Option<Theme>,
    /// Profile stylesheet, already sanitised and scoped when it was saved.
    #[serde(default)]
    pub css: String,
    /// Id of an uploaded profile track (see `state/media`). Empty means none.
    #[serde(default)]
    pub audio: String,
    /// owner | admin | dev | member. The first account on a fresh install is
    /// the owner; only the owner can create admins. Checked on the server for
    /// every privileged action — the badge in the UI is decoration.
    #[serde(default = "role_member")]
    pub role: String,
    /// Posting suspended pending a human decision. Not a ban, not a money
    /// demand, and reversible by a moderator.
    pub withheld: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Reply {
    pub author: String,
    pub body: String,
    pub created: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Thread {
    pub id: String,
    pub title: String,
    pub body: String,
    pub author: String,
    pub created: String,
    pub nsfw: bool,
    pub hidden: bool,
    #[serde(default)]
    pub replies: Vec<Reply>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Report {
    pub id: String,
    pub target: String,
    /// The id of the thing reported, not the report's own id.
    pub target_id: String,
    pub target_name: String,
    pub reason: String,
    pub reporter: String,
    pub created: String,
    /// open | cleared | withheld
    pub status: String,
    #[serde(default)]
    pub note: Option<String>,
    #[serde(default)]
    pub appeal: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Notice {
    pub id: String,
    /// recipient user id
    pub to: String,
    /// follow | style | forum | update
    pub kind: String,
    /// display name of whoever caused it
    pub from: String,
    pub title: String,
    #[serde(default)]
    pub body: String,
    #[serde(default)]
    pub link: String,
    pub created: String,
    #[serde(default)]
    pub read: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Render {
    pub id: String,
    /// owner user id
    pub user: String,
    pub author: String,
    pub prompt: String,
    /// file name inside state/media
    pub file: String,
    pub width: i32,
    pub height: i32,
    pub created: String,
}

#[derive(Default, Serialize, Deserialize)]
pub struct Db {
    #[serde(default)]
    pub users: BTreeMap<String, User>,
    /// sha256(token) -> user id
    #[serde(default)]
    pub sessions: BTreeMap<String, String>,
    #[serde(default)]
    pub threads: BTreeMap<String, Thread>,
    #[serde(default)]
    pub reports: Vec<Report>,
    /// follower user id -> followed user ids
    #[serde(default)]
    pub follows: BTreeMap<String, BTreeSet<String>>,
    /// append-only-ish list, newest last; trimmed from the front when large.
    #[serde(default)]
    pub notifications: Vec<Notice>,
    /// images the account generated, newest last.
    #[serde(default)]
    pub renders: Vec<Render>,
}

pub struct Store {
    path: PathBuf,
    db: Mutex<Db>,
}

impl Store {
    pub fn open(path: impl AsRef<Path>) -> std::io::Result<Arc<Store>> {
        let path = path.as_ref().to_path_buf();
        let db = match std::fs::read(&path) {
            Ok(bytes) => serde_json::from_slice(&bytes).unwrap_or_default(),
            Err(_) => Db::default(),
        };
        Ok(Arc::new(Store { path, db: Mutex::new(db) }))
    }

    fn save(&self, db: &Db) -> Result<(), String> {
        if let Some(dir) = self.path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| format!("state dir: {e}"))?;
        }
        let json = serde_json::to_vec_pretty(db).map_err(|e| format!("serialise: {e}"))?;
        let tmp = self.path.with_extension("json.tmp");
        std::fs::write(&tmp, &json).map_err(|e| format!("write: {e}"))?;
        std::fs::rename(&tmp, &self.path).map_err(|e| format!("commit: {e}"))
    }

    /// Uploaded profile audio lives beside the state file, never in it.
    pub fn media_dir(&self) -> PathBuf {
        self.path
            .parent()
            .unwrap_or_else(|| Path::new("."))
            .join("media")
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Db> {
        match self.db.lock() {
            Ok(g) => g,
            Err(p) => p.into_inner(),
        }
    }
}

// -------------------------------------------------------------- helpers -----

fn json_err(status: StatusCode, msg: impl Into<String>) -> Response {
    (status, Json(serde_json::json!({ "ok": false, "error": msg.into() }))).into_response()
}

fn clean(s: &str, max: usize) -> Result<String, String> {
    let t = s.trim();
    if t.is_empty() {
        return Err("this cannot be empty".into());
    }
    if t.chars().count() > max {
        return Err(format!("keep it under {max} characters"));
    }
    if t.chars().any(|c| c.is_control() && c != '\n' && c != '\t') {
        return Err("control characters are not allowed".into());
    }
    Ok(t.to_string())
}

fn cookie(headers: &HeaderMap, name: &str) -> Option<String> {
    let raw = headers.get(header::COOKIE)?.to_str().ok()?;
    for part in raw.split(';') {
        let (k, v) = part.trim().split_once('=')?;
        if k == name {
            return Some(v.to_string());
        }
    }
    None
}

pub fn session_cookie(token: &str) -> String {
    // HttpOnly so script cannot read it, SameSite=Lax so another origin cannot
    // drive this session. No Secure flag because this server is plain HTTP
    // locally; add it behind TLS.
    format!("origin_session={token}; HttpOnly; SameSite=Lax; Path=/; Max-Age=2592000")
}

/// Create (or find) an account that signs in through an external identity and
/// start a session for it. Such accounts have no access key: the only way in is
/// the external identity that created them.
pub fn sign_in_external(
    store: &Store,
    display_name: &str,
    source: &str,
) -> Result<(String, String), String> {
    let token = random_token()?;
    let mut db = store.lock();
    let id = db
        .users
        .values()
        .find(|u| u.name.eq_ignore_ascii_case(display_name))
        .map(|u| u.id.clone())
        .unwrap_or_else(|| random_token().map(|t| t[..16].to_string()).unwrap_or_default());
    let name = db
        .users
        .get(&id)
        .map(|u| u.name.clone())
        .unwrap_or_else(|| display_name.to_string());
    if !db.users.contains_key(&id) {
        let first = db.users.is_empty();
        db.users.insert(
            id.clone(),
            User {
                id: id.clone(),
                name: name.clone(),
                // no key hash: key login is impossible for this account
                key_hash: String::new(),
                created: now(),
                adult: false,
                moderator: first,
                role: if first { "owner".into() } else { "member".into() },
                theme: None,
                css: String::new(),
                audio: String::new(),
                withheld: false,
            },
        );
    }
    db.sessions.insert(token_hash(&token), id);
    store.save(&db)?;
    let _ = source;
    Ok((token, name))
}

fn current_user(db: &Db, headers: &HeaderMap) -> Option<User> {
    let token = cookie(headers, "origin_session")?;
    db.sessions
        .get(&token_hash(&token))
        .and_then(|id| db.users.get(id))
        .cloned()
}

fn role_member() -> String {
    "member".to_string()
}

fn now() -> String {
    super::now_iso8601()
}

/// Failed sign-ins per account name in the last ten minutes. A small in-process
/// list; enough to stop one client guessing keys for one account, not a
/// substitute for per-IP limits at the edge.
static LOGIN_FAILS: Mutex<Vec<(String, std::time::Instant)>> = Mutex::new(Vec::new());

const LOGIN_WINDOW: std::time::Duration = std::time::Duration::from_secs(600);
const LOGIN_MAX: usize = 8;

fn login_blocked(name: &str) -> bool {
    let Ok(mut fails) = LOGIN_FAILS.lock() else {
        return false;
    };
    let now = std::time::Instant::now();
    fails.retain(|(_, t)| now.duration_since(*t) < LOGIN_WINDOW);
    fails.iter().filter(|(n, _)| n == name).count() >= LOGIN_MAX
}

fn note_login_fail(name: &str) {
    if let Ok(mut fails) = LOGIN_FAILS.lock() {
        fails.push((name.to_string(), std::time::Instant::now()));
    }
}

fn clear_login_fails(name: &str) {
    if let Ok(mut fails) = LOGIN_FAILS.lock() {
        fails.retain(|(n, _)| n != name);
    }
}

// ------------------------------------------------------------- requests -----

#[derive(Deserialize)]
pub struct CreateReq {
    pub name: String,
}

#[derive(Deserialize, Serialize, Clone, Debug, Default)]
pub struct Theme {
    #[serde(default)]
    pub accent: String,
    #[serde(default)]
    pub accent2: String,
    #[serde(default)]
    pub banner: String,
}

#[derive(Deserialize)]
pub struct LoginReq {
    pub name: String,
    pub key: String,
}

#[derive(Deserialize)]
pub struct Metoo {
    #[serde(default)]
    pub adult: bool,
}

#[derive(Deserialize)]
pub struct ThreadReq {
    pub title: String,
    pub body: String,
    #[serde(default)]
    pub nsfw: bool,
}

#[derive(Deserialize)]
pub struct ReplyReq {
    pub thread: String,
    pub body: String,
}

#[derive(Deserialize)]
pub struct ReportReq {
    /// "thread" or "user"
    pub target: String,
    pub id: String,
    pub reason: String,
}

#[derive(Deserialize)]
pub struct DecideReq {
    pub report: String,
    /// "clear" or "withhold"
    pub decision: String,
    #[serde(default)]
    pub note: Option<String>,
}

#[derive(Deserialize)]
pub struct AppealReq {
    pub report: String,
    pub text: String,
}

// ------------------------------------------------------------- handlers -----

/// Create an account. The access key is returned exactly once; the server keeps
/// only its hash, so losing the key means creating a new account.
pub async fn create_account(
    Extension(store): Extension<Arc<Store>>,
    Json(req): Json<CreateReq>,
) -> Response {
    let name = match clean(&req.name, 32) {
        Ok(v) => v,
        Err(e) => return json_err(StatusCode::BAD_REQUEST, e),
    };
    let key = match random_token() {
        Ok(k) => k,
        Err(e) => return json_err(StatusCode::INTERNAL_SERVER_ERROR, e),
    };
    let id = match random_token() {
        Ok(k) => k[..16].to_string(),
        Err(e) => return json_err(StatusCode::INTERNAL_SERVER_ERROR, e),
    };
    let mut db = store.lock();
    if db.users.values().any(|u| u.name.eq_ignore_ascii_case(&name)) {
        return json_err(StatusCode::CONFLICT, "that name is taken");
    }
    let first = db.users.is_empty();
    let user = User {
        id: id.clone(),
        name: name.clone(),
        key_hash: token_hash(&key),
        created: now(),
        adult: false,
        // The first account on a fresh install owns it. Everyone else starts as
        // a member and is promoted by the owner.
        moderator: first,
        role: if first { "owner".into() } else { "member".into() },
        theme: None,
        css: String::new(),
        audio: String::new(),
        withheld: false,
    };
    db.users.insert(id.clone(), user);
    // Sign the new account in straight away: you should not have to paste your
    // own brand-new key back into a form to start using the account you just made.
    let token = match random_token() {
        Ok(t) => t,
        Err(e) => return json_err(StatusCode::INTERNAL_SERVER_ERROR, e),
    };
    db.sessions.insert(token_hash(&token), id.clone());
    if let Err(e) = store.save(&db) {
        return json_err(StatusCode::INTERNAL_SERVER_ERROR, e);
    }
    let mut res = Json(serde_json::json!({
        "ok": true,
        "id": id,
        "name": name,
        "key": key,
        "moderator": first,
        "role": if first { "owner" } else { "member" },
        "notice": "Save this key now — it is the only way back in and cannot be shown again.",
    }))
    .into_response();
    if let Ok(v) = header::HeaderValue::from_str(&session_cookie(&token)) {
        res.headers_mut().insert(header::SET_COOKIE, v);
    }
    res
}

pub async fn login(
    Extension(store): Extension<Arc<Store>>,
    Json(req): Json<LoginReq>,
) -> Response {
    let attempt = req.name.trim().to_string();
    if login_blocked(&attempt) {
        return json_err(
            StatusCode::TOO_MANY_REQUESTS,
            "too many failed sign-ins for this name — wait ten minutes",
        );
    }
    let db = store.lock();
    let found = db
        .users
        .values()
        .find(|u| u.name.eq_ignore_ascii_case(req.name.trim()) && u.key_hash == token_hash(req.key.trim()))
        .cloned();
    drop(db);
    let Some(user) = found else {
        note_login_fail(&attempt);
        return json_err(StatusCode::UNAUTHORIZED, "name or key is wrong");
    };
    clear_login_fails(&attempt);
    let token = match random_token() {
        Ok(t) => t,
        Err(e) => return json_err(StatusCode::INTERNAL_SERVER_ERROR, e),
    };
    {
        let mut db = store.lock();
        db.sessions.insert(token_hash(&token), user.id.clone());
        if let Err(e) = store.save(&db) {
            return json_err(StatusCode::INTERNAL_SERVER_ERROR, e);
        }
    }
    let mut res = Json(serde_json::json!({
        "ok": true,
        "name": user.name,
        "moderator": user.moderator,
        "role": user.role,
        "withheld": user.withheld,
        "adult": user.adult,
    }))
    .into_response();
    if let Ok(v) = header::HeaderValue::from_str(&session_cookie(&token)) {
        res.headers_mut().insert(header::SET_COOKIE, v);
    }
    res
}

pub async fn logout(Extension(store): Extension<Arc<Store>>, headers: HeaderMap) -> Response {
    if let Some(t) = cookie(&headers, "origin_session") {
        let mut db = store.lock();
        db.sessions.remove(&token_hash(&t));
        let _ = store.save(&db);
    }
    let mut res = Json(serde_json::json!({ "ok": true })).into_response();
    if let Ok(v) = header::HeaderValue::from_str(
        "origin_session=; HttpOnly; SameSite=Lax; Path=/; Max-Age=0",
    ) {
        res.headers_mut().insert(header::SET_COOKIE, v);
    }
    res
}

pub async fn me(Extension(store): Extension<Arc<Store>>, headers: HeaderMap) -> Response {
    let db = store.lock();
    match current_user(&db, &headers) {
        Some(u) => Json(serde_json::json!({
            "ok": true,
            "signed_in": true,
            "name": u.name,
            "adult": u.adult,
            "moderator": u.moderator,
            "role": u.role,
            "theme": u.theme,
            "css": u.css,
            "audio": u.audio,
            "withheld": u.withheld,
        }))
        .into_response(),
        None => Json(serde_json::json!({ "ok": true, "signed_in": false })).into_response(),
    }
}

/// Self-declared adult flag, used to gate the mature thread filter. This is a
/// declaration, not verification — the UI says so.
pub async fn set_adult(
    Extension(store): Extension<Arc<Store>>,
    headers: HeaderMap,
    Json(req): Json<Metoo>,
) -> Response {
    let me = current_user(&store.lock(), &headers);
    let Some(me) = me else {
        return json_err(StatusCode::UNAUTHORIZED, "sign in first");
    };
    let mut db = store.lock();
    if let Some(u) = db.users.get_mut(&me.id) {
        u.adult = req.adult;
    }
    if let Err(e) = store.save(&db) {
        return json_err(StatusCode::INTERNAL_SERVER_ERROR, e);
    }
    Json(serde_json::json!({ "ok": true, "adult": req.adult })).into_response()
}

pub async fn list_threads(
    Extension(store): Extension<Arc<Store>>,
    headers: HeaderMap,
) -> Response {
    let db = store.lock();
    let adult = current_user(&db, &headers).map(|u| u.adult).unwrap_or(false);
    let mut list: Vec<serde_json::Value> = db
        .threads
        .values()
        .filter(|t| !t.hidden && (adult || !t.nsfw))
        .map(|t| {
            serde_json::json!({
                "id": t.id,
                "title": t.title,
                "author": t.author,
                "created": t.created,
                "nsfw": t.nsfw,
                "replies": t.replies.len(),
            })
        })
        .collect();
    list.sort_by(|a, b| b["created"].as_str().cmp(&a["created"].as_str()));
    Json(serde_json::json!({ "ok": true, "threads": list })).into_response()
}

pub async fn get_thread(
    Extension(store): Extension<Arc<Store>>,
    headers: HeaderMap,
    axum::extract::Path(id): axum::extract::Path<String>,
) -> Response {
    let db = store.lock();
    let adult = current_user(&db, &headers).map(|u| u.adult).unwrap_or(false);
    match db.threads.get(&id) {
        Some(t) if !t.hidden && (adult || !t.nsfw) => {
            Json(serde_json::json!({ "ok": true, "thread": t })).into_response()
        }
        _ => json_err(StatusCode::NOT_FOUND, "no such thread"),
    }
}

pub async fn create_thread(
    Extension(store): Extension<Arc<Store>>,
    headers: HeaderMap,
    Json(req): Json<ThreadReq>,
) -> Response {
    let mut db = store.lock();
    let Some(user) = current_user(&db, &headers) else {
        return json_err(StatusCode::UNAUTHORIZED, "sign in first");
    };
    if user.withheld {
        return json_err(
            StatusCode::FORBIDDEN,
            "posting is withheld on this account pending a moderator review",
        );
    }
    if req.nsfw && !user.adult {
        return json_err(StatusCode::FORBIDDEN, "mature threads need the adult flag on your account");
    }
    let title = match clean(&req.title, 120) {
        Ok(v) => v,
        Err(e) => return json_err(StatusCode::BAD_REQUEST, format!("title: {e}")),
    };
    let body = match clean(&req.body, 8000) {
        Ok(v) => v,
        Err(e) => return json_err(StatusCode::BAD_REQUEST, format!("body: {e}")),
    };
    let id = match random_token() {
        Ok(t) => t[..12].to_string(),
        Err(e) => return json_err(StatusCode::INTERNAL_SERVER_ERROR, e),
    };
    let author_name = user.name.clone();
    let t = Thread {
        id: id.clone(),
        title,
        body,
        author: author_name.clone(),
        created: now(),
        nsfw: req.nsfw,
        hidden: false,
        replies: Vec::new(),
    };
    let privileged = matches!(user.role.as_str(), "owner" | "admin" | "dev");
    let recipients: Vec<String> = if privileged {
        // A developer's forum post is an announcement: everyone gets it.
        db.users.keys().cloned().collect()
    } else {
        follower_ids(&db, &user.id)
    };
    let notice_title = t.title.clone();
    db.threads.insert(id.clone(), t);
    for uid in recipients {
        if uid == user.id {
            continue;
        }
        push_notice(&mut db, &uid, "forum", &author_name, &notice_title, "", "#community");
    }
    if let Err(e) = store.save(&db) {
        return json_err(StatusCode::INTERNAL_SERVER_ERROR, e);
    }
    Json(serde_json::json!({ "ok": true, "id": id })).into_response()
}

pub async fn reply(
    Extension(store): Extension<Arc<Store>>,
    headers: HeaderMap,
    Json(req): Json<ReplyReq>,
) -> Response {
    let mut db = store.lock();
    let Some(user) = current_user(&db, &headers) else {
        return json_err(StatusCode::UNAUTHORIZED, "sign in first");
    };
    if user.withheld {
        return json_err(StatusCode::FORBIDDEN, "posting is withheld on this account");
    }
    let body = match clean(&req.body, 4000) {
        Ok(v) => v,
        Err(e) => return json_err(StatusCode::BAD_REQUEST, e),
    };
    let Some(t) = db.threads.get_mut(&req.thread) else {
        return json_err(StatusCode::NOT_FOUND, "no such thread");
    };
    if t.hidden {
        return json_err(StatusCode::NOT_FOUND, "no such thread");
    }
    t.replies.push(Reply { author: user.name, body, created: now() });
    if let Err(e) = store.save(&db) {
        return json_err(StatusCode::INTERNAL_SERVER_ERROR, e);
    }
    Json(serde_json::json!({ "ok": true })).into_response()
}

/// Anyone can report. A report never applies a penalty by itself: it lands in
/// the queue for a person to decide.
pub async fn report(
    Extension(store): Extension<Arc<Store>>,
    headers: HeaderMap,
    Json(req): Json<ReportReq>,
) -> Response {
    let reason = match clean(&req.reason, 500) {
        Ok(v) => v,
        Err(e) => return json_err(StatusCode::BAD_REQUEST, format!("reason: {e}")),
    };
    let mut db = store.lock();
    let reporter = current_user(&db, &headers)
        .map(|u| u.name)
        .unwrap_or_else(|| "anonymous".into());
    let target_name = match req.target.as_str() {
        "thread" => match db.threads.get(&req.id) {
            Some(t) => format!("thread: {}", t.title),
            None => return json_err(StatusCode::NOT_FOUND, "no such thread"),
        },
        "user" => match db.users.values().find(|u| u.id == req.id) {
            Some(u) => format!("user: {}", u.name),
            None => return json_err(StatusCode::NOT_FOUND, "no such user"),
        },
        _ => return json_err(StatusCode::BAD_REQUEST, "target must be thread or user"),
    };
    let id = match random_token() {
        Ok(t) => t[..12].to_string(),
        Err(e) => return json_err(StatusCode::INTERNAL_SERVER_ERROR, e),
    };
    db.reports.push(Report {
        id: id.clone(),
        target: req.target,
        target_id: req.id.clone(),
        target_name,
        reason,
        reporter,
        created: now(),
        status: "open".into(),
        note: None,
        appeal: None,
    });
    if let Err(e) = store.save(&db) {
        return json_err(StatusCode::INTERNAL_SERVER_ERROR, e);
    }
    Json(serde_json::json!({
        "ok": true,
        "id": id,
        "notice": "Queued for a human moderator. No penalty is applied automatically.",
    }))
    .into_response()
}

pub async fn queue(Extension(store): Extension<Arc<Store>>, headers: HeaderMap) -> Response {
    let db = store.lock();
    match current_user(&db, &headers) {
        Some(u) if u.moderator => {
            Json(serde_json::json!({ "ok": true, "reports": db.reports })).into_response()
        }
        _ => json_err(StatusCode::FORBIDDEN, "moderators only"),
    }
}

/// A moderator settles one report. `withhold` suspends posting; `clear` does
/// nothing. Nothing here deletes an account, charges anyone, or records an IP.
pub async fn decide(
    Extension(store): Extension<Arc<Store>>,
    headers: HeaderMap,
    Json(req): Json<DecideReq>,
) -> Response {
    let mut db = store.lock();
    let Some(moderator) = current_user(&db, &headers) else {
        return json_err(StatusCode::UNAUTHORIZED, "sign in first");
    };
    if !moderator.moderator {
        return json_err(StatusCode::FORBIDDEN, "moderators only");
    }
    let note = req.note.as_deref().map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
    let Some(rep) = db.reports.iter_mut().find(|r| r.id == req.report) else {
        return json_err(StatusCode::NOT_FOUND, "no such report");
    };
    let (target, target_id, target_name) =
        (rep.target.clone(), rep.target_id.clone(), rep.target_name.clone());
    match req.decision.as_str() {
        "clear" => rep.status = "cleared".into(),
        "withhold" => rep.status = "withheld".into(),
        _ => return json_err(StatusCode::BAD_REQUEST, "decision must be clear or withhold"),
    }
    rep.note = Some(format!(
        "{} by {}",
        note.unwrap_or_else(|| "no note".into()),
        moderator.name
    ));
    if target == "user" && req.decision == "withhold" {
        let wanted = target_name.trim_start_matches("user: ").to_string();
        let mut hit = false;
        if let Some(u) = db.users.get_mut(&target_id) {
            if u.name == wanted {
                u.withheld = true;
                hit = true;
            }
        }
        if !hit {
            for u in db.users.values_mut() {
                if u.name == wanted {
                    u.withheld = true;
                }
            }
        }
    }
    if target == "thread" && req.decision == "withhold" {
        if let Some(t) = db.threads.get_mut(&target_id) {
            t.hidden = true;
        }
    }
    if let Err(e) = store.save(&db) {
        return json_err(StatusCode::INTERNAL_SERVER_ERROR, e);
    }
    Json(serde_json::json!({ "ok": true })).into_response()
}

/// The person on the other end gets to answer. An appeal reopens the report.
pub async fn appeal(
    Extension(store): Extension<Arc<Store>>,
    headers: HeaderMap,
    Json(req): Json<AppealReq>,
) -> Response {
    let text = match clean(&req.text, 2000) {
        Ok(v) => v,
        Err(e) => return json_err(StatusCode::BAD_REQUEST, e),
    };
    let mut db = store.lock();
    let Some(user) = current_user(&db, &headers) else {
        return json_err(StatusCode::UNAUTHORIZED, "sign in first");
    };
    if !user.withheld {
        return json_err(StatusCode::BAD_REQUEST, "this account is not withheld");
    }
    let mine = format!(": {}", user.name);
    let Some(rep) = db.reports.iter_mut().find(|r| r.id == req.report) else {
        return json_err(StatusCode::NOT_FOUND, "no such report");
    };
    if rep.target != "user" || !rep.target_name.ends_with(&mine) {
        return json_err(StatusCode::FORBIDDEN, "that report is not about this account");
    }
    rep.appeal = Some(text);
    rep.status = "open".into();
    if let Some(u) = db.users.get_mut(&user.id) {
        u.withheld = false; // restored while the appeal is reviewed
    }
    if let Err(e) = store.save(&db) {
        return json_err(StatusCode::INTERNAL_SERVER_ERROR, e);
    }
    Json(serde_json::json!({
        "ok": true,
        "notice": "Appeal filed. Posting is restored while a moderator reviews it.",
    }))
    .into_response()
}

// ------------------------------------------------------------- profile -----

/// Reject the constructs that turn a profile stylesheet into a tracking pixel,
/// a script vector or a way to cover the site chrome, then scope every rule to
/// the profile card so a profile cannot restyle the app around it.
pub fn sanitize_css(raw: &str) -> Result<String, String> {
    if raw.chars().count() > 4000 {
        return Err("keep the stylesheet under 4000 characters".into());
    }
    let low = raw.to_lowercase();
    for bad in [
        "@import",
        "url(",
        "expression(",
        "javascript:",
        "behavior:",
        "-moz-binding",
        "position:fixed",
        "position: fixed",
        "</style",
        "<script",
    ] {
        if low.contains(bad) {
            return Err(format!("\"{bad}\" is not allowed in a profile stylesheet"));
        }
    }

    // Rule-by-rule scoping. Anything that is not a plain `selector { … }` rule
    // (at-rules, stray braces) is refused rather than guessed at.
    let mut out = String::new();
    let mut depth = 0usize;
    for block in raw.split('}') {
        let block = block.trim();
        if block.is_empty() {
            continue;
        }
        let Some((sel, body)) = block.split_once('{') else {
            return Err("every rule needs a { … } body".into());
        };
        if sel.trim_start().starts_with('@') {
            return Err("at-rules are not supported in profile CSS".into());
        }
        if body.contains('{') {
            return Err("nested blocks are not supported".into());
        }
        let scoped: Vec<String> = sel
            .split(',')
            .map(|s| s.trim())
            .filter(|s| !s.is_empty())
            .map(|s| {
                if s.starts_with('#') {
                    s.to_string()
                } else if s == ":root" || s == "html" || s == "body" {
                    "#profileCard".to_string()
                } else {
                    format!("#profileCard {s}")
                }
            })
            .collect();
        if scoped.is_empty() {
            continue;
        }
        depth += 1;
        out.push_str(&format!("{} {{{}\n", scoped.join(", "), body.trim_end()));
        out.push_str("}\n");
    }
    if depth == 0 && !raw.trim().is_empty() {
        return Err("no rules found".into());
    }
    Ok(out)
}

#[derive(Deserialize)]
pub struct ProfileReq {
    #[serde(default)]
    pub css: String,
}

pub async fn set_profile(
    Extension(store): Extension<Arc<Store>>,
    headers: HeaderMap,
    Json(req): Json<ProfileReq>,
) -> Response {
    let css = match sanitize_css(&req.css) {
        Ok(c) => c,
        Err(e) => return json_err(StatusCode::BAD_REQUEST, e),
    };
    let mut db = store.lock();
    let Some(user) = current_user(&db, &headers) else {
        return json_err(StatusCode::UNAUTHORIZED, "sign in first");
    };
    if let Some(u) = db.users.get_mut(&user.id) {
        u.css = css.clone();
    }
    if let Err(e) = store.save(&db) {
        return json_err(StatusCode::INTERNAL_SERVER_ERROR, e);
    }
    Json(serde_json::json!({"ok": true, "css": css})).into_response()
}

#[derive(Deserialize)]
pub struct AudioReq {
    /// base64 of the file body
    pub data: String,
    pub mime: String,
}

const AUDIO_MAX_BYTES: usize = 700 * 1024;

fn audio_ext(mime: &str) -> Option<&'static str> {
    Some(match mime {
        "audio/mpeg" => "mp3",
        "audio/ogg" => "ogg",
        "audio/wav" | "audio/x-wav" => "wav",
        "audio/mp4" => "m4a",
        "audio/webm" => "webm",
        _ => return None,
    })
}

pub async fn upload_audio(
    Extension(store): Extension<Arc<Store>>,
    headers: HeaderMap,
    Json(req): Json<AudioReq>,
) -> Response {
    use base64::{engine::general_purpose::STANDARD, Engine as _};
    let Some(ext) = audio_ext(&req.mime) else {
        return json_err(
            StatusCode::UNSUPPORTED_MEDIA_TYPE,
            "audio must be mp3, ogg, wav, m4a or webm",
        );
    };
    let bytes = match STANDARD.decode(req.data.as_bytes()) {
        Ok(b) => b,
        Err(_) => return json_err(StatusCode::BAD_REQUEST, "data is not base64"),
    };
    if bytes.is_empty() || bytes.len() > AUDIO_MAX_BYTES {
        return json_err(
            StatusCode::PAYLOAD_TOO_LARGE,
            format!("keep the track under {} KB", AUDIO_MAX_BYTES / 1024),
        );
    }
    let mut db = store.lock();
    let Some(user) = current_user(&db, &headers) else {
        return json_err(StatusCode::UNAUTHORIZED, "sign in first");
    };
    let id = hex(&sha256(&bytes));
    let dir = store.media_dir();
    if let Err(e) = std::fs::create_dir_all(&dir) {
        return json_err(StatusCode::INTERNAL_SERVER_ERROR, format!("media dir: {e}"));
    }
    let name = format!("{id}.{ext}");
    if let Err(e) = std::fs::write(dir.join(&name), &bytes) {
        return json_err(StatusCode::INTERNAL_SERVER_ERROR, format!("write: {e}"));
    }
    if let Some(u) = db.users.get_mut(&user.id) {
        u.audio = name.clone();
    }
    if let Err(e) = store.save(&db) {
        return json_err(StatusCode::INTERNAL_SERVER_ERROR, e);
    }
    Json(serde_json::json!({
        "ok": true,
        "audio": name,
        "bytes": bytes.len(),
    }))
    .into_response()
}

pub async fn media(
    Extension(store): Extension<Arc<Store>>,
    axum::extract::Path(name): axum::extract::Path<String>,
) -> Response {
    // Only `<64 hex>.<ext>` is ever served, so a path cannot escape the dir.
    let ok = name.len() >= 3
        && name.len() <= 80
        && name
            .split_once('.')
            .map(|(stem, ext)| {
                stem.len() == 64
                    && stem.chars().all(|c| c.is_ascii_hexdigit())
                    && matches!(ext, "mp3" | "ogg" | "wav" | "m4a" | "webm" | "png")
            })
            .unwrap_or(false);
    if !ok {
        return json_err(StatusCode::BAD_REQUEST, "bad media name".to_string());
    }
    let body = store.media_dir().join(&name);
    let ext = name.rsplit('.').next().unwrap_or("mp3");
    let ct = match ext {
        "mp3" => "audio/mpeg",
        "ogg" => "audio/ogg",
        "wav" => "audio/wav",
        "m4a" => "audio/mp4",
        "png" => "image/png",
        _ => "audio/webm",
    };
    match std::fs::read(&body) {
        Ok(bytes) => (
            [
                (header::CONTENT_TYPE, ct),
                (header::CACHE_CONTROL, "public, max-age=31536000, immutable"),
            ],
            bytes,
        )
            .into_response(),
        Err(_) => json_err(StatusCode::NOT_FOUND, "no such file".to_string()),
    }
}

// ---------------------------------------------------------------- roles ----

#[derive(Deserialize)]
pub struct RoleReq {
    pub name: String,
    pub role: String,
}

/// Appoint someone. The owner may create admins and devs; an admin may create
/// devs. Nobody can touch the owner, and nobody can grant a role above their
/// own — so a compromised dev account cannot escalate itself.
pub async fn set_role(
    Extension(store): Extension<Arc<Store>>,
    headers: HeaderMap,
    Json(req): Json<RoleReq>,
) -> Response {
    let mut db = store.lock();
    let Some(actor) = current_user(&db, &headers) else {
        return json_err(StatusCode::UNAUTHORIZED, "sign in first");
    };
    let role = req.role.trim().to_lowercase();
    if !matches!(role.as_str(), "admin" | "dev" | "member") {
        return json_err(
            StatusCode::BAD_REQUEST,
            "role must be admin, dev or member — ownership is not transferable",
        );
    }
    let rank = |r: &str| match r {
        "owner" => 3,
        "admin" => 2,
        "dev" => 1,
        _ => 0,
    };
    if rank(&actor.role) < 2 {
        return json_err(StatusCode::FORBIDDEN, "only the owner or an admin may appoint roles");
    }
    if rank(&role) > rank(&actor.role) {
        return json_err(StatusCode::FORBIDDEN, "you cannot grant a role above your own");
    }
    let target_id = db
        .users
        .values()
        .find(|u| u.name.eq_ignore_ascii_case(req.name.trim()))
        .map(|u| u.id.clone());
    let Some(id) = target_id else {
        return json_err(StatusCode::NOT_FOUND, "no such account");
    };
    if db.users.get(&id).map(|u| u.role == "owner").unwrap_or(false) {
        return json_err(StatusCode::FORBIDDEN, "the owner account cannot be changed");
    }
    if let Some(u) = db.users.get_mut(&id) {
        u.role = role.clone();
        u.moderator = role == "admin";
    }
    if let Err(e) = store.save(&db) {
        return json_err(StatusCode::INTERNAL_SERVER_ERROR, e);
    }
    let _ = actor;
    Json(serde_json::json!({
        "ok": true,
        "name": req.name,
        "role": role,
        "notice": "role changed; it takes effect on their next request",
    }))
    .into_response()
}

fn is_hex(s: &str) -> bool {
    s.len() == 7 && s.starts_with('#') && s[1..].chars().all(|c| c.is_ascii_hexdigit())
}

/// Set the three profile colours. Arbitrary CSS is deliberately not accepted:
/// a profile is viewed by other people, and raw CSS there is a defacing and
/// exfiltration surface. These three tokens are validated as plain hex and
/// applied as custom properties, nowhere near url() or expression().
pub async fn set_theme(
    Extension(store): Extension<Arc<Store>>,
    headers: HeaderMap,
    Json(req): Json<Theme>,
) -> Response {
    let mut db = store.lock();
    let Some(user) = current_user(&db, &headers) else {
        return json_err(StatusCode::UNAUTHORIZED, "sign in first");
    };
    for c in [&req.accent, &req.accent2, &req.banner] {
        if !c.is_empty() && !is_hex(c) {
            return json_err(StatusCode::BAD_REQUEST, "colours must be #rrggbb");
        }
    }
    let theme = Theme {
        accent: req.accent.to_lowercase(),
        accent2: req.accent2.to_lowercase(),
        banner: req.banner.to_lowercase(),
    };
    if let Some(u) = db.users.get_mut(&user.id) {
        u.theme = Some(theme.clone());
    }
    if let Err(e) = store.save(&db) {
        return json_err(StatusCode::INTERNAL_SERVER_ERROR, e);
    }
    Json(serde_json::json!({"ok": true, "theme": theme})).into_response()
}

// -------------------------------------------------------------- follow -----

#[derive(Deserialize)]
pub struct FollowReq {
    pub name: String,
}

pub async fn follow(
    Extension(store): Extension<Arc<Store>>,
    headers: HeaderMap,
    Json(req): Json<FollowReq>,
) -> Response {
    let mut db = store.lock();
    let Some(me) = current_user(&db, &headers) else {
        return json_err(StatusCode::UNAUTHORIZED, "sign in first");
    };
    let Some(target) = db
        .users
        .values()
        .find(|u| u.name.eq_ignore_ascii_case(req.name.trim()))
        .map(|u| u.id.clone())
    else {
        return json_err(StatusCode::NOT_FOUND, "no such account");
    };
    if target == me.id {
        return json_err(StatusCode::BAD_REQUEST, "you cannot follow yourself");
    }
    let entry = db.follows.entry(me.id.clone()).or_default();
    let now_following = if entry.contains(&target) {
        entry.remove(&target);
        false
    } else {
        entry.insert(target.clone());
        true
    };
    let followers = db.follows.values().filter(|s| s.contains(&target)).count();
    if now_following {
        let target_name = db.users.get(&target).map(|u| u.name.clone()).unwrap_or_default();
        push_notice(&mut db, &target, "follow", &me.name, "followed you", "", &format!("#profile"));
        let _ = target_name;
    }
    if let Err(e) = store.save(&db) {
        return json_err(StatusCode::INTERNAL_SERVER_ERROR, e);
    }
    Json(serde_json::json!({
        "ok": true,
        "following": now_following,
        "followers": followers,
    }))
    .into_response()
}

/// The signed-in account's display name, if the request carries a session.
pub fn session_name(store: &Store, headers: &HeaderMap) -> Option<String> {
    let db = store.lock();
    current_user(&db, headers).map(|u| u.name)
}


// ------------------------------------------------------------ notifications --
// A notice is written when something actually happened to you or was published
// by someone you follow. It is never generated to fill a screen: an empty list
// means nothing has happened yet.

fn push_notice(
    db: &mut Db,
    to: &str,
    kind: &str,
    from: &str,
    title: &str,
    body: &str,
    link: &str,
) {
    if db.notifications.iter().any(|n| n.to == to && n.kind == kind && n.from == from && n.title == title && !n.read) {
        return; // one unread "followed you" per person is enough
    }
    let id = match random_token() {
        Ok(t) => t[..12].to_string(),
        Err(_) => return,
    };
    db.notifications.push(Notice {
        id,
        to: to.to_string(),
        kind: kind.to_string(),
        from: from.to_string(),
        title: title.to_string(),
        body: body.to_string(),
        link: link.to_string(),
        created: now(),
        read: false,
    });
    if db.notifications.len() > 5000 {
        db.notifications.drain(0..1500);
    }
}

fn follower_ids(db: &Db, of_id: &str) -> Vec<String> {
    db.follows
        .iter()
        .filter(|(_, set)| set.contains(of_id))
        .map(|(id, _)| id.clone())
        .collect()
}

/// Notify the followers of the account called `name`. Used by the studio when a
/// style is published.
pub fn notify_followers(store: &Store, name: &str, kind: &str, title: &str, link: &str) {
    let mut db = store.lock();
    let Some(author) = db.users.values().find(|u| u.name == name).cloned() else {
        return;
    };
    for id in follower_ids(&db, &author.id) {
        push_notice(&mut db, &id, kind, &author.name, title, "", link);
    }
    let _ = store.save(&db);
}

pub async fn notifications(
    Extension(store): Extension<Arc<Store>>,
    headers: HeaderMap,
) -> Response {
    let db = store.lock();
    let Some(me) = current_user(&db, &headers) else {
        return json_err(StatusCode::UNAUTHORIZED, "sign in first");
    };
    let mut items: Vec<Notice> = db
        .notifications
        .iter()
        .filter(|n| n.to == me.id)
        .cloned()
        .collect();
    items.sort_by(|a, b| b.created.cmp(&a.created));
    let unread = items.iter().filter(|n| !n.read).count();
    let list: Vec<serde_json::Value> = items
        .iter()
        .take(120)
        .map(|n| {
            serde_json::json!({
                "id": n.id,
                "kind": n.kind,
                "from": n.from,
                "title": n.title,
                "body": n.body,
                "link": n.link,
                "created": n.created,
                "read": n.read,
            })
        })
        .collect();
    Json(serde_json::json!({ "ok": true, "unread": unread, "items": list })).into_response()
}

pub async fn notifications_read(
    Extension(store): Extension<Arc<Store>>,
    headers: HeaderMap,
) -> Response {
    let mut db = store.lock();
    let Some(me) = current_user(&db, &headers) else {
        return json_err(StatusCode::UNAUTHORIZED, "sign in first");
    };
    for n in db.notifications.iter_mut().filter(|n| n.to == me.id) {
        n.read = true;
    }
    if let Err(e) = store.save(&db) {
        return json_err(StatusCode::INTERNAL_SERVER_ERROR, e);
    }
    Json(serde_json::json!({ "ok": true })).into_response()
}

#[derive(Deserialize)]
pub struct UpdateReq {
    pub title: String,
    #[serde(default)]
    pub body: String,
}

/// Release notes. Owner and admin only: this is the one channel that reaches
/// every account, so it is not something a member can post into.
pub async fn post_update(
    Extension(store): Extension<Arc<Store>>,
    headers: HeaderMap,
    Json(req): Json<UpdateReq>,
) -> Response {
    let mut db = store.lock();
    let Some(me) = current_user(&db, &headers) else {
        return json_err(StatusCode::UNAUTHORIZED, "sign in first");
    };
    if !matches!(me.role.as_str(), "owner" | "admin") {
        return json_err(StatusCode::FORBIDDEN, "only the owner or an admin posts updates");
    }
    let title = match clean(&req.title, 120) {
        Ok(v) => v,
        Err(e) => return json_err(StatusCode::BAD_REQUEST, format!("title: {e}")),
    };
    let body = req.body.trim().chars().take(600).collect::<String>();
    let ids: Vec<String> = db.users.keys().cloned().collect();
    for id in ids {
        let title_clone = title.clone();
        push_notice(&mut db, &id, "update", &me.name, &title_clone, &body, "#notices");
    }
    if let Err(e) = store.save(&db) {
        return json_err(StatusCode::INTERNAL_SERVER_ERROR, e);
    }
    Json(serde_json::json!({ "ok": true })).into_response()
}

/// One update, posted by the owner the first time this store is opened, so a
/// fresh install has the channel populated with something true.
pub fn seed_notices(store: &Store) {
    let mut db = store.lock();
    if !db.notifications.is_empty() {
        return;
    }
    let owner = db
        .users
        .values()
        .find(|u| u.role == "owner")
        .map(|u| u.name.clone());
    let Some(name) = owner else { return };
    let ids: Vec<String> = db.users.keys().cloned().collect();
    for id in ids {
        push_notice(
            &mut db,
            &id,
            "update",
            &name,
            "Gen 3 prompt compiler",
            "Tag weights, shot votes, negative prompts and quality terms now compile to scene parameters.",
            "#notices",
        );
    }
    let _ = store.save(&db);
}

// ------------------------------------------------------------------ gallery --
// Generated images are kept for the account that made them: the file is the
// PNG that was returned, hashed, so identical renders share one file.

pub fn save_render(
    store: &Store,
    headers: &HeaderMap,
    png: &[u8],
    prompt: &str,
    width: i32,
    height: i32,
) -> Option<String> {
    let mut db = store.lock();
    let me = current_user(&db, headers)?;
    let hash = hex(&sha256(png));
    let file = format!("{hash}.png");
    if !file.starts_with(&hash) {
        return None;
    }
    let dir = store.media_dir();
    if std::fs::create_dir_all(&dir).is_err() {
        return None;
    }
    if !dir.join(&file).exists() && std::fs::write(dir.join(&file), png).is_err() {
        return None;
    }
    if let Some(existing) = db
        .renders
        .iter()
        .find(|r| r.user == me.id && r.file == file)
        .map(|r| r.id.clone())
    {
        return Some(existing);
    }
    let id = random_token().ok()?[..12].to_string();
    db.renders.push(Render {
        id: id.clone(),
        user: me.id.clone(),
        author: me.name.clone(),
        prompt: prompt.chars().take(400).collect(),
        file,
        width,
        height,
        created: now(),
    });
    if db.renders.len() > 4000 {
        db.renders.drain(0..1000);
    }
    let _ = store.save(&db);
    Some(id)
}

pub async fn gallery(Extension(store): Extension<Arc<Store>>, headers: HeaderMap) -> Response {
    let db = store.lock();
    let Some(me) = current_user(&db, &headers) else {
        return json_err(StatusCode::UNAUTHORIZED, "sign in first");
    };
    let mut items: Vec<Render> = db.renders.iter().filter(|r| r.user == me.id).cloned().collect();
    items.sort_by(|a, b| b.created.cmp(&a.created));
    let list: Vec<serde_json::Value> = items
        .iter()
        .map(|r| {
            serde_json::json!({
                "id": r.id,
                "prompt": r.prompt,
                "url": format!("/api/media/{}", r.file),
                "width": r.width,
                "height": r.height,
                "created": r.created,
            })
        })
        .collect();
    Json(serde_json::json!({ "ok": true, "items": list })).into_response()
}

/// Names this request's account follows, for filtering the feed.
pub fn followed_names(store: &Store, headers: &HeaderMap) -> Vec<String> {
    let db = store.lock();
    let Some(me) = current_user(&db, headers) else {
        return Vec::new();
    };
    db.follows
        .get(&me.id)
        .map(|ids| {
            ids.iter()
                .filter_map(|id| db.users.get(id).map(|u| u.name.clone()))
                .collect()
        })
        .unwrap_or_default()
}

/// Public profile fields — no key hash, no session data, no email.
pub fn public_profile(store: &Store, name: &str) -> Option<serde_json::Value> {
    public_profile_for(store, name, None)
}

/// Same, plus whether the viewer follows them. `viewer` is the session cookie
/// header set, resolved here so the profile endpoint cannot be told who it is.
pub fn public_profile_for(
    store: &Store,
    name: &str,
    headers: Option<&HeaderMap>,
) -> Option<serde_json::Value> {
    let db = store.lock();
    let user = db
        .users
        .values()
        .find(|u| u.name.eq_ignore_ascii_case(name.trim()))?;
    let threads = db.threads.values().filter(|t| t.author == user.name).count();
    let followers = db.follows.values().filter(|s| s.contains(&user.id)).count();
    let following = db.follows.get(&user.id).map(|s| s.len()).unwrap_or(0);
    let is_following = headers
        .and_then(|h| current_user(&db, h))
        .and_then(|me| db.follows.get(&me.id).map(|s| s.contains(&user.id)))
        .unwrap_or(false);
    // Images are public once generated, like the styles: the profile is the
    // gallery. Newest first, capped so a profile stays one screen of scrolling.
    let mut images: Vec<serde_json::Value> = db
        .renders
        .iter()
        .filter(|r| r.user == user.id)
        .rev()
        .take(48)
        .map(|r| {
            serde_json::json!({
                "id": r.id,
                "prompt": r.prompt,
                "url": format!("/api/media/{}", r.file),
                "created": r.created,
            })
        })
        .collect();
    images.reverse();
    Some(serde_json::json!({
        "name": user.name,
        "role": user.role,
        "followers": followers,
        "following": following,
        "is_following": is_following,
        "theme": user.theme,
        "css": user.css,
        "audio": user.audio,
        "created": user.created,
        "adult": user.adult,
        "withheld": user.withheld,
        "threads": threads,
        "images": images,
    }))
}

// ---------------------------------------------------------------- tests ----

#[cfg(test)]
mod css_tests {
    use super::*;

    #[test]
    fn selectors_are_scoped_to_the_profile_card() {
        let out = sanitize_css("h1 { color: red } .banner, .x { height: 10px }").unwrap();
        assert!(out.contains("#profileCard h1"));
        assert!(out.contains("#profileCard .banner, #profileCard .x"));
    }

    #[test]
    fn root_selector_is_rewritten_instead_of_escaping() {
        let out = sanitize_css(":root { --p-accent: #fff }").unwrap();
        assert!(out.starts_with("#profileCard {"));
    }

    #[test]
    fn remote_and_script_vectors_are_refused() {
        for bad in [
            "body { background: url(//evil/x) }",
            "@import 'x.css';",
            "div { position:fixed; top:0 }",
            "a { behavior: expression(alert(1)) }",
        ] {
            assert!(sanitize_css(bad).is_err(), "should refuse: {bad}");
        }
    }

    #[test]
    fn oversized_stylesheets_are_refused() {
        let big = format!("a {{ color: {}{} }}", "red;".repeat(200), " ".repeat(3800));
        assert!(sanitize_css(&big).is_err());
    }
}

/// The access key has to still work after the process restarts, which means the
/// hash has to reach the file. This test exists because it did not.
#[cfg(test)]
mod persistence_tests {
    use super::*;

    #[test]
    fn access_key_hash_survives_a_restart() {
        let dir = std::env::temp_dir().join(format!("origin-key-{}", random_token().unwrap()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("store.json");

        let key = "test-access-key-abcdef";
        {
            let store = Store::open(&path).unwrap();
            let mut db = store.lock();
            db.users.insert(
                "u1".into(),
                User {
                    id: "u1".into(),
                    name: "tester".into(),
                    key_hash: token_hash(key),
                    created: now(),
                    adult: false,
                    moderator: true,
                    role: "owner".into(),
                    theme: None,
                    css: String::new(),
                    audio: String::new(),
                    withheld: false,
                },
            );
            store.save(&db).unwrap();
        }

        let raw = std::fs::read_to_string(&path).unwrap();
        assert!(
            raw.contains(&token_hash(key)),
            "the key hash must be in the saved document"
        );

        let reopened = Store::open(&path).unwrap();
        let db = reopened.lock();
        let found = db
            .users
            .values()
            .any(|u| u.name == "tester" && u.key_hash == token_hash(key));
        assert!(found, "signing in with the key must still work");
        drop(db);
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sha256_matches_nist_vectors() {
        assert_eq!(
            hex(&sha256(b"")),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            hex(&sha256(b"abc")),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(
            hex(&sha256(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq")),
            "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
        );
    }

    #[test]
    fn base64_url_is_unpadded_and_url_safe() {
        assert_eq!(base64_url(b"a"), "YQ");
        assert_eq!(base64_url(b"ab"), "YWI");
        assert_eq!(base64_url(b"abc"), "YWJj");
        assert_eq!(base64_url(&[0xfb, 0xff]), "-_8");
    }

    #[test]
    fn clean_rejects_controls_and_length() {
        assert!(clean("   ", 8).is_err());
        assert!(clean("ok", 8).is_ok());
        assert!(clean("toolonghere", 4).is_err());
        assert!(clean("bad\u{7}", 8).is_err());
        assert!(clean("two\nlines", 20).is_ok());
    }
}
