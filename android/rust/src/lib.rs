//! Pont JNI : l'interface Kotlin appelle le cœur Rust (mêmes demandes que le site, sans réseau).

use jni::objects::{JClass, JString};
use jni::sys::jstring;
use jni::JNIEnv;
use monprof_coeur::store::Data;
use serde_json::{json, Value};
use std::path::Path;
use std::sync::Mutex;

const CORPS_MAX: usize = 300 * 1024;
static DATA: Mutex<Option<Data>> = Mutex::new(None);

fn texte(env: &mut JNIEnv, s: &JString) -> String {
    env.get_string(s).map(|x| x.into()).unwrap_or_default()
}

fn now_ms() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}

fn repondre(methode: &str, url: &str, corps: &str) -> (u16, Value) {
    if corps.len() > CORPS_MAX {
        return (413, json!({ "erreur": "Envoi trop gros." }));
    }
    let (chemin, question) = url.split_once('?').unwrap_or((url, ""));
    let mut g = DATA.lock().unwrap_or_else(|p| p.into_inner());
    match g.as_mut() {
        Some(d) => monprof_coeur::traiter(d, methode, chemin, question, corps.as_bytes(), now_ms()),
        None => (500, json!({ "erreur": "Les données de l'appli ne sont pas ouvertes." })),
    }
}

/// Ouvre (ou crée) le dossier des données, dans le stockage privé de l'appli.
#[no_mangle]
pub extern "system" fn Java_com_monprof_app_Coeur_ouvrir<'l>(mut env: JNIEnv<'l>, _c: JClass<'l>, dossier: JString<'l>) {
    let dossier = texte(&mut env, &dossier);
    let _ = std::panic::catch_unwind(|| {
        *DATA.lock().unwrap_or_else(|p| p.into_inner()) = Some(Data::load(Path::new(&dossier)));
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
