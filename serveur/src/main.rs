//! MonProf : serveur du site (à installer sur le Zima, joint par Tailscale).
//!
//! Variables d'environnement :
//! - MONPROF_CODE (obligatoire, 8 caractères au moins) : code d'accès du site.
//! - MONPROF_DATA (défaut /data), MONPROF_WEB (défaut /app/web), MONPROF_PORT (défaut 8490).
//! - MP_BUILD, MP_DATE : numéro de construction et date (fournis par GitHub Actions).

mod bilan;
mod dates;
mod store;

use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::io::Read;
use std::net::IpAddr;
use std::path::PathBuf;
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use store::Data;

const SESSION_DAYS: i64 = 180;
const MAX_TRIES: u32 = 5;
const LOCK_MINUTES: u64 = 15;
const COOKIE: &str = "mp_session";
const BODY_MAX: u64 = 300 * 1024;
static SEQ: AtomicI64 = AtomicI64::new(0);

struct Resp {
    status: u16,
    ctype: &'static str,
    body: Vec<u8>,
    extra: Vec<(String, String)>,
}

impl Resp {
    fn ok(v: Value) -> Resp {
        Resp { status: 200, ctype: "application/json; charset=utf-8", body: serde_json::to_vec(&v).unwrap_or_default(), extra: vec![] }
    }
    fn err(status: u16, msg: &str) -> Resp {
        Resp { status, ..Resp::ok(json!({ "erreur": msg })) }
    }
}

struct Version {
    build: i64,
    date: String,
    next: AtomicI64,
}

/// Session : date de création et empreinte courte du code en vigueur (changer le code ferme les sessions).
#[derive(Clone, serde::Serialize, serde::Deserialize)]
struct Session {
    c: i64,
    k: String,
}

struct App {
    code_hash: [u8; 32],
    code_fp: String,
    data: Mutex<Data>,
    web: PathBuf,
    sessions: Mutex<HashMap<String, Session>>, // empreinte SHA-256 du jeton → session
    tries: Mutex<HashMap<IpAddr, (u32, Instant)>>,
    version: Version,
}

fn now_ms() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}

fn sha(b: &[u8]) -> [u8; 32] {
    Sha256::digest(b).into()
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// Comparaison en temps constant (les deux côtés sont des empreintes de même longueur).
fn same(a: &[u8; 32], b: &[u8; 32]) -> bool {
    a.iter().zip(b.iter()).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|p| p.into_inner())
}

impl App {
    fn save_sessions(&self, s: &HashMap<String, Session>) {
        if let Ok(b) = serde_json::to_vec(s) {
            let p = lock(&self.data).dir().join("sessions.json");
            let _ = store::write_atomic(&p, &b);
        }
    }

    fn new_session(&self) -> String {
        let mut raw = [0u8; 32];
        getrandom::getrandom(&mut raw).expect("générateur aléatoire indisponible");
        let token = hex(&raw);
        let mut s = lock(&self.sessions);
        let now = now_ms();
        s.retain(|_, t| now - t.c < SESSION_DAYS * 86_400_000 && t.k == self.code_fp);
        s.insert(hex(&sha(token.as_bytes())), Session { c: now, k: self.code_fp.clone() });
        self.save_sessions(&s);
        token
    }

    fn connecte(&self, token: &str) -> bool {
        if token.len() != 64 {
            return false;
        }
        lock(&self.sessions).get(&hex(&sha(token.as_bytes()))).is_some_and(|t| now_ms() - t.c < SESSION_DAYS * 86_400_000 && t.k == self.code_fp)
    }

    fn end_session(&self, token: &str) {
        let mut s = lock(&self.sessions);
        s.remove(&hex(&sha(token.as_bytes())));
        self.save_sessions(&s);
    }

    fn locked_out(&self, ip: IpAddr) -> bool {
        let mut t = lock(&self.tries);
        if let Some((n, since)) = t.get(&ip).copied() {
            if since.elapsed() > Duration::from_secs(LOCK_MINUTES * 60) {
                t.remove(&ip);
                return false;
            }
            return n >= MAX_TRIES;
        }
        false
    }

    fn failed(&self, ip: IpAddr) {
        let mut t = lock(&self.tries);
        if t.len() > 10_000 {
            t.retain(|_, v| v.1.elapsed() < Duration::from_secs(LOCK_MINUTES * 60));
        }
        let e = t.entry(ip).or_insert((0, Instant::now()));
        e.0 += 1;
        e.1 = Instant::now();
    }
}

