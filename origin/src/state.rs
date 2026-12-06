//! Persistent state: accounts, media, moderation, and the ledger they hang off.
//!
//! Everything durable is a record in the evidence ledger. The JSON files here are
//! *derived views* used for cheap lookups, rebuilt from records where it matters
//! (accounts keep their own file because a secret hash is state, not evidence).

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde::{Deserialize, Serialize};

use crate::g::Encoder;
use crate::l0::index::Index;
use crate::l2::Knowledge;
use crate::util::sha256::digest_hex;
use crate::util::time::now_iso;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Theme {
    pub accent: String,
    pub accent2: String,
    pub banner: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Account {
    pub name: String,
    pub salt: String,
    pub hash: String,
    pub role: String,
    pub created: String,
    pub adult: bool,
    pub withheld: bool,
    pub theme: Theme,
    pub css: String,
    pub audio: Option<String>,
    #[serde(default)]
    pub following: Vec<String>,
    #[serde(default)]
    pub followers: Vec<String>,
    #[serde(default)]
    pub read_through: u64,
}

#[derive(Default, Serialize, Deserialize)]
struct AccountsFile {
    order: Vec<String>,
    accounts: BTreeMap<String, Account>,
}

pub struct Accounts {
    path: PathBuf,
    data: AccountsFile,
}

fn key_hash(salt: &str, key: &str) -> String {
    digest_hex(format!("{salt}:{key}").as_bytes())
}

impl Accounts {
    pub fn open(path: impl AsRef<Path>) -> Accounts {
        let path = path.as_ref().to_path_buf();
        let data = fs::read_to_string(&path)
            .ok()
            .and_then(|s| serde_json::from_str::<AccountsFile>(&s).ok())
            .unwrap_or_default();
        Accounts { path, data }
    }

    fn save(&self) {
        if let Some(dir) = self.path.parent() {
            let _ = fs::create_dir_all(dir);
        }
        if let Ok(s) = serde_json::to_string_pretty(&self.data) {
            let tmp = self.path.with_extension("json.tmp");
            if fs::write(&tmp, s).is_ok() {
                let _ = fs::rename(&tmp, &self.path);
            }
        }
    }

    fn normalise(name: &str) -> String {
        name.trim().to_string()
    }

    pub fn create(&mut self, name: &str) -> Result<(Account, String), String> {
        let name = Accounts::normalise(name);
        if name.len() < 2 || name.len() > 24 {
            return Err("a name needs 2–24 characters".into());
        }
        if !name.chars().all(|c| c.is_alphanumeric() || c == '_' || c == '-' || c == ' ') {
            return Err("letters, digits, spaces, _ and - only".into());
        }
        if self.data.accounts.contains_key(&name) {
            return Err(format!("the name \"{name}\" is taken"));
        }
        let salt = digest_hex(format!("{name}:{}", now_iso()).as_bytes())[..16].to_string();
        let secret = digest_hex(format!("{}{}", now_iso(), name.len()).as_bytes());
        let key = format!(
            "{}-{}-{}",
            &secret[..8],
            &secret[8..16],
            &secret[16..24]
        );
        let role = if self.data.accounts.is_empty() {
            "owner"
        } else {
            "member"
        };
        let account = Account {
            name: name.clone(),
            salt: salt.clone(),
            hash: key_hash(&salt, &key),
            role: role.to_string(),
            created: now_iso(),
            adult: false,
            withheld: false,
            theme: Theme {
                accent: "#7aa2f7".into(),
                accent2: "#bb9af7".into(),
                banner: "#1b1f2e".into(),
            },
            css: String::new(),
            audio: None,
            following: Vec::new(),
            followers: Vec::new(),
            read_through: 0,
        };
        self.data.order.push(name.clone());
        self.data.accounts.insert(name, account.clone());
        self.save();
        Ok((account, key))
    }

    pub fn login(&self, name: &str, key: &str) -> Result<Account, String> {
        let name = Accounts::normalise(name);
        let a = self
            .data
            .accounts
            .get(&name)
            .ok_or_else(|| "no such account".to_string())?;
        if key_hash(&a.salt, key.trim()) == a.hash {
            Ok(a.clone())
        } else {
            Err("that key does not match".into())
        }
    }

    pub fn get(&self, name: &str) -> Option<Account> {
        self.data.accounts.get(&Accounts::normalise(name)).cloned()
    }

    pub fn all(&self) -> Vec<Account> {
        self.data
            .order
            .iter()
            .filter_map(|n| self.data.accounts.get(n).cloned())
            .collect()
    }

    pub fn update<F: FnOnce(&mut Account)>(&mut self, name: &str, f: F) -> Option<Account> {
        let key = Accounts::normalise(name);
        let a = self.data.accounts.get_mut(&key)?;
        f(a);
        let out = a.clone();
        self.save();
        Some(out)
    }

    /// Follow is symmetric bookkeeping on two accounts, so it happens once.
    pub fn follow(&mut self, follower: &str, target: &str) -> Result<bool, String> {
        if follower.eq_ignore_ascii_case(target) {
            return Err("you cannot follow yourself".into());
        }
        let target_name = Accounts::normalise(target);
        let Some(_) = self.data.accounts.get(&target_name) else {
            return Err(format!("no account named \"{target}\""));
        };
        let f = Accounts::normalise(follower);
        let already = self
            .data
            .accounts
            .get(&f)
            .map(|a| a.following.iter().any(|x| x.eq_ignore_ascii_case(&target_name)))
            .unwrap_or(false);
        if already {
            if let Some(a) = self.data.accounts.get_mut(&f) {
                a.following.retain(|x| !x.eq_ignore_ascii_case(&target_name));
            }
            if let Some(t) = self.data.accounts.get_mut(&target_name) {
                t.followers.retain(|x| !x.eq_ignore_ascii_case(&f));
            }
            self.save();
            return Ok(false);
        }
        if let Some(a) = self.data.accounts.get_mut(&f) {
            a.following.push(target_name.clone());
        }
        if let Some(t) = self.data.accounts.get_mut(&target_name) {
            if !t.followers.iter().any(|x| x.eq_ignore_ascii_case(&f)) {
                t.followers.push(f);
            }
        }
        self.save();
        Ok(true)
    }
}

/// Everything a request handler may need.
pub struct App {
    pub root: PathBuf,
    pub web: PathBuf,
    pub accounts: Mutex<Accounts>,
    pub knowledge: Mutex<Knowledge>,
    /// Reusable construction knowledge (attempts, promoted abstractions,
    /// versions). Separate from the L2 claim ledger above.
    pub synthesis_knowledge: Mutex<crate::knowledge::Store>,
    pub sessions: Mutex<BTreeMap<String, String>>,
    pub encoder: Mutex<Encoder>,
    pub index: Mutex<Index>,
    pub sample_png: Vec<u8>,
    pub started: String,
    pub started_at: i64,
}

impl App {
    pub fn open(root: PathBuf, web: PathBuf) -> Result<App, String> {
        fs::create_dir_all(root.join("media")).map_err(|e| e.to_string())?;
        fs::create_dir_all(root.join("train")).map_err(|e| e.to_string())?;
        let knowledge = Knowledge::open(root.join("ledger.jsonl")).map_err(|e| e.to_string())?;
        let synthesis_knowledge =
            crate::knowledge::Store::open(root.join("synthesis")).map_err(|e| e.to_string())?;
        let accounts = Accounts::open(root.join("accounts.json"));
        // The sample frame is generated once, through the same pipeline a request
        // uses, so the studio always has something real to open.
        let sample = {
            let intent = crate::prompt::interpret(
                "anime girl with long hair in a high ponytail and a red bow, city street at dusk",
            );
            let graph = crate::visual_graph::build(&intent);
            crate::construct::solve::draw(&intent, &graph, 720, 540, 3)
        };
        let sample_png = crate::image::encode_png(&sample.to_rgb()).unwrap_or_default();
        Ok(App {
            root,
            web,
            accounts: Mutex::new(accounts),
            knowledge: Mutex::new(knowledge),
            synthesis_knowledge: Mutex::new(synthesis_knowledge),
            sessions: Mutex::new(BTreeMap::new()),
            encoder: Mutex::new(Encoder::default()),
            index: Mutex::new(Index::new()),
            sample_png,
            started: now_iso(),
            started_at: crate::util::time::now_secs(),
        })
    }

    pub fn ledger_tail(&self, kind: &str, limit: usize) -> Vec<serde_json::Value> {
        let k = self.knowledge.lock().unwrap();
        k.kind(kind)
            .into_iter()
            .take(limit)
            .map(|r| {
                let mut v = r.body.clone();
                if let Some(o) = v.as_object_mut() {
                    o.insert("id".into(), serde_json::json!(r.id));
                    o.insert("at".into(), serde_json::json!(r.at));
                    o.insert("seq".into(), serde_json::json!(r.seq));
                }
                v
            })
            .collect()
    }

    pub fn append(&self, kind: &str, body: serde_json::Value) -> Option<String> {
        let mut k = self.knowledge.lock().unwrap();
        k.remember(kind, body).ok().map(|r| r.id)
    }

    pub fn media_path(&self, name: &str) -> PathBuf {
        self.root.join("media").join(name)
    }

    pub fn write_media(&self, name: &str, bytes: &[u8]) -> Result<(), String> {
        let path = self.media_path(name);
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        fs::write(path, bytes).map_err(|e| e.to_string())
    }

    pub fn train_status(&self) -> serde_json::Value {
        let dir = self.root.join("train");
        let status_path = dir.join("status.json");
        let control_path = dir.join("control.json");
        let status: serde_json::Value = fs::read_to_string(&status_path)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_else(|| serde_json::json!({"state": "not-running"}));
        let age = fs::metadata(&status_path)
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.elapsed().ok())
            .map(|d| d.as_secs());
        let control: serde_json::Value = fs::read_to_string(&control_path)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or(serde_json::json!({}));
        let running = control["action"].as_str() == Some("start")
            && age.map(|a| a < 120).unwrap_or(false);
        serde_json::json!({
            "running": running,
            "status": status,
            "status_age_seconds": age,
            "status_path": status_path.to_string_lossy(),
            "model": {},
            "control": control,
        })
    }

    pub fn train_control(&self, action: &str) -> Result<serde_json::Value, String> {
        if !matches!(action, "start" | "stop" | "pause") {
            return Err(format!("unknown trainer action \"{action}\""));
        }
        let path = self.root.join("train").join("control.json");
        let body = serde_json::json!({"action": action, "at": now_iso(), "by": "origind"});
        fs::write(&path, serde_json::to_string_pretty(&body).unwrap()).map_err(|e| e.to_string())?;
        Ok(self.train_status())
    }
}

/// Guard against a request that means to read outside the web root.
pub fn safe_join(root: &Path, rel: &str) -> Option<PathBuf> {
    if rel.contains("..") || rel.contains('\\') || rel.starts_with('/') {
        return None;
    }
    let p = root.join(rel);
    if p.starts_with(root) {
        Some(p)
    } else {
        None
    }
}
