//! Mode « Répéter » : compare ce que le téléphone a compris avec la phrase attendue, mot par mot.
//! Juge les mots, pas l'accent.

use crate::bilan::propre;
use serde_json::{json, Value};

const TEXTE_MAX: usize = 300;
const CANDIDATS_MAX: usize = 5;

/// Formes contractées et écritures équivalentes, ramenées à la même suite de mots.
fn developper(mot: &str) -> Vec<String> {
    let fixe: &[&str] = match mot {
        "i'm" => &["i", "am"],
        "can't" | "cannot" => &["can", "not"],
        "won't" => &["will", "not"],
        "let's" => &["let", "us"],
        "a.m" | "a.m." => &["am"],
        "p.m" | "p.m." => &["pm"],
        "ok" => &["okay"],
        "0" => &["zero"],
        "1" => &["one"],
        "2" => &["two"],
        "3" => &["three"],
        "4" => &["four"],
        "5" => &["five"],
        "6" => &["six"],
        "7" => &["seven"],
        "8" => &["eight"],
        "9" => &["nine"],
        "10" => &["ten"],
        "11" => &["eleven"],
        "12" => &["twelve"],
        _ => &[],
    };
    if !fixe.is_empty() {
        return fixe.iter().map(|s| s.to_string()).collect();
    }
    for (fin, mots) in [("n't", "not"), ("'re", "are"), ("'ve", "have"), ("'ll", "will"), ("'d", "would")] {
        if let Some(debut) = mot.strip_suffix(fin).filter(|d| !d.is_empty()) {
            return vec![debut.to_string(), mots.to_string()];
        }
    }
    // « it's », « what's », « that's »… ; le possessif (« mom's ») passe aussi par là, des deux côtés de la même façon
    if let Some(debut) = mot.strip_suffix("'s").filter(|d| !d.is_empty()) {
        return vec![debut.to_string(), "is".to_string()];
    }
    vec![mot.to_string()]
}

/// Un mot tel qu'on le compare : minuscules, apostrophe droite, sans ponctuation autour.
fn net(mot: &str) -> String {
    mot.to_lowercase().replace(['’', '‘', '`'], "'").trim_matches(|c: char| !c.is_alphanumeric()).to_string()
}

fn jetons(texte: &str) -> Vec<String> {
    texte.split(|c: char| c.is_whitespace() || c == '-' || c == '/').map(net).filter(|m| !m.is_empty()).flat_map(|m| developper(&m)).collect()
}

/// Pour chaque jeton attendu : retrouvé dans l'ordre dans ce qui a été entendu ? (plus longue suite commune)
fn retrouves(attendu: &[String], entendu: &[String]) -> Vec<bool> {
    let (n, m) = (attendu.len(), entendu.len());
    let mut t = vec![vec![0u16; m + 1]; n + 1];
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            t[i][j] = if attendu[i] == entendu[j] { t[i + 1][j + 1] + 1 } else { t[i + 1][j].max(t[i][j + 1]) };
        }
    }
    let mut ok = vec![false; n];
    let (mut i, mut j) = (0, 0);
    while i < n && j < m {
        if attendu[i] == entendu[j] {
            ok[i] = true;
            i += 1;
            j += 1;
        } else if t[i + 1][j] >= t[i][j + 1] {
            i += 1;
        } else {
            j += 1;
        }
    }
    ok
}

