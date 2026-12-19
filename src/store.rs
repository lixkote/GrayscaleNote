//! Local storage: notes.json, account.json, settings.json in the user's config directory.

use crate::util::{now_ms, uuid_v4, ZERO_TIME};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use std::path::PathBuf;

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct Sticky {
    pub open: bool,
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    #[serde(default)]
    pub ontop: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(default)]
pub struct Note {
    pub uuid: String,
    pub revision: i64,
    /// normal | archived | recyclebin | deleted
    pub state: String,
    /// ColorNote "space" (16 = archive); kept so other bits survive a round trip
    pub space: i64,
    /// raw ColorNote type (0 text, 16 list, 256 pref, ...)
    pub raw_type: i64,
    /// ColorNote 4.9 "ext" string, passed through untouched
    pub ext: String,
    /// text | list
    #[serde(rename = "type")]
    pub kind: String,
    pub flags: i64,
    pub folder: i64,
    pub importance: i64,
    /// ColorNote palette index 1..9
    pub color: i64,
    pub created: i64,
    pub modified: i64,
    pub modified_minor: i64,
    pub version: i64,
    pub reminder: Option<Value>,
    pub locked: String,
    pub title: String,
    pub content: String,
    pub raw_title: Option<Value>,
    pub raw_content: Option<Value>,
    /// 0 = in sync, otherwise local change sequence number
    pub dirty: u64,
    pub sticky: Option<Sticky>,
    pub sync_error: bool,
    #[serde(skip)]
    pub minor_only: bool,
}

impl Default for Note {
    fn default() -> Self {
        Note {
            uuid: String::new(),
            revision: 0,
            state: "normal".into(),
            space: 0,
            raw_type: 0,
            ext: String::new(),
            kind: "text".into(),
            flags: 0,
            folder: 0,
            importance: 0,
            color: 3,
            created: 0,
            modified: 0,
            modified_minor: 0,
            version: 1,
            reminder: None,
            locked: "none".into(),
            title: String::new(),
            content: String::new(),
            raw_title: None,
            raw_content: None,
            dirty: 0,
            sticky: None,
            sync_error: false,
            minor_only: false,
        }
    }
}

impl Note {
    /// Title shown in lists: explicit title, else first line of content.
    pub fn display_title(&self) -> String {
        if self.locked != "none" {
            let t = if self.title.trim().is_empty() { "Note" } else { self.title.trim() };
            return format!("🔒 {}", t);
        }
        if !self.title.trim().is_empty() {
            return self.title.trim().to_string();
        }
        let first = self.content.lines().find(|l| !l.trim().is_empty()).unwrap_or("");
        let first = strip_check(first).1;
        if first.is_empty() {
            "(untitled)".into()
        } else {
            first.chars().take(80).collect()
        }
    }
}

/// Parses a checklist line. Returns (checked, text).
pub fn strip_check(line: &str) -> (bool, &str) {
    if let Some(r) = line.strip_prefix("[V]") {
        (true, r.strip_prefix(' ').unwrap_or(r))
    } else if let Some(r) = line.strip_prefix("[ ]") {
        (false, r.strip_prefix(' ').unwrap_or(r))
    } else {
        (false, line)
    }
}

pub fn list_items(content: &str) -> Vec<(bool, String)> {
    content
        .lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| {
            let (c, t) = strip_check(l);
            (c, t.to_string())
        })
        .collect()
}

