# MonProf

Mon évolution en anglais : ce qu'on a appris avec le prof, ce que je dois encore bosser, et des cartes pour réviser.

## Comment ça marche

1. Le prof d'anglais (un projet Claude) reçoit une fois la consigne `docs/consigne-prof.txt` (aussi dans le site : Réglages).
2. À la fin de chaque leçon, il écrit un **bilan**. Je le copie et le colle dans le site (bouton « + »).
3. Le site vérifie le bilan, l'enregistre et met à jour : Évolution, Appris, À bosser, Réviser.
4. Avant une leçon : « Copier pour le prof » (onglet À bosser) lui donne mes points faibles du moment.

Les leçons restent sur le Zima (`/DATA/AppData/monprof`). **Aucun bilan dans ce dépôt : il est public.**

## Contenu

- `serveur/` : le serveur (Rust). `web/` : le site, sans bibliothèque externe. `tests/` : contrôles par HTTP.
- `Dockerfile`, `.github/workflows/publier.yml` : à chaque envoi sur `main`, contrôles puis image `ghcr.io/cedwik/monprof`.
- `zimaos-app.yaml` : installation sur ZimaOS, port **18490**. Remplacer `CHANGEZ-MOI` par un code d'au moins 8 caractères.

## Essayer sur son ordinateur

```
cd serveur && cargo build --release && cd ..
MONPROF_CODE=un-code-a-moi MONPROF_DATA=./data MONPROF_WEB=web serveur/target/release/monprof-serveur
```
Puis ouvrir http://127.0.0.1:8490 et coller `tests/exemple-bilan.json`.
