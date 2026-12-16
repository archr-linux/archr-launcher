#!/usr/bin/env node
// Archer Player mock-ups: writes html/<id>.html per screen, renders each at
// 640x480, 720x720 and 1024x768 to png/<id>-<w>x<h>.png with headless
// Chromium (playwright-core), checks every render and writes index.html
// (gallery, images by relative path png/...) and check.txt.
//
//   node build.js            all screens
//   node build.js s08 s09a   only ids starting with these prefixes
//
// Environment: PLAYWRIGHT_CORE (module path) and CHROME (executable) override
// the defaults below.
'use strict';
const fs = require('fs');
const path = require('path');
const L = require('./lib');
const CONTROLS = require('./controls');

const PW = process.env.PLAYWRIGHT_CORE || '/home/douglas/archr-build/tmp/splash-render/node_modules/playwright-core';
const CHROME = process.env.CHROME || path.join(process.env.HOME, '.cache/ms-playwright/chromium_headless_shell-1234/chrome-headless-shell-linux64/chrome-headless-shell');
const SIZES = [[640, 480], [720, 720], [1024, 768]];
const DIR = __dirname;
const HTML = path.join(DIR, 'html');
const PNG = path.join(DIR, 'png');

const SCREENS = [
  ...require('./screens/onboarding'),
  ...require('./screens/media'),
  ...require('./screens/online'),
  ...require('./screens/tools'),
  ...require('./screens/spotify'),
];

function labelled(s) {
  const table = CONTROLS[s.ctl];
  if (!table) throw new Error(`${s.id}: no controls table "${s.ctl}"`);
  const problems = [];
  const h = (s.hints || []).map((b) => {
    if (!(b in table)) problems.push(`${s.id}: hint ${b} not in controls.${s.ctl}`);
    return [b, table[b]];
  });
  return { h, problems };
}

function page(s, h) {
  const v = s.view(L, h);
  const body = L.shell({ ...v, hints: h });
  return `<!doctype html>
<html lang="pt-BR"><head><meta charset="utf-8"><title>${s.id}</title>
<link rel="stylesheet" href="../tokens.css">
<script>document.documentElement.classList.add(innerWidth / innerHeight < 1.2 ? 'sq' : 'c')</script>
<style>${s.css || ''}</style></head>
<body class="${s.noFocus ? 'nofocus' : ''}">${body}</body></html>`;
}

