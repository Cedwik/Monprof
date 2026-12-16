//! Pont JNI : l'interface Kotlin appelle le cœur Rust (mêmes demandes que le site).
//! Le seul accès au réseau de l'appli est ici : la synchronisation avec le site MonProf, en HTTPS, par Tailscale.

use jni::objects::{JClass, JString};
use jni::sys::jstring;
use jni::JNIEnv;
use monprof_coeur::store::Data;
use serde_json::{json, Value};
use std::io::Read;
use std::path::Path;
use std::sync::Mutex;
use std::time::Duration;

const CORPS_MAX: usize = 300 * 1024;
const REPONSE_MAX: u64 = 6 * 1024 * 1024;
static DATA: Mutex<Option<Data>> = Mutex::new(None);

fn texte(env: &mut JNIEnv, s: &JString) -> String {
    env.get_string(s).map(|x| x.into()).unwrap_or_default()
}

fn now_ms() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}

fn donnees() -> std::sync::MutexGuard<'static, Option<Data>> {
    DATA.lock().unwrap_or_else(|p| p.into_inner())
}

fn repondre(methode: &str, url: &str, corps: &str) -> (u16, Value) {
    if corps.len() > CORPS_MAX {
        return (413, json!({ "erreur": "Envoi trop gros." }));
    }
    // la synchronisation ne passe pas par la page : elle a sa propre fonction, avec l'adresse et le code
    if url.starts_with("/api/synchro") {
        return (404, json!({ "erreur": "Adresse inconnue." }));
    }
    let (chemin, question) = url.split_once('?').unwrap_or((url, ""));
    match donnees().as_mut() {
        Some(d) => monprof_coeur::traiter(d, methode, chemin, question, corps.as_bytes(), now_ms()),
        None => (500, json!({ "erreur": "Les données de l'appli ne sont pas ouvertes." })),
    }
}

/// L'adresse du site, telle qu'on l'accepte : https, un nom Tailscale (…​.ts.net), un port éventuel, rien d'autre.
/// Renvoie l'adresse remise au propre (sans barre finale).
pub fn adresse_sure(saisie: &str) -> Result<String, String> {
    let s = saisie.trim().trim_end_matches('/');
    let reste = s.strip_prefix("https://").ok_or("L'adresse doit commencer par https:// (le site doit être en HTTPS par Tailscale).")?;
    let (hote, port) = match reste.split_once(':') {
        Some((h, p)) => (h, Some(p)),
        None => (reste, None),
    };
    let hote = hote.to_ascii_lowercase();
    let nom_ok = hote.len() <= 253 && hote.split('.').all(|l| !l.is_empty() && l.len() <= 63 && !l.starts_with('-') && !l.ends_with('-') && l.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-'));
    if !nom_ok || !hote.ends_with(".ts.net") || hote.split('.').count() < 4 {
        return Err("Seule une adresse Tailscale est acceptée, du genre https://zima.mon-reseau.ts.net:8443".into());
    }
    match port {
        None => Ok(format!("https://{hote}")),
        Some(p) => match p.parse::<u16>() {
            Ok(n) if n > 0 && p.len() <= 5 && p.bytes().all(|c| c.is_ascii_digit()) => Ok(format!("https://{hote}:{n}")),
            _ => Err("Le port de l'adresse est illisible.".into()),
        },
    }
}

/// Envoie l'état de l'appli au site, qui le fusionne avec le sien et renvoie l'état commun.
fn echanger(base: &str, code: &str, etat: &Value) -> Result<Value, String> {
    let agent = ureq::AgentBuilder::new().timeout(Duration::from_secs(25)).redirects(0).user_agent("monprof-appli").build();
    let rep = agent.post(&format!("{base}/api/synchro")).set("X-MonProf", "1").set("X-MonProf-Code", code).set("Content-Type", "application/json").send_string(&etat.to_string());
    let rep = match rep {
        Ok(r) => r,
        Err(ureq::Error::Status(401, _)) => return Err("Le site refuse ce code.".into()),
        Err(ureq::Error::Status(429, _)) => return Err("Trop d'essais avec un mauvais code. Réessayez dans 15 minutes.".into()),
        Err(ureq::Error::Status(n, _)) => return Err(format!("Le site a répondu par une erreur ({n}).")),
        Err(_) => return Err("Site injoignable. Tailscale est-il allumé sur le téléphone, et le site en HTTPS ?".into()),
    };
    let mut corps = Vec::new();
    rep.into_reader().take(REPONSE_MAX + 1).read_to_end(&mut corps).map_err(|_| "La réponse du site s'est interrompue.".to_string())?;
    if corps.len() as u64 > REPONSE_MAX {
        return Err("La réponse du site est trop grosse.".into());
    }
    serde_json::from_slice(&corps).map_err(|_| "La réponse du site est illisible.".to_string())
}

/// Synchronisation complète. `base` est déjà vérifiée (ou locale, dans les tests).
fn synchroniser_avec(base: &str, code: &str) -> Result<Value, String> {
    if code.trim().is_empty() {
        return Err("Le code du site n'est pas enregistré.".into());
    }
    let etat = donnees().as_ref().map(|d| d.etat_synchro()).ok_or("Les données de l'appli ne sont pas ouvertes.")?;
    // pas de verrou pendant l'échange : l'appli reste utilisable, et la fusion tient compte de ce qui a changé entre-temps
    let commun = echanger(base, code.trim(), &etat)?;
    donnees().as_mut().ok_or("Les données de l'appli ne sont pas ouvertes.")?.fusionner(&commun)
}

/// Ouvre (ou crée) le dossier des données, dans le stockage privé de l'appli.
#[no_mangle]
pub extern "system" fn Java_com_monprof_app_Coeur_ouvrir<'l>(mut env: JNIEnv<'l>, _c: JClass<'l>, dossier: JString<'l>) {
    let dossier = texte(&mut env, &dossier);
    let _ = std::panic::catch_unwind(|| {
        *donnees() = Some(Data::load(Path::new(&dossier)));
    });
}

