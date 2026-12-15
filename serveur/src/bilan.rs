//! Lecture et vérification d'un bilan de leçon écrit par le prof (texte collé par l'utilisateur).
//! Rien de ce texte n'est utilisé sans être vérifié : types, longueurs, valeurs.

use crate::dates;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

pub const TEXTE_MAX: usize = 200 * 1024;
pub const TYPES: [&str; 5] = ["vocabulaire", "grammaire", "expression", "prononciation", "autre"];
pub const COMPETENCES: [&str; 5] = ["comprehension", "expression", "grammaire", "vocabulaire", "prononciation"];
const NIVEAUX: [&str; 6] = ["A1", "A2", "B1", "B2", "C1", "C2"];

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Item {
    #[serde(rename = "type")]
    pub genre: String,
    pub en: String,
    #[serde(default)]
    pub fr: String,
    #[serde(default)]
    pub exemple: String,
    #[serde(default)]
    pub note: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Point {
    pub sujet: String,
    #[serde(default)]
    pub detail: String,
    #[serde(default)]
    pub erreur: String,
    #[serde(default)]
    pub correction: String,
    #[serde(default = "deux")]
    pub gravite: u8,
}

fn deux() -> u8 {
    2
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Lecon {
    #[serde(default)]
    pub id: i64,
    pub date: String,
    #[serde(default)]
    pub duree: u32,
    #[serde(default)]
    pub niveau: String,
    pub theme: String,
    #[serde(default)]
    pub resume: String,
    #[serde(default)]
    pub appris: Vec<Item>,
    #[serde(default)]
    pub a_travailler: Vec<Point>,
    #[serde(default)]
    pub acquis: Vec<String>,
    #[serde(default)]
    pub notes: BTreeMap<String, u8>,
    #[serde(default)]
    pub ajout: i64,
}

/// Texte nettoyé : sans caractères de contrôle, espaces resserrés, longueur plafonnée.
pub fn propre(s: &str, max: usize) -> String {
    let mut out = String::new();
    let mut espace = false;
    for c in s.chars() {
        if c.is_whitespace() || c.is_control() {
            espace = !out.is_empty();
            continue;
        }
        // caractères invisibles ou qui retournent le sens de lecture
        if matches!(c, '\u{200B}'..='\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}' | '\u{FEFF}') {
            continue;
        }
        if espace {
            out.push(' ');
            espace = false;
        }
        out.push(c);
        if out.chars().count() >= max {
            break;
        }
    }
    out
}

fn champ(v: &Value, k: &str, max: usize) -> String {
    v.get(k).and_then(|x| x.as_str()).map(|s| propre(s, max)).unwrap_or_default()
}

/// Clé de rapprochement d'un sujet ou d'un mot d'une leçon à l'autre.
pub fn cle(s: &str) -> String {
    propre(s, 300).to_lowercase().trim_end_matches(['.', '!', '?', ':', ';', ',']).trim().replace('’', "'")
}

/// Trouve dans le texte collé le premier objet JSON qui porte « monprof ».
fn extraire(texte: &str) -> Option<Value> {
    let mut essais = 0;
    for (i, c) in texte.char_indices() {
        if c != '{' {
            continue;
        }
        essais += 1;
        if essais > 200 {
            break;
        }
        let mut flux = serde_json::Deserializer::from_str(&texte[i..]).into_iter::<Value>();
        if let Some(Ok(v)) = flux.next() {
            if v.is_object() && v.get("monprof").is_some() {
                return Some(v);
            }
        }
    }
    None
}

pub fn lire(texte: &str) -> Result<Lecon, String> {
    if texte.len() > TEXTE_MAX {
        return Err("Ce texte est trop long pour un bilan (200 Ko au plus).".into());
    }
    let v = extraire(texte).ok_or("Je ne trouve pas de bilan MonProf dans ce texte. Collez tout le bloc donné par le prof, de la première accolade à la dernière.")?;
    if v["monprof"].as_i64() != Some(1) {
        return Err("Ce bilan est d'un format que cette version ne connaît pas.".into());
    }
    let date = champ(&v, "date", 10);
    if dates::parse(&date).is_none() {
        return Err("La date du bilan est absente ou illisible (attendu : AAAA-MM-JJ).".into());
    }
    let duree = v.get("duree_min").or_else(|| v.get("duree")).and_then(|x| x.as_f64()).filter(|d| (0.0..=600.0).contains(d)).map(|d| d.round() as u32).unwrap_or(0);
    let niveau = champ(&v, "niveau", 2).to_uppercase();
    let niveau = if NIVEAUX.contains(&niveau.as_str()) { niveau } else { String::new() };
    let mut theme = champ(&v, "theme", 120);
    if theme.is_empty() {
        theme = "Leçon".into();
    }

    let mut appris = Vec::new();
    for it in v.get("appris").and_then(|x| x.as_array()).map(|a| a.as_slice()).unwrap_or(&[]).iter().take(300) {
        let en = champ(it, "en", 300);
        if en.is_empty() {
            continue;
        }
        let g = champ(it, "type", 20).to_lowercase().replace('é', "e");
        let genre = if TYPES.contains(&g.as_str()) { g } else { "autre".into() };
        appris.push(Item { genre, en, fr: champ(it, "fr", 300), exemple: champ(it, "exemple", 500), note: champ(it, "note", 500) });
    }

    let mut a_travailler = Vec::new();
    for p in v.get("a_travailler").and_then(|x| x.as_array()).map(|a| a.as_slice()).unwrap_or(&[]).iter().take(60) {
        let sujet = champ(p, "sujet", 160);
        if sujet.is_empty() {
            continue;
        }
        let gravite = p.get("gravite").and_then(|x| x.as_f64()).map(|g| g.round().clamp(1.0, 3.0) as u8).unwrap_or(2);
        a_travailler.push(Point { sujet, detail: champ(p, "detail", 800), erreur: champ(p, "erreur", 300), correction: champ(p, "correction", 300), gravite });
    }

    let acquis: Vec<String> = v
        .get("acquis")
        .and_then(|x| x.as_array())
        .map(|a| a.iter().take(60).filter_map(|s| s.as_str()).map(|s| propre(s, 160)).filter(|s| !s.is_empty()).collect())
        .unwrap_or_default();

    let mut notes = BTreeMap::new();
    if let Some(o) = v.get("notes").and_then(|x| x.as_object()) {
        for k in COMPETENCES {
            if let Some(n) = o.get(k).and_then(|x| x.as_f64()).filter(|n| (0.0..=5.0).contains(n)) {
                notes.insert(k.to_string(), n.round() as u8);
            }
        }
    }

    let resume = champ(&v, "resume", 2000);
    if appris.is_empty() && a_travailler.is_empty() && resume.is_empty() {
        return Err("Ce bilan est vide : ni résumé, ni point appris, ni point à travailler.".into());
    }
    Ok(Lecon { id: 0, date, duree, niveau, theme, resume, appris, a_travailler, acquis, notes, ajout: 0 })
}

#[cfg(test)]
mod tests {
    use super::*;

    const BON: &str = r#"Voici ton bilan :
```json
{"monprof":1,"date":"2026-12-15","duree_min":35,"niveau":"a2","theme":"Au restaurant",
 "resume":"Commander un plat.","appris":[{"type":"Vocabulaire","en":"the bill","fr":"l'addition","exemple":"Can I have the bill?"},
 {"type":"truc","en":"  starter  "},{"type":"grammaire","en":""}],
 "a_travailler":[{"sujet":"Present perfect","erreur":"I have went","correction":"I have gone","gravite":9},{"detail":"sans sujet"}],
 "acquis":["Les nombres", 4],"notes":{"grammaire":2.6,"vocabulaire":4,"triche":5,"expression":12}}
```
À demain {ceci n'est pas du json}"#;

    #[test]
    fn bilan_lu_et_nettoye() {
        let l = lire(BON).unwrap();
        assert_eq!((l.date.as_str(), l.duree, l.niveau.as_str(), l.theme.as_str()), ("2026-12-15", 35, "A2", "Au restaurant"));
        assert_eq!(l.appris.len(), 2);
        assert_eq!((l.appris[0].genre.as_str(), l.appris[1].genre.as_str(), l.appris[1].en.as_str()), ("vocabulaire", "autre", "starter"));
        assert_eq!(l.a_travailler.len(), 1);
        assert_eq!(l.a_travailler[0].gravite, 3);
        assert_eq!(l.acquis, vec!["Les nombres"]);
        assert_eq!(l.notes.get("grammaire"), Some(&3));
        assert_eq!(l.notes.len(), 2); // « triche » inconnue, « expression » hors bornes
    }

    #[test]
    fn refus() {
        assert!(lire("bonjour").is_err());
        assert!(lire(r#"{"date":"2026-12-15","resume":"x"}"#).is_err()); // pas de marque monprof
        assert!(lire(r#"{"monprof":2,"date":"2026-12-15","resume":"x"}"#).is_err());
        assert!(lire(r#"{"monprof":1,"date":"15/12/2026","resume":"x"}"#).is_err());
        assert!(lire(r#"{"monprof":1,"date":"2026-12-15"}"#).is_err()); // vide
        assert!(lire(&"{".repeat(TEXTE_MAX + 1)).is_err());
        assert!(lire(&"{".repeat(5000)).is_err()); // ne tourne pas indéfiniment
    }

    #[test]
    fn types_inattendus_sans_plantage() {
        let l = lire(r#"{"monprof":1,"date":"2026-12-15","resume":"ok","appris":"non","a_travailler":{"a":1},"acquis":3,"notes":[1],"duree_min":"long","theme":7}"#).unwrap();
        assert!(l.appris.is_empty() && l.a_travailler.is_empty() && l.acquis.is_empty() && l.notes.is_empty());
        assert_eq!((l.duree, l.theme.as_str()), (0, "Leçon"));
    }

    #[test]
    fn nettoyage() {
        assert_eq!(propre("  a\u{0}\n\tb\u{202E}c  ", 50), "a bc");
        assert_eq!(propre("abcdef", 3), "abc");
        assert_eq!(cle("  Present   PERFECT. "), "present perfect");
    }
}
