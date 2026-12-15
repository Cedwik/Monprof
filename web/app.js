'use strict';
/* MonProf : site. Le serveur vérifie et calcule tout ; ici, seulement l'affichage.
   Tout texte venu des bilans est posé avec textContent, jamais interprété comme du HTML. */

const $ = (s, r = document) => r.querySelector(s);
const SVG = 'http://www.w3.org/2000/svg';
const S = { data: null, filtre: '', cherche: '', rev: null };

function h(tag, attrs, ...kids) {
  const e = document.createElement(tag);
  for (const [k, v] of Object.entries(attrs || {})) {
    if (v == null || v === false) continue;
    if (k === 'text') e.textContent = v;
    else if (k.startsWith('on')) e.addEventListener(k.slice(2), v);
    else e.setAttribute(k, v === true ? '' : v);
  }
  for (const k of kids.flat()) if (k != null && k !== false) e.append(k);
  return e;
}
function s(tag, attrs, ...kids) {
  const e = document.createElementNS(SVG, tag);
  for (const [k, v] of Object.entries(attrs || {})) {
    if (k === 'text') e.textContent = v; else if (k.startsWith('on')) e.addEventListener(k.slice(2), v); else e.setAttribute(k, v);
  }
  e.append(...kids.flat().filter(Boolean));
  return e;
}
const ICONS = {
  courbe: 'M3 17l5-6 4 3 6-8M3 21h18', livre: 'M4 5a2 2 0 0 1 2-2h13v16H6a2 2 0 0 0-2 2zM4 5v16M9 8h6',
  cible: 'M12 21a9 9 0 1 0 0-18 9 9 0 0 0 0 18zM12 16a4 4 0 1 0 0-8 4 4 0 0 0 0 8zM12 12h.01',
  cartes: 'M7 4h11a2 2 0 0 1 2 2v11M4 8h12v12H4z', plus: 'M12 5v14M5 12h14',
  roue: 'M4 6h10M18 6h2M4 12h2M10 12h10M4 18h12M20 18h0M16 4v4M8 10v4M18 16v4',
  retour: 'M15 5l-7 7 7 7',
};
const icon = n => s('svg', { class: 'i', viewBox: '0 0 24 24', 'aria-hidden': 'true' }, s('path', { d: ICONS[n] }));

