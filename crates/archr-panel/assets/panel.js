'use strict';
/* The panel's page. Every text comes from /texts.json, in the console's
   language; what the console says is only ever set as text. */
const $ = id => document.getElementById(id);
const all = (q, from = document) => [...from.querySelectorAll(q)];
const sleep = ms => new Promise(r => setTimeout(r, ms));
const el = (tag, props = {}, ...inside) => {
  const e = Object.assign(document.createElement(tag), props);
  e.append(...inside.filter(x => x !== null && x !== undefined));
  return e;
};
const icon = id => {
  const ns = $('icons').namespaceURI, s = document.createElementNS(ns, 'svg'), u = document.createElementNS(ns, 'use');
  s.setAttribute('width', 22); s.setAttribute('height', 22); s.setAttribute('aria-hidden', 'true');
  u.setAttribute('href', '#' + id); s.append(u);
  return s;
};

/* ---- texts ---- */
let texts = {}, lang = 'en', consoleLang, rules = new Intl.PluralRules('en');
/* "9 Std. 46 Min." at the end of a sentence brings its own full stop. */
const fill = (s, a) => s.replace(/\{(\w+)\}/g, (m, k) => k in a ? a[k] : m).replace(/\.\.$/, '.');
const t = (key, a = {}) => { const x = texts[key]; return fill(typeof x === 'string' ? x : x?.other ?? key, a) };
const tn = (key, n, a = {}) => { const x = texts[key]; return fill(x?.[rules.select(n)] ?? x?.other ?? x ?? key, { n: num(n), ...a }) };
const num = (n, digits = 0) => new Intl.NumberFormat(lang, { maximumFractionDigits: digits }).format(n);
const dur = s => {
  const m = Math.floor(s / 60), h = Math.floor(m / 60);
  if (m < 1) return t('dur.less');
  if (!h) return t('dur.m', { m });
  return m % 60 ? t('dur.hm', { h, m: String(m % 60).padStart(2, '0') }) : t('dur.h', { h });
};
const short = s => { const m = Math.floor(s / 60); return m < 60 ? dur(s) : t('dur.short', { h: Math.floor(m / 60), m: String(m % 60).padStart(2, '0') }) };
const size = b => {
  const [u, k] = b < 1048576 ? [1024, 'size.kb'] : b < 1073741824 ? [1048576, 'size.mb'] : [1073741824, 'size.gb'];
  const n = b / u;
  return t(k, { n: num(u === 1024 ? Math.ceil(n) : n, n < 10 && u !== 1024 ? 1 : 0) });
};
/* "412 of 983 MB": the part in the unit of the whole. */
const sizes = (part, total) => {
  const u = total < 1048576 ? 1024 : total < 1073741824 ? 1048576 : 1073741824, n = part / u;
  return t('files.of', { part: num(n, n < 10 ? 1 : 0), total: size(total) });
};
const midnight = d => new Date(d.getFullYear(), d.getMonth(), d.getDate());
const when = s => {
  const d = new Date(s * 1000), days = Math.round((midnight(new Date()) - midnight(d)) / 864e5);
  if (days < 2) return new Intl.RelativeTimeFormat(lang, { numeric: 'auto' }).format(-Math.max(days, 0), 'day');
  if (days < 7) return d.toLocaleDateString(lang, { weekday: 'long' }).replace('-feira', '');
  const year = d.getFullYear() === new Date().getFullYear() ? {} : { year: 'numeric' };
  return d.toLocaleDateString(lang, { day: 'numeric', month: 'short', ...year });
};
const setText = (id, s) => { const e = $(id); if (e.textContent !== s) e.textContent = s };
const loadTexts = async () => {
  const r = await (await fetch('/texts.json')).json();
  texts = r.texts; lang = r.lang.replace('_', '-'); rules = new Intl.PluralRules(lang);
  document.documentElement.lang = lang;
  document.title = r.name + ' - ArcherOS';
  setText('name', r.name); setText('lname', r.name);
  for (const e of all('[data-t]')) e.textContent = t(e.dataset.t);
  for (const e of all('[data-tp]')) e.placeholder = t(e.dataset.tp);
  for (const e of all('[data-ta]')) e.setAttribute('aria-label', t(e.dataset.ta));
  for (const e of all('[data-tl]')) e.alt = t(e.dataset.tl);
};

