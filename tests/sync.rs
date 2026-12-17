//! End-to-end sync test against a fake ColorNote server that mimics the JSON-RPC shapes from the APK.
use grayscalenote::colornote::{decrypt, encrypt, Client};
use grayscalenote::store::{Nek, Store};
use grayscalenote::util::{hex_encode, random_bytes, uuid_v4, ZERO_TIME};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};

struct Srv {
    nek: Nek,
    head: i64,
    notes: HashMap<String, Value>,
    log: Vec<(i64, String)>,
}

impl Srv {
    fn checkout_since(&self, rev: i64, limit: usize) -> (i64, Vec<Value>) {
        let mut latest: HashMap<&String, i64> = HashMap::new();
        for (r, u) in &self.log {
            if *r > rev {
                latest.insert(u, *r);
            }
        }
        let mut pairs: Vec<(i64, &String)> = latest.into_iter().map(|(u, r)| (r, u)).collect();
        pairs.sort();
        let full = pairs.len() > limit;
        pairs.truncate(limit);
        let base = if full { pairs.last().unwrap().0 } else { self.head };
        (base, pairs.iter().map(|(r, u)| json!([r, [self.notes[*u].clone()]])).collect())
    }
    fn edit(&mut self, u: &str, content: &str) {
        let mut n = self.notes[u].clone();
        n["content"] = encrypt(&self.nek, content);
        self.head += 1;
        n["revision"] = json!(self.head);
        self.notes.insert(u.into(), n);
        self.log.push((self.head, u.into()));
    }
}

fn hdr_path_v2(h: &HashMap<String, String>) -> bool {
    h.get("x-path").map(|p| p.starts_with("/api/v2/jsonrpc/")).unwrap_or(false)
}

fn handle(s: &Arc<Mutex<Srv>>, method: &str, hdr: &HashMap<String, String>, p: Value) -> Value {
    let mut s = s.lock().unwrap();
    let account = json!({"id": 42, "nek": {"key128": s.nek.key128, "key256": s.nek.key256},
        "created": ZERO_TIME, "modified": ZERO_TIME, "repository_built": "2020-01-01 00:00:00.000",
        "identities": {"google": {"email": "test@gmail.com"}}, "notes_count": s.notes.len()});
    let device = json!({"created": ZERO_TIME, "last_synced": ZERO_TIME, "state": "active",
        "authentication": {"authority": "google"}, "token": {"access_token": "tok-123"}});
    match method {
        "login" => {
            assert!(p["device"]["id"].as_str().unwrap().len() == 40);
            assert_eq!(p["device"]["info"]["colornote_version"], grayscalenote::colornote::CN_VERSION);
            assert!(hdr_path_v2(hdr));
            json!({"result": {"account": account, "device": device}})
        }
        "sync" => {
            assert_eq!(hdr["x-colornote-token-v1"], "tok-123");
            assert_eq!(hdr["x-colornote-device-id"], p["device"]["id"].as_str().unwrap());
            assert_eq!(p["apiversion"], "1.1");
            assert_eq!(p["account_id"], 42);
            let mut ci = serde_json::Map::new();
            for rec in p["checkin"].as_array().unwrap() {
                let mut rec = rec.clone();
                let cid = rec["cid"].to_string();
                rec.as_object_mut().unwrap().remove("cid");
                decrypt(&s.nek, &rec["title"]).unwrap();
                decrypt(&s.nek, &rec["content"]).unwrap();
                assert!(rec["created"].as_str().unwrap().len() == 23);
                for k in ["state", "space", "type", "locked"] {
                    assert!(rec[k].is_i64(), "{} must be an integer in the 4.9 format: {}", k, rec[k]);
                }
                assert!(rec["ext"].is_string());
                let u = rec["uuid"].as_str().unwrap().to_string();
                if let Some(cur) = s.notes.get(&u) {
                    if cur["revision"] != rec["revision"] {
                        ci.insert(cid, json!([409, cur.clone()]));
                        continue;
                    }
                }
                s.head += 1;
                let h = s.head;
                rec["revision"] = json!(h);
                s.notes.insert(u.clone(), rec);
                s.log.push((h, u));
                ci.insert(cid, json!([200, h]));
            }
            let (base, co) = s.checkout_since(p["checkout"].as_i64().unwrap(), 3);
            json!({"result": {"BASE": base, "HEAD": s.head, "account": account, "device": device,
                              "checkin": ci, "checkout": co}})
        }
        _ => json!({"result": null}),
    }
}