// Runs inside the page: hides list items that do not fit whole, then checks.
function inPage(minPx) {
  const out = [];
  const W = innerWidth, H = innerHeight;
  const vis = (el) => el.getClientRects().length > 0 && getComputedStyle(el).visibility !== 'hidden';
  // 1) Lists show as many whole items as fit.
  for (const c of document.querySelectorAll('.fit')) {
    const b = c.getBoundingClientRect(), cs = getComputedStyle(c);
    const cr = { bottom: b.bottom - parseFloat(cs.paddingBottom) - parseFloat(cs.borderBottomWidth), right: b.right - parseFloat(cs.paddingRight) - parseFloat(cs.borderRightWidth) };
    for (const ch of [...c.children]) {
      const r = ch.getBoundingClientRect();
      if (r.bottom > cr.bottom + 0.5 || r.right > cr.right + 0.5) ch.style.display = 'none';
    }
    // a section title never ends a list without its rows
    const shown = [...c.children].filter((ch) => ch.style.display !== 'none');
    while (shown.length && shown[shown.length - 1].classList.contains('lg')) shown.pop().style.display = 'none';
  }
  const txt = (s) => s.trim().replace(/\s+/g, ' ').slice(0, 40);
  // 2) Text: size floor, inside the screen, inside clipping boxes, not cut.
  const tw = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
  const texts = [];
  let n;
  while ((n = tw.nextNode())) {
    if (!n.textContent.trim()) continue;
    const el = n.parentElement;
    if (!vis(el) || el.closest('[data-skip]')) continue;
    const cs = getComputedStyle(el);
    const fs = parseFloat(cs.fontSize);
    if (fs < minPx - 0.05) out.push(`text ${fs.toFixed(1)}px < ${minPx.toFixed(1)}px: "${txt(n.textContent)}"`);
    const rg = document.createRange();
    rg.selectNodeContents(n);
    const r = rg.getBoundingClientRect();
    if (r.width === 0) continue;
    if (r.left < -0.5 || r.top < -0.5 || r.right > W + 0.5 || r.bottom > H + 0.5) out.push(`text off screen: "${txt(n.textContent)}"`);
    for (let a = el; a && a !== document.body; a = a.parentElement) {
      const s = getComputedStyle(a);
      if (s.overflowX !== 'visible' || s.overflowY !== 'visible') {
        const ar = a.getBoundingClientRect();
        if (r.left < ar.left - 0.5 || r.right > ar.right + 0.5 || r.top < ar.top - 1 || r.bottom > ar.bottom + 1) {
          out.push(`text clipped by .${(a.className || a.tagName).toString().split(' ')[0]}: "${txt(n.textContent)}"`);
          break;
        }
      }
    }
    if ((cs.overflowX === 'hidden') && el.scrollWidth > el.clientWidth + 1) out.push(`text cut (ellipsis): "${txt(el.textContent)}"`);
    // covered by something that is not part of it
    if (!el.closest('.under')) {
      const cx = Math.min(Math.max(r.left + r.width / 2, 0), W - 1), cy = Math.min(Math.max(r.top + r.height / 2, 0), H - 1);
      const hit = document.elementFromPoint(cx, cy);
      if (hit && !(hit === el || el.contains(hit) || hit.contains(el))) out.push(`text covered by .${(hit.className || hit.tagName).toString().split(' ')[0]}: "${txt(n.textContent)}"`);
    }
    texts.push({ r, under: !!el.closest('.under'), t: txt(n.textContent) });
  }
  // 3) Text over text.
  const top = texts.filter((x) => !x.under);
  for (let i = 0; i < top.length; i++) for (let j = i + 1; j < top.length; j++) {
    const a = top[i].r, b = top[j].r;
    const w = Math.min(a.right, b.right) - Math.max(a.left, b.left);
    const h = Math.min(a.bottom, b.bottom) - Math.max(a.top, b.top);
    if (w > 1 && h > 3) out.push(`text overlaps: "${top[i].t}" x "${top[j].t}"`);
  }
  // 4) Controls inside the screen.
  for (const el of document.querySelectorAll('.r,.card,.btn,.k,.tb,.hint,.hints,.glass,.panel,.cover,.dialog,.sheet,.menu,.status,.key,.btn-g')) {
    if (!vis(el) || el.closest('.bleed') || el.closest('[data-skip]')) continue;
    const r = el.getBoundingClientRect();
    if (r.left < -0.5 || r.top < -0.5 || r.right > W + 0.5 || r.bottom > H + 0.5) out.push(`box off screen: .${el.className.toString().split(' ')[0]} ${Math.round(r.left)},${Math.round(r.top)},${Math.round(r.right)},${Math.round(r.bottom)}`);
  }
  // 4a) What sits in the content area stays inside it (header and footer free).
  for (const m of document.querySelectorAll('.main')) {
    if (m.closest('.under')) continue;
    const mr = m.getBoundingClientRect();
    for (const el of m.querySelectorAll('*')) {
      // a .fit box reaches into the margins only with empty padding; its children are checked
      if (!vis(el) || el.closest('.bleed') || el.closest('[data-skip]') || el.closest('.lift') || el.classList.contains('fit')) continue;
      if (getComputedStyle(el).position === 'fixed') continue;
      const r = el.getBoundingClientRect();
      if (r.width === 0 || r.height === 0) continue;
      if (r.top < mr.top - 1 || r.bottom > mr.bottom + 1 || r.left < mr.left - 1 || r.right > mr.right + 1) { out.push(`outside content area: .${el.className.toString().split(' ')[0] || el.tagName}`); break; }
    }
  }
  // 4b) Boxes over boxes (neither inside the other).
  const boxes = [...document.querySelectorAll('.glass,.card,.r,.btn,.panel,.dialog,.cover,.k,.tile')].filter((e) => vis(e) && !e.closest('.bleed') && !e.closest('.under') && !e.closest('[data-skip]'));
  for (let i = 0; i < boxes.length; i++) for (let j = i + 1; j < boxes.length; j++) {
    const A = boxes[i], B = boxes[j];
    if (A.contains(B) || B.contains(A)) continue;
    const a = A.getBoundingClientRect(), b = B.getBoundingClientRect();
    const w = Math.min(a.right, b.right) - Math.max(a.left, b.left);
    const h = Math.min(a.bottom, b.bottom) - Math.max(a.top, b.top);
    if (w > 2 && h > 2) out.push(`boxes overlap: .${A.className.toString().split(' ')[0]} x .${B.className.toString().split(' ')[0]}`);
  }
  // 4c) Focused/lifted elements: the whole painted box (transform plus the
  // ring drawn by box-shadow spread or outline) stays at least 2 px inside
  // every clipping ancestor and the screen.
  const ringOf = (el) => {
    const cs = getComputedStyle(el);
    let g = 0;
    if (cs.boxShadow && cs.boxShadow !== 'none') {
      for (const sh of cs.boxShadow.split(/,(?![^(]*\))/)) {
        if (/inset/.test(sh)) continue;
        const [x, y, b, sp] = sh.replace(/rgba?\([^)]*\)/, '').trim().split(/\s+/).map(parseFloat);
        if (x === 0 && y === 0 && !b && sp > 0) g = Math.max(g, sp);
      }
    }
    if (cs.outlineStyle !== 'none') g = Math.max(g, parseFloat(cs.outlineWidth) + (parseFloat(cs.outlineOffset) || 0));
    return g;
  };
  const GAP = 2;
  for (const f of document.querySelectorAll('.focus,.lift')) {
    if (!vis(f) || f.closest('.under') || f.closest('[data-skip]')) continue;
    for (const el of [f, ...f.querySelectorAll('*')]) {
      if (!vis(el)) continue;
      const g = ringOf(el);
      if (el !== f && g === 0) continue;
      const r = el.getBoundingClientRect();
      const p = { l: r.left - g, t: r.top - g, r: r.right + g, b: r.bottom + g };
      const name = `.${el.className.toString().split(' ')[0] || el.tagName}`;
      if (p.l < GAP - 0.5 || p.t < GAP - 0.5 || p.r > W - GAP + 0.5 || p.b > H - GAP + 0.5) out.push(`focus ring off screen: ${name}`);
      for (let a = el.parentElement; a && a !== document.documentElement; a = a.parentElement) {
        const s = getComputedStyle(a);
        if (s.overflowX === 'visible' && s.overflowY === 'visible') continue;
        if (a === document.body) continue;
        const ar = a.getBoundingClientRect();
        const c = { l: ar.left + a.clientLeft, t: ar.top + a.clientTop, r: ar.left + a.clientLeft + a.clientWidth, b: ar.top + a.clientTop + a.clientHeight };
        const cut = [];
        if (p.l < c.l + GAP - 0.5) cut.push('left');
        if (p.r > c.r - GAP + 0.5) cut.push('right');
        if (p.t < c.t + GAP - 0.5) cut.push('top');
        if (p.b > c.b - GAP + 0.5) cut.push('bottom');
        if (cut.length) { out.push(`focus ring clipped (${cut.join('/')}) by .${(a.className || a.tagName).toString().split(' ')[0]}: ${name}`); break; }
      }
    }
  }
  // 5) Focus visible.
  if (!document.body.classList.contains('nofocus')) {
    const f = [...document.querySelectorAll('.focus')].filter((e) => vis(e) && !e.closest('.under'));
    if (!f.length) out.push('no visible focus');
  }
  // 6) Hints capsule does not collide with the now-playing chip.
  const hs = document.querySelectorAll('.foot');
  for (const f of hs) {
    const np = f.querySelector('.np'), hi = f.querySelector('.hints');
    if (np && hi && np.getBoundingClientRect().right > hi.getBoundingClientRect().left - 4) out.push('footer: now-playing chip touches the hints');
  }
  return out;
}