const pad = n => String(n).padStart(2, '0');
function today() { const d = new Date(); return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}`; }
function fr(date, court) {
  const [y, m, d] = date.split('-');
  return court ? `${d}/${m}` : `${d}/${m}/${y}`;
}
const pluriel = (n, mot, mots) => `${n} ${n > 1 ? (mots || mot + 's') : mot}`;
const TYPES = { vocabulaire: 'Vocabulaire', grammaire: 'Grammaire', expression: 'Expression', prononciation: 'Prononciation', autre: 'Autre' };
const COMP = { comprehension: 'Compréhension', expression: 'Expression', grammaire: 'Grammaire', vocabulaire: 'Vocabulaire', prononciation: 'Prononciation' };

async function api(method, url, body) {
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
    const pas0 = max ? max : 4; // note sur 5 : un trait par point entier
    for (let k = 0; k <= pas0; k++) {
      const v = top * k / pas0;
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

function shell(titre, ...contenu) {
  const r = route();
  const e = S.data ? S.data.evolution : {};
  const tab = ([id, nom, ic]) => {
    const n = id === 'bosser' ? e.aTravailler : id === 'reviser' ? e.dues : 0;
    return h('a', { href: '#/' + id, class: r === id ? 'on' : '', 'aria-current': r === id ? 'page' : null }, icon(ic), h('span', { text: nom }), n ? h('span', { class: 'pastille', text: n > 99 ? '99+' : String(n) }) : null);
  };
  const secondaire = r === 'ajouter' || r === 'reglages';
  $('#app').replaceChildren(h('div', { class: 'shell' },
    h('header', { class: 'top' },
      secondaire ? h('a', { class: 'icon-btn', href: '#/', 'aria-label': 'Retour' }, icon('retour')) : null,
      h('h1', { text: titre }),
      secondaire ? null : h('a', { class: 'icon-btn', href: '#/reglages', 'aria-label': 'Réglages' }, icon('roue'))),
    h('main', { class: 'stack' }, ...contenu)),
    h('nav', { class: 'nav', 'aria-label': 'Onglets' }, tab(TABS[0]), tab(TABS[1]),
      h('a', { class: 'plus', href: '#/ajouter', 'aria-label': 'Ajouter un bilan' }, icon('plus')), tab(TABS[2]), tab(TABS[3])));
}

async function charger() { S.data = await api('GET', '/api/tout?jour=' + today()); }

function render() {
  const r = route();
  if (r !== 'reviser') S.rev = null;
  ({ '': vueEvolution, appris: vueAppris, bosser: vueBosser, reviser: vueReviser, ajouter: vueAjouter, reglages: vueReglages }[r] || vueEvolution)();
  window.scrollTo(0, 0);
}
window.addEventListener('hashchange', () => { if (S.data) render(); });

// ---------- Évolution ----------

function vide() {
  return h('div', { class: 'card stack' },
    h('h2', { text: 'Aucune leçon pour l\'instant' }),
    h('p', { class: 'muted', text: 'MonProf se remplit avec les bilans que le prof d\'anglais écrit à la fin de chaque leçon. Il faut d\'abord lui donner la consigne (une seule fois), puis coller ici chaque bilan.' }),
    h('div', { class: 'row' }, h('a', { class: 'btn primary', href: '#/reglages', text: '1. Consigne pour le prof' }), h('a', { class: 'btn', href: '#/ajouter', text: '2. Coller un bilan' })));
}

function vueEvolution() {
  const e = S.data.evolution;
  if (!e.lecons) return shell('Mon évolution', vide());
  const heures = e.minutes >= 60 ? `${Math.floor(e.minutes / 60)} h ${pad(e.minutes % 60)}` : `${e.minutes} min`;
  const rythme = e.depuis === 0 ? 'Leçon aujourd\'hui' : e.depuis === 1 ? 'Dernière leçon hier' : e.depuis > 1 ? `Dernière leçon il y a ${e.depuis} jours` : 'Prochaine leçon à venir';
  const notes = e.serie.filter(p => p.moyenne != null).map(p => ({ date: p.date, y: p.moyenne, label: p.theme }));
  const cumul = e.serie.map(p => ({ date: p.date, y: p.appris, label: p.theme }));
  const comps = e.competences.filter(c => c.note != null);
  shell('Mon évolution',
    h('div', { class: 'card hero' },
      h('div', { class: 'niveau' + (e.niveau ? '' : ' vide'), 'aria-label': 'Niveau', text: e.niveau || '?' }),
      h('div', { class: 'grow' },
        h('h2', { text: e.niveau ? `Niveau ${e.niveau}` : 'Niveau pas encore estimé' }),
        h('p', { class: 'muted', text: `${rythme} · ${pluriel(e.recentes, 'leçon')} sur 30 jours` }),
        e.niveaux.length > 1 ? h('p', { class: 'small muted', text: e.niveaux.map(n => `${n.niveau} le ${fr(n.date)}`).join(' → ') }) : null)),
    h('div', { class: 'tuiles' },
      h('div', { class: 'tuile' }, h('b', { text: String(e.lecons) }), h('span', { text: e.lecons > 1 ? 'leçons' : 'leçon' })),
      h('div', { class: 'tuile' }, h('b', { text: heures }), h('span', { text: 'de cours' })),
      h('a', { class: 'tuile', href: '#/appris' }, h('b', { text: String(e.appris) }), h('span', { text: 'mots et règles appris' })),
      h('a', { class: 'tuile rouge', href: '#/bosser' }, h('b', { text: String(e.aTravailler) }), h('span', { text: e.aTravailler > 1 ? 'points à bosser' : 'point à bosser' })),
      h('a', { class: 'tuile vert', href: '#/bosser' }, h('b', { text: String(e.acquis) }), h('span', { text: e.acquis > 1 ? 'points acquis' : 'point acquis' })),
      h('a', { class: 'tuile', href: '#/reviser' }, h('b', { text: String(e.dues) }), h('span', { text: e.dues > 1 ? 'cartes à revoir' : 'carte à revoir' }))),
    notes.length ? h('section', {}, h('h2', { class: 'h2', text: 'Note moyenne par leçon (sur 5)' }), h('div', { class: 'card' }, courbe(notes, { max: 5, unite: ' / 5', titre: 'Note moyenne par leçon' }))) : null,
    comps.length ? h('section', {}, h('h2', { class: 'h2', text: 'Compétences, dernière note (sur 5)' }),
      h('div', { class: 'card' }, comps.map(c => {
        const bar = h('i'); bar.style.width = (c.note / 5 * 100) + '%';
        const delta = c.note - c.debut;
        return h('div', { class: 'comp' }, h('span', { text: COMP[c.nom] }), h('div', { class: 'rail' }, bar),
          h('span', { class: 'val' }, h('b', { text: String(c.note) }), delta ? ` (${delta > 0 ? '+' : '−'}${Math.abs(delta)})` : ''));
      }), h('p', { class: 'small muted', text: 'Entre parenthèses : l\'écart avec la première note.' }))) : null,
    h('section', {}, h('h2', { class: 'h2', text: 'Mots et règles appris, en tout' }), h('div', { class: 'card stack' },
      courbe(cumul, { unite: '', titre: 'Mots et règles appris, cumul' }),
      h('div', { class: 'chips' }, Object.entries(e.parType).map(([t, n]) => h('span', { class: 'tag', text: `${TYPES[t] || t} : ${n}` }))))),
    h('details', {}, h('summary', { text: 'Voir les chiffres' }), h('div', { class: 'card defile' },
      h('table', { class: 'chiffres' }, h('thead', {}, h('tr', {}, ['Date', 'Leçon', 'Moyenne', ...Object.values(COMP), 'Appris'].map(t => h('th', { text: t })))),
        h('tbody', {}, e.serie.map(p => h('tr', {}, [fr(p.date), p.theme, p.moyenne == null ? '–' : String(p.moyenne).replace('.', ','), ...Object.keys(COMP).map(k => p.notes[k] ?? '–'), p.appris].map(t => h('td', { text: String(t) })))))))));
}

// ---------- Appris ----------

function ligneItem(it, date) {
  return h('div', { class: 'item' },
    h('div', { class: 'row' }, h('span', { class: 'en grow', text: it.en, lang: 'en' }), h('span', { class: 'tag', text: TYPES[it.type] || it.type }), date ? h('span', { class: 'small muted', text: fr(date, true) }) : null),
    it.fr ? h('div', { text: it.fr }) : null,
    it.exemple ? h('div', { class: 'ex', text: it.exemple, lang: 'en' }) : null,
    it.note ? h('div', { class: 'small muted', text: it.note }) : null);
}

function vueAppris() {
  const lecons = [...S.data.lecons].reverse();
  if (!lecons.length) return shell('Ce qu\'on a appris', vide());
  const zone = h('div', { class: 'stack' });
  const liste = () => {
    const q = S.cherche.trim().toLowerCase();
    const garde = it => (!S.filtre || it.type === S.filtre) && (!q || [it.en, it.fr, it.exemple, it.note].some(t => t.toLowerCase().includes(q)));
    if (q || S.filtre) {
      const trouves = lecons.flatMap(l => l.appris.filter(garde).map(it => ligneItem(it, l.date)));
      zone.replaceChildren(h('div', { class: 'card' }, h('p', { class: 'muted small', text: pluriel(trouves.length, 'résultat') }), trouves));
    } else {
      zone.replaceChildren(...lecons.map((l, i) => h('details', { class: 'card lecon', open: i === 0 },
        h('summary', {}, h('span', { class: 'titre' }, h('b', { text: l.theme }), h('br'), h('span', { class: 'small muted', text: [fr(l.date), l.duree ? `${l.duree} min` : '', l.niveau, pluriel(l.appris.length, 'point')].filter(Boolean).join(' · ') }))),
        l.resume ? h('p', { text: l.resume }) : null,
        l.appris.map(it => ligneItem(it)),
        l.a_travailler.length ? h('p', { class: 'small' }, h('span', { class: 'tag rouge', text: 'À bosser' }), ' ' + l.a_travailler.map(t => t.sujet).join(' · ')) : null,
        l.acquis.length ? h('p', { class: 'small' }, h('span', { class: 'tag vert', text: 'Acquis' }), ' ' + l.acquis.join(' · ')) : null,
        h('div', { class: 'row' }, h('button', { class: 'btn petit danger', type: 'button', text: 'Supprimer cette leçon', onclick: async () => {
          if (!confirm(`Supprimer la leçon « ${l.theme} » du ${fr(l.date)} ? Ses cartes de révision partent avec.`)) return;
          try { await api('DELETE', '/api/lecon/' + l.id); await charger(); render(); toast('Leçon supprimée.'); } catch (e) { toast(e.message); }
        } })))));
    }
  };
  const chips = h('div', { class: 'chips' });
  const peindre = () => chips.replaceChildren(...[['', 'Tout'], ...Object.entries(TYPES)].map(([t, nom]) =>
    h('button', { class: 'chip' + (S.filtre === t ? ' on' : ''), type: 'button', 'aria-pressed': String(S.filtre === t), text: nom, onclick: () => { S.filtre = t; peindre(); liste(); } })));
  peindre(); liste();
  shell('Ce qu\'on a appris',
    h('input', { type: 'search', placeholder: 'Chercher un mot, en anglais ou en français', 'aria-label': 'Chercher', value: S.cherche, oninput: ev => { S.cherche = ev.target.value; liste(); } }),
    chips, zone);
}

// ---------- À bosser ----------

function briefing(points) {
  const lignes = points.map(p => {
    const v = p.vus[p.vus.length - 1];
    return `- ${p.sujet} (vu ${p.fois} fois, dernière fois le ${fr(p.derniere)})${v.erreur ? ` ; ma faute : « ${v.erreur} »` : ''}`;
  });
  return `Points à travailler (MonProf), au ${fr(today())}. Fais-moi réviser ceux-ci en priorité, et reprends ces sujets mot pour mot dans le bilan :\n${lignes.join('\n')}`;
}

function cartePoint(p) {
  const v = p.vus[p.vus.length - 1];
  const basculer = async acquis => {
    try { await api('PUT', '/api/point', { cle: p.cle, acquis, jour: today() }); await charger(); render(); toast(acquis ? 'Rangé dans les acquis.' : 'Remis à travailler.'); } catch (e) { toast(e.message); }
  };
  return h('div', { class: `card stack point g${p.gravite}${p.acquis ? ' acquis' : ''}` },
    h('div', { class: 'row' }, h('h3', { class: 'grow', text: p.sujet }),
      p.acquis ? h('span', { class: 'tag vert', text: 'Acquis' }) : h('span', { class: 'tag' + (p.gravite > 1 ? ' rouge' : ''), text: ['', 'Petit défaut', 'À travailler', 'Gênant'][p.gravite] })),
    h('p', { class: 'small muted', text: `Vu ${p.fois} fois · du ${fr(p.premiere)} au ${fr(p.derniere)}${p.acquis && p.acquisLe ? ` · acquis le ${fr(p.acquisLe)}` : ''}` }),
    v.detail ? h('p', { text: v.detail }) : null,
    [...new Map(p.vus.filter(x => x.erreur || x.correction).map(x => [x.erreur + '|' + x.correction, x])).values()].slice(-3).reverse().map(x => h('div', { class: 'faute', lang: 'en' }, x.erreur ? h('s', { text: x.erreur }) : null, x.correction ? h('b', { text: x.correction }) : null)),
    h('div', { class: 'row' }, p.acquis
      ? h('button', { class: 'btn petit', type: 'button', text: 'Remettre à travailler', onclick: () => basculer(false) })
      : h('button', { class: 'btn petit', type: 'button', text: 'Je le maîtrise', onclick: () => basculer(true) })));
}

function vueBosser() {
  const pts = S.data.points;
  if (!S.data.lecons.length) return shell('Ce que je dois bosser', vide());
  const cours = pts.filter(p => !p.acquis), acquis = pts.filter(p => p.acquis);
  shell('Ce que je dois bosser',
    cours.length ? h('div', { class: 'row' }, h('p', { class: 'grow muted', text: `${pluriel(cours.length, 'point')} en cours, les plus gênants d'abord.` }),
      h('button', { class: 'btn petit', type: 'button', text: 'Copier pour le prof', onclick: () => copier(briefing(cours)) }),
      h('a', { class: 'btn petit primary', href: '#/reviser', text: 'Réviser' }))
      : h('div', { class: 'card' }, h('p', { text: 'Rien à bosser pour l\'instant : le prof n\'a signalé aucun point faible en cours.' })),
    cours.map(cartePoint),
    acquis.length ? h('details', {}, h('summary', { text: `Acquis (${acquis.length})` }), h('div', { class: 'stack' }, acquis.map(cartePoint))) : null);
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
    h('p', { class: 'muted', text: 'Les cartes viennent des bilans : une par mot appris avec sa traduction, une par faute corrigée.' })));
  if (!R.file.length) {
    const reste = R.dues - R.n;
    return shell('Réviser', h('div', { class: 'card stack' },
      h('h2', { text: R.fait ? 'Séance terminée' : 'Rien à revoir aujourd\'hui' }),
      R.fait ? h('p', { text: `${pluriel(R.bon, 'carte sue', 'cartes sues')}, ${pluriel(R.rate, 'à revoir', 'à revoir')}.` }) : h('p', { class: 'muted', text: `Les ${R.total} cartes sont à jour. Revenez demain.` }),
      h('div', { class: 'row' }, R.fait && (reste > 0 || R.rate) ? h('button', { class: 'btn primary', type: 'button', text: 'Continuer', onclick: () => { S.rev = null; vueReviser(); } }) : null,
        h('a', { class: 'btn', href: '#/', text: 'Mon évolution' }))));
  }
  const c = R.file[0];
  const repondre = async ok => {
    try { await api('POST', '/api/revision', { cle: c.cle, ok, jour: today() }); } catch (e) { return toast(e.message); }
    R.file.shift(); R.vue = false;
    if (ok) R.bon += R.repasse.has(c.cle) ? 0 : 1;
    else if (!R.repasse.has(c.cle)) { R.rate++; R.repasse.add(c.cle); R.file.push(c); } // une ratée repasse une fois en fin de séance
    R.fait++;
    if (!R.file.length) { try { await charger(); } catch (e) { /* les pastilles se mettront à jour plus tard */ } }
    if (route() === 'reviser') vueReviser();
  };
  const bar = h('i'); bar.style.width = (R.fait / (R.fait + R.file.length) * 100) + '%';
  shell('Réviser',
    h('div', { class: 'row' }, h('div', { class: 'avance grow' }, bar), h('span', { class: 'small muted', text: `${R.fait + 1} / ${R.fait + R.file.length}` })),
    h('div', { class: 'card carte' },
      h('span', { class: 'tag' + (c.faute ? ' rouge' : ''), text: c.faute ? 'Corrigez cette phrase' : `${TYPES[c.type] || c.type} · dites-le en anglais` }),
      h('div', { class: 'recto' + (c.faute && R.vue ? ' barre' : ''), text: c.recto, lang: c.faute ? 'en' : 'fr' }),
      R.vue ? [h('div', { class: 'verso', text: c.verso, lang: 'en' }),
        c.exemple ? h('div', { class: 'muted', text: c.exemple }) : null,
        c.note ? h('div', { class: 'small muted', text: c.note }) : null] : null),
    R.vue
      ? h('div', { class: 'deux' }, h('button', { class: 'btn', type: 'button', text: 'À revoir', onclick: () => repondre(false) }), h('button', { class: 'btn primary', type: 'button', text: 'Je savais', onclick: () => repondre(true) }))
      : h('button', { class: 'btn primary', type: 'button', text: 'Voir la réponse', onclick: () => { R.vue = true; vueReviser(); } }));
}