/// Compare la phrase attendue aux propositions du téléphone et garde la meilleure.
pub fn comparer(attendu: &str, entendus: &[String]) -> Result<Value, String> {
    let attendu = propre(attendu, TEXTE_MAX);
    // les mots affichés, et pour chacun ses jetons de comparaison (« didn't » = did + not)
    let mots: Vec<(String, Vec<String>)> = attendu.split_whitespace().map(|m| (m.to_string(), jetons(m))).filter(|(_, j)| !j.is_empty()).collect();
    let plat: Vec<String> = mots.iter().flat_map(|(_, j)| j.clone()).collect();
    if plat.is_empty() {
        return Err("Phrase attendue vide.".into());
    }
    let mut meilleur: (usize, String, Vec<bool>) = (0, String::new(), vec![false; plat.len()]);
    for e in entendus.iter().take(CANDIDATS_MAX) {
        let e = propre(e, TEXTE_MAX);
        let ok = retrouves(&plat, &jetons(&e));
        let n = ok.iter().filter(|x| **x).count();
        if n > meilleur.0 || meilleur.1.is_empty() {
            meilleur = (n, e, ok);
        }
    }
    let mut k = 0;
    let mut bons = 0;
    let detail: Vec<Value> = mots
        .iter()
        .map(|(mot, j)| {
            let ok = meilleur.2[k..k + j.len()].iter().all(|x| *x);
            k += j.len();
            bons += ok as usize;
            json!({ "mot": mot, "ok": ok })
        })
        .collect();
    Ok(json!({ "mots": detail, "bons": bons, "total": mots.len(), "entendu": meilleur.1, "parfait": bons == mots.len() }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn c(attendu: &str, entendus: &[&str]) -> Value {
        comparer(attendu, &entendus.iter().map(|s| s.to_string()).collect::<Vec<_>>()).unwrap()
    }
    fn rates(v: &Value) -> Vec<String> {
        v["mots"].as_array().unwrap().iter().filter(|m| m["ok"] == false).map(|m| m["mot"].as_str().unwrap().to_string()).collect()
    }

    #[test]
    fn phrase_exacte_malgre_la_ponctuation_et_la_casse() {
        let v = c("Yesterday, I didn't find the problem.", &["yesterday I did not find the problem"]);
        assert_eq!((v["parfait"].as_bool(), v["bons"].as_u64(), v["total"].as_u64()), (Some(true), Some(6), Some(6)));
        assert!(c("It depends on the operator.", &["It depends on the operator"])["parfait"] == true);
        assert!(c("I’m a good mechanic", &["I am a good mechanic"])["parfait"] == true);
        assert!(c("At two or three a.m.", &["at 2 or 3 AM"])["parfait"] == true);
        assert!(c("I can't find it", &["I cannot find it"])["parfait"] == true);
        assert!(c("I repaired my mom's iPad.", &["I repaired my mom's iPad"])["parfait"] == true);
    }

    #[test]
    fn mots_manques_signales() {
        let v = c("It depends on the operator.", &["it depend of the operator"]);
        assert_eq!(rates(&v), vec!["depends", "on"]);
        assert_eq!((v["bons"].as_u64(), v["parfait"].as_bool()), (Some(3), Some(false)));
        // une contraction ratée à moitié : le mot entier est à revoir
        assert_eq!(rates(&c("I didn't work", &["I did work"])), vec!["didn't"]);
        // mots en trop ou dans le désordre
        assert!(c("I went to work", &["well I went to to work yesterday"])["parfait"] == true);
        assert_eq!(rates(&c("I took my tools", &["tools my took I"])).len(), 3);
    }

    #[test]
    fn meilleure_proposition_gardee() {
        let v = c("The blade was blunt.", &["the blade was blonde", "the blade was blunt", "blade"]);
        assert_eq!((v["parfait"].as_bool(), v["entendu"].as_str()), (Some(true), Some("the blade was blunt")));
    }

    #[test]
    fn rien_entendu_ou_entrees_piegees() {
        let v = c("See you tomorrow.", &[]);
        assert_eq!((v["bons"].as_u64(), v["entendu"].as_str()), (Some(0), Some("")));
        assert_eq!(c("See you tomorrow.", &[""])["bons"], 0);
        assert!(comparer("  ...  ", &["x".into()]).is_err());
        let long = "word ".repeat(500);
        let v = c(&long, &[&long, &long, &long, &long, &long, &long, &long]);
        assert!(v["total"].as_u64().unwrap() <= 61); // 300 caractères au plus
    }
}