pub fn list_join(items: &[(bool, String)]) -> String {
    items
        .iter()
        .map(|(c, t)| format!("{} {}", if *c { "[V]" } else { "[ ]" }, t))
        .collect::<Vec<_>>()
        .join("\n")
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct Nek {
    pub key128: String,
    pub key256: String,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(default)]
pub struct Account {
    pub device_id: String,
    pub client_id: String,
    pub server: String,
    pub account_id: Option<i64>,
    pub device_token: Option<String>,
    pub authority: String,
    pub identity: String,
    pub nek: Option<Nek>,
    pub repository_built: String,
    pub revision: i64,
    pub last_sync: i64,
}

impl Default for Account {
    fn default() -> Self {
        Account {
            device_id: String::new(),
            client_id: String::new(),
            server: String::new(),
            account_id: None,
            device_token: None,
            authority: String::new(),
            identity: String::new(),
            nek: None,
            repository_built: ZERO_TIME.into(),
            revision: 0,
            last_sync: 0,
        }
    }
}

impl Account {
    pub fn logged_in(&self) -> bool {
        self.device_token.is_some() && self.nek.is_some() && self.account_id.is_some()
    }
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(default)]
pub struct Settings {
    pub default_color: i64,
    pub auto_sync_minutes: u32,
    /// modified | title | color | created
    pub sort: String,
    pub main_geom: Option<(i32, i32, i32, i32)>,
    pub font_size: i32,
    pub stickies_on_top: bool,
    pub dark: bool,
    /// when started by autostart: open only the sticky notes, keep the main window in the tray
    pub autostart_notes_only: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            default_color: 3,
            auto_sync_minutes: 15,
            sort: "modified".into(),
            main_geom: None,
            font_size: 14,
            stickies_on_top: false,
            dark: false,
            autostart_notes_only: false,
        }
    }
}

pub fn data_dir() -> PathBuf {
    let base = if cfg!(windows) {
        std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."))
            .join("GrayscaleNote")
    } else {
        std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
            .unwrap_or_else(|| PathBuf::from("."))
            .join("grayscalenote")
    };
    let _ = std::fs::create_dir_all(&base);
    base
}

fn load<T: for<'de> Deserialize<'de> + Default>(p: &PathBuf) -> T {
    for path in [p.clone(), p.with_extension("json.bak")] {
        if let Ok(s) = std::fs::read_to_string(&path) {
            if let Ok(v) = serde_json::from_str(&s) {
                return v;
            }
        }
    }
    T::default()
}

fn save_atomic<T: Serialize>(p: &PathBuf, v: &T) {
    let tmp = p.with_extension("json.tmp");
    if let Ok(s) = serde_json::to_string_pretty(v) {
        if std::fs::write(&tmp, s).is_ok() {
            if p.exists() {
                let _ = std::fs::copy(p, p.with_extension("json.bak"));
            }
            let _ = std::fs::rename(&tmp, p);
        }
    }
}

pub struct Store {
    pub dir: PathBuf,
    pub notes: HashMap<String, Note>,
    pub account: Account,
    pub settings: Settings,
    seq: u64,
    /// bumped on every change, the UI polls it to know when to refresh
    pub generation: u64,
}

impl Store {
    pub fn open(dir: PathBuf) -> Store {
        let notes: Vec<Note> = load(&dir.join("notes.json"));
        let seq = notes.iter().map(|n| n.dirty).max().unwrap_or(0);
        Store {
            notes: notes.into_iter().map(|n| (n.uuid.clone(), n)).collect(),
            account: load(&dir.join("account.json")),
            settings: load(&dir.join("settings.json")),
            dir,
            seq,
            generation: 1,
        }
    }

    pub fn save(&mut self) {
        self.write_files();
        self.generation += 1;
    }

    /// Persist without signalling the UI (window geometry etc.)
    pub fn write_files(&self) {
        let mut v: Vec<&Note> = self.notes.values().collect();
        v.sort_by(|a, b| a.created.cmp(&b.created));
        save_atomic(&self.dir.join("notes.json"), &v);
        save_atomic(&self.dir.join("account.json"), &self.account);
        save_atomic(&self.dir.join("settings.json"), &self.settings);
    }

    fn bump(&mut self, uuid: &str) {
        self.seq += 1;
        let s = self.seq;
        if let Some(n) = self.notes.get_mut(uuid) {
            n.dirty = s;
        }
    }

    // ------------------------------------------------ local edits
    pub fn new_note(&mut self, kind: &str, color: Option<i64>) -> String {
        let t = now_ms();
        let n = Note {
            uuid: uuid_v4(),
            kind: kind.into(),
            color: color.unwrap_or(self.settings.default_color),
            created: t,
            modified: t,
            modified_minor: t,
            ..Default::default()
        };
        let id = n.uuid.clone();
        self.notes.insert(id.clone(), n);
        self.bump(&id);
        self.save();
        id
    }