/* ---- talking to the console ---- */
class Refused extends Error {}
const why = e => {
  const w = e instanceof Refused ? e.message : 'offline';
  return 'error.' + w in texts ? t('error.' + w) : t('error.other', { word: w });
};
let toasting;
const say = s => { $('toast').textContent = s; clearTimeout(toasting); toasting = setTimeout(() => $('toast').textContent = '', 4000) };
const query = a => {
  const p = Object.entries({ ...a, ...(advanced() ? { advanced: 1 } : {}) });
  return '?' + p.flatMap(([k, v]) => [v].flat().map(x => k + '=' + encodeURIComponent(x))).join('&');
};
const api = async (path, body, args) => {
  const o = body ? { method: 'POST', body: JSON.stringify(body), headers: { 'Content-Type': 'application/json' } } : {};
  const r = await fetch('/api/' + path + (args || body ? query(args || {}) : ''), o);
  const v = await r.json().catch(() => ({}));
  if (r.status === 401 && v.error === 'session') lock();
  if (!r.ok) throw Object.assign(new Refused(v.error || String(r.status)), { after: +r.headers.get('Retry-After'), body: v });
  return v;
};

/* ---- the dialog ---- */
let answer = () => {};
const ask = (title, text, ok, field, bad) => new Promise(done => {
  $('dt').textContent = title; $('dp').textContent = text; $('dp').hidden = !text;
  $('dy').textContent = ok; $('dy').className = bad ? 'bad' : 'go';
  $('df').replaceChildren(...(field ? [field] : []));
  answer = v => { answer = () => {}; $('dlg').close(); done(v) };
  $('dlg').showModal();
  if (field) { field.focus(); field.select?.() } else $('dn').focus();
});
const accept = () => { const f = $('df').firstChild, v = f ? f.value.trim() : true; v ? answer(v) : f.focus() };
$('dy').onclick = accept;
$('dn').onclick = () => answer(null);
$('dlg').oncancel = e => { e.preventDefault(); answer(null) };
$('df').onkeydown = e => { if (e.key === 'Enter' && !e.isComposing) { e.preventDefault(); accept() } };

/* ---- signing in ---- */
let open = false;
const lock = () => { open = false; $('app').hidden = true; $('lock').hidden = false; answer(null); $('pw').focus() };
const enter = async () => {
  open = true; $('lock').hidden = true; $('app').hidden = false; $('pw').value = '';
  route(); await tick(); attach();
};
$('lf').onsubmit = async e => {
  e.preventDefault();
  if (!$('pw').value || $('enter').disabled) return $('pw').focus();
  $('enter').disabled = true; $('lerr').textContent = '';
  try { await api('login', { password: $('pw').value }); await enter() }
  catch (x) {
    $('lerr').textContent = x.message === 'wait' ? tn('lock.wait', x.after || 1) : why(x);
    $('pw').select();
  }
  $('enter').disabled = false;
};
$('lockb').onclick = async () => { try { await api('logout', {}) } catch { /* it closes here anyway */ } lock() };

/* ---- where we are ---- */
const VIEWS = ['home', 'files', 'playing', 'time', 'system', 'screen'];
let view = 'home';
const route = () => {
  if (!open) return;
  const [v, ...rest] = location.hash.slice(1).split('/'), before = view;
  view = VIEWS.includes(v) ? v : 'home';
  for (const k of VIEWS) $('s-' + k).hidden = k !== view;
  for (const a of all('#nav a')) {
    if (a.hash !== '#' + view) { a.removeAttribute('aria-current'); continue }
    a.setAttribute('aria-current', 'page'); a.scrollIntoView({ block: 'nearest', inline: 'nearest' });
  }
  if (view !== before) scrollTo(0, 0);
  if (view === 'files') {
    let at = [];
    try { at = rest.map(decodeURIComponent) } catch { /* a broken address: the start */ }
    visit(at[0] || 'games', at.slice(1).filter(Boolean));
  } else loadTime();
  draw(); watch();
};
addEventListener('hashchange', route);