fn header<'a>(rq: &'a tiny_http::Request, name: &str) -> Option<&'a str> {
    rq.headers().iter().find(|h| h.field.as_str().as_str().eq_ignore_ascii_case(name)).map(|h| h.value.as_str())
}

fn cookie(rq: &tiny_http::Request, name: &str) -> Option<String> {
    header(rq, "Cookie")?.split(';').find_map(|c| {
        let (k, v) = c.trim().split_once('=')?;
        (k == name).then(|| v.to_string())
    })
}

fn send(rq: tiny_http::Request, mut r: Resp) {
    let h = [
        ("Content-Security-Policy", "default-src 'self'; img-src 'self' data:; style-src 'self'; script-src 'self'; connect-src 'self'; object-src 'none'; base-uri 'none'; frame-ancestors 'none'; form-action 'self'"),
        ("X-Content-Type-Options", "nosniff"),
        ("Referrer-Policy", "no-referrer"),
        ("X-Frame-Options", "DENY"),
        ("Permissions-Policy", "camera=(), geolocation=(), microphone=()"),
        ("Cross-Origin-Opener-Policy", "same-origin"),
        ("Cross-Origin-Resource-Policy", "same-origin"),
    ];
    for (k, v) in h {
        r.extra.push((k.into(), v.into()));
    }
    if !r.extra.iter().any(|(k, _)| k == "Cache-Control") {
        r.extra.push(("Cache-Control".into(), "no-store".into()));
    }
    let mut resp = tiny_http::Response::from_data(r.body).with_status_code(r.status);
    if let Ok(h) = tiny_http::Header::from_bytes("Content-Type", r.ctype) {
        resp.add_header(h);
    }
    for (k, v) in r.extra {
        if let Ok(h) = tiny_http::Header::from_bytes(k.as_bytes(), v.as_bytes()) {
            resp.add_header(h);
        }
    }
    let _ = rq.respond(resp);
}

fn content_type(name: &str) -> &'static str {
    match name.rsplit('.').next().unwrap_or("") {
        "html" => "text/html; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "js" => "text/javascript; charset=utf-8",
        "txt" => "text/plain; charset=utf-8",
        "webmanifest" => "application/manifest+json",
        "png" => "image/png",
        _ => "application/octet-stream",
    }
}

fn safe_name(n: &str) -> bool {
    !n.is_empty() && n.len() <= 80 && !n.starts_with('.') && n.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-' || c == '_')
}

fn html_attr(s: &str) -> String {
    s.chars().filter(|c| c.is_ascii_alphanumeric() || ".:-T Z".contains(*c)).collect()
}

fn static_file(app: &App, name: &str) -> Resp {
    if !safe_name(name) {
        return Resp::err(404, "Introuvable.");
    }
    let Ok(mut body) = std::fs::read(app.web.join(name)) else { return Resp::err(404, "Introuvable.") };
    if name == "index.html" {
        let v = &app.version;
        let ver = if v.build > 0 { v.build.to_string() } else { "dev".into() };
        body = String::from_utf8_lossy(&body).replace("__V__", &ver).replace("__MAJ__", &html_attr(&v.date)).into_bytes();
    }
    let mut r = Resp { status: 200, ctype: content_type(name), body, extra: vec![] };
    if name != "index.html" {
        r.extra.push(("Cache-Control".into(), "public, max-age=3600".into()));
    }
    r
}

fn param(query: &str, k: &str) -> String {
    query.split('&').find_map(|kv| kv.strip_prefix(k).and_then(|v| v.strip_prefix('='))).unwrap_or("").to_string()
}

fn field(v: &Value, k: &str) -> String {
    v.get(k).and_then(|x| x.as_str()).unwrap_or("").to_string()
}

fn jour(s: &str) -> Result<String, Resp> {
    dates::parse(s).map(|_| s.to_string()).ok_or_else(|| Resp::err(400, "Jour illisible."))
}

