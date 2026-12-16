# MonProf

Mon évolution en anglais, à partir des bilans que mon prof (un projet Claude) envoie après chaque cours : ce qu'on a appris, ce que je dois encore bosser, et des cartes pour réviser.

## Comment ça marche

1. Après le cours, le prof donne un fichier de bilan (format `monprof-bilan`, version 1 ; exemple inventé : `tests/exemple-bilan.json`).
2. Je l'ouvre dans MonProf : « Ouvrir avec MonProf » sur le téléphone, ou le bouton « + ».
3. MonProf vérifie le bilan, l'enregistre et met à jour : Évolution, Appris, À bosser, Réviser.

**Aucun vrai bilan dans ce dépôt : il est public.**

## Contenu

- `coeur/` : le cœur (Rust), commun à l'appli et au site : lecture des bilans, points à bosser, révisions.
- `android/` : l'appli Android (interface Kotlin, pont `android/rust` vers le cœur). Les données restent sur le téléphone. Voix anglaise et mode « Répéter » sur l'appareil. Deux permissions : le micro, et le réseau pour la seule synchronisation avec le site (HTTPS, adresse Tailscale).
- `serveur/` + `web/` : le site (serveur Rust, pages sans bibliothèque externe). L'appli affiche les mêmes pages.
- `.github/workflows/publier.yml` : à chaque envoi sur `main`, contrôles, image du site `ghcr.io/cedwik/monprof`, et fabrication de l'APK.
- `zimaos-app.yaml` : installation du site sur ZimaOS, port **18490**. Remplacer `CHANGEZ-MOI` par un code d'au moins 8 caractères.

## Essayer le site sur son ordinateur

```
cd serveur && cargo build --release && cd ..
MONPROF_CODE=un-code-a-moi MONPROF_DATA=./data MONPROF_WEB=web serveur/target/release/monprof-serveur
```
Puis ouvrir http://127.0.0.1:8490 et choisir `tests/exemple-bilan.json`.