function gallery(results) {
  const groups = [];
  for (const s of SCREENS) {
    let g = groups.find((x) => x.name === s.group);
    if (!g) groups.push((g = { name: s.group, items: [] }));
    g.items.push(s);
  }
  const total = results.reduce((a, r) => a + r.issues.length, 0);
  const nav = groups.map((g, i) => `<a href="#g${i}">${g.name}</a>`).join('');
  const secs = groups.map((g, i) => `<section id="g${i}"><h2>${g.name}</h2>${g.items.map((s) => `
  <article id="${s.id}"><h3><code>${s.id}</code> ${s.name}</h3><div class="sizes">${SIZES.map(([w, h]) => `<figure><a href="png/${s.id}-${w}x${h}.png"><img src="png/${s.id}-${w}x${h}.png" style="width:${w / 2}px;height:${h / 2}px" alt="${s.id} ${w}x${h}" loading="lazy"></a><figcaption>${w}×${h}</figcaption></figure>`).join('')}</div></article>`).join('')}</section>`).join('');
  return `<!doctype html><html lang="pt-BR"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<title>Archer Player — maquetes</title><style>
:root{color-scheme:dark;--bg:#0b0b0e;--fg:#f5f5f7;--mut:#8e8e93;--line:#2a2a33}
body{margin:0;background:var(--bg);color:var(--fg);font:15px/1.4 Inter,system-ui,sans-serif;padding:0 24px 64px}
header{position:sticky;top:0;background:#0b0b0ef2;backdrop-filter:blur(12px);padding:16px 0 10px;border-bottom:1px solid var(--line);z-index:2}
h1{font-size:22px;margin:0 0 4px}p.meta{margin:0 0 8px;color:var(--mut)}
nav{display:flex;flex-wrap:wrap;gap:6px}nav a{color:var(--fg);text-decoration:none;border:1px solid var(--line);border-radius:14px;padding:3px 10px;font-size:13px}
h2{font-size:19px;margin:36px 0 8px;padding-top:8px;border-top:1px solid var(--line)}h3{font-size:15px;font-weight:600;margin:18px 0 8px}code{color:#6cb6ff}
.sizes{display:flex;gap:16px;overflow-x:auto;align-items:flex-start;padding-bottom:6px}
figure{margin:0;flex:none}figure img{display:block;border-radius:8px;outline:1px solid var(--line)}
figcaption{color:var(--mut);font-size:13px;margin-top:4px}
</style></head><body><header><h1>Archer Player — maquetes</h1>
<p class="meta">${SCREENS.length} telas · ${SCREENS.length * 3} imagens (metade do tamanho real; clique para abrir) · verificação automática: ${total} problema(s)</p><nav>${nav}</nav></header>${secs}</body></html>`;
}

