#!/usr/bin/env node
// Maquetes do launcher completo (tema Ellegance): escreve html/<id>.html por
// tela e a renderiza em 640x480 e 720x720 para png/<id>-<w>x<h>.png com o
// Chromium headless (playwright-core), como docs/launcher-minimal/maquetes.
// Confere texto saindo da tela e fonte que não carregou; escreve index.html
// (galeria, com as capturas reais de hoje em ref/ e os textos propostos).
//
//   node build.js          todas as telas
//   node build.js m24b     só as que começam com esses prefixos
//
// Ambiente: PLAYWRIGHT_CORE (caminho do módulo) e CHROME (executável).
'use strict';
const fs = require('fs');
const path = require('path');

const PW = process.env.PLAYWRIGHT_CORE || '/home/douglas/archr-build/tmp/splash-render/node_modules/playwright-core';
const CHROME = process.env.CHROME || path.join(process.env.HOME, '.cache/ms-playwright/chromium_headless_shell-1234/chrome-headless-shell-linux64/chrome-headless-shell');
const SIZES = [[640, 480], [720, 720]];
const DIR = __dirname;
const HTML = path.join(DIR, 'html');
const PNG = path.join(DIR, 'png');
const SCREENS = require('./screens');
const STRINGS = require('./strings');

// Ícones Lucide, guardados em icons.json depois da primeira leitura.
const ICON_CACHE = path.join(DIR, 'icons.json');
const LUCIDE = '/media/disco-local/ArchR/archr-website/node_modules/lucide-react/dist/esm/icons';
const icons = fs.existsSync(ICON_CACHE) ? JSON.parse(fs.readFileSync(ICON_CACHE, 'utf8')) : {};
let dirty = false;
function I(name) {
  if (!icons[name]) {
    const src = fs.readFileSync(path.join(LUCIDE, name + '.mjs'), 'utf8');
    const m = src.match(/const __iconNode = (\[[\s\S]*?\]);\n/);
    if (!m) throw new Error('icon format: ' + name);
    // eslint-disable-next-line no-new-func
    icons[name] = Function('return ' + m[1])().map(([tag, attrs]) =>
      `<${tag} ${Object.entries(attrs).filter(([k]) => k !== 'key').map(([k, v]) => `${k}="${v}"`).join(' ')}/>`).join('');
    dirty = true;
  }
  return `<svg class="i" viewBox="0 0 24 24">${icons[name]}</svg>`;
}

function page(s) {
  return `<!doctype html>
<html lang="pt-BR"><head><meta charset="utf-8"><title>${s.id}</title>
<link rel="stylesheet" href="../style.css"></head>
<body><div id="screen">${s.draw(I)}</div>
<script>
// A referência 640x480 escalada como o launcher faz (render.rs): a escala
// que cabe, e a altura que sobra vira mais linhas.
const z = Math.min(innerWidth / 640, innerHeight / 480), el = document.getElementById('screen');
el.style.height = innerHeight / z + 'px';
el.style.transform = 'scale(' + z + ')';
</script></body></html>`;
}