/* ---- status ---- */
let S = null, P = null, timer, playedAt = 0;
const EVERY = { home: 5000, playing: 5000, system: 3000 };
const tick = async () => {
  clearTimeout(timer);
  if (!open || document.hidden) return;
  try {
    const was = S?.game?.name;
    S = await api('status');
    $('offline').hidden = true;
    if (consoleLang !== undefined && consoleLang !== S.lang) { await loadTexts(); if (view === 'files') paint() }
    consoleLang = S.lang;
    if (was !== S.game?.name) { playedAt = 0; loadTime(); if (view === 'files' && !S.game) load() }
    draw();
  } catch (e) { if (!(e instanceof Refused)) $('offline').hidden = false }
  clearTimeout(timer);
  /* A game gives up less when it is asked less. */
  timer = setTimeout(tick, Math.max(EVERY[view] || 10000, S?.game ? 10000 : 0));
};
const loadTime = async () => {
  if (Date.now() - playedAt < 60000) return;
  playedAt = Date.now();
  try { P = await api('playtime'); draw() } catch { playedAt = 0 }
};
document.addEventListener('visibilitychange', () => { if (!document.hidden) { tick(); watch() } });

const pairs = list => list.filter(x => x[1]).flatMap(([a, b]) => [el('dt', { textContent: a }), el('dd', { textContent: b })]);
const lines = (list, none) => list.length
  ? list.map(([a, b]) => el('li', {}, el('span', { textContent: a }), el('span', { textContent: b })))
  : [el('li', {}, el('span', { textContent: none }))];
const meter = (name, value, part) => {
  const i = el('i'); i.style.width = Math.min(100, Math.max(0, part * 100)) + '%';
  return el('div', { className: 'g' }, el('span', { textContent: name }), el('span', { textContent: value }), el('div', { className: 'bar' }, i));
};
const EMULATORS = { retroarch: 'RetroArch', 'retroarch32': 'RetroArch', mgba: 'mGBA', ppsspp: 'PPSSPP', duckstation: 'DuckStation', flycast: 'Flycast', drastic: 'DraStic' };
const DRIVERS = { libmali: 'LibMali', panfrost: 'Panfrost' };
const nice = s => EMULATORS[s] || s;
const emulator = g => [...new Set([g.emulator, g.core].filter(Boolean).map(nice))].join(', ');

const battery = b => b.state === 'charging' ? t('battery.charging') : b.state === 'full' ? t('battery.full')
  : b.state === 'plugged' ? t('battery.plugged') : b.minutes ? t('battery.left', { time: dur(b.minutes * 60) }) : t('battery.plain');

