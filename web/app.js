'use strict';
/* MonProf : site. Le serveur vérifie et calcule tout ; ici, seulement l'affichage.
   Tout texte venu des bilans est posé avec textContent, jamais interprété comme du HTML. */

const $ = (s, r = document) => r.querySelector(s);
const SVG = 'http://www.w3.org/2000/svg';
const S = { data: null, filtre: '', cherche: '', rev: null, rep: null, recu: '' };
/* Dans l'appli Android, le cœur Rust est appelé directement (pas de réseau, pas de connexion). */
const NATIF = typeof window.MonProfNative !== 'undefined';

function h(tag, attrs, ...kids) {
  const e = document.createElement(tag);
  for (const [k, v] of Object.entries(attrs || {})) {
    if (v == null || v === false) continue;
    if (k === 'text') e.textContent = v;
    else if (k.startsWith('on')) e.addEventListener(k.slice(2), v);
    else e.setAttribute(k, v === true ? '' : v);
  }
  for (const k of kids.flat(Infinity)) if (k != null && k !== false) e.append(k);
  return e;
}
function s(tag, attrs, ...kids) {
  const e = document.createElementNS(SVG, tag);
  for (const [k, v] of Object.entries(attrs || {})) {
    if (k === 'text') e.textContent = v; else if (k.startsWith('on')) e.addEventListener(k.slice(2), v); else e.setAttribute(k, v);
  }
  e.append(...kids.flat(Infinity).filter(Boolean));
  return e;
}
const ICONS = {
  courbe: 'M3 17l5-6 4 3 6-8M3 21h18', livre: 'M4 5a2 2 0 0 1 2-2h13v16H6a2 2 0 0 0-2 2zM4 5v16M9 8h6',
  cible: 'M12 21a9 9 0 1 0 0-18 9 9 0 0 0 0 18zM12 16a4 4 0 1 0 0-8 4 4 0 0 0 0 8zM12 12h.01',
  cartes: 'M7 4h11a2 2 0 0 1 2 2v11M4 8h12v12H4z', plus: 'M12 5v14M5 12h14',
  roue: 'M4 6h10M18 6h2M4 12h2M10 12h10M4 18h12M20 18h0M16 4v4M8 10v4M18 16v4',
  retour: 'M15 5l-7 7 7 7',
  son: 'M4 9v6h4l5 4V5L8 9zM16 9a4 4 0 0 1 0 6M18.5 6.5a8 8 0 0 1 0 11',
  personne: 'M12 12a4 4 0 1 0 0-8 4 4 0 0 0 0 8zM4 21a8 8 0 0 1 16 0',
  info: 'M12 21a9 9 0 1 0 0-18 9 9 0 0 0 0 18zM12 11v6M12 7.5h.01',
  nuage: 'M7 18a4 4 0 0 1-.5-8A6 6 0 0 1 18 9.500a4.300 4.300 0 0 1-.500 8.500zM9.500 13l2.500-2.500 2.500 2.500M12 10.500v5',
  micro: 'M12 3a3 3 0 0 0-3 3v6a3 3 0 0 0 6 0V6a3 3 0 0 0-3-3zM6 11a6 6 0 0 0 12 0M12 17v4',
};
const icon = n => s('svg', { class: 'i', viewBox: '0 0 24 24', 'aria-hidden': 'true' }, s('path', { d: ICONS[n] }));

const pad = n => String(n).padStart(2, '0');
function today() { const d = new Date(); return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}`; }
function fr(date, court) {
  const [y, m, d] = date.split('-');
  return court ? `${d}/${m}` : `${d}/${m}/${y}`;
}
const pluriel = (n, mot, mots) => `${n} ${n > 1 ? (mots || mot + 's') : mot}`;
const TYPES = { expression: 'Expression', vocabulaire: 'Vocabulaire', grammaire: 'Grammaire', prononciation: 'Prononciation', autre: 'Autre' };
const titre = l => l.numero ? `Séance ${l.numero}` : (l.themes[0] || l.genre || 'Séance');

async function api(method, url, body) {
  if (NATIF) {
    const r = JSON.parse(window.MonProfNative.appel(method, url, body ? JSON.stringify(body) : ''));
    if (r.status !== 200) throw new Error((r.body && r.body.erreur) || 'L\'appli a refusé.');
    return r.body;
  }
  const r = await fetch(url, {
    method, credentials: 'same-origin',
    headers: method === 'GET' ? {} : { 'Content-Type': 'application/json', 'X-MonProf': '1' },
    body: body ? JSON.stringify(body) : undefined,
  });
  let j = {};
  try { j = await r.json(); } catch (e) { /* réponse vide */ }
  if (r.status === 401 && url !== '/api/connexion') { showLogin(); throw new Error('Connexion nécessaire.'); }
  if (!r.ok) throw new Error(j.erreur || 'Le serveur a refusé.');
  return j;
}

/* Voix du téléphone (appli seulement) : lit une phrase en anglais. */
const parler = (texte, lent) => { if (NATIF) window.MonProfNative.parler(String(texte), !!lent); };
const boutonSon = texte => NATIF ? h('button', { class: 'icon-btn son', type: 'button', 'aria-label': 'Écouter', onclick: ev => { ev.preventDefault(); ev.stopPropagation(); parler(texte); } }, icon('son')) : null;

let toastTimer = 0;
function toast(msg) {
  $('.toast')?.remove();
  document.body.append(h('div', { class: 'toast', role: 'status', text: msg }));
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => $('.toast')?.remove(), 3500);
}

async function copier(texte) {
  try {
    if (navigator.clipboard && window.isSecureContext) await navigator.clipboard.writeText(texte);
    else {
      // en http (Tailscale sans https), le presse-papiers moderne est refusé : ancienne méthode
      const t = h('textarea', { class: 'sr', 'aria-hidden': 'true' });
      t.value = texte; document.body.append(t); t.select();
      const ok = document.execCommand('copy'); t.remove();
      if (!ok) throw new Error();
    }
    toast('Copié.');
  } catch (e) { toast('Copie impossible : sélectionnez le texte à la main.'); }
}

// ---------- Pastille de version (standard du projet) ----------

const V = { loaded: document.body.dataset.version || 'dev', maj: document.body.dataset.maj || '', state: 'ok', next: 0, timer: 0 };
function renderBadge() {
  let b = $('.ver-badge');
  if (!b) { b = h('div', { class: 'ver-badge', onclick: () => { if (V.state === 'ready') location.reload(); } }); document.body.append(b); }
  const parts = [V.loaded === 'dev' ? 'dev' : 'v' + V.loaded];
  const d = new Date(V.maj);
  if (V.maj && !isNaN(d)) parts.push(`${pad(d.getDate())}/${pad(d.getMonth() + 1)} ${pad(d.getHours())}:${pad(d.getMinutes())}`);
  parts.push({ ok: 'à jour', busy: `n° ${V.next} en cours d'installation`, down: 'serveur en redémarrage…', ready: 'nouvelle version installée · recharger', dev: 'version de développement' }[V.state]);
  b.className = 'ver-badge ' + (V.state === 'down' ? 'busy' : V.state);
  b.replaceChildren(h('i', { class: 'dot' }), h('span', { text: parts.join(' · ') }));
  b.title = V.state === 'ready' ? 'Toucher pour recharger' : '';
}
async function checkVersion() {
  clearTimeout(V.timer);
  let delay = 180000;
  try {
    const e = await (await fetch('/api/etat', { credentials: 'same-origin' })).json();
    if (V.loaded === 'dev' || !e.version) V.state = 'dev';
    else if (e.version > +V.loaded) V.state = 'ready';
    else if (e.suivante > e.version) { V.state = 'busy'; V.next = e.suivante; delay = 30000; }
    else V.state = 'ok';
  } catch (err) { V.state = 'down'; delay = 10000; }
  renderBadge();
  V.timer = setTimeout(checkVersion, delay);
}
document.addEventListener('visibilitychange', () => { if (!document.hidden) checkVersion(); });