function gallery() {
  const shots = SCREENS.map((s) => `<article><h3><code>${s.id}</code> ${s.name}</h3><div class="sizes">${SIZES.map(([w, h]) =>
    `<figure><a href="png/${s.id}-${w}x${h}.png"><img src="png/${s.id}-${w}x${h}.png" style="width:${w / 2}px;height:${h / 2}px" alt="${s.id} ${w}x${h}"></a><figcaption>${w}×${h}</figcaption></figure>`).join('')}</div></article>`).join('');
  const refs = fs.readdirSync(path.join(DIR, 'ref')).filter((f) => f.endsWith('.png')).sort().map((f) =>
    `<figure><a href="ref/${f}"><img src="ref/${f}" style="width:${f.includes('720x720') ? 360 : 320}px" alt="${f}"></a><figcaption>${f}</figcaption></figure>`).join('');
  const rows = STRINGS.map(([key, pt, en, note]) => `<tr><td><code>${key}</code></td><td>${pt}</td><td>${en}</td><td>${note || ''}</td></tr>`).join('');
  return `<!doctype html><html lang="pt-BR"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<title>Launcher completo — maquetes</title><style>
:root{color-scheme:dark;--bg:#0b0b0e;--fg:#f5f5f7;--mut:#8e8e93;--line:#2a2a33}
body{margin:0;background:var(--bg);color:var(--fg);font:15px/1.4 system-ui,sans-serif;padding:0 24px 64px}
h1{font-size:22px;margin:16px 0 4px}h2{font-size:19px;margin:36px 0 8px;padding-top:8px;border-top:1px solid var(--line)}
h3{font-size:15px;font-weight:600;margin:18px 0 8px}code{color:#6cb6ff}p{color:var(--mut);max-width:900px}
.sizes{display:flex;gap:16px;flex-wrap:wrap;align-items:flex-start}figure{margin:0}figure img{display:block;outline:1px solid var(--line)}
figcaption{color:var(--mut);font-size:13px;margin-top:4px}table{border-collapse:collapse;font-size:14px}td,th{border:1px solid var(--line);padding:4px 8px;text-align:left;vertical-align:top}
</style></head><body><h1>Launcher completo (Ellegance) — maquetes</h1>
<p>Proposta m24 (aguarda aprovação): ejetar o pendrive e o segundo cartão. Metade do tamanho real; clique para abrir. Mesmas telas no Clássico em docs/launcher-minimal/maquetes (m24*).</p>
<h2>Hoje (capturas reais, launcher 0.21.23)</h2><div class="sizes">${refs}</div>
<h2>Proposta</h2>${shots}
<h2>Textos propostos (pt-BR e en)</h2><table><tr><th>chave</th><th>pt-BR</th><th>en</th><th>nota</th></tr>${rows}</table>
</body></html>`;
}

(async () => {
  const only = process.argv.slice(2);
  const list = only.length ? SCREENS.filter((s) => only.some((p) => s.id.startsWith(p))) : SCREENS;
  fs.mkdirSync(HTML, { recursive: true });
  fs.mkdirSync(PNG, { recursive: true });
  const { chromium } = require(PW);
  const browser = await chromium.launch({ executablePath: CHROME });
  let issues = 0;
  for (const s of list) {
    const file = path.join(HTML, s.id + '.html');
    fs.writeFileSync(file, page(s));
    for (const [w, h] of SIZES) {
      const p = await browser.newPage({ viewport: { width: w, height: h } });
      const errors = [];
      p.on('pageerror', (e) => errors.push('page error: ' + e.message));
      p.on('requestfailed', (r) => errors.push('missing: ' + r.url()));
      await p.goto('file://' + file);
      await p.evaluate(() => document.fonts.ready);
      errors.push(...await p.evaluate(() => {
        const out = [];
        if (![...document.fonts].some((f) => f.family === 'Inter' && f.status === 'loaded')) out.push('Inter did not load');
        const box = document.getElementById('screen').getBoundingClientRect();
        for (const el of document.querySelectorAll('.tt, .bd, .t, .s, .v, .label, .n, .capsule, h1')) {
          const r = el.getBoundingClientRect();
          if (el.closest('.list') && r.top > box.bottom) continue; // linhas roladas para baixo
          if (r.right > box.right + 1 || r.left < box.left - 1) out.push('off screen: ' + el.textContent.slice(0, 30));
          if (el.scrollWidth > el.clientWidth + 1 && getComputedStyle(el).overflow !== 'visible') out.push('cut: ' + el.textContent.slice(0, 30));
        }
        return out;
      }));
      await p.screenshot({ path: path.join(PNG, `${s.id}-${w}x${h}.png`) });
      await p.close();
      if (errors.length) console.log(`${s.id} ${w}x${h}:\n  ` + errors.join('\n  '));
      issues += errors.length;
    }
  }
  await browser.close();
  if (dirty) fs.writeFileSync(ICON_CACHE, JSON.stringify(icons));
  if (!only.length) fs.writeFileSync(path.join(DIR, 'index.html'), gallery());
  console.log(`screens ${list.length}, renders ${list.length * SIZES.length}, issues ${issues}`);
  process.exit(issues ? 1 : 0);
})().catch((e) => { console.error(e); process.exit(2); });