// ---------- Ajouter un bilan ----------

function vueAjouter() {
  const zone = h('textarea', { 'aria-label': 'Bilan du prof', placeholder: 'Collez ici le bilan donné par le prof (le bloc qui commence par { "monprof": 1 …).', spellcheck: 'false' });
  const retour = h('div', { class: 'stack' });
  const verifier = async () => {
    retour.replaceChildren(h('p', { class: 'muted', text: 'Vérification…' }));
    try {
      const { lecon: l, existe } = await api('POST', '/api/bilans', { texte: zone.value });
      retour.replaceChildren(h('div', { class: 'card stack' },
        h('h2', { text: l.theme }),
        h('p', { class: 'muted', text: [fr(l.date), l.duree ? `${l.duree} min` : '', l.niveau ? `niveau ${l.niveau}` : ''].filter(Boolean).join(' · ') }),
        l.resume ? h('p', { text: l.resume }) : null,
        h('div', { class: 'chips' }, h('span', { class: 'tag', text: `${pluriel(l.appris.length, 'point appris', 'points appris')}` }), h('span', { class: 'tag rouge', text: `${l.a_travailler.length} à bosser` }), h('span', { class: 'tag vert', text: `${pluriel(l.acquis.length, 'acquis', 'acquis')}` })),
        l.appris.filter(i => !i.fr).length ? h('p', { class: 'small muted', text: `${pluriel(l.appris.filter(i => !i.fr).length, 'point')} sans traduction : pas de carte de révision pour ceux-là.` }) : null,
        existe ? h('p', { class: 'erreur', text: 'Une leçon du même jour et du même thème existe déjà : elle sera remplacée.' }) : null,
        h('button', { class: 'btn primary', type: 'button', text: existe ? 'Remplacer la leçon' : 'Enregistrer la leçon', onclick: async ev => {
          ev.target.disabled = true;
          try { await api('POST', '/api/bilans', { texte: zone.value, enregistrer: true }); await charger(); location.hash = '#/appris'; toast('Leçon enregistrée.'); }
          catch (e) { ev.target.disabled = false; toast(e.message); }
        } })));
    } catch (e) { retour.replaceChildren(h('p', { class: 'erreur', role: 'alert', text: e.message })); }
  };
  shell('Ajouter un bilan',
    h('p', { class: 'muted', text: 'À la fin de la leçon, demandez « bilan » au prof, copiez sa réponse et collez-la ici. Rien n\'est enregistré avant la vérification.' }),
    zone, h('div', { class: 'row' }, h('button', { class: 'btn primary', type: 'button', text: 'Vérifier', onclick: verifier }),
      h('a', { class: 'btn', href: '#/reglages', text: 'Consigne pour le prof' })), retour);
}