/// Une demande de l'interface. Renvoie {"status": …, "body": …} en JSON.
#[no_mangle]
pub extern "system" fn Java_com_monprof_app_Coeur_appel<'l>(mut env: JNIEnv<'l>, _c: JClass<'l>, methode: JString<'l>, url: JString<'l>, corps: JString<'l>) -> jstring {
    let (m, u, c) = (texte(&mut env, &methode), texte(&mut env, &url), texte(&mut env, &corps));
    // une erreur imprévue ne doit pas fermer l'appli
    let (status, body) = std::panic::catch_unwind(|| repondre(&m, &u, &c)).unwrap_or_else(|_| (500, json!({ "erreur": "Erreur interne." })));
    let rep = json!({ "status": status, "body": body }).to_string();
    env.new_string(rep).map(|s| s.into_raw()).unwrap_or(std::ptr::null_mut())
}

/// Vérifie une adresse de site. Renvoie {"ok": true, "adresse": …} ou {"ok": false, "message": …}.
#[no_mangle]
pub extern "system" fn Java_com_monprof_app_Coeur_verifierAdresse<'l>(mut env: JNIEnv<'l>, _c: JClass<'l>, adresse: JString<'l>) -> jstring {
    let a = texte(&mut env, &adresse);
    let rep = match adresse_sure(&a) {
        Ok(a) => json!({ "ok": true, "adresse": a }),
        Err(m) => json!({ "ok": false, "message": m }),
    };
    env.new_string(rep.to_string()).map(|s| s.into_raw()).unwrap_or(std::ptr::null_mut())
}

/// Synchronise avec le site (appelé hors du fil de l'écran). Renvoie {"ok": …, "message": …} en JSON.
#[no_mangle]
pub extern "system" fn Java_com_monprof_app_Coeur_synchroniser<'l>(mut env: JNIEnv<'l>, _c: JClass<'l>, adresse: JString<'l>, code: JString<'l>) -> jstring {
    let (a, c) = (texte(&mut env, &adresse), texte(&mut env, &code));
    let res = std::panic::catch_unwind(|| adresse_sure(&a).and_then(|base| synchroniser_avec(&base, &c))).unwrap_or_else(|_| Err("Erreur interne.".into()));
    let rep = match res {
        Ok(v) => json!({ "ok": true, "recues": v["recues"], "retirees": v["retirees"], "lecons": v["lecons"] }),
        Err(m) => json!({ "ok": false, "message": m }),
    };
    env.new_string(rep.to_string()).map(|s| s.into_raw()).unwrap_or(std::ptr::null_mut())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adresses() {
        assert_eq!(adresse_sure(" https://Zima.Tail1234.ts.net:8443/ ").unwrap(), "https://zima.tail1234.ts.net:8443");
        assert_eq!(adresse_sure("https://zima.tail1234.ts.net").unwrap(), "https://zima.tail1234.ts.net");
        for mauvaise in [
            "http://zima.tail1234.ts.net:8443",          // en clair
            "https://192.168.1.10:8443",                 // pas un nom Tailscale
            "https://exemple.com",
            "https://ts.net", "https://x.ts.net",         // pas un appareil d'un réseau Tailscale
            "https://zima.tail1234.ts.net.exemple.com",  // ts.net au milieu
            "https://exemple.com/zima.tail1234.ts.net",
            "https://exemple.com#.tail1234.ts.net", "https://exemple.com?a.tail1234.ts.net",
            "https://user:mdp@zima.tail1234.ts.net",     // identifiants dans l'adresse
            "https://zima.tail1234.ts.net:8443/chemin",
            "https://zima.tail1234.ts.net:0", "https://zima.tail1234.ts.net:99999", "https://zima.tail1234.ts.net:+80",
            "https://zima..ts.net", "https://-a.b.ts.net", "https://zi ma.tail.ts.net", "", "zima.tail1234.ts.net",
        ] {
            assert!(adresse_sure(mauvaise).is_err(), "{mauvaise}");
        }
    }

    /// Échange réel contre un serveur MonProf lancé à part : MONPROF_TEST_URL=http://127.0.0.1:8490 MONPROF_TEST_CODE=…
    #[test]
    fn echange_reel() {
        let (Ok(url), Ok(code)) = (std::env::var("MONPROF_TEST_URL"), std::env::var("MONPROF_TEST_CODE")) else { return };
        let dir = std::env::temp_dir().join(format!("monprof-appli-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut d = Data::load(&dir);
        let bilan = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/exemple-bilan.json")).unwrap();
        d.ajouter(monprof_coeur::bilan::lire(&bilan).unwrap(), 42, 1000).unwrap();
        *donnees() = Some(d);
        assert_eq!(synchroniser_avec(&url, "mauvais-code-000").unwrap_err(), "Le site refuse ce code.");
        assert!(synchroniser_avec(&url, "  ").is_err());
        let r = synchroniser_avec(&url, &code).unwrap();
        assert!(r["lecons"].as_u64().unwrap() >= 1, "{r}");
        // la page ne peut pas lancer une synchronisation par le pont ordinaire
        assert_eq!(repondre("POST", "/api/synchro", "{}").0, 404);
        println!("échange réel : {r}");
    }
}