fn api(app: &App, method: &str, path: &str, query: &str, body: &[u8]) -> Result<Resp, Resp> {
    let v: Value = if body.is_empty() { json!({}) } else { serde_json::from_slice(body).map_err(|_| Resp::err(400, "Données illisibles."))? };
    let mut d = lock(&app.data);
    let e400 = |m: String| Resp::err(400, &m);
    Ok(match (method, path) {
        ("GET", "/api/tout") => Resp::ok(d.tout(&jour(&param(query, "jour"))?)),
        // Bilan collé : lu, vérifié, montré ; enregistré seulement si « enregistrer » est vrai.
        ("POST", "/api/bilans") => {
            let mut l = bilan::lire(&field(&v, "texte")).map_err(e400)?;
            if v["enregistrer"] != true {
                let existe = d.lecons.iter().any(|x| x.date == l.date && bilan::cle(&x.theme) == bilan::cle(&l.theme));
                return Ok(Resp::ok(json!({ "lecon": l, "existe": existe })));
            }
            let now = now_ms();
            let (id, remplace) = d.ajouter(l.clone(), now * 1000 + SEQ.fetch_add(1, Ordering::Relaxed) % 1000, now).map_err(|m| Resp::err(500, &m))?;
            l.id = id;
            Resp::ok(json!({ "lecon": l, "remplacee": remplace }))
        }
        ("DELETE", p) if p.starts_with("/api/lecon/") => {
            let id: i64 = p[11..].parse().map_err(|_| Resp::err(404, "Leçon introuvable."))?;
            if !d.supprimer(id).map_err(|m| Resp::err(500, &m))? {
                return Err(Resp::err(404, "Leçon introuvable."));
            }
            Resp::ok(json!({ "ok": true }))
        }
        ("PUT", "/api/point") => {
            let acquis = v["acquis"].as_bool().ok_or_else(|| Resp::err(400, "Réponse attendue : oui ou non."))?;
            d.choisir(&field(&v, "cle"), acquis, &jour(&field(&v, "jour"))?).map_err(|m| Resp::err(404, &m))?;
            Resp::ok(json!({ "ok": true }))
        }
        ("GET", "/api/revision") => Resp::ok(d.a_revoir(&jour(&param(query, "jour"))?, 20)),
        ("POST", "/api/revision") => {
            let ok = v["ok"].as_bool().ok_or_else(|| Resp::err(400, "Réponse attendue : oui ou non."))?;
            Resp::ok(d.repondre(&field(&v, "cle"), ok, &jour(&field(&v, "jour"))?).map_err(|m| Resp::err(404, &m))?)
        }
        _ => Resp::err(404, "Adresse inconnue."),
    })
}

fn serve(app: &App, mut rq: tiny_http::Request) {
    let method = rq.method().as_str().to_string();
    let full = rq.url().to_string();
    let (path, query) = full.split_once('?').unwrap_or((&full, ""));
    let (path, query) = (path.to_string(), query.to_string());
    let ip = rq.remote_addr().map(|a| a.ip()).unwrap_or(IpAddr::from([0, 0, 0, 0]));
    let token = cookie(&rq, COOKIE).unwrap_or_default();

    // Fichiers du site (sans données)
    if method == "GET" && !path.starts_with("/api/") {
        let name = if path == "/" { "index.html" } else { path.trim_start_matches('/') };
        return send(rq, static_file(app, name));
    }

    // Lecture du corps, plafonnée
    if rq.body_length().is_some_and(|l| l as u64 > BODY_MAX) {
        return send(rq, Resp::err(413, "Envoi trop gros."));
    }
    let mut body = Vec::new();
    if rq.as_reader().take(BODY_MAX + 1).read_to_end(&mut body).is_err() || body.len() as u64 > BODY_MAX {
        return send(rq, Resp::err(413, "Envoi trop gros."));
    }
    // Protection contre les requêtes venues d'un autre site : un en-tête que seul notre script envoie.
    if method != "GET" && header(&rq, "X-MonProf").is_none() {
        return send(rq, Resp::err(403, "Requête refusée."));
    }
    let connecte = app.connecte(&token);
    let efface = format!("{COOKIE}=; Path=/; HttpOnly; SameSite=Strict; Max-Age=0");

    match (method.as_str(), path.as_str()) {
        ("GET", "/api/etat") => {
            let v = &app.version;
            return send(rq, Resp::ok(json!({ "connecte": connecte, "version": v.build, "maj": v.date, "suivante": v.next.load(Ordering::Relaxed) })));
        }
        ("POST", "/api/connexion") => {
            if app.locked_out(ip) {
                return send(rq, Resp::err(429, "Trop d'essais. Réessayez dans 15 minutes."));
            }
            let v = serde_json::from_slice::<Value>(&body).unwrap_or(json!({}));
            if !same(&sha(field(&v, "code").trim().as_bytes()), &app.code_hash) {
                app.failed(ip);
                std::thread::sleep(Duration::from_millis(600));
                return send(rq, Resp::err(401, "Code incorrect."));
            }
            lock(&app.tries).remove(&ip);
            let t = app.new_session();
            let mut r = Resp::ok(json!({ "ok": true }));
            r.extra.push(("Set-Cookie".into(), format!("{COOKIE}={t}; Path=/; HttpOnly; SameSite=Strict; Max-Age={}", SESSION_DAYS * 86400)));
            return send(rq, r);
        }
        ("POST", "/api/deconnexion") => {
            app.end_session(&token);
            let mut r = Resp::ok(json!({ "ok": true }));
            r.extra.push(("Set-Cookie".into(), efface));
            return send(rq, r);
        }
        _ => {}
    }
    if !connecte {
        return send(rq, Resp::err(401, "Connexion nécessaire."));
    }
    send(rq, api(app, &method, &path, &query, &body).unwrap_or_else(|e| e));
}

