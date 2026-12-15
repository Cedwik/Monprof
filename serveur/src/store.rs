//! Données (leçons, points faibles, cartes de révision) et tout ce qui se calcule dessus.

use crate::bilan::{cle, Lecon, COMPETENCES};
use crate::dates;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::{Path, PathBuf};

pub const LECONS_MAX: usize = 5000;
/// Jours avant de revoir une carte, selon sa boîte (1 à 5).
const DELAIS: [i64; 6] = [0, 1, 3, 7, 14, 30];
const MAITRISE: u8 = 4;

#[derive(Serialize, Deserialize, Clone, Default)]
pub struct Etat {
    /// boîte (0 = à revoir tout de suite, 5 = très bien sue)
    pub b: u8,
    /// jour de la prochaine révision
    pub du: String,
    pub ok: u32,
    pub ko: u32,
}

/// Choix fait à la main sur un point faible (prioritaire tant qu'aucune leçon plus récente n'en reparle).
#[derive(Serialize, Deserialize, Clone)]
pub struct Choix {
    pub acquis: bool,
    pub date: String,
}

pub struct Data {
    dir: PathBuf,
    pub lecons: Vec<Lecon>,
    pub cartes: HashMap<String, Etat>,
    pub choix: HashMap<String, Choix>,
}

pub struct Carte {
    pub cle: String,
    pub faute: bool,
    pub genre: String,
    pub recto: String,
    pub verso: String,
    pub exemple: String,
    pub note: String,
    pub date: String,
}

fn read_json<T: serde::de::DeserializeOwned>(p: &Path) -> Option<T> {
    serde_json::from_slice(&fs::read(p).ok()?).ok()
}

pub fn write_atomic(p: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let tmp = p.with_extension("tmp");
    fs::write(&tmp, bytes)?;
    fs::rename(&tmp, p)
}

fn empreinte(prefixe: &str, s: &str) -> String {
    let h = Sha256::digest(format!("{prefixe}|{}", cle(s)).as_bytes());
    h[..10].iter().map(|x| format!("{x:02x}")).collect()
}

pub fn cle_point(sujet: &str) -> String {
    empreinte("p", sujet)
}

