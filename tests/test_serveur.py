#!/usr/bin/env python3
"""Contrôles par HTTP du serveur MonProf (serveur vide lancé à part).
Usage : python3 tests/test_serveur.py http://127.0.0.1:8490 <code>"""
import json, sys, urllib.request, urllib.error, socket, os

BASE, CODE = sys.argv[1].rstrip("/"), sys.argv[2]
ICI = os.path.dirname(os.path.abspath(__file__))
ok = ko = 0

def check(nom, cond, detail=""):
    global ok, ko
    if cond: ok += 1
    else:
        ko += 1
        print(f"ÉCHEC : {nom} {detail}")

def call(method, path, body=None, cookie=None, entete=True, brut=None):
    data = brut if brut is not None else (json.dumps(body).encode() if body is not None else None)
    rq = urllib.request.Request(BASE + path, data=data, method=method)
    if entete and method != "GET": rq.add_header("X-MonProf", "1")
    if data is not None: rq.add_header("Content-Type", "application/json")
    if cookie: rq.add_header("Cookie", cookie)
    try:
        r = urllib.request.urlopen(rq, timeout=10)
    except urllib.error.HTTPError as e:
        r = e
    txt = r.read()
    try: j = json.loads(txt)
    except Exception: j = None
    return r.status if hasattr(r, "status") else r.code, j, r.headers, txt

# --- Sans connexion ---
st, j, hd, txt = call("GET", "/")
check("page d'accueil", st == 200 and b'data-version="5"' in txt)
check("CSP", "script-src 'self'" in hd.get("Content-Security-Policy", "") and hd.get("X-Frame-Options") == "DENY" and hd.get("X-Content-Type-Options") == "nosniff")
check("fichier du site inconnu", call("GET", "/consigne.txt")[0] == 404)
for p in ["/../serveur/Cargo.toml", "/..%2f..%2fetc%2fpasswd", "/.env", "/sessions.json", "/lecons.json", "/a/b", "/%2e%2e/x"]:
    check("fichier refusé " + p, call("GET", p)[0] == 404)
st, j, _, _ = call("GET", "/api/etat")
check("état sans connexion", st == 200 and j["connecte"] is False and j["version"] == 5)
for m, p in [("GET", "/api/tout?jour=2026-12-15"), ("GET", "/api/revision?jour=2026-12-15"), ("POST", "/api/bilans"), ("POST", "/api/revision"), ("PUT", "/api/point"), ("DELETE", "/api/lecon/1")]:
    check(f"401 sans connexion {m} {p}", call(m, p, {} if m != "GET" else None)[0] == 401)
check("connexion sans en-tête refusée", call("POST", "/api/connexion", {"code": CODE}, entete=False)[0] == 403)
check("mauvais code", call("POST", "/api/connexion", {"code": "faux-code-000"})[0] == 401)
check("faux cookie", call("GET", "/api/tout?jour=2026-12-15", cookie="mp_session=" + "a" * 64)[0] == 401)

st, j, hd, _ = call("POST", "/api/connexion", {"code": " " + CODE + " "})
sc = hd.get("Set-Cookie", "")
check("connexion", st == 200 and "HttpOnly" in sc and "SameSite=Strict" in sc)
C = sc.split(";")[0]

# --- Connecté, serveur vide ---
st, j, _, _ = call("GET", "/api/tout?jour=2026-12-15", cookie=C)
check("tout, vide", st == 200 and j["lecons"] == [] and j["evolution"]["lecons"] == 0 and j["evolution"]["depuis"] is None)
check("jour illisible", call("GET", "/api/tout?jour=demain", cookie=C)[0] == 400)
check("jour absent", call("GET", "/api/tout", cookie=C)[0] == 400)
check("écriture sans en-tête refusée", call("POST", "/api/bilans", {"texte": "x"}, cookie=C, entete=False)[0] == 403)
check("données illisibles", call("POST", "/api/bilans", cookie=C, brut=b"{oups")[0] == 400)
st, j, _, _ = call("POST", "/api/bilans", {"texte": "bonjour"}, cookie=C)
check("texte sans bilan", st == 400 and "bilan" in j["erreur"])
check("texte pas une chaîne", call("POST", "/api/bilans", {"texte": 12}, cookie=C)[0] == 400)
check("envoi trop gros", call("POST", "/api/bilans", {"texte": "a" * 400000}, cookie=C)[0] == 413)