const draw = () => {
  if (!open || !S) return;
  const g = S.game, last = P?.recent?.[0] || P?.opened?.[0];
  $('factory').hidden = !S.default_password; $('paused').hidden = !g;
  setText('foot', [S.battery && t('battery.foot', { n: S.battery.percent }), S.wifi && t('wifi.' + S.wifi)].filter(Boolean).join(', '));
  for (const c of all('.con')) c.classList.toggle('plain', !/R3[36]|G80|Soysauce/i.test(S.device || ''));
  if (view === 'home') {
    setText('h-state', g ? (g.seconds >= 60 ? t('home.playing_for', { time: dur(g.seconds) }) : t('home.playing')) : last ? t('home.last') : t('home.nothing'));
    setText('h-game', g ? g.name : last ? last.name : t('home.menu'));
    const total = P?.playing?.seconds;
    setText('h-more', g ? [t('home.with', { system: g.system || '', emulator: nice(g.core || g.emulator || '') }), total ? t('home.total', { time: dur(total) }) : ''].filter(Boolean).join(' ') : last ? last.system : '');
    $('h-detail').hidden = !g && !last;
    setText('n-bat', S.battery ? S.battery.percent + '%' : '-'); setText('n-bat-t', S.battery ? battery(S.battery) : t('battery.none'));
    setText('n-temp', S.temperature === null ? '-' : S.temperature + ' °C');
    const card = S.storage.find(s => s.id === 'games') || S.storage[0];
    setText('n-free', card ? size(card.free) : '-');
    setText('n-week', P ? dur0(week()) : '-');
    if (P) {
      const r = P.recent.length ? P.recent.slice(0, 5).map(x => [x.name, when(x.start) + ', ' + dur(x.seconds)])
        : P.opened.slice(0, 5).map(x => [x.name, x.last ? when(x.last) : tn('time.times', x.count)]);
      $('recent').replaceChildren(...lines(g ? [[g.name, t('home.now')], ...r.filter(x => x[0] !== g.name)].slice(0, 5) : r, t('home.none')));
    }
  }
  if (view === 'playing') {
    setText('p-title', g || !last ? t('nav.playing') : t('home.last'));
    setText('p-game', g ? g.name : last ? last.name : t('home.nothing'));
    const s = g ? P?.playing : last && P.top.find(x => x.name === last.name && x.system === last.system);
    const count = s?.count || last?.count;
    $('p-list').replaceChildren(...pairs([
      [t('playing.system'), (g || last)?.system], [t('playing.emulator'), g && emulator(g)],
      [g ? t('playing.run') : t('playing.last_run'), g ? dur(g.seconds || 0) : last?.seconds && when(last.start) + ', ' + dur(last.seconds)],
      [t('playing.total'), s?.seconds && dur(s.seconds)], [t('playing.count'), count && num(count)],
    ]));
    $('save').hidden = !g; setText('p-note', g ? t('playing.note') : t('playing.none'));
  }
  if (view === 'time' && P) drawTime();
  if (view === 'system') {
    const mhz = n => n ? n + ' MHz' : '';
    $('y-list').replaceChildren(...pairs([
      [t('system.device'), S.device], [t('system.version'), S.version], [t('system.uptime'), S.uptime && dur(S.uptime)],
      [t('system.cpu'), [mhz(S.cpu_mhz), S.temperature === null ? '' : S.temperature + ' °C'].filter(Boolean).join(', ')],
      [t('system.gpu'), [mhz(S.gpu_mhz), DRIVERS[S.gpu_driver] || S.gpu_driver].filter(Boolean).join(', ')], [t('system.address'), location.host],
    ]));
    const NAMES = { games: 'system.card', internal: 'system.own', card2: 'place.card2' };
    const rows = S.storage.map(s => [t(NAMES[s.id]), s.total - s.free, s.total]);
    if (S.memory) rows.push([t('system.memory'), S.memory.used, S.memory.total]);
    $('y-space').replaceChildren(...rows.map(([n, a, b]) => meter(n, sizes(a, b), b ? a / b : 0)));
    $('report').disabled = !!g || reporting;
  }
  setText('rate', S.game ? t('screen.rate_game') : t('screen.rate_menu'));
};

/* ---- play time ---- */
const week = () => P.week.reduce((n, d) => n + d.seconds, 0);
const dur0 = s => s ? dur(s) : '0';
const drawTime = () => {
  const most = P.week.reduce((a, b) => b.seconds > a.seconds ? b : a), day = d => new Date(d.day + 'T12:00');
  setText('t-title', week() ? t('time.title', { time: dur(week()), day: t('day.' + day(most).getDay()) }) : t('time.none'));
  $('weeks').hidden = !week();
  $('weeks').replaceChildren(...P.week.map(d => {
    const i = el('i'); i.style.height = (most.seconds ? d.seconds / most.seconds * 140 : 0) + 'px';
    return el('div', { className: d === most ? 'top' : '' }, el('span', { textContent: d.seconds ? short(d.seconds) : '0' }), i,
      el('b', { textContent: day(d).toLocaleDateString(lang, { weekday: 'short' }).replace('.', '').replace(/^./, c => c.toLocaleUpperCase(lang)) }));
  }));
  const timed = P.top.length > 0;
  setText('t-top', timed ? t('time.top') : t('time.opened'));
  $('top').replaceChildren(...timed ? P.top.map(g => meter(g.name, short(g.seconds), g.seconds / P.top[0].seconds))
    : P.opened.length ? P.opened.map(g => meter(g.name, tn('time.times', g.count), g.count / Math.max(...P.opened.map(x => x.count))))
      : [el('p', { textContent: t('home.none') })]);
  $('t-sys').hidden = !timed;
  $('bysys').replaceChildren(...lines(P.by_system.map(s => [s.system, short(s.seconds)]), ''));
  setText('t-since', P.since ? t('time.since', { date: new Date(P.since * 1000).toLocaleDateString(lang, { day: 'numeric', month: 'long', year: 'numeric' }) }) : t('time.begins'));
};

