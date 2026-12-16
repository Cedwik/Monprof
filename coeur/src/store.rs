//! Données (leçons, points faibles, cartes de révision) et tout ce qui se calcule dessus.

use crate::bilan::{cle, Lecon};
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

/// Profil : le prénom et la photo affichés dans le menu (entrée des réglages).
#[derive(Serialize, Deserialize, Clone, Default)]
pub struct Profil {
    #[serde(default)]
    pub nom: String,
    /// image JPEG réduite par l'appareil, en « data:image/jpeg;base64,… » ; vide = initiale du prénom
    #[serde(default)]
    pub photo: String,
}

const PHOTO_MAX: usize = 160_000;
const PHOTO_DEBUT: &str = "data:image/jpeg;base64,";

fn photo_valide(p: &str) -> bool {
    p.is_empty() || (p.len() <= PHOTO_MAX && p.strip_prefix(PHOTO_DEBUT).is_some_and(|b| b.len() > 100 && b.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'+' || c == b'/' || c == b'=')))
}

pub struct Data {
    dir: PathBuf,
    pub profil: Profil,
    pub lecons: Vec<Lecon>,
    pub cartes: HashMap<String, Etat>,
    pub choix: HashMap<String, Choix>,
}

pub struct Carte {
    pub cle: String,
    /// phrase à réviser donnée par le prof (sinon : mot ou expression appris)
    pub phrase: bool,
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
            profil: read_json(&dir.join("profil.json")).unwrap_or_default(),
        };
        if !photo_valide(&d.profil.photo) {
            d.profil.photo.clear();
        }
        d.profil.nom = crate::bilan::propre(&d.profil.nom, 40);
        // un fichier modifié à la main ne doit pas faire planter les calculs
        d.lecons.retain(|l| dates::parse(&l.date).is_some());
        d.trier();
        d
    }

    /// Change le prénom et/ou la photo (photo vide = la retirer).
    pub fn regler_profil(&mut self, nom: Option<&str>, photo: Option<&str>) -> Result<(), String> {
        if let Some(p) = photo {
            if !photo_valide(p) {
                return Err("Cette photo n'est pas acceptée (image JPEG réduite attendue).".into());
            }
            self.profil.photo = p.to_string();
        }
        if let Some(n) = nom {
            self.profil.nom = crate::bilan::propre(n, 40);
        }
        self.ecrire("profil.json", &self.profil)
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
        self.lecons.sort_by(|a, b| a.date.cmp(&b.date).then(a.numero.cmp(&b.numero)).then(a.id.cmp(&b.id)));
    }

    /// Ajoute la séance ; un bilan de la même séance la remplace. Renvoie (id, remplacée).
    pub fn ajouter(&mut self, mut l: Lecon, id: i64, maintenant: i64) -> Result<(i64, bool), String> {
        let pos = self.lecons.iter().position(|x| x.meme_seance(&l));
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
            priorite: u8,
            vus: Vec<Value>,
        }
        let mut ordre: Vec<String> = Vec::new();
        let mut map: HashMap<String, P> = HashMap::new();
        for l in &self.lecons {
            for t in &l.a_bosser {
                let k = cle_point(&t.sujet);
                let p = map.entry(k.clone()).or_insert_with(|| {
                    ordre.push(k.clone());
                    P { sujet: t.sujet.clone(), fois: 0, premiere: l.date.clone(), derniere: l.date.clone(), priorite: t.priorite, vus: vec![] }
                });
                p.sujet = t.sujet.clone();
                p.fois += 1;
                p.derniere = l.date.clone();
                p.priorite = t.priorite;
                p.vus.push(json!({ "date": l.date, "lecon": l.id, "constat": t.constat, "conseil": t.conseil }));
            }
        }
        let mut out: Vec<(bool, u8, u32, String, Value)> = ordre
            .into_iter()
            .filter_map(|k| map.remove(&k).map(|p| (k, p)))
            .map(|(k, p)| {
                // « je le maîtrise » tient tant qu'aucune séance plus récente n'en reparle
                let choix = self.choix.get(&k).filter(|c| c.date >= p.derniere);
                let acquis = choix.is_some_and(|c| c.acquis);
                let v = json!({ "cle": k, "sujet": p.sujet, "fois": p.fois, "premiere": p.premiere, "derniere": p.derniere, "priorite": p.priorite,
                    "acquis": acquis, "acquisLe": choix.filter(|_| acquis).map(|c| c.date.clone()).unwrap_or_default(), "vus": p.vus });
                (acquis, p.priorite, p.fois, p.derniere, v)
            })
            .collect();
        // à bosser d'abord, puis par priorité du prof, les plus fréquents, les plus récents
        out.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.cmp(&b.1)).then(b.2.cmp(&a.2)).then(b.3.cmp(&a.3)));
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

    /// Une carte par phrase à réviser et par mot ou expression traduit ; la séance la plus récente gagne.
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
            for r in &l.revisions {
                poser(Carte { cle: empreinte("r", &r.en), phrase: true, genre: "phrase".into(), recto: r.fr.clone(), verso: r.en.clone(), exemple: String::new(), note: String::new(), date: l.date.clone() });
            }
            for it in l.appris.iter().filter(|i| !i.fr.is_empty() && !i.en.is_empty()) {
                poser(Carte { cle: empreinte("m", &it.en), phrase: false, genre: it.genre.clone(), recto: it.fr.clone(), verso: it.en.clone(), exemple: it.exemple.clone(), note: it.note.clone(), date: l.date.clone() });
            }
        }
        ordre.into_iter().filter_map(|k| map.remove(&k)).collect()
    }

    /// Toutes les cartes dans l'ordre : phrases du prof, puis expressions et mots ; les plus récentes d'abord.
    pub fn toutes_cartes(&self) -> Value {
        let mut c = self.liste_cartes();
        c.sort_by(|a, b| b.phrase.cmp(&a.phrase).then(b.date.cmp(&a.date)));
        json!({ "cartes": c.iter().map(|c| json!({ "cle": c.cle, "phrase": c.phrase, "type": c.genre, "recto": c.recto, "verso": c.verso, "note": c.note })).collect::<Vec<_>>() })
    }

    fn due(&self, c: &Carte, jour: &str) -> bool {
        self.cartes.get(&c.cle).is_none_or(|e| e.du.as_str() <= jour)
    }

    /// Cartes à revoir ce jour-là : les ratées d'abord, puis celles déjà vues (les plus en retard), puis les nouvelles, phrases du prof en tête.
    pub fn a_revoir(&self, jour: &str, max: usize) -> Value {
        let toutes = self.liste_cartes();
        let mut dues: Vec<&Carte> = toutes.iter().filter(|c| self.due(c, jour)).collect();
        let rang = |c: &Carte| match self.cartes.get(&c.cle) {
            Some(e) if e.b == 0 => (0, e.du.clone()),
            Some(e) => (1, e.du.clone()),
            None => (if c.phrase { 2 } else { 3 }, c.date.clone()),
        };
        dues.sort_by_key(|c| rang(c));
        let total = dues.len();
        let cartes: Vec<Value> = dues
            .into_iter()
            .take(max)
            .map(|c| {
                let e = self.cartes.get(&c.cle);
                json!({ "cle": c.cle, "phrase": c.phrase, "type": c.genre, "recto": c.recto, "verso": c.verso, "exemple": c.exemple, "note": c.note,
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
                if vus.insert(format!("{}|{}", it.genre, cle(if it.en.is_empty() { &it.fr } else { &it.en }))) {
                    cumul += 1;
                    *par_type.entry(it.genre.clone()).or_default() += 1;
                }
            }
            if !l.niveau.is_empty() && l.niveau != niveau {
                niveau = l.niveau.clone();
                niveaux.push(json!({ "date": l.date, "niveau": niveau }));
            }
            serie.push(json!({ "id": l.id, "date": l.date, "numero": l.numero, "appris": cumul, "aBosser": l.a_bosser.len() }));
        }
        let jours = |l: &Lecon| dates::parse(&l.date).unwrap_or(0);
        let recentes = self.lecons.iter().filter(|l| (0..30).contains(&(j - jours(l)))).count();
        let depuis = self.lecons.last().map(|l| j - jours(l));
        json!({
            "lecons": self.lecons,
            "points": points,
            "profil": self.profil,
            "evolution": {
                "lecons": self.lecons.len(),
                "niveau": niveau, "niveaux": niveaux,
                "appris": cumul, "parType": par_type,
                "aTravailler": en_cours, "acquis": points.len() - en_cours,
                "cartes": cartes.len(), "dues": dues, "sues": sues,
                "recentes": recentes, "depuis": depuis,
                "serie": serie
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

    fn bilan(date: &str, numero: u32, reste: &str) -> Lecon {
        lire(&format!(r#"{{"format":"monprof-bilan","version":1,"seance":{{"date":"{date}","numero":{numero}}},"evolution":{{"commentaire":"c"}},{reste}}}"#)).unwrap()
    }

    #[test]
    fn points_a_bosser_reviennent_et_s_acquierent() {
        let mut d = data();
        d.ajouter(bilan("2026-12-01", 1, r#""a_bosser":[{"priorite":2,"point":"Depends on"},{"priorite":1,"point":"Le s final"}]"#), 1, 0).unwrap();
        d.ajouter(bilan("2026-12-08", 2, r#""a_bosser":[{"priorite":1,"point":"depends  ON.","constat":"encore"}]"#), 2, 0).unwrap();
        let p = d.points();
        assert_eq!(p.len(), 2);
        assert_eq!((p[0]["sujet"].as_str(), p[0]["fois"].as_u64(), p[0]["priorite"].as_u64()), (Some("depends ON."), Some(2), Some(1)));
        assert_eq!(p[0]["vus"][1]["constat"], "encore");
        // à la main : acquis (rangé après), puis une séance plus récente le remet à bosser
        let k = p[0]["cle"].as_str().unwrap().to_string();
        d.choisir(&k, true, "2026-12-09").unwrap();
        let p = d.points();
        assert_eq!((p[1]["cle"].as_str(), p[1]["acquis"].as_bool(), p[1]["acquisLe"].as_str()), (Some(k.as_str()), Some(true), Some("2026-12-09")));
        d.ajouter(bilan("2026-12-10", 3, r#""a_bosser":[{"point":"Depends on"}]"#), 3, 0).unwrap();
        assert_eq!(d.points().iter().find(|x| x["cle"] == k.as_str()).unwrap()["acquis"], false);
        assert!(d.choisir("inconnu", true, "2026-12-10").is_err());
    }

    #[test]
    fn profil() {
        let mut d = data();
        let photo = format!("data:image/jpeg;base64,{}", "A".repeat(200));
        d.regler_profil(Some("  Cédric\u{0}  "), Some(&photo)).unwrap();
        assert_eq!((d.profil.nom.as_str(), d.profil.photo.len()), ("Cédric", photo.len()));
        for mauvaise in ["data:image/svg+xml;base64,AAAA", "https://exemple.invalid/x.jpg", "data:image/jpeg;base64,<script>", &format!("data:image/jpeg;base64,{}", "A".repeat(PHOTO_MAX))] {
            assert!(d.regler_profil(None, Some(mauvaise)).is_err());
        }
        assert_eq!(d.profil.photo, photo); // une photo refusée ne remplace pas l'ancienne
        d.regler_profil(None, Some("")).unwrap();
        assert!(d.profil.photo.is_empty() && d.profil.nom == "Cédric");
        assert_eq!(Data::load(d.dir()).profil.nom, "Cédric");
        assert_eq!(d.tout("2026-12-16")["profil"]["nom"], "Cédric");
    }

    #[test]
    fn meme_seance_remplace() {
        let mut d = data();
        let (a, r1) = d.ajouter(bilan("2026-12-01", 1, r#""revisions":[{"fr":"a","en":"b"}]"#), 7, 0).unwrap();
        let (b, r2) = d.ajouter(bilan("2026-12-01", 1, r#""revisions":[{"fr":"c","en":"d"}]"#), 8, 0).unwrap();
        let (c, r3) = d.ajouter(bilan("2026-12-01", 2, r#""revisions":[{"fr":"e","en":"f"}]"#), 9, 0).unwrap();
        assert_eq!((a, r1, b, r2, c, r3, d.lecons.len()), (7, false, 7, true, 9, false, 2));
        assert!(d.supprimer(7).unwrap());
        assert!(!d.supprimer(7).unwrap());
    }

    #[test]
    fn revisions() {
        let mut d = data();
        d.ajouter(bilan("2026-12-01", 1, r#""appris":{"expressions":[{"en":"the bill","fr":"l'addition"},{"en":"sans traduction"}],"grammaire":[{"regle":"r","exemple":"e"}]},"revisions":[{"fr":"Ça dépend.","en":"It depends."}]"#), 1, 0).unwrap();
        let r = d.a_revoir("2026-12-01", 20);
        assert_eq!((r["dues"].as_u64(), r["total"].as_u64()), (Some(2), Some(2)));
        assert_eq!(r["cartes"][0]["phrase"], true); // les phrases du prof passent avant les mots
        let phrase = r["cartes"][0]["cle"].as_str().unwrap().to_string();
        let mot = r["cartes"][1]["cle"].as_str().unwrap().to_string();
        assert_eq!(d.repondre(&mot, true, "2026-12-01").unwrap()["du"], "2026-12-02");
        assert_eq!(d.repondre(&phrase, false, "2026-12-01").unwrap()["du"], "2026-12-01");
        assert_eq!(d.a_revoir("2026-12-01", 20)["dues"], 1);
        assert_eq!(d.repondre(&mot, true, "2026-12-02").unwrap()["du"], "2026-12-05");
        assert_eq!(d.a_revoir("2026-12-05", 20)["cartes"][0]["cle"], phrase.as_str()); // la ratée en premier
        for (jour, du) in [("2026-12-05", "2026-12-12"), ("2026-12-12", "2026-12-26"), ("2026-12-26", "2027-01-25"), ("2027-01-25", "2027-02-24")] {
            assert_eq!(d.repondre(&mot, true, jour).unwrap()["du"], du);
        }
        assert!(d.repondre("inconnue", true, "2026-12-01").is_err());
        assert!(d.repondre(&mot, true, "demain").is_err());
        let t = d.tout("2027-01-26");
        assert_eq!((t["evolution"]["cartes"].as_u64(), t["evolution"]["sues"].as_u64(), t["evolution"]["dues"].as_u64()), (Some(2), Some(1), Some(1)));
        // séance supprimée : ses cartes disparaissent
        d.supprimer(1).unwrap();
        assert_eq!(d.a_revoir("2030-01-01", 20)["total"], 0);
    }

    #[test]
    fn evolution() {
        let mut d = data();
        d.ajouter(bilan("2026-12-10", 2, r#""appris":{"vocabulaire":[{"en":"Cat","fr":"chat"}],"grammaire":[{"regle":"used to"}]}"#).tap(|l| l.niveau = "B1".into()), 2, 0).unwrap();
        d.ajouter(bilan("2026-11-01", 1, r#""appris":{"vocabulaire":[{"en":"cat","fr":"chat"}]}"#).tap(|l| l.niveau = "A2".into()), 1, 0).unwrap();
        let e = &d.tout("2026-12-15")["evolution"];
        assert_eq!((e["lecons"].as_u64(), e["niveau"].as_str(), e["appris"].as_u64()), (Some(2), Some("B1"), Some(2)));
        assert_eq!((e["recentes"].as_u64(), e["depuis"].as_i64()), (Some(1), Some(5)));
        assert_eq!((e["serie"][0]["appris"].as_u64(), e["serie"][1]["appris"].as_u64()), (Some(1), Some(2)));
        assert_eq!(e["niveaux"].as_array().unwrap().len(), 2);
        let _ = d.tout(""); // jour illisible : pas de plantage
    }

    trait Tap: Sized {
        fn tap(mut self, f: impl FnOnce(&mut Self)) -> Self {
            f(&mut self);
            self
        }
    }
    impl Tap for Lecon {}
}