// ---------- Graphique : une courbe, une échelle ----------

function courbe(points, { max, unite, titre }) {
  const box = h('div', { class: 'graphe' });
  const draw = () => {
    const W = Math.max(280, box.clientWidth || 600), H = 190, L = 30, R = 34, T = 12, B = 26;
    const top = max || Math.max(4, Math.ceil(Math.max(...points.map(p => p.y)) / 4) * 4);
    const x = i => points.length === 1 ? L + (W - L - R) / 2 : L + i * (W - L - R) / (points.length - 1);
    const y = v => T + (H - T - B) * (1 - v / top);
    const svg = s('svg', { viewBox: `0 0 ${W} ${H}`, role: 'img', 'aria-label': titre });
    for (let k = 0; k <= 4; k++) {
      const v = top * k / 4;
      svg.append(s('line', { class: 'grille', x1: L, x2: W - R, y1: y(v), y2: y(v) }), s('text', { class: 'axe', x: L - 6, y: y(v) + 4, 'text-anchor': 'end', text: String(Math.round(v * 10) / 10).replace('.', ',') }));
    }
    // étiquettes de dates : la première, la dernière, et celles qui tiennent entre les deux
    const pas = Math.max(1, Math.ceil(points.length / Math.max(2, Math.floor((W - L - R) / 56))));
    points.forEach((p, i) => { if (i % pas === 0 || i === points.length - 1) { if (i !== points.length - 1 && points.length - 1 - i < pas * 0.6) return; svg.append(s('text', { class: 'axe', x: x(i), y: H - 8, 'text-anchor': 'middle', text: fr(p.date, true) })); } });
    const d = points.map((p, i) => `${i ? 'L' : 'M'}${x(i).toFixed(1)} ${y(p.y).toFixed(1)}`).join(' ');
    if (points.length > 1) svg.append(s('path', { class: 'aire', d: `${d} L${x(points.length - 1)} ${y(0)} L${x(0)} ${y(0)} Z` }), s('path', { class: 'trait', d }));
    const fil = s('line', { class: 'fil', y1: T, y2: H - B, visibility: 'hidden' });
    svg.append(fil);
    const dots = points.map((p, i) => s('circle', { class: 'pt', cx: x(i), cy: y(p.y), r: points.length > 24 ? 0 : 4 }));
    svg.append(...dots);
    const last = points[points.length - 1];
    svg.append(s('text', { class: 'fin', x: x(points.length - 1) + 8, y: y(last.y) + 4, text: String(last.y).replace('.', ',') }));
    const bulle = h('div', { class: 'bulle', hidden: true });
    const voir = i => {
      const p = points[i];
      fil.setAttribute('x1', x(i)); fil.setAttribute('x2', x(i)); fil.setAttribute('visibility', 'visible');
      dots.forEach((c, k) => c.setAttribute('r', k === i ? 6 : (points.length > 24 ? 0 : 4)));
      bulle.replaceChildren(h('b', { text: `${String(p.y).replace('.', ',')}${unite}` }), h('br'), `${fr(p.date)} · ${p.label}`);
      bulle.hidden = false;
      const k = box.clientWidth / W;
      bulle.style.left = Math.min(Math.max(x(i) * k, 110), box.clientWidth - 110) + 'px';
      bulle.style.top = (y(p.y) * k - 12) + 'px';
    };
    const cacher = () => { bulle.hidden = true; fil.setAttribute('visibility', 'hidden'); dots.forEach(c => c.setAttribute('r', points.length > 24 ? 0 : 4)); };
    const bande = points.length > 1 ? (W - L - R) / (points.length - 1) : W - L - R;
    points.forEach((p, i) => svg.append(s('rect', { class: 'zone', x: x(i) - bande / 2, y: 0, width: bande, height: H, onpointerenter: () => voir(i), onpointerdown: () => voir(i) })));
    svg.addEventListener('pointerleave', cacher);
    box.replaceChildren(svg, bulle);
  };
  requestAnimationFrame(draw);
  box._draw = draw;
  return box;
}
let resizeTimer = 0;
window.addEventListener('resize', () => { clearTimeout(resizeTimer); resizeTimer = setTimeout(() => document.querySelectorAll('.graphe').forEach(g => g._draw && g._draw()), 150); });

// ---------- Navigation ----------