/* ---- the picture ---- */
let watching = 0;
const watch = async () => {
  const mine = ++watching;
  while (mine === watching && open && !document.hidden && ['home', 'playing', 'screen'].includes(view)) {
    const con = document.querySelector('#s-' + view + ' .con'), old = con.querySelector('.scr'), off = con.querySelector('.off');
    let url, word;
    try {
      const r = await fetch('/api/screen');
      if (r.ok) url = URL.createObjectURL(await r.blob());
      else { word = (await r.json().catch(() => ({}))).error; if (r.status === 401) return lock() }
    } catch { word = 'offline' }
    if (url) {
      const img = new Image(); img.src = url;
      try { await img.decode(); old.src = url; old.hidden = false; off.hidden = true } catch { word = 'screen' }
      if (old.dataset.url) URL.revokeObjectURL(old.dataset.url);
      old.dataset.url = url;
    }
    if (word) { old.hidden = true; off.hidden = false; off.textContent = t(word === 'screen_off' ? 'screen.off' : 'screen.none') }
    const g = S?.game;
    await sleep(word ? 5000 : view === 'screen' ? (g ? 2000 : 500) : g ? 10000 : 3000);
  }
};
for (const b of all('[data-shot]')) b.onclick = async () => {
  b.disabled = true;
  try { await api('screenshot', {}); say(t('screen.saved')) } catch (e) { say(why(e)) }
  b.disabled = false;
};
$('save').onclick = async () => {
  $('save').disabled = true; say(t('playing.saving'));
  try { await api('save-exit', {}); say(t('playing.saved')); tick() } catch (e) { say(why(e)) }
  $('save').disabled = false;
};

/* ---- system ---- */
const link = url => { const a = el('a', { href: url, download: '' }); document.body.append(a); a.click(); a.remove() };
let reporting = false;
$('report').onclick = async () => {
  reporting = $('report').disabled = true; say(t('system.reporting'));
  try { const r = await api('report', {}); link('/api/get' + query({ place: r.place, path: r.path })); say(t('system.reported')) } catch (e) { say(why(e)) }
  reporting = false; draw();
};
const power = (id, title, text, ok) => $(id).onclick = async () => {
  if (!await ask(t(title), S?.game ? t('system.saves_first') : t(text), t(ok), null, id === 'poweroff')) return;
  say(t('system.sent'));
  try { await api(id, { confirm: true }) } catch (e) { say(why(e)) }
};
power('reboot', 'system.reboot_ask', 'system.reboot_text', 'system.reboot');
power('poweroff', 'system.poweroff_ask', 'system.poweroff_text', 'system.poweroff');