BILAN = open(os.path.join(ICI, "exemple-bilan.json"), encoding="utf-8").read()
texte = "Voici ton bilan :\n```json\n" + BILAN + "\n```\nÀ demain !"
st, j, _, _ = call("POST", "/api/bilans", {"texte": texte}, cookie=C)
check("aperçu", st == 200 and j["existe"] is False and j["lecon"]["numero"] == 1 and len(j["lecon"]["appris"]) == 5 and len(j["lecon"]["revisions"]) == 2)
check("aperçu n'enregistre rien", call("GET", "/api/tout?jour=2026-12-15", cookie=C)[1]["lecons"] == [])
st, j, _, _ = call("POST", "/api/bilans", {"texte": BILAN, "enregistrer": True}, cookie=C)
check("enregistrement (fichier brut)", st == 200 and j["remplacee"] is False and j["lecon"]["id"] > 0)
ID = j["lecon"]["id"]
st, j, _, _ = call("POST", "/api/bilans", {"texte": texte}, cookie=C)
check("aperçu signale le doublon", j["existe"] is True)
st, j, _, _ = call("POST", "/api/bilans", {"texte": texte, "enregistrer": True}, cookie=C)
check("même séance remplacée, pas doublée", j["remplacee"] is True and j["lecon"]["id"] == ID)
check("ancien format refusé", call("POST", "/api/bilans", {"texte": '{"monprof":1,"date":"2026-12-15","resume":"x"}'}, cookie=C)[0] == 400)

# du HTML dans un bilan reste du texte (le site l'affiche avec textContent) et les caractères de contrôle partent
mechant = json.dumps({"format": "monprof-bilan", "version": 1, "seance": {"date": "2026-12-08", "numero": 0, "themes": ["<img src=x onerror=alert(1)>"]},
                      "evolution": {"commentaire": "a\u0000b‮c", "niveau_estime": "<b>"},
                      "appris": {"<script>": [{"en": "<script>alert(1)</script>", "fr": "x"}]},
                      "a_bosser": [{"point": "le passé des verbes  IRRÉGULIERS.", "constat": "encore", "priorite": 3}]})
st, j, _, _ = call("POST", "/api/bilans", {"texte": mechant, "enregistrer": True}, cookie=C)
check("bilan piégé gardé comme texte", st == 200 and j["lecon"]["appris"][0]["type"] == "autre" and j["lecon"]["commentaire"] == "a bc" and j["lecon"]["niveau"] == "")
ID2 = j["lecon"]["id"]

st, j, _, _ = call("GET", "/api/tout?jour=2026-12-16", cookie=C)
e = j["evolution"]
check("séances triées par date", [l["date"] for l in j["lecons"]] == ["2026-12-08", "2026-12-15"])
check("évolution", e["lecons"] == 2 and e["niveau"] == "A2" and e["appris"] == 6 and e["depuis"] == 1 and e["recentes"] == 2, str(e))
check("série", [p["appris"] for p in e["serie"]] == [1, 6])
pts = j["points"]
check("points à bosser regroupés", len(pts) == 2 and pts[0]["sujet"] == "Le passé des verbes irréguliers" and pts[0]["fois"] == 2 and pts[0]["priorite"] == 1, str(pts)[:300])
check("cartes comptées", e["cartes"] == 6 and e["dues"] == 6 and e["sues"] == 0, str(e))
K = pts[0]["cle"]

check("point inconnu", call("PUT", "/api/point", {"cle": "zzz", "acquis": True, "jour": "2026-12-16"}, cookie=C)[0] == 404)
check("point sans réponse", call("PUT", "/api/point", {"cle": K, "jour": "2026-12-16"}, cookie=C)[0] == 400)
check("point maîtrisé à la main", call("PUT", "/api/point", {"cle": K, "acquis": True, "jour": "2026-12-16"}, cookie=C)[0] == 200)
j = call("GET", "/api/tout?jour=2026-12-16", cookie=C)[1]
p = [x for x in j["points"] if x["cle"] == K][0]
check("maîtrisé affiché et rangé après", p["acquis"] is True and p["acquisLe"] == "2026-12-16" and j["points"][-1]["cle"] == K and j["evolution"]["aTravailler"] == 1)
call("PUT", "/api/point", {"cle": K, "acquis": False, "jour": "2026-12-16"}, cookie=C)
check("remis à bosser", call("GET", "/api/tout?jour=2026-12-16", cookie=C)[1]["evolution"]["aTravailler"] == 2)