const TABS = [['', 'Évolution', 'courbe'], ['appris', 'Appris', 'livre'], ['bosser', 'À bosser', 'cible'], ['reviser', 'Réviser', 'cartes']];
const route = () => location.hash.replace(/^#\/?/, '').split('/')[0];
const sousRoute = () => location.hash.replace(/^#\/?/, '').split('/')[1] || '';

/** Photo de profil (ou initiale) : entrée des réglages, comme sur les autres sites. */
function avatar(grand) {
  const p = (S.data && S.data.profil) || {};
  const nom = p.nom || 'Moi';
  const rond = p.photo ? h('img', { class: 'avatar' + (grand ? ' grand' : ''), src: p.photo, alt: '' })
    : h('span', { class: 'avatar' + (grand ? ' grand' : ''), text: nom.trim()[0].toUpperCase() });
  return grand ? rond : h('a', { class: 'icon-btn', href: '#/reglages/compte', 'aria-label': `Réglages et compte (${nom})`, title: nom }, rond);
}

function shell(titre, ...contenu) {
  const r = route();
  const e = S.data ? S.data.evolution : {};
  const tab = ([id, nom, ic]) => {
    const n = id === 'bosser' ? e.aTravailler : id === 'reviser' ? e.dues : 0;
    return h('a', { href: '#/' + id, class: r === id || (id === 'reviser' && r === 'repeter') ? 'on' : '', 'aria-current': r === id ? 'page' : null }, icon(ic), h('span', { text: nom }), n ? h('span', { class: 'pastille', text: n > 99 ? '99+' : String(n) }) : null);
  };
  const secondaire = r === 'ajouter' || r === 'reglages' || r === 'repeter';
  $('#app').replaceChildren(h('div', { class: 'shell' },
    h('header', { class: 'top' },
      secondaire ? h('a', { class: 'icon-btn', href: r === 'repeter' ? '#/reviser' : '#/', 'aria-label': 'Retour' }, icon('retour')) : null,
      h('h1', { class: 'label', text: `MonProf · ${titre}` }),
      r === 'reglages' ? null : avatar()),
    h('nav', { class: 'nav', 'aria-label': 'Onglets' }, tab(TABS[0]), tab(TABS[1]),
      h('a', { class: 'plus', href: '#/ajouter', 'aria-label': 'Ajouter un bilan', title: 'Ajouter un bilan' }, icon('plus')), tab(TABS[2]), tab(TABS[3])),
    h('main', { class: 'stack' }, ...contenu)));
}

async function charger() { S.data = await api('GET', '/api/tout?jour=' + today()); }

function render() {
  const r = route();
  if (r !== 'reviser') S.rev = null;
  if (r !== 'repeter') { S.rep = null; if (NATIF) window.MonProfNative.arreterVoix(); }
  ({ '': vueEvolution, appris: vueAppris, bosser: vueBosser, reviser: vueReviser, repeter: vueRepeter, ajouter: vueAjouter, reglages: vueReglages }[r] || vueEvolution)();
  window.scrollTo(0, 0);
}
window.addEventListener('hashchange', () => { if (S.data) render(); });

// ---------- Évolution ----------

function vide() {
  return h('div', { class: 'card stack' },
    h('h2', { text: 'Aucune séance pour l\'instant' }),
    h('p', { class: 'muted', text: 'MonProf se remplit avec le bilan que le prof d\'anglais envoie après chaque cours. Ouvrez-le ici pour voir votre évolution, ce qu\'on a appris et ce qui reste à bosser.' }),
    h('div', { class: 'row' }, h('a', { class: 'btn primary', href: '#/ajouter', text: 'Ajouter un bilan' })));
}

const puces = (titreBloc, lignes) => lignes && lignes.length ? h('section', { class: 'card stack' }, h('h2', { class: 'h3', text: titreBloc }), h('ul', { class: 'puces' }, lignes.map(x => h('li', { text: x })))) : null;

function vueEvolution() {
  const e = S.data.evolution;
  if (!e.lecons) return shell('Mon évolution', vide());
  const der = S.data.lecons[S.data.lecons.length - 1];
  const rythme = e.depuis === 0 ? 'Séance aujourd\'hui' : e.depuis === 1 ? 'Dernière séance hier' : e.depuis > 1 ? `Dernière séance il y a ${e.depuis} jours` : 'Prochaine séance à venir';
  const cumul = e.serie.map(p => ({ date: p.date, y: p.appris, label: p.numero ? `séance ${p.numero}` : 'séance' }));
  const pr = der.prochaine;
  shell('Mon évolution',
    h('div', { class: 'card hero' },
      h('div', { class: 'niveau' + (e.niveau ? '' : ' vide'), 'aria-label': 'Niveau', text: e.niveau || '?' }),
      h('div', { class: 'grow' },
        h('h2', { text: e.niveau ? `Niveau ${e.niveau}` : 'Niveau pas encore estimé' }),
        h('p', { class: 'muted', text: `${rythme} · ${pluriel(e.recentes, 'séance')} sur 30 jours` }),
        e.niveaux.length > 1 ? h('p', { class: 'small muted', text: e.niveaux.map(n => `${n.niveau} le ${fr(n.date)}`).join(' → ') }) : null),
      der.commentaire ? h('p', { class: 'large', text: der.commentaire }) : null),
    h('div', { class: 'tuiles' },
      h('a', { class: 'tuile', href: '#/appris' }, h('b', { text: String(e.lecons) }), h('span', { text: e.lecons > 1 ? 'séances' : 'séance' })),
      h('a', { class: 'tuile', href: '#/appris' }, h('b', { text: String(e.appris) }), h('span', { text: 'expressions, mots et règles appris' })),
      h('a', { class: 'tuile rouge', href: '#/bosser' }, h('b', { text: String(e.aTravailler) }), h('span', { text: e.aTravailler > 1 ? 'points à bosser' : 'point à bosser' })),
      h('a', { class: 'tuile vert', href: '#/bosser' }, h('b', { text: String(e.acquis) }), h('span', { text: e.acquis > 1 ? 'points maîtrisés' : 'point maîtrisé' })),
      h('a', { class: 'tuile', href: '#/reviser' }, h('b', { text: String(e.dues) }), h('span', { text: `${e.dues > 1 ? 'cartes' : 'carte'} à revoir sur ${e.cartes}` })),
      h('a', { class: 'tuile vert', href: '#/reviser' }, h('b', { text: String(e.sues) }), h('span', { text: e.sues > 1 ? 'cartes bien sues' : 'carte bien sue' }))),
    pr.ouverture || pr.objectifs.length || pr.rythme ? h('section', { class: 'card stack' }, h('h2', { class: 'h3', text: 'Prochaine séance' }),
      pr.ouverture ? h('p', { text: pr.ouverture }) : null,
      pr.objectifs.length ? h('ul', { class: 'puces' }, pr.objectifs.map(x => h('li', { text: x }))) : null,
      pr.rythme ? h('p', { class: 'small muted', text: `Rythme conseillé : ${pr.rythme}` }) : null) : null,
    puces(`Progrès pendant la séance du ${fr(der.date)}`, der.progres),
    puces('Points forts', der.forts),
    h('section', {}, h('h2', { class: 'h2', text: 'Expressions, mots et règles appris, en tout' }), h('div', { class: 'card stack' },
      courbe(cumul, { unite: '', titre: 'Points appris, cumul' }),
      h('div', { class: 'chips' }, Object.keys(TYPES).filter(k => e.parType[k]).map(k => h('span', { class: 'tag', text: `${TYPES[k]} : ${e.parType[k]}` }))))),
    h('details', {}, h('summary', { text: 'Voir les chiffres' }), h('div', { class: 'card defile' },
      h('table', { class: 'chiffres' }, h('thead', {}, h('tr', {}, ['Date', 'Séance', 'Appris en tout', 'Points à bosser'].map(x => h('th', { text: x })))),
        h('tbody', {}, e.serie.map(p => h('tr', {}, [fr(p.date), p.numero || '–', p.appris, p.aBosser].map(x => h('td', { text: String(x) })))))))));
}

// ---------- Appris ----------

function ligneItem(it, date) {
  return h('div', { class: 'item' },
    h('div', { class: 'row' }, h('span', { class: 'en grow', text: it.en || it.fr, lang: it.en ? 'en' : 'fr' }), it.en ? boutonSon(it.en) : null, h('span', { class: 'tag', text: TYPES[it.type] || it.type }), date ? h('span', { class: 'small muted', text: fr(date, true) }) : null),
    it.en && it.fr ? h('div', { text: it.fr }) : null,
    it.exemple ? h('div', { class: 'ex', text: it.exemple, lang: 'en' }) : null,
    it.note ? h('div', { class: 'small muted', text: it.note }) : null);
}

function vueAppris() {
  const lecons = [...S.data.lecons].reverse();
  if (!lecons.length) return shell('Ce qu\'on a appris', vide());
  const zone = h('div', { class: 'stack' });
  const liste = () => {
    const q = S.cherche.trim().toLowerCase();
    const garde = it => (!S.filtre || it.type === S.filtre) && (!q || [it.en, it.fr, it.exemple, it.note].some(x => x.toLowerCase().includes(q)));
    if (q || S.filtre) {
      const trouves = lecons.flatMap(l => l.appris.filter(garde).map(it => ligneItem(it, l.date)));
      zone.replaceChildren(h('div', { class: 'card' }, h('p', { class: 'muted small', text: pluriel(trouves.length, 'résultat') }), trouves));
    } else {
      zone.replaceChildren(...lecons.map((l, i) => h('details', { class: 'card lecon', open: i === 0 },
        h('summary', {}, h('span', { class: 'titre' }, h('b', { text: titre(l) }), h('br'), h('span', { class: 'small muted', text: [fr(l.date), l.mode, l.niveau, pluriel(l.appris.length, 'point')].filter(Boolean).join(' · ') }))),
        l.genre ? h('p', { class: 'muted', text: l.genre.charAt(0).toUpperCase() + l.genre.slice(1) }) : null,
        l.themes.length ? h('div', { class: 'chips' }, l.themes.map(x => h('span', { class: 'tag', text: x }))) : null,
        Object.keys(TYPES).filter(k => l.appris.some(it => it.type === k)).map(k => [h('h3', { class: 'h2', text: TYPES[k] }), l.appris.filter(it => it.type === k).map(it => ligneItem(it))]),
        l.a_bosser.length ? h('p', { class: 'small' }, h('span', { class: 'tag rouge', text: 'À bosser' }), ' ' + l.a_bosser.map(x => x.sujet).join(' · ')) : null,
        h('div', { class: 'row' }, h('button', { class: 'btn petit danger', type: 'button', text: 'Supprimer cette séance', onclick: async () => {
          if (!confirm(`Supprimer « ${titre(l)} » du ${fr(l.date)} ? Ses cartes de révision partent avec.`)) return;
          try { await api('DELETE', '/api/lecon/' + l.id); await charger(); render(); toast('Séance supprimée.'); synchroAuto(); } catch (e) { toast(e.message); }
        } })))));
    }
  };
  const chips = h('div', { class: 'chips' });
  const peindre = () => chips.replaceChildren(...[['', 'Tout'], ...Object.entries(TYPES)].map(([k, nom]) =>
    h('button', { class: 'chip' + (S.filtre === k ? ' on' : ''), type: 'button', 'aria-pressed': String(S.filtre === k), text: nom, onclick: () => { S.filtre = k; peindre(); liste(); } })));
  peindre(); liste();
  shell('Ce qu\'on a appris',
    h('input', { type: 'search', placeholder: 'Chercher un mot, en anglais ou en français', 'aria-label': 'Chercher', value: S.cherche, oninput: ev => { S.cherche = ev.target.value; liste(); } }),
    chips, zone);
}

// ---------- À bosser ----------

function briefing(points) {
  const lignes = points.map(p => `- ${p.sujet} (signalé ${p.fois} fois, dernière fois le ${fr(p.derniere)})`);
  return `Points à bosser (MonProf), au ${fr(today())}. Fais-moi travailler ceux-ci en priorité. S'ils reviennent dans le bilan, garde exactement le même intitulé dans « point » :\n${lignes.join('\n')}`;
}

function cartePoint(p) {
  const v = p.vus[p.vus.length - 1];
  const basculer = async acquis => {
    try { await api('PUT', '/api/point', { cle: p.cle, acquis, jour: today() }); await charger(); render(); toast(acquis ? 'Rangé dans les points maîtrisés.' : 'Remis à bosser.'); synchroAuto(); } catch (e) { toast(e.message); }
  };
  return h('div', { class: `card stack point${p.priorite > 3 ? ' g1' : ''}${p.acquis ? ' acquis' : ''}` },
    h('div', { class: 'row' }, h('h3', { class: 'grow', text: p.sujet }),
      p.acquis ? h('span', { class: 'tag vert', text: 'Maîtrisé' }) : h('span', { class: 'tag' + (p.priorite <= 3 ? ' rouge' : ''), text: `Priorité ${p.priorite}` })),
    h('p', { class: 'small muted', text: (p.fois > 1 ? `Signalé ${p.fois} fois · du ${fr(p.premiere)} au ${fr(p.derniere)}` : `Signalé le ${fr(p.derniere)}`) + (p.acquis && p.acquisLe ? ` · maîtrisé le ${fr(p.acquisLe)}` : '') }),
    v.constat ? h('p', { text: v.constat }) : null,
    v.conseil ? h('div', { class: 'faute' }, h('span', { class: 'small muted', text: 'Conseil du prof' }), h('b', { text: v.conseil })) : null,
    h('div', { class: 'row' }, p.acquis
      ? h('button', { class: 'btn petit', type: 'button', text: 'Remettre à bosser', onclick: () => basculer(false) })
      : h('button', { class: 'btn petit', type: 'button', text: 'Je le maîtrise', onclick: () => basculer(true) })));
}

function vueBosser() {
  const pts = S.data.points;
  if (!S.data.lecons.length) return shell('Ce que je dois bosser', vide());
  const cours = pts.filter(p => !p.acquis), acquis = pts.filter(p => p.acquis);
  shell('Ce que je dois bosser',
    cours.length ? h('div', { class: 'row' }, h('p', { class: 'grow muted', text: `${pluriel(cours.length, 'point')} en cours, dans l'ordre de priorité du prof.` }),
      h('button', { class: 'btn petit', type: 'button', text: 'Copier pour le prof', onclick: () => copier(briefing(cours)) }),
      h('a', { class: 'btn petit primary', href: '#/reviser', text: 'Réviser' }))
      : h('div', { class: 'card' }, h('p', { text: 'Rien à bosser pour l\'instant : aucun point en cours.' })),
    cours.map(cartePoint),
    acquis.length ? h('details', {}, h('summary', { text: `Maîtrisés (${acquis.length})` }), h('div', { class: 'stack' }, acquis.map(cartePoint))) : null);
}

// ---------- Réviser ----------

async function vueReviser() {
  if (!S.rev) {
    shell('Réviser', h('p', { class: 'muted', text: 'Chargement…' }));
    try {
      const r = await api('GET', '/api/revision?jour=' + today());
      S.rev = { file: r.cartes, dues: r.dues, total: r.total, fait: 0, bon: 0, rate: 0, vue: false, repasse: new Set(), n: r.cartes.length };
    } catch (e) { return shell('Réviser', h('p', { class: 'erreur', text: e.message })); }
    if (route() !== 'reviser') return;
  }
  const R = S.rev;
  if (!R.total) return shell('Réviser', h('div', { class: 'card stack' }, h('h2', { text: 'Pas encore de cartes' }),
    h('p', { class: 'muted', text: 'Les cartes viennent des bilans : les phrases à réviser choisies par le prof, puis les expressions et les mots appris.' })));
  if (!R.file.length) {
    const reste = R.dues - R.n;
    return shell('Réviser', h('div', { class: 'card stack' },
      h('h2', { text: R.fait ? 'Série terminée' : 'Rien à revoir aujourd\'hui' }),
      R.fait ? h('p', { text: `${pluriel(R.bon, 'carte sue', 'cartes sues')} du premier coup, ${R.rate} à revoir.` }) : h('p', { class: 'muted', text: `Les ${R.total} cartes sont à jour. Revenez demain.` }),
      R.fait && reste > 0 ? h('p', { class: 'muted', text: `Encore ${pluriel(reste, 'carte')} à voir aujourd'hui.` }) : null,
      h('div', { class: 'row' }, R.fait && (reste > 0 || R.rate) ? h('button', { class: 'btn primary', type: 'button', text: 'Continuer', onclick: () => { S.rev = null; vueReviser(); } }) : null,
        h('a', { class: 'btn', href: '#/', text: 'Mon évolution' }), lienRepeter())));
  }
  const c = R.file[0];
  const repondre = async ok => {
    try { await api('POST', '/api/revision', { cle: c.cle, ok, jour: today() }); } catch (e) { return toast(e.message); }
    R.file.shift(); R.vue = false;
    if (ok) R.bon += R.repasse.has(c.cle) ? 0 : 1;
    else if (!R.repasse.has(c.cle)) { R.rate++; R.repasse.add(c.cle); R.file.push(c); } // une ratée repasse une fois en fin de série
    R.fait++;
    if (!R.file.length) { try { await charger(); } catch (e) { /* les pastilles se mettront à jour plus tard */ } synchroAuto(); }
    if (route() === 'reviser') vueReviser();
  };
  const bar = h('i'); bar.style.width = (R.fait / (R.fait + R.file.length) * 100) + '%';
  shell('Réviser',
    h('div', { class: 'row' }, h('div', { class: 'avance grow' }, bar), h('span', { class: 'small muted', text: `${R.fait + 1} / ${R.fait + R.file.length}` })),
    h('div', { class: 'card carte' },
      h('span', { class: 'tag', text: `${c.phrase ? 'Phrase' : (TYPES[c.type] || c.type)} · dites-le en anglais` }),
      h('div', { class: 'recto', text: c.recto, lang: 'fr' }),
      R.vue ? [h('div', { class: 'verso', text: c.verso, lang: 'en' }),
        NATIF ? h('div', { class: 'row' }, h('button', { class: 'btn petit', type: 'button', onclick: () => parler(c.verso) }, icon('son'), 'Écouter'), h('button', { class: 'btn petit', type: 'button', text: 'Lentement', onclick: () => parler(c.verso, true) })) : null,
        c.exemple ? h('div', { class: 'muted', text: c.exemple }) : null,
        c.note ? h('div', { class: 'small muted', text: c.note }) : null] : null),
    R.vue
      ? h('div', { class: 'deux' }, h('button', { class: 'btn', type: 'button', text: 'À revoir', onclick: () => repondre(false) }), h('button', { class: 'btn primary', type: 'button', text: 'Je savais', onclick: () => repondre(true) }))
      : h('button', { class: 'btn primary', type: 'button', text: 'Voir la réponse', onclick: () => { R.vue = true; vueReviser(); } }),
    lienRepeter());
}

// ---------- Répéter à voix haute (appli seulement) ----------

const lienRepeter = () => NATIF ? h('a', { class: 'btn', href: '#/repeter' }, icon('micro'), 'Répéter à voix haute') : null;

/* L'appli Android appelle cette fonction pendant l'écoute, puis avec ce qu'elle a compris. */
window.voixRecue = async o => {
  const R = S.rep;
  if (!R || route() !== 'repeter' || !o) return;
  if (o.etat === 'ecoute' || o.etat === 'analyse') R.etat = o.etat;
  else if (o.etat === 'resultat') {
    try { R.res = await api('POST', '/api/comparer', { attendu: R.cartes[R.i].verso, entendus: (o.textes || []).slice(0, 1).map(String) }); R.etat = 'resultat'; }
    catch (e) { R.etat = 'erreur'; R.message = e.message; }
  } else { R.etat = 'erreur'; R.message = String(o.message || 'L\'écoute n\'a pas marché.'); }
  if (S.rep === R && route() === 'repeter') vueRepeter();
};

async function vueRepeter() {
  if (!NATIF) { location.hash = '#/reviser'; return; }
  if (!S.rep) {
    shell('Répéter', h('p', { class: 'muted', text: 'Chargement…' }));
    try { S.rep = { cartes: (await api('GET', '/api/cartes')).cartes, i: 0, etat: 'attente', res: null, message: '', dit: -1, bons: 0, faits: 0 }; }
    catch (e) { return shell('Répéter', h('p', { class: 'erreur', text: e.message })); }
    if (route() !== 'repeter') return;
  }
  const R = S.rep;
  if (!R.cartes.length) return shell('Répéter', h('div', { class: 'card stack' }, h('h2', { text: 'Pas encore de phrases' }), h('p', { class: 'muted', text: 'Les phrases à répéter viennent des bilans du prof.' })));
  if (R.i >= R.cartes.length) return shell('Répéter', h('div', { class: 'card stack' }, h('h2', { text: 'Tour terminé' }),
    h('p', { text: `Phrases comprises en entier du premier coup : ${R.bons} sur ${R.faits}.` }),
    h('div', { class: 'row' }, h('button', { class: 'btn primary', type: 'button', text: 'Recommencer', onclick: () => { S.rep = null; vueRepeter(); } }), h('a', { class: 'btn', href: '#/reviser', text: 'Retour aux cartes' }))));
  const c = R.cartes[R.i];
  if (R.dit !== R.i) { R.dit = R.i; parler(c.verso); } // l'appli dit la phrase une fois, à l'arrivée sur la carte
  const ecoute = () => { R.etat = 'ecoute'; R.message = ''; if (!R.res) R.essai = true; window.MonProfNative.ecouter(); vueRepeter(); };
  const suivante = () => { window.MonProfNative.arreterVoix(); R.i++; R.etat = 'attente'; R.res = null; R.message = ''; R.compte = false; vueRepeter(); };
  if (R.etat === 'resultat' && R.res && !R.compte) { R.compte = true; R.faits++; if (R.res.parfait) R.bons++; } // seul le premier essai de chaque phrase compte
  const occupe = R.etat === 'ecoute' || R.etat === 'analyse';
  const res = R.etat === 'resultat' ? R.res : null;
  const bar = h('i'); bar.style.width = (R.i / R.cartes.length * 100) + '%';
  shell('Répéter',
    h('div', { class: 'row' }, h('div', { class: 'avance grow' }, bar), h('span', { class: 'small muted', text: `${R.i + 1} / ${R.cartes.length}` })),
    h('div', { class: 'card carte' },
      h('span', { class: 'tag', text: `${c.phrase ? 'Phrase' : (TYPES[c.type] || c.type)} · écoutez, puis répétez` }),
      h('div', { class: 'muted', text: c.recto, lang: 'fr' }),
      res ? h('div', { class: 'verso mots', lang: 'en' }, res.mots.map(m => h('span', { class: m.ok ? 'bon' : 'rate', text: m.mot })))
          : h('div', { class: 'verso', text: c.verso, lang: 'en' }),
      h('div', { class: 'row' }, h('button', { class: 'btn petit', type: 'button', disabled: occupe, onclick: () => parler(c.verso) }, icon('son'), 'Écouter'),
        h('button', { class: 'btn petit', type: 'button', text: 'Lentement', disabled: occupe, onclick: () => parler(c.verso, true) })),
      res ? [h('p', { class: res.parfait ? 'verdict bon' : 'verdict', role: 'status', text: res.parfait ? 'Tout a été compris.' : res.bons === 0 ? 'Rien n\'a été reconnu. Rapprochez le téléphone et réessayez.' : `${res.bons} ${res.bons > 1 ? 'mots compris' : 'mot compris'} sur ${res.total}. En rouge : à redire.` }),
        res.entendu ? h('p', { class: 'small muted', lang: 'en', text: `Compris : « ${res.entendu} »` }) : null] : null,
      occupe ? h('p', { class: 'verdict', role: 'status', text: R.etat === 'ecoute' ? 'Je vous écoute…' : 'Un instant…' }) : null,
      R.etat === 'erreur' ? h('p', { class: 'erreur', role: 'alert', text: R.message }) : null),
    h('div', { class: 'deux' },
      h('button', { class: 'btn primary', type: 'button', disabled: occupe, onclick: ecoute }, icon('micro'), res || R.etat === 'erreur' ? 'Réessayer' : 'Répéter'),
      h('button', { class: 'btn', type: 'button', text: R.i + 1 < R.cartes.length ? 'Suivante' : 'Terminer', onclick: suivante })),
    h('p', { class: 'small muted', text: 'L\'écoute se fait sur le téléphone, sans internet. Elle juge les mots, pas l\'accent.' }));
}

// ---------- Ajouter un bilan ----------

/* L'appli Android appelle cette fonction quand on ouvre un fichier de bilan avec MonProf. */
window.recevoirBilan = texte => {
  S.recu = String(texte || '');
  if (!S.data) return; // sera repris après le chargement
  if (route() === 'ajouter') vueAjouter(); else location.hash = '#/ajouter';
};

function vueAjouter() {
  const zone = h('textarea', { 'aria-label': 'Bilan du prof', placeholder: 'Ou collez ici le bilan du prof (le texte qui commence par { "format": "monprof-bilan" …).', spellcheck: 'false' });
  const retour = h('div', { class: 'stack' });
  const verifier = async () => {
    retour.replaceChildren(h('p', { class: 'muted', text: 'Vérification…' }));
    try {
      const { lecon: l, existe } = await api('POST', '/api/bilans', { texte: zone.value });
      const cartes = l.revisions.length + l.appris.filter(i => i.en && i.fr).length;
      retour.replaceChildren(h('div', { class: 'card stack' },
        h('h2', { text: titre(l) }),
        h('p', { class: 'muted', text: [fr(l.date), l.mode, l.niveau ? `niveau ${l.niveau}` : ''].filter(Boolean).join(' · ') }),
        l.commentaire ? h('p', { text: l.commentaire }) : null,
        h('div', { class: 'chips' }, h('span', { class: 'tag', text: pluriel(l.appris.length, 'point appris', 'points appris') }), h('span', { class: 'tag rouge', text: `${l.a_bosser.length} à bosser` }), h('span', { class: 'tag vert', text: pluriel(cartes, 'carte de révision', 'cartes de révision') })),
        existe ? h('p', { class: 'erreur', text: 'Le bilan de cette séance est déjà enregistré : il sera remplacé.' }) : null,
        h('button', { class: 'btn primary', type: 'button', text: existe ? 'Remplacer la séance' : 'Enregistrer la séance', onclick: async ev => {
          ev.target.disabled = true;
          try { await api('POST', '/api/bilans', { texte: zone.value, enregistrer: true }); await charger(); location.hash = '#/'; toast('Séance enregistrée.'); synchroAuto(); }
          catch (e) { ev.target.disabled = false; toast(e.message); }
        } })));
    } catch (e) { retour.replaceChildren(h('p', { class: 'erreur', role: 'alert', text: e.message })); }
  };
  const fichier = h('input', { type: 'file', accept: '.json,application/json,text/plain', class: 'sr', tabindex: '-1', 'aria-hidden': 'true', onchange: async ev => {
    const f = ev.target.files[0]; ev.target.value = '';
    if (!f) return;
    if (f.size > 200 * 1024) return toast('Ce fichier est trop gros pour un bilan.');
    zone.value = await f.text(); verifier();
  } });
  shell('Ajouter un bilan',
    h('p', { class: 'muted', text: 'Ouvrez le fichier que le prof envoie après le cours. Rien n\'est enregistré avant la vérification.' }),
    h('div', { class: 'row' }, h('button', { class: 'btn primary', type: 'button', text: 'Choisir le fichier du prof', onclick: () => NATIF ? window.MonProfNative.choisirFichier() : fichier.click() }), fichier),
    zone, h('div', { class: 'row' }, h('button', { class: 'btn', type: 'button', text: 'Vérifier le texte collé', onclick: verifier })), retour);
  if (S.recu) { zone.value = S.recu; S.recu = ''; verifier(); }
}

// ---------- Réglages ----------

const RUBRIQUES = [['compte', 'Compte', 'personne'], ...(NATIF ? [['site', 'Site', 'nuage']] : []), ['apropos', 'À propos', 'info']];

/* Appli : après un changement, on synchronise avec le site s'il est réglé (une seule fois pour plusieurs changements rapprochés). */
let synchroTimer = 0;
function synchroAuto() { if (!NATIF) return; clearTimeout(synchroTimer); synchroTimer = setTimeout(() => window.MonProfNative.synchroniser(false), 1500); }

/* L'appli Android appelle cette fonction quand un échange avec le site est terminé. */
window.synchroFinie = async o => {
  if (!o) return;
  if (o.ok && S.data) {
    try { await charger(); } catch (e) { /* on garde l'affichage actuel */ }
    if (['', 'appris', 'bosser', 'reglages'].includes(route())) render(); // sans déranger une révision ou un bilan en cours
  } else if (route() === 'reglages') vueReglages();
  if (o.manuel) toast(o.ok ? `Synchronisé avec le site : ${pluriel(o.lecons, 'séance')}.` : String(o.message || 'La synchronisation n\'a pas abouti.'));
};

/* Réduit la photo choisie à un carré de 256 px en JPEG, sur l'appareil, avant de l'envoyer. */
function reduirePhoto(fichier) {
  return new Promise((ok, ko) => {
    const url = URL.createObjectURL(fichier), img = new Image();
    img.onload = () => {
      const c = document.createElement('canvas'), cote = Math.min(img.naturalWidth, img.naturalHeight);
      c.width = c.height = 256;
      c.getContext('2d').drawImage(img, (img.naturalWidth - cote) / 2, (img.naturalHeight - cote) / 2, cote, cote, 0, 0, 256, 256);
      URL.revokeObjectURL(url); ok(c.toDataURL('image/jpeg', 0.82));
    };
    img.onerror = () => { URL.revokeObjectURL(url); ko(new Error('Cette image est illisible.')); };
    img.src = url;
  });
}

function vueReglages() {
  const sec = RUBRIQUES.some(x => x[0] === sousRoute()) ? sousRoute() : 'compte';
  const nav = h('nav', { 'aria-label': 'Rubriques' }, RUBRIQUES.map(([k, nom, ic]) => h('button', { class: k === sec ? 'on' : '', type: 'button', 'aria-current': k === sec ? 'page' : null, onclick: () => location.replace('#/reglages/' + k) }, icon(ic), nom)));
  const corps = h('div', { class: 'card stack' });
  const p = S.data.profil || {};
  const regler = async (patch, message) => { try { S.data.profil = (await api('PUT', '/api/profil', patch)).profil; vueReglages(); toast(message); synchroAuto(); } catch (e) { toast(e.message); } };
  if (sec === 'compte') {
    const nom = h('input', { type: 'text', maxlength: '40', value: p.nom || '', placeholder: 'Votre prénom', 'aria-label': 'Votre prénom', autocomplete: 'given-name' });
    const fichier = h('input', { type: 'file', accept: 'image/*', class: 'sr', tabindex: '-1', 'aria-hidden': 'true', onchange: async ev => {
      const f = ev.target.files[0]; ev.target.value = '';
      if (!f) return;
      try { await regler({ photo: await reduirePhoto(f) }, 'Photo enregistrée.'); } catch (e) { toast(e.message); }
    } });
    corps.append(
      h('div', { class: 'row' }, avatar(true), h('div', { class: 'grow' }, h('b', { class: 'h3', text: p.nom || 'Moi' }), h('div', { class: 'small muted', text: NATIF ? 'Sur ce téléphone' : 'Entré avec le code d\'accès' }))),
      h('div', { class: 'row' }, h('button', { class: 'btn petit', type: 'button', text: p.photo ? 'Changer la photo' : 'Ajouter une photo', onclick: () => fichier.click() }),
        p.photo ? h('button', { class: 'btn petit', type: 'button', text: 'Retirer', onclick: () => regler({ photo: '' }, 'Photo retirée.') }) : null, fichier),
      h('form', { class: 'row', onsubmit: ev => { ev.preventDefault(); regler({ nom: nom.value }, 'Prénom enregistré.'); } }, h('div', { class: 'grow' }, nom), h('button', { class: 'btn primary', type: 'submit', text: 'Enregistrer' })),
      NATIF ? null : h('div', { class: 'row' }, h('button', { class: 'btn', type: 'button', text: 'Se déconnecter', onclick: async () => { try { await api('POST', '/api/deconnexion'); } catch (e) { /* déjà déconnecté */ } S.data = null; showLogin(); } })));
  } else if (sec === 'site') {
    let s = {};
    try { s = JSON.parse(window.MonProfNative.siteInfo()); } catch (e) { /* pas encore réglé */ }
    const adresse = h('input', { type: 'text', inputmode: 'url', autocapitalize: 'none', spellcheck: 'false', value: s.adresse || '', placeholder: 'https://zima.mon-reseau.ts.net:8443', 'aria-label': 'Adresse du site MonProf' });
    const code = h('input', { type: 'password', autocomplete: 'off', placeholder: s.code ? 'Code enregistré (laisser vide pour le garder)' : 'Code d\'accès du site', 'aria-label': 'Code d\'accès du site' });
    const q = new Date(s.quand);
    const quand = s.quand ? `${pad(q.getDate())}/${pad(q.getMonth() + 1)} à ${pad(q.getHours())}:${pad(q.getMinutes())}` : '';
    corps.append(h('h2', { class: 'h3', text: 'Site MonProf' }),
      h('p', { class: 'muted', text: 'Reliez l\'appli à votre site sur le Zima : les séances, les révisions, les points maîtrisés et le profil seront les mêmes des deux côtés.' }),
      h('form', { class: 'stack', onsubmit: ev => {
        ev.preventDefault();
        let r = {};
        try { r = JSON.parse(window.MonProfNative.siteRegler(adresse.value, code.value)); } catch (e) { r = { ok: false, message: 'Enregistrement impossible.' }; }
        if (!r.ok) return toast(r.message);
        vueReglages(); toast('Enregistré. Synchronisation…'); window.MonProfNative.synchroniser(true);
      } }, adresse, code, h('div', { class: 'row' }, h('button', { class: 'btn primary', type: 'submit', text: 'Enregistrer' }),
        s.adresse && s.code ? h('button', { class: 'btn', type: 'button', text: 'Synchroniser maintenant', onclick: () => { toast('Synchronisation…'); window.MonProfNative.synchroniser(true); } }) : null)),
      quand ? h('p', { class: s.reussie ? 'small muted' : 'small erreur', role: 'status', text: s.reussie ? `Dernière synchronisation réussie le ${quand}.` : `Dernier essai le ${quand} : ${s.message || 'sans succès'}` }) : null,
      h('p', { class: 'small muted', text: 'Seule une adresse Tailscale en https est acceptée. Le code est gardé dans le coffre du téléphone. La synchronisation se fait à l\'ouverture de l\'appli et après chaque changement.' }),
      s.adresse ? h('div', { class: 'row' }, h('button', { class: 'btn petit danger', type: 'button', text: 'Oublier ce site', onclick: () => {
        if (!confirm('Oublier l\'adresse et le code du site ? Les séances restent sur le téléphone et sur le site.')) return;
        window.MonProfNative.siteOublier(); vueReglages(); toast('Site oublié.');
      } })) : null);
  } else {
    let i = {};
    if (NATIF) { try { i = JSON.parse(window.MonProfNative.info()); } catch (e) { /* pas d'information de version */ } }
    const d = new Date(NATIF ? i.date : V.maj);
    const maj = !isNaN(d) && (NATIF ? i.date : V.maj) ? `${pad(d.getDate())}/${pad(d.getMonth() + 1)}/${d.getFullYear()} à ${pad(d.getHours())}:${pad(d.getMinutes())}` : '';
    const e = S.data.evolution;
    corps.append(h('h2', { class: 'h3', text: 'À propos' }),
      h('p', { class: 'muted', text: 'MonProf suit mes cours d\'anglais à partir des bilans du prof : mon évolution, ce qu\'on a appris, ce qui reste à bosser, et des cartes pour réviser.' }),
      h('p', { class: 'muted', text: NATIF ? 'Tout reste sur ce téléphone. Le réseau ne sert qu\'à synchroniser avec votre site, si vous l\'avez réglé dans « Site », en https par Tailscale.' : 'Les données restent sur le Zima. L\'appli Android peut s\'y relier (Réglages, « Site »).' }),
      NATIF ? h('p', { class: 'muted', text: 'Le micro ne sert que pour « Répéter à voix haute », pendant que vous répétez ; la reconnaissance se fait sur le téléphone, et rien n\'est enregistré.' }) : null,
      h('table', { class: 'ref' }, h('tbody', {},
        [[NATIF ? 'Version de l\'appli' : 'Site, construction n°', NATIF ? i.version : V.loaded], ['Mise à jour', maj], ['Séances', e.lecons], ['Cartes de révision', e.cartes]]
          .filter(x => x[1] !== '' && x[1] != null).map(([a, b]) => h('tr', {}, h('td', { text: a }), h('td', { text: String(b) }))))),
      NATIF ? null : h('div', { class: 'row' }, h('button', { class: 'btn', type: 'button', text: 'Recharger le site', onclick: () => location.reload() })));
    if (NATIF) corps.append(h('p', { class: 'small muted version', text: `MonProf ${i.version || ''}${maj ? ` · mise à jour le ${maj}` : ''}` }));
  }
  shell('Réglages', h('h2', { class: 'title', text: 'Réglages' }), h('div', { class: 'settings' }, nav, corps));
  const on = nav.querySelector('.on'); if (on && nav.scrollWidth > nav.clientWidth) nav.scrollLeft = on.offsetLeft - 16;
}

// ---------- Connexion ----------

function showLogin() {
  const code = h('input', { type: 'password', autocomplete: 'current-password', 'aria-label': 'Code d\'accès', placeholder: 'Code d\'accès' });
  const msg = h('p', { class: 'erreur', role: 'alert' });
  $('#app').replaceChildren(h('div', { class: 'login' }, h('form', { class: 'card stack', onsubmit: async ev => {
    ev.preventDefault(); msg.textContent = '';
    try { await api('POST', '/api/connexion', { code: code.value }); await start(); } catch (e) { msg.textContent = e.message; }
  } }, h('img', { src: 'icone-192.png', alt: '' }), h('h1', { text: 'MonProf' }), h('p', { class: 'muted', text: 'Mon évolution en anglais' }), code, msg,
    h('button', { class: 'btn primary', type: 'submit', text: 'Entrer' }))));
  code.focus();
}

async function start() { await charger(); if (S.recu) location.hash = '#/ajouter'; render(); }

(async function boot() {
  if (NATIF) {
    try { await start(); } catch (e) { $('#app').replaceChildren(h('div', { class: 'login' }, h('div', { class: 'card stack' }, h('h1', { text: 'MonProf' }), h('p', { class: 'erreur', text: e.message })))); }
    window.MonProfNative.pret();
    return;
  }
  renderBadge(); checkVersion();
  try {
    const e = await (await fetch('/api/etat', { credentials: 'same-origin' })).json();
    if (e.connecte) await start(); else showLogin();
  } catch (err) {
    $('#app').replaceChildren(h('div', { class: 'login' }, h('div', { class: 'card stack' }, h('h1', { text: 'MonProf' }),
      h('p', { class: 'muted', text: 'Serveur injoignable. Vérifiez que Tailscale est allumé, puis rechargez la page.' }),
      h('button', { class: 'btn primary', type: 'button', text: 'Recharger', onclick: () => location.reload() }))));
  }
})();