/* ---- files ---- */
const KEEP = 'panel.advanced';
const advanced = () => $('adv').checked;
$('adv').checked = localStorage.getItem(KEEP) === '1';
$('adv').onchange = () => {
  localStorage.setItem(KEEP, advanced() ? '1' : '0');
  if (!advanced() && place === 'internal') location.hash = 'files/games'; else load();
};
let place = 'games', path = [], entries = [], shown = [], places = [], sel = new Set(), turn = 0, truncated = false;
const go = (p, at) => location.hash = ['files', p, ...at].map(encodeURIComponent).join('/');
const here = () => path.join('/');
const inside = name => [...path, name].join('/');
const placeName = id => t('place.' + id);
const visit = (p, at) => {
  if (p !== place || at.join('/') !== here()) { sel.clear(); $('q').value = ''; entries = []; truncated = false }
  place = p; path = at; load();
};
const load = async () => {
  const mine = ++turn;
  paint();
  try {
    const [p, l] = await Promise.all([api('places', null, {}), api('list', null, { place, path: here() })]);
    if (mine !== turn) return;
    places = p.places; entries = l.entries; truncated = l.truncated;
    const names = new Set(entries.map(e => e.name));
    for (const n of sel) if (!names.has(n)) sel.delete(n);
  } catch (e) {
    if (mine !== turn) return;
    say(why(e));
    if (e.message === 'missing' && path.length) return go(place, path.slice(0, -1));
  }
  paint();
};
const paint = () => {
  const find = $('q').value.trim().toLowerCase(), by = $('sort').value;
  $('places').replaceChildren(...places.map(p => {
    const b = el('button', { textContent: placeName(p.id), onclick: () => go(p.id, []) });
    if (p.id === place) b.setAttribute('aria-current', 'true');
    return b;
  }));
  const now = places.find(p => p.id === place);
  $('space').hidden = !now?.total;
  if (now?.total) {
    $('space').querySelector('i').style.width = (1 - now.free / now.total) * 100 + '%';
    $('space').querySelector('span').textContent = t('files.free', { free: size(now.free), total: size(now.total) });
  }
  const trail = [placeName(place), ...path];
  $('crumb').replaceChildren(...trail.flatMap((n, i) => i < trail.length - 1
    ? [el('button', { textContent: n, onclick: () => go(place, path.slice(0, i)) }), '/'] : [el('span', { textContent: n })]));
  const order = new Intl.Collator(lang, { numeric: true, sensitivity: 'base' });
  shown = entries.filter(e => e.name.toLowerCase().includes(find)).sort((a, b) => b.dir - a.dir
    || (by === 's' ? b.size - a.size : by === 'd' ? b.modified - a.modified : 0) || order.compare(a.name, b.name));
  const date = new Intl.DateTimeFormat(lang, { day: '2-digit', month: '2-digit', year: 'numeric' });
  $('rows').replaceChildren(...shown.map(e => {
    const box = el('input', { type: 'checkbox', checked: sel.has(e.name), onchange: () => pick(e.name) });
    box.setAttribute('aria-label', t('files.select', { name: e.name }));
    const name = el('button', { className: 'nm', onclick: () => e.dir ? go(place, [...path, e.name]) : pick(e.name) }, icon(e.dir ? 'folder' : 'file'), e.name);
    return el('tr', { className: sel.has(e.name) ? 'on' : '' }, el('td', {}, box), el('td', {}, name),
      el('td', { className: 'r', textContent: e.dir ? '' : size(e.size) }), el('td', { className: 'r dt', textContent: e.modified ? date.format(e.modified * 1000) : '' }));
  }));
  if (!shown.length) $('rows').append(el('tr', {}, el('td'), el('td', { colSpan: 3, textContent: t(find ? 'files.no_match' : 'files.empty') })));
  $('cut').hidden = !truncated;
  chosen();
};
const chosen = () => {
  $('sel').hidden = !sel.size; setText('seln', tn('files.selected', sel.size)); $('ren').disabled = sel.size !== 1;
  $('all').checked = shown.length > 0 && shown.every(e => sel.has(e.name));
};
/* Only the row changes: a long folder is not drawn again for one tick. */
const pick = name => {
  sel.has(name) ? sel.delete(name) : sel.add(name);
  const row = $('rows').children[shown.findIndex(e => e.name === name)];
  if (row) { row.className = sel.has(name) ? 'on' : ''; row.querySelector('input').checked = sel.has(name) }
  chosen();
};
$('all').onchange = () => { for (const e of shown) $('all').checked ? sel.add(e.name) : sel.delete(e.name); paint() };
$('q').oninput = paint; $('sort').onchange = paint;

