//! Cœur de MonProf : lecture des bilans, points à bosser, révisions, évolution.
//! Le serveur du site et l'appli Android passent tous deux par `traiter`.

pub mod bilan;
pub mod dates;
pub mod store;
pub mod voix;

use serde_json::{json, Value};
use std::sync::atomic::{AtomicI64, Ordering};
use store::Data;

static SEQ: AtomicI64 = AtomicI64::new(0);

pub type Rep = (u16, Value);

fn err(status: u16, msg: &str) -> Rep {
    (status, json!({ "erreur": msg }))
}

fn param(query: &str, k: &str) -> String {
    query.split('&').find_map(|kv| kv.strip_prefix(k).and_then(|v| v.strip_prefix('='))).unwrap_or("").to_string()
}

fn field(v: &Value, k: &str) -> String {
    v.get(k).and_then(|x| x.as_str()).unwrap_or("").to_string()
}

fn jour(s: &str) -> Result<String, Rep> {
    dates::parse(s).map(|_| s.to_string()).ok_or_else(|| err(400, "Jour illisible."))
}

/// Une demande du site ou de l'appli (déjà identifiée) : renvoie le code et la réponse.
pub fn traiter(d: &mut Data, method: &str, path: &str, query: &str, body: &[u8], now_ms: i64) -> Rep {
    faire(d, method, path, query, body, now_ms).unwrap_or_else(|e| e)
}

fn faire(d: &mut Data, method: &str, path: &str, query: &str, body: &[u8], now: i64) -> Result<Rep, Rep> {
    let v: Value = if body.is_empty() { json!({}) } else { serde_json::from_slice(body).map_err(|_| err(400, "Données illisibles."))? };
    let ok = |v: Value| (200u16, v);
    Ok(match (method, path) {
        ("GET", "/api/tout") => ok(d.tout(&jour(&param(query, "jour"))?)),
        // Bilan reçu : lu, vérifié, montré ; enregistré seulement si « enregistrer » est vrai.
        ("POST", "/api/bilans") => {
            let mut l = bilan::lire(&field(&v, "texte")).map_err(|m| err(400, &m))?;
            if v["enregistrer"] != true {
                let existe = d.lecons.iter().any(|x| x.meme_seance(&l));
                return Ok(ok(json!({ "lecon": l, "existe": existe })));
            }
            let (id, remplace) = d.ajouter(l.clone(), now * 1000 + SEQ.fetch_add(1, Ordering::Relaxed) % 1000, now).map_err(|m| err(500, &m))?;
            l.id = id;
            ok(json!({ "lecon": l, "remplacee": remplace }))
        }
        ("DELETE", p) if p.starts_with("/api/lecon/") => {
            let id: i64 = p[11..].parse().map_err(|_| err(404, "Séance introuvable."))?;
            if !d.supprimer(id, now).map_err(|m| err(500, &m))? {
                return Err(err(404, "Séance introuvable."));
            }
            ok(json!({ "ok": true }))
        }
        ("PUT", "/api/point") => {
            let acquis = v["acquis"].as_bool().ok_or_else(|| err(400, "Réponse attendue : oui ou non."))?;
            d.choisir(&field(&v, "cle"), acquis, &jour(&field(&v, "jour"))?, now).map_err(|m| err(404, &m))?;
            ok(json!({ "ok": true }))
        }
        // Le téléphone envoie son état ; le site le fusionne et renvoie l'état commun.
        ("POST", "/api/synchro") => {
            d.fusionner(&v).map_err(|m| err(400, &m))?;
            ok(d.etat_synchro())
        }
        ("PUT", "/api/profil") => {
            let texte = |k: &str| match v.get(k) {
                None => Ok(None),
                Some(x) => x.as_str().map(Some).ok_or_else(|| err(400, "Données illisibles.")),
            };
            d.regler_profil(texte("nom")?, texte("photo")?, now).map_err(|m| err(400, &m))?;
            ok(json!({ "profil": d.profil }))
        }
        ("GET", "/api/revision") => ok(d.a_revoir(&jour(&param(query, "jour"))?, 20)),
        ("POST", "/api/revision") => {
            let bon = v["ok"].as_bool().ok_or_else(|| err(400, "Réponse attendue : oui ou non."))?;
            ok(d.repondre(&field(&v, "cle"), bon, &jour(&field(&v, "jour"))?, now).map_err(|m| err(404, &m))?)
        }
        // Toutes les cartes, pour s'entraîner à répéter (sans toucher au calendrier des révisions).
        ("GET", "/api/cartes") => ok(d.toutes_cartes()),
        ("POST", "/api/comparer") => {
            let entendus: Vec<String> = v["entendus"].as_array().map(|a| a.iter().filter_map(|x| x.as_str()).map(|s| s.to_string()).collect()).unwrap_or_default();
            ok(voix::comparer(&field(&v, "attendu"), &entendus).map_err(|m| err(400, &m))?)
        }
        _ => err(404, "Adresse inconnue."),
    })
}