fn serve(state: Arc<Mutex<Srv>>) -> String {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = format!("http://{}", l.local_addr().unwrap());
    std::thread::spawn(move || {
        for st in l.incoming() {
            let mut st = st.unwrap();
            let mut r = BufReader::new(st.try_clone().unwrap());
            let mut line = String::new();
            r.read_line(&mut line).unwrap();
            let path = line.split_whitespace().nth(1).unwrap_or("").to_string();
            let mut hdr = HashMap::new();
            loop {
                let mut h = String::new();
                r.read_line(&mut h).unwrap();
                let h = h.trim_end();
                if h.is_empty() {
                    break;
                }
                let (k, v) = h.split_once(':').unwrap();
                hdr.insert(k.trim().to_lowercase(), v.trim().to_string());
            }
            let len: usize = hdr.get("content-length").map(|v| v.parse().unwrap()).unwrap_or(0);
            let mut body = vec![0; len];
            r.read_exact(&mut body).unwrap();
            hdr.insert("x-path".into(), path.clone());
            let method = path.rsplit('/').next().unwrap().to_string();
            let mut resp = handle(&state, &method, &hdr, serde_json::from_slice(&body).unwrap());
            resp["id"] = json!(1);
            let out = resp.to_string();
            write!(st, "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}", out.len(), out).unwrap();
        }
    });
    addr
}