    /// Apply `f` to a note; if it changed anything, mark dirty and save.
    pub fn edit<F: FnOnce(&mut Note)>(&mut self, uuid: &str, major: bool, f: F) -> bool {
        let Some(n) = self.notes.get_mut(uuid) else { return false };
        let before = (n.title.clone(), n.content.clone(), n.state.clone(), n.kind.clone(), n.color);
        f(n);
        let after = (n.title.clone(), n.content.clone(), n.state.clone(), n.kind.clone(), n.color);
        if before == after {
            return false;
        }
        let t = now_ms();
        n.modified_minor = t;
        if major {
            n.modified = t;
        }
        self.bump(uuid);
        self.save();
        true
    }

    /// Local-only fields (sticky geometry) – not synced, no dirty flag.
    pub fn set_sticky(&mut self, uuid: &str, s: Option<Sticky>) {
        if let Some(n) = self.notes.get_mut(uuid) {
            if n.sticky != s {
                n.sticky = s;
                self.write_files();
            }
        }
    }

    pub fn delete_forever(&mut self, uuid: &str) {
        let Some(n) = self.notes.get(uuid) else { return };
        if n.revision == 0 {
            self.notes.remove(uuid);
            self.save();
            return;
        }
        self.edit(uuid, false, |n| {
            n.state = "deleted".into();
            n.title.clear();
            n.content.clear();
            n.sticky = None;
        });
    }

    pub fn empty_trash(&mut self) {
        let ids: Vec<String> = self.notes.values().filter(|n| n.state == "recyclebin").map(|n| n.uuid.clone()).collect();
        for id in ids {
            self.delete_forever(&id);
        }
    }

    // ------------------------------------------------ sync hooks
    pub fn dirty_notes(&self, limit: usize) -> Vec<Note> {
        let mut v: Vec<Note> = self.notes.values().filter(|n| n.dirty != 0).cloned().collect();
        v.sort_by_key(|n| n.dirty);
        v.truncate(limit);
        v
    }

    pub fn checkin_ok(&mut self, uuid: &str, revision: i64, sent_seq: u64) {
        let mut remove = false;
        if let Some(n) = self.notes.get_mut(uuid) {
            n.revision = revision;
            n.sync_error = false;
            if n.dirty == sent_seq {
                n.dirty = 0;
                remove = n.state == "deleted";
            }
        }
        if remove {
            self.notes.remove(uuid);
        }
    }

    pub fn checkin_rejected(&mut self, uuid: &str) {
        if let Some(n) = self.notes.get_mut(uuid) {
            n.dirty = 0;
            n.sync_error = true;
        }
    }

    fn replace_with_remote(&mut self, mut srv: Note) {
        if srv.state == "deleted" {
            self.notes.remove(&srv.uuid);
            return;
        }
        if let Some(old) = self.notes.get(&srv.uuid) {
            if srv.minor_only {
                srv.title = old.title.clone();
                srv.content = old.content.clone();
            }
            srv.sticky = old.sticky.clone();
        }
        srv.minor_only = false;
        srv.dirty = 0;
        self.notes.insert(srv.uuid.clone(), srv);
    }

    fn fork_local_copy(&mut self, local: &Note) {
        let mut cp = local.clone();
        cp.uuid = uuid_v4();
        cp.revision = 0;
        cp.title = format!("{} (conflict)", local.display_title());
        cp.sticky = None;
        let id = cp.uuid.clone();
        self.notes.insert(id.clone(), cp);
        self.bump(&id);
    }

    /// Server change. Returns true if applied.
    pub fn apply_remote(&mut self, srv: Note) -> bool {
        if let Some(local) = self.notes.get(&srv.uuid).cloned() {
            if local.dirty != 0 {
                if srv.revision <= local.revision {
                    return false; // echo of something we already have, keep local edit
                }
                let same = local.title == srv.title && local.content == srv.content;
                if !same && local.state != "deleted" && !srv.minor_only {
                    self.fork_local_copy(&local);
                }
            }
        }
        self.replace_with_remote(srv);
        true
    }

    pub fn resolve_conflict(&mut self, uuid: &str, srv: Note) {
        if let Some(local) = self.notes.get(uuid).cloned() {
            let same = local.title == srv.title && local.content == srv.content;
            if !same && local.state != "deleted" {
                self.fork_local_copy(&local);
            }
        }
        self.replace_with_remote(srv);
    }
}