impl Data {
    pub fn load(dir: &Path) -> Data {
        let _ = fs::create_dir_all(dir);
        let mut d = Data {
            dir: dir.to_path_buf(),
            lecons: read_json(&dir.join("lecons.json")).unwrap_or_default(),
            cartes: read_json(&dir.join("cartes.json")).unwrap_or_default(),
            choix: read_json(&dir.join("points.json")).unwrap_or_default(),
        };
        // un fichier modifié à la main ne doit pas faire planter les calculs
        d.lecons.retain(|l| dates::parse(&l.date).is_some());
        d.trier();
        d
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    fn ecrire<T: Serialize>(&self, fichier: &str, v: &T) -> Result<(), String> {
        let b = serde_json::to_vec(v).map_err(|_| "Conversion impossible.".to_string())?;
        write_atomic(&self.dir.join(fichier), &b).map_err(|e| {
            eprintln!("Écriture impossible de {fichier} : {e}");
            "Enregistrement impossible sur le serveur.".to_string()
        })
    }

    fn trier(&mut self) {
        self.lecons.sort_by(|a, b| a.date.cmp(&b.date).then(a.id.cmp(&b.id)));
    }

    /// Ajoute la leçon ; une leçon du même jour et du même thème est remplacée. Renvoie (id, remplacée).
    pub fn ajouter(&mut self, mut l: Lecon, id: i64, maintenant: i64) -> Result<(i64, bool), String> {
        let pos = self.lecons.iter().position(|x| x.date == l.date && cle(&x.theme) == cle(&l.theme));
        if pos.is_none() && self.lecons.len() >= LECONS_MAX {
            return Err("Trop de leçons enregistrées.".into());
        }
        l.ajout = maintenant;
        let remplace = pos.is_some();
        match pos {
            Some(i) => {
                l.id = self.lecons[i].id;
                self.lecons[i] = l.clone();
            }
            None => {
                l.id = id;
                self.lecons.push(l.clone());
            }
        }
        self.trier();
        self.ecrire("lecons.json", &self.lecons)?;
        Ok((l.id, remplace))
    }

    pub fn supprimer(&mut self, id: i64) -> Result<bool, String> {
        let avant = self.lecons.len();
        self.lecons.retain(|l| l.id != id);
        if self.lecons.len() == avant {
            return Ok(false);
        }
        self.ecrire("lecons.json", &self.lecons)?;
        Ok(true)
    }

    // ---------- Points faibles ----------

    pub fn points(&self) -> Vec<Value> {
        struct P {
            sujet: String,
            fois: u32,
            premiere: String,
            derniere: String,
            gravite: u8,
            acquis_le: Option<String>,
            vus: Vec<Value>,
        }
        let mut ordre: Vec<String> = Vec::new();
        let mut map: HashMap<String, P> = HashMap::new();
        for l in &self.lecons {
            // « acquis » d'abord : si la même leçon le remet à travailler, c'est « à travailler » qui gagne
            for a in &l.acquis {
                if let Some(p) = map.get_mut(&cle_point(a)) {
                    p.acquis_le = Some(l.date.clone());
                }
            }
            for t in &l.a_travailler {
                let k = cle_point(&t.sujet);
                let p = map.entry(k.clone()).or_insert_with(|| {
                    ordre.push(k.clone());
                    P { sujet: t.sujet.clone(), fois: 0, premiere: l.date.clone(), derniere: l.date.clone(), gravite: t.gravite, acquis_le: None, vus: vec![] }
                });
                p.sujet = t.sujet.clone();
                p.fois += 1;
                p.derniere = l.date.clone();
                p.gravite = t.gravite;
                p.acquis_le = None;
                p.vus.push(json!({ "date": l.date, "lecon": l.id, "detail": t.detail, "erreur": t.erreur, "correction": t.correction }));
            }
        }
        let mut out: Vec<(bool, u8, u32, String, Value)> = ordre
            .into_iter()
            .filter_map(|k| map.remove(&k).map(|p| (k, p)))
            .map(|(k, p)| {
                let dernier = p.acquis_le.clone().unwrap_or_default().max(p.derniere.clone());
                let (acquis, depuis, main) = match self.choix.get(&k).filter(|c| c.date >= dernier) {
                    Some(c) => (c.acquis, c.date.clone(), true),
                    None => (p.acquis_le.is_some(), p.acquis_le.clone().unwrap_or_default(), false),
                };
                let v = json!({ "cle": k, "sujet": p.sujet, "fois": p.fois, "premiere": p.premiere, "derniere": p.derniere,
                    "gravite": p.gravite, "acquis": acquis, "acquisLe": if acquis { depuis } else { String::new() }, "aLaMain": main, "vus": p.vus });
                (acquis, p.gravite, p.fois, p.derniere, v)
            })
            .collect();
        // à travailler d'abord, puis les plus graves, les plus fréquents, les plus récents
        out.sort_by(|a, b| a.0.cmp(&b.0).then(b.1.cmp(&a.1)).then(b.2.cmp(&a.2)).then(b.3.cmp(&a.3)));
        out.into_iter().map(|x| x.4).collect()
    }

    pub fn choisir(&mut self, k: &str, acquis: bool, jour: &str) -> Result<(), String> {
        if !self.points().iter().any(|p| p["cle"] == k) {
            return Err("Point introuvable.".into());
        }
        self.choix.insert(k.to_string(), Choix { acquis, date: jour.to_string() });
        self.ecrire("points.json", &self.choix)
    }

    // ---------- Cartes de révision ----------

    /// Une carte par mot appris (français → anglais) et par faute corrigée ; la leçon la plus récente gagne.
    pub fn liste_cartes(&self) -> Vec<Carte> {
        let mut ordre: Vec<String> = Vec::new();
        let mut map: HashMap<String, Carte> = HashMap::new();
        let mut poser = |c: Carte| {
            if !map.contains_key(&c.cle) {
                ordre.push(c.cle.clone());
            }
            map.insert(c.cle.clone(), c);
        };
        for l in &self.lecons {
            for it in l.appris.iter().filter(|i| !i.fr.is_empty()) {
                poser(Carte { cle: empreinte("m", &it.en), faute: false, genre: it.genre.clone(), recto: it.fr.clone(), verso: it.en.clone(), exemple: it.exemple.clone(), note: it.note.clone(), date: l.date.clone() });
            }
            for t in l.a_travailler.iter().filter(|t| !t.erreur.is_empty() && !t.correction.is_empty()) {
                poser(Carte { cle: empreinte("f", &t.erreur), faute: true, genre: "faute".into(), recto: t.erreur.clone(), verso: t.correction.clone(), exemple: t.detail.clone(), note: t.sujet.clone(), date: l.date.clone() });
            }
        }
        ordre.into_iter().filter_map(|k| map.remove(&k)).collect()
    }

    fn due(&self, c: &Carte, jour: &str) -> bool {
        self.cartes.get(&c.cle).is_none_or(|e| e.du.as_str() <= jour)
    }

    /// Cartes à revoir ce jour-là : les ratées d'abord, puis les fautes, puis les plus en retard, puis les nouvelles.
    pub fn a_revoir(&self, jour: &str, max: usize) -> Value {
        let toutes = self.liste_cartes();
        let mut dues: Vec<&Carte> = toutes.iter().filter(|c| self.due(c, jour)).collect();
        let rang = |c: &Carte| match self.cartes.get(&c.cle) {
            Some(e) if e.b == 0 => (0, e.du.clone()),
            Some(e) => (if c.faute { 1 } else { 2 }, e.du.clone()),
            None => (if c.faute { 1 } else { 3 }, c.date.clone()),
        };
        dues.sort_by_key(|c| rang(c));
        let total = dues.len();
        let cartes: Vec<Value> = dues
            .into_iter()
            .take(max)
            .map(|c| {
                let e = self.cartes.get(&c.cle);
                json!({ "cle": c.cle, "faute": c.faute, "type": c.genre, "recto": c.recto, "verso": c.verso, "exemple": c.exemple, "note": c.note,
                    "boite": e.map(|e| e.b).unwrap_or(0), "nouvelle": e.is_none() })
            })
            .collect();
        json!({ "cartes": cartes, "dues": total, "total": toutes.len() })
    }

    pub fn repondre(&mut self, k: &str, ok: bool, jour: &str) -> Result<Value, String> {
        let j = dates::parse(jour).ok_or("Jour illisible.")?;
        if !self.liste_cartes().iter().any(|c| c.cle == k) {
            return Err("Carte introuvable.".into());
        }
        let e = self.cartes.entry(k.to_string()).or_default();
        if ok {
            e.b = (e.b + 1).min(5);
            e.ok = e.ok.saturating_add(1);
        } else {
            e.b = 0;
            e.ko = e.ko.saturating_add(1);
        }
        e.du = dates::fmt(j + DELAIS[e.b as usize]);
        let rep = json!({ "boite": e.b, "du": e.du });
        // les cartes de leçons supprimées ne s'accumulent pas
        let vivantes: std::collections::HashSet<String> = self.liste_cartes().into_iter().map(|c| c.cle).collect();
        self.cartes.retain(|k, _| vivantes.contains(k));
        self.ecrire("cartes.json", &self.cartes)?;
        Ok(rep)
    }

    // ---------- Vue d'ensemble ----------

    pub fn tout(&self, jour: &str) -> Value {
        let j = dates::parse(jour).unwrap_or(0);
        let points = self.points();
        let en_cours = points.iter().filter(|p| p["acquis"] == false).count();
        let cartes = self.liste_cartes();
        let dues = cartes.iter().filter(|c| self.due(c, jour)).count();
        let sues = cartes.iter().filter(|c| self.cartes.get(&c.cle).is_some_and(|e| e.b >= MAITRISE)).count();

        let mut par_type: BTreeMap<String, usize> = BTreeMap::new();
        let mut cumul = 0usize;
        let mut vus: std::collections::HashSet<String> = Default::default();
        let mut serie = Vec::new();
        let mut niveaux: Vec<Value> = Vec::new();
        let mut niveau = String::new();
        for l in &self.lecons {
            for it in &l.appris {
                if vus.insert(format!("{}|{}", it.genre, cle(&it.en))) {
                    cumul += 1;
                    *par_type.entry(it.genre.clone()).or_default() += 1;
                }
            }
            if !l.niveau.is_empty() && l.niveau != niveau {
                niveau = l.niveau.clone();
                niveaux.push(json!({ "date": l.date, "niveau": niveau }));
            }
            let n: Vec<f64> = COMPETENCES.iter().filter_map(|k| l.notes.get(*k)).map(|x| *x as f64).collect();
            let moyenne = if n.is_empty() { Value::Null } else { json!((n.iter().sum::<f64>() / n.len() as f64 * 10.0).round() / 10.0) };
            serie.push(json!({ "id": l.id, "date": l.date, "theme": l.theme, "moyenne": moyenne, "notes": l.notes, "appris": cumul }));
        }
        // dernière note connue et première note connue de chaque compétence
        let competences: Vec<Value> = COMPETENCES
            .iter()
            .map(|k| {
                let mut it = self.lecons.iter().filter_map(|l| l.notes.get(*k).map(|n| (*n, l.date.clone())));
                let premiere = it.next();
                let derniere = it.next_back().or(premiere.clone());
                json!({ "nom": k, "note": derniere.as_ref().map(|x| x.0), "date": derniere.map(|x| x.1), "debut": premiere.map(|x| x.0) })
            })
            .collect();
        let jours = |l: &Lecon| dates::parse(&l.date).unwrap_or(0);
        let recentes = self.lecons.iter().filter(|l| (0..30).contains(&(j - jours(l)))).count();
        let depuis = self.lecons.last().map(|l| j - jours(l));
        json!({
            "lecons": self.lecons,
            "points": points,
            "evolution": {
                "lecons": self.lecons.len(),
                "minutes": self.lecons.iter().map(|l| l.duree as u64).sum::<u64>(),
                "niveau": niveau, "niveaux": niveaux,
                "appris": cumul, "parType": par_type,
                "aTravailler": en_cours, "acquis": points.len() - en_cours,
                "cartes": cartes.len(), "dues": dues, "sues": sues,
                "recentes": recentes, "depuis": depuis,
                "serie": serie, "competences": competences
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bilan::lire;

    fn data() -> Data {
        let dir = std::env::temp_dir().join(format!("monprof-test-{}-{:?}", std::process::id(), std::thread::current().id()));
        let _ = fs::remove_dir_all(&dir);
        Data::load(&dir)
    }

    fn bilan(date: &str, theme: &str, reste: &str) -> Lecon {
        lire(&format!(r#"{{"monprof":1,"date":"{date}","theme":"{theme}","resume":"r",{reste}}}"#)).unwrap()
    }

    #[test]
    fn points_faibles_reviennent_et_s_acquierent() {
        let mut d = data();
        d.ajouter(bilan("2026-12-01", "A", r#""a_travailler":[{"sujet":"Present perfect","gravite":3},{"sujet":"Articles"}]"#), 1, 0).unwrap();
        d.ajouter(bilan("2026-12-08", "B", r#""a_travailler":[{"sujet":"present  PERFECT."}],"acquis":["articles"]"#), 2, 0).unwrap();
        let p = d.points();
        assert_eq!(p.len(), 2);
        assert_eq!((p[0]["sujet"].as_str(), p[0]["fois"].as_u64(), p[0]["acquis"].as_bool()), (Some("present PERFECT."), Some(2), Some(false)));
        assert_eq!((p[1]["sujet"].as_str(), p[1]["acquis"].as_bool(), p[1]["acquisLe"].as_str()), (Some("Articles"), Some(true), Some("2026-12-08")));
        // à la main : acquis, puis une leçon plus récente le remet à travailler
        let k = p[0]["cle"].as_str().unwrap().to_string();
        d.choisir(&k, true, "2026-12-09").unwrap();
        assert_eq!(d.points().iter().find(|x| x["cle"] == k.as_str()).unwrap()["acquis"], true);
        d.ajouter(bilan("2026-12-10", "C", r#""a_travailler":[{"sujet":"Present perfect"}]"#), 3, 0).unwrap();
        assert_eq!(d.points().iter().find(|x| x["cle"] == k.as_str()).unwrap()["acquis"], false);
        assert!(d.choisir("inconnu", true, "2026-12-10").is_err());
    }

    #[test]
    fn meme_jour_meme_theme_remplace() {
        let mut d = data();
        let (a, r1) = d.ajouter(bilan("2026-12-01", "Voyage", r#""appris":[{"en":"a","fr":"b"}]"#), 7, 0).unwrap();
        let (b, r2) = d.ajouter(bilan("2026-12-01", " voyage ", r#""appris":[{"en":"c","fr":"d"}]"#), 8, 0).unwrap();
        assert_eq!((a, r1, b, r2, d.lecons.len()), (7, false, 7, true, 1));
        assert!(d.supprimer(7).unwrap());
        assert!(!d.supprimer(7).unwrap());
    }

    #[test]
    fn revisions() {
        let mut d = data();
        d.ajouter(bilan("2026-12-01", "A", r#""appris":[{"en":"the bill","fr":"l'addition"},{"en":"sans traduction"}],"a_travailler":[{"sujet":"PP","erreur":"I have went","correction":"I have gone"}]"#), 1, 0).unwrap();
        let r = d.a_revoir("2026-12-01", 20);
        assert_eq!((r["dues"].as_u64(), r["total"].as_u64()), (Some(2), Some(2)));
        assert_eq!(r["cartes"][0]["faute"], true); // les fautes passent avant les mots nouveaux
        let faute = r["cartes"][0]["cle"].as_str().unwrap().to_string();
        let mot = r["cartes"][1]["cle"].as_str().unwrap().to_string();
        assert_eq!(d.repondre(&mot, true, "2026-12-01").unwrap()["du"], "2026-12-02");
        assert_eq!(d.repondre(&faute, false, "2026-12-01").unwrap()["du"], "2026-12-01");
        assert_eq!(d.a_revoir("2026-12-01", 20)["dues"], 1);
        assert_eq!(d.repondre(&mot, true, "2026-12-02").unwrap()["du"], "2026-12-05");
        assert_eq!(d.a_revoir("2026-12-05", 20)["cartes"][0]["cle"], faute.as_str()); // la ratée en premier
        for (jour, du) in [("2026-12-05", "2026-12-12"), ("2026-12-12", "2026-12-26"), ("2026-12-26", "2027-01-25"), ("2027-01-25", "2027-02-24")] {
            assert_eq!(d.repondre(&mot, true, jour).unwrap()["du"], du);
        }
        assert!(d.repondre("inconnue", true, "2026-12-01").is_err());
        assert!(d.repondre(&mot, true, "demain").is_err());
        let t = d.tout("2027-01-26");
        assert_eq!((t["evolution"]["cartes"].as_u64(), t["evolution"]["sues"].as_u64(), t["evolution"]["dues"].as_u64()), (Some(2), Some(1), Some(1)));
        // leçon supprimée : ses cartes disparaissent
        d.supprimer(1).unwrap();
        assert_eq!(d.a_revoir("2030-01-01", 20)["total"], 0);
    }

    #[test]
    fn evolution() {
        let mut d = data();
        d.ajouter(bilan("2026-11-01", "A", r#""niveau":"A2","duree_min":30,"appris":[{"type":"vocabulaire","en":"cat","fr":"chat"}],"notes":{"grammaire":2,"vocabulaire":3}"#), 1, 0).unwrap();
        d.ajouter(bilan("2026-12-10", "B", r#""niveau":"B1","duree_min":45,"appris":[{"type":"vocabulaire","en":"Cat","fr":"chat"},{"type":"grammaire","en":"used to"}],"notes":{"grammaire":4}"#), 2, 0).unwrap();
        let e = &d.tout("2026-12-15")["evolution"];
        assert_eq!((e["lecons"].as_u64(), e["minutes"].as_u64(), e["niveau"].as_str(), e["appris"].as_u64()), (Some(2), Some(75), Some("B1"), Some(2)));
        assert_eq!((e["recentes"].as_u64(), e["depuis"].as_i64()), (Some(1), Some(5)));
        assert_eq!(e["serie"][0]["moyenne"], 2.5);
        assert_eq!(e["niveaux"].as_array().unwrap().len(), 2);
        let g = e["competences"].as_array().unwrap().iter().find(|c| c["nom"] == "grammaire").unwrap();
        assert_eq!((g["debut"].as_u64(), g["note"].as_u64()), (Some(2), Some(4)));
        // jour illisible ou vide : pas de plantage
        let _ = d.tout("");
    }
}