/// Version suivante : dernier numéro de construction sur GitHub Actions (dépôt public), toutes les 5 minutes.
fn watch_github(app: Arc<App>) {
    if app.version.build <= 0 {
        return;
    }
    std::thread::spawn(move || {
        let agent = ureq::AgentBuilder::new().timeout(Duration::from_secs(10)).user_agent("monprof-serveur").build();
        loop {
            let url = "https://api.github.com/repos/Cedwik/Monprof/actions/workflows/publier.yml/runs?branch=main&per_page=5";
            let next = agent
                .get(url)
                .set("Accept", "application/vnd.github+json")
                .call()
                .ok()
                .and_then(|r| r.into_string().ok())
                .and_then(|t| serde_json::from_str::<Value>(&t).ok())
                .and_then(|v| v["workflow_runs"].as_array()?.iter().filter(|r| r["conclusion"].is_null() || r["conclusion"] == "success").filter_map(|r| r["run_number"].as_i64()).max())
                .unwrap_or(0);
            app.version.next.store(next, Ordering::Relaxed);
            std::thread::sleep(Duration::from_secs(300));
        }
    });
}

fn main() {
    let code = std::env::var("MONPROF_CODE").unwrap_or_default();
    let code = code.trim();
    if code.chars().count() < 8 || code.eq_ignore_ascii_case("changez-moi") {
        eprintln!("MONPROF_CODE manquant, trop court (8 caractères au moins) ou laissé à « CHANGEZ-MOI ». Arrêt.");
        std::process::exit(2);
    }
    let data_dir = PathBuf::from(std::env::var("MONPROF_DATA").unwrap_or_else(|_| "/data".into()));
    let web = PathBuf::from(std::env::var("MONPROF_WEB").unwrap_or_else(|_| "/app/web".into()));
    let port: u16 = std::env::var("MONPROF_PORT").ok().and_then(|p| p.parse().ok()).unwrap_or(8490);
    let data = Data::load(&data_dir);
    let sessions = std::fs::read(data_dir.join("sessions.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    let app = Arc::new(App {
        code_hash: sha(code.as_bytes()),
        code_fp: hex(&sha(&sha(code.as_bytes())))[..16].to_string(),
        data: Mutex::new(data),
        web,
        sessions: Mutex::new(sessions),
        tries: Mutex::new(HashMap::new()),
        version: Version {
            build: std::env::var("MP_BUILD").ok().and_then(|v| v.parse().ok()).unwrap_or(0),
            date: std::env::var("MP_DATE").unwrap_or_default(),
            next: AtomicI64::new(0),
        },
    });
    watch_github(app.clone());
    let server = Arc::new(tiny_http::Server::http(("0.0.0.0", port)).expect("port indisponible"));
    println!("MonProf : site sur le port {port}, données dans {}", data_dir.display());
    let mut workers = Vec::new();
    for _ in 0..4 {
        let (s, a) = (server.clone(), app.clone());
        workers.push(std::thread::spawn(move || {
            while let Ok(rq) = s.recv() {
                // une erreur imprévue sur une requête ne doit pas arrêter le serveur
                if std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| serve(&a, rq))).is_err() {
                    eprintln!("Requête interrompue par une erreur interne.");
                }
            }
        }));
    }
    for w in workers {
        let _ = w.join();
    }
}