# --- Révisions ---
st, j, _, _ = call("GET", "/api/revision?jour=2026-12-16", cookie=C)
check("cartes à revoir, phrases du prof d'abord", st == 200 and j["dues"] == 6 and len(j["cartes"]) == 6 and j["cartes"][0]["phrase"] is True and j["cartes"][-1]["phrase"] is False)
c0, c1 = j["cartes"][0]["cle"], j["cartes"][-1]["cle"]
check("carte inconnue", call("POST", "/api/revision", {"cle": "zzz", "ok": True, "jour": "2026-12-16"}, cookie=C)[0] == 404)
check("réponse sans oui/non", call("POST", "/api/revision", {"cle": c0, "jour": "2026-12-16"}, cookie=C)[0] == 400)
check("réponse, jour illisible", call("POST", "/api/revision", {"cle": c0, "ok": True, "jour": "16/12"}, cookie=C)[0] == 400)
st, j, _, _ = call("POST", "/api/revision", {"cle": c0, "ok": True, "jour": "2026-12-16"}, cookie=C)
check("carte sue : demain", st == 200 and j == {"boite": 1, "du": "2026-12-17"})
st, j, _, _ = call("POST", "/api/revision", {"cle": c1, "ok": False, "jour": "2026-12-16"}, cookie=C)
check("carte ratée : aujourd'hui", j == {"boite": 0, "du": "2026-12-16"})
j = call("GET", "/api/revision?jour=2026-12-16", cookie=C)[1]
check("ratée en premier, sue partie", j["dues"] == 5 and j["cartes"][0]["cle"] == c1)

# --- Profil : prénom et photo du menu ---
PHOTO = "data:image/jpeg;base64," + "A" * 400
st, j, _, _ = call("PUT", "/api/profil", {"nom": "  Cédric  ", "photo": PHOTO}, cookie=C)
check("profil enregistré", st == 200 and (j["profil"]["nom"], j["profil"]["photo"]) == ("Cédric", PHOTO))
check("profil rendu avec le reste", call("GET", "/api/tout?jour=2026-12-16", cookie=C)[1]["profil"]["nom"] == "Cédric")
for mauvaise in ["data:image/svg+xml;base64," + "A" * 400, "javascript:alert(1)", "https://exemple.invalid/a.jpg", "data:image/jpeg;base64,\"><script>", "data:image/jpeg;base64," + "A" * 200000]:
    check("photo refusée " + mauvaise[:28], call("PUT", "/api/profil", {"photo": mauvaise}, cookie=C)[0] == 400)
check("photo pas une chaîne", call("PUT", "/api/profil", {"photo": 3}, cookie=C)[0] == 400)
check("photo refusée : l'ancienne reste", call("GET", "/api/tout?jour=2026-12-16", cookie=C)[1]["profil"]["photo"] == PHOTO)
st, j, _, _ = call("PUT", "/api/profil", {"photo": ""}, cookie=C)
check("photo retirée, prénom gardé", (j["profil"]["nom"], j["profil"]["photo"]) == ("Cédric", ""))
check("prénom plafonné à 40", len(call("PUT", "/api/profil", {"nom": "x" * 500}, cookie=C)[1]["profil"]["nom"]) == 40)
check("profil sans connexion", call("PUT", "/api/profil", {"nom": "x"})[0] == 401)

# --- Répéter : toutes les cartes, comparaison mot par mot ---
st, j, _, _ = call("GET", "/api/cartes", cookie=C)
check("toutes les cartes, phrases d'abord", st == 200 and len(j["cartes"]) == 6 and j["cartes"][0]["phrase"] is True and j["cartes"][-1]["phrase"] is False)
st, j, _, _ = call("POST", "/api/comparer", {"attendu": "Yesterday, I ate fish.", "entendus": ["yesterday I eat fish", "yesterday I ate fish"]}, cookie=C)
check("comparaison : meilleure proposition", st == 200 and j["parfait"] is True and j["entendu"] == "yesterday I ate fish")
st, j, _, _ = call("POST", "/api/comparer", {"attendu": "I'd like a table for two.", "entendus": ["I would like a table of 2"]}, cookie=C)
check("comparaison : mot manqué signalé", j["parfait"] is False and [m["mot"] for m in j["mots"] if not m["ok"]] == ["for"], str(j))
check("comparaison : rien entendu", call("POST", "/api/comparer", {"attendu": "Hello", "entendus": []}, cookie=C)[1]["bons"] == 0)
check("comparaison : phrase vide refusée", call("POST", "/api/comparer", {"attendu": "", "entendus": ["x"]}, cookie=C)[0] == 400)
check("comparaison : types inattendus", call("POST", "/api/comparer", {"attendu": "Hello", "entendus": "non"}, cookie=C)[0] == 200)
check("comparaison sans connexion", call("POST", "/api/comparer", {"attendu": "Hello", "entendus": []})[0] == 401)

