#!/usr/bin/env node
// Maquetes do launcher mínimo: escreve html/<id>.html por tela, renderiza
// cada uma em 640x480, 720x720, 1024x768 e 480x320 para png/<id>-<w>x<h>.png
// com o Chromium headless (playwright-core), confere cada render e escreve
// index.html (galeria) e check.txt. Mesmo esquema de docs/arch-player/maquetes.
//
//   node build.js            todas as telas
//   node build.js m01 m09    só as que começam com esses prefixos
//
// Conferências: glifo faltando na fonte, texto fora da tela, texto cortado
// onde não pode, textos sobrepostos na mesma camada, dicas que não cabem e,
// no PNG final, no máximo 4 cores (a paleta) e nenhum tom fora dela.
//
// Ambiente: PLAYWRIGHT_CORE (caminho do módulo) e CHROME (executável).
'use strict';
const fs = require('fs');
const path = require('path');
const zlib = require('zlib');

const PW = process.env.PLAYWRIGHT_CORE || '/home/douglas/archr-build/tmp/splash-render/node_modules/playwright-core';
const CHROME = process.env.CHROME || path.join(process.env.HOME, '.cache/ms-playwright/chromium_headless_shell-1234/chrome-headless-shell-linux64/chrome-headless-shell');
const SIZES = [[640, 480], [720, 720], [1024, 768], [480, 320]];
const DIR = __dirname;
const HTML = path.join(DIR, 'html');
const PNG = path.join(DIR, 'png');
const SCREENS = require('./screens');

// fonts.js: as duas fontes extraídas (font/extract.js) num script só, porque
// o Chromium não deixa um file:// ler JSON.
function writeFonts() {
  const f10 = fs.readFileSync(path.join(DIR, 'font/f10.json'), 'utf8');
  const f12 = fs.readFileSync(path.join(DIR, 'font/f12.json'), 'utf8');
  fs.writeFileSync(path.join(DIR, 'font/fonts.js'), `window.FONTS={10:${f10},12:${f12}};\n`);
}

function page(s) {
  return `<!doctype html>
<html lang="pt-BR"><head><meta charset="utf-8"><title>${s.id}</title>
<style>html,body{margin:0;height:100%;overflow:hidden}body{display:flex;align-items:center;justify-content:center}canvas{image-rendering:pixelated;display:block}</style>
<script src="../font/fonts.js"></script><script src="../lib.js"></script><script src="../screens.js"></script></head>
<body><script>MINI.render(${JSON.stringify(s.id)}, innerWidth, innerHeight)</script></body></html>`;
}