fn new_store(srv: &str) -> (Arc<Mutex<Store>>, Client) {
    let dir = std::env::temp_dir().join(format!("gsn-test-{}", uuid_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut st = Store::open(dir);
    std::env::set_var("GRAYSCALENOTE_SERVER", srv);
    let c = Client::new(&mut st.account);
    c.login(&mut st.account, "google", json!({"access_token": "x", "expires_in": 3600, "expires_at": ZERO_TIME}), false).unwrap();
    assert!(st.account.logged_in());
    (Arc::new(Mutex::new(st)), c)
}

#[test]
fn full_sync_roundtrip() {
    let nek = Nek { key128: hex_encode(&random_bytes(16)), key256: hex_encode(&random_bytes(32)) };
    let mut srv = Srv { nek: nek.clone(), head: 0, notes: HashMap::new(), log: vec![] };
    for i in 0..7 {
        let u = uuid_v4();
        srv.head += 1;
        let content = if i == 2 { "[ ] mleko\n[V] chleb".to_string() } else { format!("treść {}", i) };
        srv.notes.insert(u.clone(), json!({
            "uuid": u, "revision": srv.head, "space": 0, "state": 0, "type": if i == 2 {16} else {0}, "ext": "",
            "flags": 0, "folder": 0, "importance": 0, "color": i % 9 + 1,
            "created": "2025-05-01 10:00:00.000", "modified_minor": "2025-05-01 10:00:00.000",
            "version": 1, "reminder": null, "title": encrypt(&nek, &format!("Telefon {} zażółć", i)),
            "content": encrypt(&nek, &content), "locked": 0, "modified": "2025-05-01 10:00:00.000"}));
        let h = srv.head;
        srv.log.push((h, u));
    }
    let srv = Arc::new(Mutex::new(srv));
    let url = serve(srv.clone());

    let (a, ca) = new_store(&url);
    let st = ca.sync(&a, "manual").unwrap();
    {
        let s = a.lock().unwrap();
        assert_eq!(s.notes.len(), 7, "{:?}", st);
        assert_eq!(s.account.revision, 7);
        let l = s.notes.values().find(|n| n.kind == "list").unwrap();
        assert_eq!(l.content, "[ ] mleko\n[V] chleb");
        assert!(l.title.contains("zażółć"));
        assert_eq!(l.created, grayscalenote::util::cn_to_ms("2025-05-01 10:00:00.000"));
    }

    // local new + edit
    let (nid, lid) = {
        let mut s = a.lock().unwrap();
        let nid = s.new_note("text", Some(5));
        s.edit(&nid, true, |n| { n.title = "Z PC".into(); n.content = "hej".into(); });
        let lid = s.notes.values().find(|n| n.kind == "list").unwrap().uuid.clone();
        s.edit(&lid, true, |n| n.content = "[V] mleko\n[V] chleb".into());
        (nid, lid)
    };
    let st = ca.sync(&a, "manual").unwrap();
    assert_eq!(st.sent, 2);
    assert!(a.lock().unwrap().dirty_notes(10).is_empty());
    assert_eq!(decrypt(&nek, &srv.lock().unwrap().notes[&nid]["content"]).unwrap(), "hej");
    assert_eq!(decrypt(&nek, &srv.lock().unwrap().notes[&lid]["content"]).unwrap(), "[V] mleko\n[V] chleb");

    // second device
    let (b, cb) = new_store(&url);
    cb.sync(&b, "manual").unwrap();
    assert_eq!(b.lock().unwrap().notes.len(), 8);
    assert_eq!(b.lock().unwrap().notes[&nid].content, "hej");

    // phone edit is pulled
    srv.lock().unwrap().edit(&nid, "zmienione na telefonie");
    ca.sync(&a, "manual").unwrap();
    assert_eq!(a.lock().unwrap().notes[&nid].content, "zmienione na telefonie");

    // conflict: both sides edit -> both versions kept
    srv.lock().unwrap().edit(&nid, "telefon v2");
    a.lock().unwrap().edit(&nid, true, |n| n.content = "pc v2".into());
    let st = ca.sync(&a, "manual").unwrap();
    assert!(st.conflicts >= 1);
    let mut c: Vec<String> = a.lock().unwrap().notes.values().filter(|n| n.title.starts_with("Z PC")).map(|n| n.content.clone()).collect();
    c.sort();
    assert_eq!(c, vec!["pc v2".to_string(), "telefon v2".to_string()]);
    assert!(a.lock().unwrap().dirty_notes(10).is_empty());

    // archive maps to space=16, unarchive back to 0
    a.lock().unwrap().edit(&lid, false, |n| n.state = "archived".into());
    ca.sync(&a, "manual").unwrap();
    assert_eq!(srv.lock().unwrap().notes[&lid]["space"], 16);
    assert_eq!(srv.lock().unwrap().notes[&lid]["state"], 0);
    cb.sync(&b, "manual").unwrap();
    assert_eq!(b.lock().unwrap().notes[&lid].state, "archived");
    a.lock().unwrap().edit(&lid, false, |n| n.state = "normal".into());
    ca.sync(&a, "manual").unwrap();
    assert_eq!(srv.lock().unwrap().notes[&lid]["space"], 0);

    // trash + delete forever propagates to other device
    {
        let mut s = a.lock().unwrap();
        s.edit(&nid, false, |n| n.state = "recyclebin".into());
        s.delete_forever(&nid);
    }
    ca.sync(&a, "manual").unwrap();
    assert!(!a.lock().unwrap().notes.contains_key(&nid));
    assert_eq!(srv.lock().unwrap().notes[&nid]["state"], 32);
    cb.sync(&b, "manual").unwrap();
    assert!(!b.lock().unwrap().notes.contains_key(&nid));
}