(async () => {
  const only = process.argv.slice(2);
  const list = only.length ? SCREENS.filter((s) => only.some((p) => s.id.startsWith(p))) : SCREENS;
  const ids = new Set();
  for (const s of SCREENS) { if (ids.has(s.id)) throw new Error('dup id ' + s.id); ids.add(s.id); }
  fs.mkdirSync(HTML, { recursive: true });
  fs.mkdirSync(PNG, { recursive: true });
  const { chromium } = require(PW);
  const browser = await chromium.launch({ executablePath: CHROME });
  const results = [];
  for (const s of list) {
    const { h, problems } = labelled(s);
    const file = path.join(HTML, s.id + '.html');
    fs.writeFileSync(file, page(s, h));
    for (const [w, hh] of SIZES) {
      const p = await browser.newPage({ viewport: { width: w, height: hh } });
      await p.goto('file://' + file);
      await p.evaluate(() => document.fonts.ready);
      const scale = Math.min(w / 640, hh / 480);
      const issues = await p.evaluate(inPage, 14 * scale);
      await p.screenshot({ path: path.join(PNG, `${s.id}-${w}x${hh}.png`) });
      await p.close();
      const all = [...problems, ...issues];
      results.push({ id: s.id, size: `${w}x${hh}`, issues: all });
      if (all.length) console.log(`${s.id} ${w}x${hh}: ${all.length}\n  ` + [...new Set(all)].join('\n  '));
    }
  }
  await browser.close();
  L.saveIcons();
  if (!only.length) {
    fs.writeFileSync(path.join(DIR, 'index.html'), gallery(results));
    const lines = results.map((r) => `${r.id} ${r.size}: ${r.issues.length ? r.issues.join(' | ') : 'ok'}`);
    const total = results.reduce((a, r) => a + r.issues.length, 0);
    fs.writeFileSync(path.join(DIR, 'check.txt'), `screens ${SCREENS.length}, renders ${results.length}, issues ${total}\n` + lines.join('\n') + '\n');
  }
  const total = results.reduce((a, r) => a + r.issues.length, 0);
  console.log(`screens ${list.length}, renders ${results.length}, issues ${total}`);
  process.exit(total ? 1 : 0);
})().catch((e) => { console.error(e); process.exit(2); });
