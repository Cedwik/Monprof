//! Lecture et vérification d'un bilan de séance écrit par le prof (format « monprof-bilan », version 1).
//! Rien de ce texte n'est utilisé sans être vérifié : types, longueurs, valeurs.

use crate::dates;
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub const TEXTE_MAX: usize = 200 * 1024;
const NIVEAUX: [&str; 6] = ["A1", "A2", "B1", "B2", "C1", "C2"];
const GENRES: [&str; 5] = ["expression", "vocabulaire", "grammaire", "prononciation", "autre"];

/// Un point appris. Mot ou expression : « en » et « fr ». Règle de grammaire : « fr » (la règle) et « exemple ».
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Item {
    #[serde(rename = "type")]
    pub genre: String,
    #[serde(default)]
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
    pub constat: String,
    #[serde(default)]
    pub conseil: String,
    /// 1 = le plus important
    #[serde(default = "neuf")]
    pub priorite: u8,
}

fn neuf() -> u8 {
    9
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Phrase {
    pub fr: String,
    pub en: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
pub struct Prochaine {
    #[serde(default)]
    pub ouverture: String,
    #[serde(default)]
    pub objectifs: Vec<String>,
    #[serde(default)]
    pub rythme: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Lecon {
    #[serde(default)]
    pub id: i64,
    pub date: String,
    #[serde(default)]
    pub numero: u32,
    #[serde(default)]
    pub mode: String,
    #[serde(default)]
    pub genre: String,
    #[serde(default)]
    pub themes: Vec<String>,
    #[serde(default)]
    pub niveau: String,
    #[serde(default)]
    pub commentaire: String,
    #[serde(default)]
    pub forts: Vec<String>,
    #[serde(default)]
    pub progres: Vec<String>,
    #[serde(default)]
    pub appris: Vec<Item>,
    #[serde(default)]
    pub a_bosser: Vec<Point>,
    #[serde(default)]
    pub revisions: Vec<Phrase>,
    #[serde(default)]
    pub prochaine: Prochaine,
    #[serde(default)]
    pub ajout: i64,
}

impl Lecon {
    /// Identité d'une séance, la même sur le téléphone et sur le site.
    pub fn cle_seance(&self) -> String {
        format!("{}|{}|{}", self.date, self.numero, if self.numero > 0 { String::new() } else { cle(&self.themes.join("|")) })
    }

    /// Une séance reçue d'un autre appareil : mêmes vérifications que pour un bilan (date, longueurs, valeurs).
    pub fn assainie(self) -> Option<Lecon> {
        dates::parse(&self.date)?;
        let lignes = |v: Vec<String>, n: usize, max: usize| -> Vec<String> { v.iter().map(|s| propre(s, max)).filter(|s| !s.is_empty()).take(n).collect() };
        let niveau = self.niveau.to_uppercase();
        Some(Lecon {
            id: self.id.max(0),
            date: self.date,
            numero: self.numero.min(100_000),
            mode: propre(&self.mode, 40),
            genre: propre(&self.genre, 160),
            themes: lignes(self.themes, 20, 80),
            niveau: if NIVEAUX.contains(&niveau.as_str()) { niveau } else { String::new() },
            commentaire: propre(&self.commentaire, 2000),
            forts: lignes(self.forts, 30, 400),
            progres: lignes(self.progres, 30, 400),
            appris: self
                .appris
                .into_iter()
                .take(400)
                .map(|i| Item { genre: if GENRES.contains(&i.genre.as_str()) { i.genre } else { "autre".into() }, en: propre(&i.en, 300), fr: propre(&i.fr, 300), exemple: propre(&i.exemple, 500), note: propre(&i.note, 500) })
                .filter(|i| !i.en.is_empty() || !i.fr.is_empty())
                .collect(),
            a_bosser: self.a_bosser.into_iter().take(60).map(|p| Point { sujet: propre(&p.sujet, 200), constat: propre(&p.constat, 800), conseil: propre(&p.conseil, 800), priorite: p.priorite.clamp(1, 99) }).filter(|p| !p.sujet.is_empty()).collect(),
            revisions: self.revisions.into_iter().take(200).map(|r| Phrase { fr: propre(&r.fr, 300), en: propre(&r.en, 300) }).filter(|r| !r.fr.is_empty() && !r.en.is_empty()).collect(),
            prochaine: Prochaine { ouverture: propre(&self.prochaine.ouverture, 400), objectifs: lignes(self.prochaine.objectifs, 20, 300), rythme: propre(&self.prochaine.rythme, 300) },
            ajout: self.ajout.max(0),
        })
    }

    /// Deux bilans de la même séance (même jour, même numéro ; sans numéro : mêmes thèmes) se remplacent.
    pub fn meme_seance(&self, o: &Lecon) -> bool {
        self.cle_seance() == o.cle_seance()
    }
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

fn liste<'a>(v: &'a Value, k: &str) -> &'a [Value] {
    v.get(k).and_then(|x| x.as_array()).map(|a| a.as_slice()).unwrap_or(&[])
}

fn textes(v: &Value, k: &str, n: usize, max: usize) -> Vec<String> {
    liste(v, k).iter().filter_map(|s| s.as_str()).map(|s| propre(s, max)).filter(|s| !s.is_empty()).take(n).collect()
}

/// Clé de rapprochement d'un sujet ou d'un mot d'une séance à l'autre.
pub fn cle(s: &str) -> String {
    propre(s, 300).to_lowercase().trim_end_matches(['.', '!', '?', ':', ';', ',']).trim().replace('’', "'")
}

/// Rubrique de « appris » → type affiché.
fn genre_de(rubrique: &str) -> &'static str {
    let r = rubrique.to_lowercase();
    if r.starts_with("vocabulaire") {
        "vocabulaire"
    } else if r.starts_with("expression") {
        "expression"
    } else if r.starts_with("grammaire") {
        "grammaire"
    } else if r.starts_with("prononciation") {
        "prononciation"
    } else {
        "autre"
    }
}

/// Trouve dans le texte le premier objet JSON qui se dit « monprof-bilan ».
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
            if v.get("format").and_then(|f| f.as_str()) == Some("monprof-bilan") {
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
    let v = extraire(texte).ok_or("Je ne trouve pas de bilan MonProf ici. Il faut le fichier du prof en entier (il commence par « format : monprof-bilan »).")?;
    if v["version"].as_i64() != Some(1) {
        return Err("Ce bilan est d'une version que MonProf ne connaît pas encore.".into());
    }
    let nul = Value::Null;
    let s = v.get("seance").unwrap_or(&nul);
    let date = champ(s, "date", 10);
    if dates::parse(&date).is_none() {
        return Err("La date de la séance est absente ou illisible (attendu : AAAA-MM-JJ).".into());
    }
    let numero = s.get("numero").and_then(|x| x.as_u64()).filter(|n| *n <= 100_000).unwrap_or(0) as u32;

    let e = v.get("evolution").unwrap_or(&nul);
    let niveau = champ(e, "niveau_estime", 2).to_uppercase();
    let niveau = if NIVEAUX.contains(&niveau.as_str()) { niveau } else { String::new() };

    // « appris » : une rubrique par clé (expressions, vocabulaire_technique, grammaire…), 400 points au plus en tout
    let mut appris = Vec::new();
    if let Some(o) = v.get("appris").and_then(|x| x.as_object()) {
        for (rubrique, items) in o.iter().take(20) {
            let genre = genre_de(rubrique);
            for it in items.as_array().map(|a| a.as_slice()).unwrap_or(&[]) {
                if appris.len() >= 400 {
                    break;
                }
                let (en, regle) = (champ(it, "en", 300), champ(it, "regle", 300));
                let fr = if regle.is_empty() { champ(it, "fr", 300) } else { regle };
                if en.is_empty() && fr.is_empty() {
                    continue;
                }
                appris.push(Item { genre: genre.into(), en, fr, exemple: champ(it, "exemple", 500), note: champ(it, "note", 500) });
            }
        }
    }

    let mut a_bosser = Vec::new();
    for p in liste(&v, "a_bosser").iter().take(60) {
        let sujet = champ(p, "point", 200);
        if sujet.is_empty() {
            continue;
        }
        let priorite = p.get("priorite").and_then(|x| x.as_f64()).map(|g| g.round().clamp(1.0, 99.0) as u8).unwrap_or(9);
        a_bosser.push(Point { sujet, constat: champ(p, "constat", 800), conseil: champ(p, "conseil", 800), priorite });
    }

    let revisions: Vec<Phrase> = liste(&v, "revisions")
        .iter()
        .take(200)
        .map(|r| Phrase { fr: champ(r, "fr", 300), en: champ(r, "en", 300) })
        .filter(|r| !r.fr.is_empty() && !r.en.is_empty())
        .collect();

    let p = v.get("prochaine_seance").unwrap_or(&nul);
    let l = Lecon {
        id: 0,
        date,
        numero,
        mode: champ(s, "mode", 40),
        genre: champ(s, "type", 160),
        themes: textes(s, "themes", 20, 80),
        niveau,
        commentaire: champ(e, "commentaire", 2000),
        forts: textes(e, "points_forts", 30, 400),
        progres: textes(e, "progres_pendant_la_seance", 30, 400),
        appris,
        a_bosser,
        revisions,
        prochaine: Prochaine { ouverture: champ(p, "ouverture", 400), objectifs: textes(p, "objectifs", 20, 300), rythme: champ(p, "rythme_conseille", 300) },
        ajout: 0,
    };
    if l.appris.is_empty() && l.a_bosser.is_empty() && l.revisions.is_empty() && l.commentaire.is_empty() {
        return Err("Ce bilan est vide : ni commentaire, ni point appris, ni point à bosser, ni phrase à réviser.".into());
    }
    Ok(l)
}

#[cfg(test)]
mod tests {
    use super::*;

    pub const BON: &str = r#"Voici ton bilan :
```json
{"format":"monprof-bilan","version":1,
 "seance":{"date":"2026-12-15","numero":1,"mode":"vocal","type":"conversation corrigée","themes":["pannes"," jeux  vidéo ",7]},
 "evolution":{"niveau_estime":"a2","commentaire":"Élémentaire solide.","points_forts":["Comprend bien"],"progres_pendant_la_seance":["didn't réussi"]},
 "appris":{"expressions":[{"en":"fair enough","fr":"ça se tient","note":"n"},{"en":"","fr":""}],
   "vocabulaire_technique":[{"en":"blade","fr":"lame"}],
   "grammaire":[{"regle":"pour + verbe = to","exemple":"to repair"}],
   "divers":[{"en":"seul"}], "faux":"pas une liste"},
 "a_bosser":[{"priorite":2,"point":"repair","constat":"faux ami","conseil":"The repair took two hours."},{"priorite":1,"point":"depends on"},{"constat":"sans point"}],
 "revisions":[{"fr":"Ça dépend.","en":"It depends."},{"fr":"sans anglais"}],
 "prochaine_seance":{"ouverture":"Rappel","objectifs":["Ancrer depends on"],"rythme_conseille":"15 minutes"}}
```
À demain {ceci n'est pas du json}"#;

    #[test]
    fn bilan_lu_et_nettoye() {
        let l = lire(BON).unwrap();
        assert_eq!((l.date.as_str(), l.numero, l.niveau.as_str(), l.mode.as_str()), ("2026-12-15", 1, "A2", "vocal"));
        assert_eq!(l.themes, vec!["pannes", "jeux vidéo"]);
        let genres: Vec<&str> = l.appris.iter().map(|i| i.genre.as_str()).collect();
        assert_eq!(genres.len(), 4);
        for g in ["expression", "vocabulaire", "grammaire", "autre"] {
            assert!(genres.contains(&g), "{g}");
        }
        let g = l.appris.iter().find(|i| i.genre == "grammaire").unwrap();
        assert_eq!((g.en.as_str(), g.fr.as_str(), g.exemple.as_str()), ("", "pour + verbe = to", "to repair"));
        assert_eq!(l.a_bosser.len(), 2);
        assert_eq!((l.a_bosser[0].priorite, l.a_bosser[1].priorite, l.a_bosser[1].constat.as_str()), (2, 1, ""));
        assert_eq!(l.revisions, vec![Phrase { fr: "Ça dépend.".into(), en: "It depends.".into() }]);
        assert_eq!((l.forts.len(), l.progres.len(), l.prochaine.objectifs.len(), l.prochaine.rythme.as_str()), (1, 1, 1, "15 minutes"));
    }

    #[test]
    fn refus() {
        assert!(lire("bonjour").is_err());
        assert!(lire(r#"{"seance":{"date":"2026-12-15"},"evolution":{"commentaire":"x"}}"#).is_err()); // pas de marque
        assert!(lire(r#"{"format":"autre","version":1,"seance":{"date":"2026-12-15"},"evolution":{"commentaire":"x"}}"#).is_err());
        assert!(lire(r#"{"format":"monprof-bilan","version":2,"seance":{"date":"2026-12-15"},"evolution":{"commentaire":"x"}}"#).is_err());
        assert!(lire(r#"{"format":"monprof-bilan","version":1,"seance":{"date":"15/12/2026"},"evolution":{"commentaire":"x"}}"#).is_err());
        assert!(lire(r#"{"format":"monprof-bilan","version":1,"seance":{"date":"2026-12-15"}}"#).is_err()); // vide
        assert!(lire(&"{".repeat(TEXTE_MAX + 1)).is_err());
        assert!(lire(&"{".repeat(5000)).is_err()); // ne tourne pas indéfiniment
    }

    #[test]
    fn types_inattendus_sans_plantage() {
        let l = lire(r#"{"format":"monprof-bilan","version":1,"seance":{"date":"2026-12-15","numero":-3,"themes":"non","type":5},
            "evolution":{"commentaire":"ok","niveau_estime":"Z9","points_forts":{"a":1}},"appris":[1,2],"a_bosser":{"a":1},"revisions":3,"prochaine_seance":"demain"}"#)
        .unwrap();
        assert!(l.appris.is_empty() && l.a_bosser.is_empty() && l.revisions.is_empty() && l.themes.is_empty() && l.forts.is_empty());
        assert_eq!((l.numero, l.niveau.as_str(), l.genre.as_str()), (0, "", ""));
        assert!(lire(r#"{"format":"monprof-bilan","version":1,"seance":"x","evolution":7}"#).is_err());
    }

    #[test]
    fn nettoyage() {
        assert_eq!(propre("  a\u{0}\n\tb\u{202E}c  ", 50), "a bc");
        assert_eq!(propre("abcdef", 3), "abc");
        assert_eq!(cle("  Present   PERFECT. "), "present perfect");
    }

    #[test]
    fn meme_seance() {
        let a = lire(BON).unwrap();
        let mut b = a.clone();
        b.themes.clear();
        assert!(a.meme_seance(&b)); // même jour, même numéro
        b.numero = 2;
        assert!(!a.meme_seance(&b));
        let (mut c, mut d) = (a.clone(), a.clone());
        c.numero = 0;
        d.numero = 0;
        assert!(c.meme_seance(&d));
        d.themes = vec!["autre".into()];
        assert!(!c.meme_seance(&d));
    }
}