// PNG mínimo (8 bits RGB/RGBA, sem entrelaçamento): conta as cores.
function pngColors(buf) {
  let p = 8, w = 0, h = 0, ct = 0;
  const idat = [];
  while (p < buf.length) {
    const len = buf.readUInt32BE(p), type = buf.toString('ascii', p + 4, p + 8);
    const data = buf.subarray(p + 8, p + 8 + len);
    if (type === 'IHDR') { w = data.readUInt32BE(0); h = data.readUInt32BE(4); ct = data[9]; if (data[8] !== 8 || data[12]) throw new Error('png format'); }
    else if (type === 'IDAT') idat.push(data);
    p += 12 + len;
  }
  const bpp = ct === 6 ? 4 : ct === 2 ? 3 : 0;
  if (!bpp) throw new Error('png color type ' + ct);
  const raw = zlib.inflateSync(Buffer.concat(idat));
  const stride = w * bpp, prev = Buffer.alloc(stride), cur = Buffer.alloc(stride);
  const colors = new Set();
  for (let y = 0; y < h; y++) {
    const f = raw[y * (stride + 1)];
    raw.copy(cur, 0, y * (stride + 1) + 1, (y + 1) * (stride + 1));
    for (let i = 0; i < stride; i++) {
      const a = i >= bpp ? cur[i - bpp] : 0, b = prev[i], c = i >= bpp ? prev[i - bpp] : 0;
      let v = cur[i];
      if (f === 1) v += a; else if (f === 2) v += b; else if (f === 3) v += (a + b) >> 1;
      else if (f === 4) { const pp = a + b - c, pa = Math.abs(pp - a), pb = Math.abs(pp - b), pc = Math.abs(pp - c); v += pa <= pb && pa <= pc ? a : pb <= pc ? b : c; }
      cur[i] = v & 255;
    }
    for (let x = 0; x < w; x++) colors.add((cur[x * bpp] << 16) | (cur[x * bpp + 1] << 8) | cur[x * bpp + 2]);
    cur.copy(prev);
  }
  return colors;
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
<title>Launcher mínimo — maquetes</title><style>
:root{color-scheme:dark;--bg:#0b0b0e;--fg:#f5f5f7;--mut:#8e8e93;--line:#2a2a33}
body{margin:0;background:var(--bg);color:var(--fg);font:15px/1.4 system-ui,sans-serif;padding:0 24px 64px}
header{position:sticky;top:0;background:#0b0b0ef2;padding:16px 0 10px;border-bottom:1px solid var(--line);z-index:2}
h1{font-size:22px;margin:0 0 4px}p.meta{margin:0 0 8px;color:var(--mut)}
nav{display:flex;flex-wrap:wrap;gap:6px}nav a{color:var(--fg);text-decoration:none;border:1px solid var(--line);border-radius:14px;padding:3px 10px;font-size:13px}
h2{font-size:19px;margin:36px 0 8px;padding-top:8px;border-top:1px solid var(--line)}h3{font-size:15px;font-weight:600;margin:18px 0 8px}code{color:#6cb6ff}
.sizes{display:flex;gap:16px;overflow-x:auto;align-items:flex-start;padding-bottom:6px}
figure{margin:0;flex:none}figure img{display:block;image-rendering:pixelated;outline:1px solid var(--line)}
figcaption{color:var(--mut);font-size:13px;margin-top:4px}
</style></head><body><header><h1>Launcher mínimo — maquetes</h1>
<p class="meta">${SCREENS.length} telas · ${SCREENS.length * SIZES.length} imagens (metade do tamanho real; clique para abrir) · verificação automática: ${total} problema(s) · fonte Fusion Pixel 10/12 px (OFL)</p><nav>${nav}</nav></header>${secs}</body></html>`;
}

(async () => {
  const only = process.argv.slice(2);
  const list = only.length ? SCREENS.filter((s) => only.some((p) => s.id.startsWith(p))) : SCREENS;
  const ids = new Set();
  for (const s of SCREENS) { if (ids.has(s.id)) throw new Error('dup id ' + s.id); ids.add(s.id); }
  writeFonts();
  fs.mkdirSync(HTML, { recursive: true });
  fs.mkdirSync(PNG, { recursive: true });
  const { chromium } = require(PW);
  const browser = await chromium.launch({ executablePath: CHROME });
  const results = [];
  for (const s of list) {
    const file = path.join(HTML, s.id + '.html');
    fs.writeFileSync(file, page(s));
    for (const [w, h] of SIZES) {
      const p = await browser.newPage({ viewport: { width: w, height: h } });
      const errors = [];
      p.on('pageerror', (e) => errors.push('page error: ' + e.message));
      await p.goto('file://' + file);
      const issues = [...errors, ...((await p.evaluate(() => window.ISSUES)) || ['did not render'])];
      const out = path.join(PNG, `${s.id}-${w}x${h}.png`);
      await p.screenshot({ path: out });
      await p.close();
      const colors = pngColors(fs.readFileSync(out));
      if (colors.size > 4) issues.push(`png has ${colors.size} colors (max 4)`);
      const all = [...new Set(issues)];
      results.push({ id: s.id, size: `${w}x${h}`, issues: all });
      if (all.length) console.log(`${s.id} ${w}x${h}: ${all.length}\n  ` + all.join('\n  '));
    }
  }
  await browser.close();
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