/* Asks again before it says no: the game may have just closed. */
const free = async () => { if (S?.game) await tick(); if (S?.game) say(t('files.paused')); return !S?.game };
/* Does it, then follows its job to the end. */
const change = async (what, body, said) => {
  try {
    const r = await api(what, body);
    const end = r.job === undefined || await follow(r.job, what);
    if (end === false) return;
    if (end !== 'cancelled') say(said);
  } catch (e) { say(why(e)) }
  sel.clear(); load();
};
$('mk').onclick = async () => {
  if (!await free()) return;
  const f = el('input', { type: 'text' }); f.setAttribute('aria-label', t('files.folder_name'));
  const name = await ask(t('files.new_folder'), t('files.new_in', { folder: path.at(-1) || placeName(place) }), t('files.create'), f);
  if (name) change('mkdir', { place, path: here(), name }, t('files.created'));
};
$('sel').onclick = async e => { const a = e.target.dataset.act; if (a && await free() && sel.size) acts[a]([...sel]) };
const label = names => names.length === 1 ? names[0] : tn('files.items', names.length);
const acts = {
  download(names) {
    if (names.length === 1 && !entries.find(e => e.name === names[0])?.dir) return link('/api/get' + query({ place, path: inside(names[0]) }));
    /* An address has a limit: a long list goes in more than one zip. */
    const parts = [[]];
    for (const n of names) {
      if (query({ place, path: [...parts.at(-1), inside(n)] }).length > 6000 && parts.at(-1).length) parts.push([]);
      parts.at(-1).push(inside(n));
    }
    parts.forEach((p, i) => setTimeout(() => link('/api/zip' + query({ place, path: p })), i * 800));
    say(t('files.downloading', { name: label(names) }));
  },
  async delete(names) {
    if (await ask(t('files.delete_ask', { name: label(names) }), t('files.delete_text'), t('files.delete'), null, true))
      change('delete', { place, paths: names.map(inside) }, t('files.deleted'));
  },
  async rename([old]) {
    const f = el('input', { type: 'text', value: old }); f.setAttribute('aria-label', t('files.new_name'));
    const name = await ask(t('files.rename'), old, t('files.rename'), f);
    if (name && name !== old) change('rename', { place, path: inside(old), name }, t('files.renamed'));
  },
  copy: names => paste('copy', names),
  move: names => paste('move', names),
};
const paste = async (what, names) => {
  const cut = what === 'move';
  const dirs = async (p, at) => (await api('list', null, { place: p, path: at }).catch(() => ({ entries: [] }))).entries
    .filter(e => e.dir).map(e => ({ place: p, path: at ? at + '/' + e.name : e.name }));
  const lists = await Promise.all([dirs(place, here()), path.length ? dirs(place, '') : [], place === 'games' ? [] : dirs('games', '')]);
  const seen = new Set([JSON.stringify({ place, path: here() })]), gone = new Set(names.map(inside));
  const to = [...lists.flat(), ...places.map(p => ({ place: p.id, path: '' }))].filter(d => {
    const k = JSON.stringify(d), old = seen.has(k) || d.place === place && gone.has(d.path);
    seen.add(k); return !old;
  });
  const f = el('select', {}, ...to.map((d, i) => el('option', { value: 'd' + i, textContent: [placeName(d.place), d.path.replaceAll('/', ' / ')].filter(Boolean).join(' / ') })));
  f.setAttribute('aria-label', t('files.to'));
  const v = await ask(t(cut ? 'files.move_ask' : 'files.copy_ask', { name: label(names) }), t('files.choose'), t(cut ? 'files.move_here' : 'files.copy_here'), f);
  if (!v) return;
  const d = to[+v.slice(1)];
  change(what, { place, paths: names.map(inside), to_place: d.place, to: d.path }, what === 'move' ? t('files.moved') : t('files.copied'));
};

/* ---- what is under way ---- */
const progress = (name, cancel) => {
  const i = el('i'), left = el('span', { textContent: name }), right = el('span'), said = el('b'), line = el('div', { className: 'l' }, left, right);
  const stop = el('button', { textContent: t('cancel'), onclick: cancel });
  right.append(said, stop);
  const box = el('div', {}, line, el('div', { className: 'bar' }, i));
  $('up').append(box);
  return {
    at(part, s) { i.style.width = part * 100 + '%'; said.textContent = s ?? Math.floor(part * 100) + '%' },
    done() { box.remove() },
    failed(s) { said.textContent = s; line.classList.add('bad'); stop.textContent = t('close'); stop.onclick = () => box.remove() },
  };
};
const follow = async (id, kind) => {
  await sleep(300);
  let bar;
  for (;; await sleep(700)) {
    let j;
    try { j = (await api('jobs')).job } catch (e) { if (e instanceof Refused && !open) return false; continue }
    if (!j || j.id !== id) { bar?.done(); return true }
    if (j.state === 'running') {
      bar ||= progress(t('job.' + kind), () => api('jobs/cancel', {}).catch(e => say(why(e))));
      const part = j.total ? j.bytes / j.total : j.total_items ? j.items / j.total_items : 0;
      bar.at(part, j.paused ? t('files.waiting') : undefined);
      continue;
    }
    bar?.done();
    if (j.state === 'failed') throw new Refused(j.error);
    return j.state === 'cancelled' ? j.state : true;
  }
};
/* A job begun before this page was opened. */
const attach = async () => {
  try {
    const j = (await api('jobs')).job;
    if (j?.state === 'running') { await follow(j.id, j.kind); load() }
  } catch (e) { if (e instanceof Refused) say(why(e)) }
};