// ---------- Réglages ----------

async function vueReglages() {
  const pre = h('pre', { class: 'consigne', text: 'Chargement…' });
  shell('Réglages',
    h('section', { class: 'card stack' }, h('h2', { text: 'Consigne pour le prof' }),
      h('p', { class: 'muted', text: 'À coller une seule fois dans les instructions du projet du prof d\'anglais. Il écrira alors un bilan à la fin de chaque leçon.' }),
      pre, h('div', { class: 'row' }, h('button', { class: 'btn primary', type: 'button', text: 'Copier la consigne', onclick: () => copier(pre.textContent) }))),
    h('section', { class: 'card stack' }, h('h2', { text: 'Compte' }),
      h('div', { class: 'row' }, h('button', { class: 'btn', type: 'button', text: 'Se déconnecter', onclick: async () => { try { await api('POST', '/api/deconnexion'); } catch (e) { /* déjà déconnecté */ } S.data = null; showLogin(); } }))),
    h('section', { class: 'card stack' }, h('h2', { text: 'À propos' }),
      h('p', { class: 'muted', text: 'MonProf suit mes leçons d\'anglais : ce qu\'on a appris, ce qui reste à bosser, et des cartes pour réviser. Les données restent sur le Zima.' })));
  try { pre.textContent = await (await fetch('consigne.txt')).text(); } catch (e) { pre.textContent = 'Consigne introuvable.'; }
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

async function start() { await charger(); render(); }

(async function boot() {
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