# --- Synchronisation avec l'appli (identifiée par le code, dans un en-tête) ---
def synchro(etat, code=CODE, entete=True):
    rq = urllib.request.Request(BASE + "/api/synchro", data=json.dumps(etat).encode(), method="POST")
    if entete: rq.add_header("X-MonProf", "1")
    if code is not None: rq.add_header("X-MonProf-Code", code)
    rq.add_header("Content-Type", "application/json")
    try: r = urllib.request.urlopen(rq, timeout=10)
    except urllib.error.HTTPError as e: r = e
    txt = r.read()
    try: return (r.status if hasattr(r, "status") else r.code), json.loads(txt)
    except Exception: return (r.status if hasattr(r, "status") else r.code), None
VIDE = {"format": "monprof-synchro", "version": 1}
check("synchro sans code", synchro(VIDE, code=None)[0] == 401)
check("synchro sans en-tête de protection", synchro(VIDE, entete=False)[0] == 403)
check("synchro, format inconnu", synchro({"format": "autre", "version": 1})[0] == 400)
st, site = synchro(VIDE)
check("synchro : le site rend son état", st == 200 and len(site["lecons"]) == 2 and site["profil"]["nom"] == "x" * 40 and len(site["cartes"]) == 2, str(site)[:200])
tel = json.loads(json.dumps(site))
nouvelle = json.loads(json.dumps(site["lecons"][1])); nouvelle.update(date="2026-12-20", numero=3, id=555, ajout=site["lecons"][1]["ajout"] + 10)
tel["lecons"] = [nouvelle, {"date": "n'importe quoi"}]
tel["profil"] = {"nom": "Cédric", "photo": "", "m": site["profil"]["m"] + 10}
tel["supprimees"] = {site["lecons"][0]["date"] + "|0|" + "<img src=x onerror=alert(1)>".lower(): 9999999999999}
st, commun = synchro(tel)
check("synchro : séance du téléphone ajoutée, élément illisible ignoré", st == 200 and [l["date"] for l in commun["lecons"]][-1] == "2026-12-20", str([l["date"] for l in commun["lecons"]]))
check("synchro : suppression venue du téléphone appliquée", len(commun["lecons"]) == 2 and "2026-12-08" not in [l["date"] for l in commun["lecons"]])
check("synchro : profil le plus récent gardé", commun["profil"]["nom"] == "Cédric")
st2, encore = synchro(commun)
check("synchro : recommencer ne change rien", encore == commun)
j = call("GET", "/api/tout?jour=2026-12-21", cookie=C)[1]
check("synchro : visible sur le site", j["evolution"]["lecons"] == 2 and j["profil"]["nom"] == "Cédric")
check("le code en en-tête n'ouvre que la synchronisation", urllib.request.Request and call("GET", "/api/tout?jour=2026-12-21")[0] == 401)
ID2 = [l["id"] for l in j["lecons"] if l["date"] == "2026-12-20"][0]

# --- Suppression ---
check("leçon inconnue", call("DELETE", "/api/lecon/123", cookie=C)[0] == 404)
check("identifiant illisible", call("DELETE", "/api/lecon/abc", cookie=C)[0] == 404)
check("suppression", call("DELETE", f"/api/lecon/{ID2}", cookie=C)[0] == 200)
j = call("GET", "/api/tout?jour=2026-12-16", cookie=C)[1]
check("après suppression", j["evolution"]["lecons"] == 1 and j["evolution"]["cartes"] == 5 and j["points"][0]["fois"] == 1)
check("suppression retenue pour la synchronisation", len(synchro(VIDE)[1]["supprimees"]) == 2)
check("adresse inconnue", call("GET", "/api/nimporte", cookie=C)[0] == 404)

# --- Un Content-Length énorme n'arrête pas le serveur ---
h, p = BASE.split("//")[1].split(":")
s = socket.create_connection((h, int(p)), timeout=5)
s.sendall(b"POST /api/bilans HTTP/1.1\r\nHost: x\r\nX-MonProf: 1\r\nContent-Length: 99999999999\r\n\r\nabc")
rep = s.recv(200); s.close()
check("Content-Length énorme : 413", b" 413 " in rep, repr(rep[:40]))
check("serveur toujours en vie", call("GET", "/api/etat")[0] == 200)

# --- Déconnexion, puis blocage après 5 mauvais codes ---
check("déconnexion", call("POST", "/api/deconnexion", cookie=C)[0] == 200)
check("session fermée", call("GET", "/api/tout?jour=2026-12-16", cookie=C)[0] == 401)
codes = [call("POST", "/api/connexion", {"code": f"faux-{i}-000000"})[0] for i in range(6)]
check("blocage après 5 essais", codes[-1] == 429 and codes[0] == 401, str(codes))
check("bon code refusé pendant le blocage", call("POST", "/api/connexion", {"code": CODE})[0] == 429)
check("synchro refusée pendant le blocage", synchro(VIDE)[0] == 429)

print(f"{ok} contrôles réussis, {ko} échec(s)")
sys.exit(1 if ko else 0)