/* ---- sending ---- */
const queue = [];
let sending = false, listed = 0;
const FINAL = ['no_space', 'too_big', 'name', 'missing', 'outside', 'protected', 'io', 'request', 'busy', 'not_found'];
const send = async (files, at) => {
  /* [file, its folder under the one shown] */
  if (!files.length || !await free()) return;
  const made = new Set();
  for (const [file, dir] of files) {
    const u = { file, place: at.place, path: at.path, dir, made, stopped: false, xhr: null };
    u.bar = progress(file.name, () => { u.stopped = true; u.xhr?.abort() });
    u.bar.at(0, t('files.queued'));
    queue.push(u);
  }
  if (sending) return;
  sending = true;
  for (let u; (u = queue.shift());) {
    try { if (!u.stopped) await one(u); u.bar.done() } catch (e) { u.bar.failed(why(e)) }
    if (Date.now() - listed > 5000) { listed = Date.now(); load() }
  }
  sending = false; load();
};
/* The folders of a folder sent, one level after the other. */
const folders = async u => {
  let at = u.path;
  for (const name of u.dir) {
    const next = at ? at + '/' + name : name;
    if (!u.made.has(next)) {
      try { await api('mkdir', { place: u.place, path: at, name }) } catch (e) { if (e.message !== 'exists') throw e }
      u.made.add(next);
    }
    at = next;
  }
  return at;
};
const one = async u => {
  let at = null, cuts = 0;
  for (; !u.stopped;) {
    try {
      at ??= await folders(u);
      const a = { place: u.place, path: at, name: u.file.name, size: u.file.size, stamp: u.file.lastModified };
      const s = await api('put', null, a);
      if (s.paused) { u.bar.at(s.received / (u.file.size || 1), t('files.waiting')); await sleep(5000); continue }
      const r = await put(u, a, s.received);
      if (r.name !== u.file.name) say(t('files.saved_as', { name: r.name }));
      return;
    } catch (e) {
      if (u.stopped) break;
      if (e instanceof Refused && FINAL.includes(e.message)) throw e;
      /* Cut, asleep, signed out or in a game: goes on when it is back. */
      u.bar.at(0, t('files.waiting'));
      await sleep(Math.min(1000 * ++cuts, 5000));
    }
  }
  if (at !== null) await api('put/cancel', { place: u.place, path: at, name: u.file.name, size: u.file.size, stamp: String(u.file.lastModified) }).catch(() => {});
};
const put = (u, a, offset) => new Promise((done, fail) => {
  const x = u.xhr = new XMLHttpRequest(), size = u.file.size || 1;
  x.open('PUT', '/api/put' + query({ ...a, offset }));
  x.upload.onprogress = e => u.bar.at(Math.min(1, (offset + e.loaded) / size));
  x.onload = () => {
    let v = {}; try { v = JSON.parse(x.responseText) } catch { /* not ours */ }
    x.status === 200 ? done(v) : fail(new Refused(v.error || String(x.status)));
  };
  x.onerror = x.onabort = () => fail(new Error('cut'));
  x.send(offset ? u.file.slice(offset) : u.file);
});
const now = () => ({ place, path: here() });
$('fup').onchange = e => { send([...e.target.files].map(f => [f, []]), now()); e.target.value = '' };
$('dup').onchange = e => { send([...e.target.files].map(f => [f, f.webkitRelativePath.split('/').slice(0, -1)]), now()); e.target.value = '' };
const dropped = async items => {
  const out = [], walk = async (e, dir) => {
    if (e.isFile) return out.push([await new Promise((a, b) => e.file(a, b)), dir]);
    const r = e.createReader();
    for (let l; (l = await new Promise((a, b) => r.readEntries(a, b))).length;) for (const x of l) await walk(x, [...dir, e.name]);
  };
  for (const e of [...items].map(i => i.webkitGetAsEntry?.()).filter(Boolean)) await walk(e, []);
  return out;
};
for (const n of ['dragover', 'dragleave', 'drop']) $('s-files').addEventListener(n, e => {
  e.preventDefault(); $('drop').classList.toggle('over', n === 'dragover');
  if (n === 'drop') { const at = now(); dropped(e.dataTransfer.items).then(l => send(l, at)).catch(() => say(t('error.other', { word: 'drop' }))) }
});
/* A file let go outside the box must not take the page away. */
for (const n of ['dragover', 'drop']) addEventListener(n, e => e.preventDefault());
addEventListener('beforeunload', e => { if (sending) e.preventDefault() });

/* ---- start ---- */
(async () => {
  await loadTexts();
  try { S = await api('status'); consoleLang = S.lang; await enter() } catch (e) { if (!(e instanceof Refused)) throw e; lock() }
})();
