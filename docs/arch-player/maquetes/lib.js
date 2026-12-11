// Shared components of the Arch Player mock-ups. Every size is in reference
// pixels (rem, see tokens.css). Icons: Lucide (ISC), the set the launcher's
// default theme ships (themes/default/icons/CREDITS); cached in icons.json.
'use strict';
const fs = require('fs');
const path = require('path');

const ICON_CACHE = path.join(__dirname, 'icons.json');
const LUCIDE = '/media/disco-local/ArchR/archr-website/node_modules/lucide-react/dist/esm/icons';
let icons = fs.existsSync(ICON_CACHE) ? JSON.parse(fs.readFileSync(ICON_CACHE, 'utf8')) : {};
let iconsDirty = false;

function iconNode(name) {
  if (icons[name]) return icons[name];
  const file = path.join(LUCIDE, name + '.mjs');
  if (!fs.existsSync(file)) throw new Error('icon missing: ' + name);
  let src = fs.readFileSync(file, 'utf8');
  const alias = src.match(/export \{ default \} from '\.\/([\w-]+)\.mjs'/);
  if (alias) src = fs.readFileSync(path.join(LUCIDE, alias[1] + '.mjs'), 'utf8');
  const m = src.match(/const __iconNode = (\[[\s\S]*?\]);\n/);
  if (!m) throw new Error('icon format: ' + name);
  // eslint-disable-next-line no-new-func
  const node = Function('return ' + m[1])();
  const svg = node.map(([tag, attrs]) => {
    const a = Object.entries(attrs).filter(([k]) => k !== 'key').map(([k, v]) => `${k}="${v}"`).join(' ');
    return `<${tag} ${a}/>`;
  }).join('');
  icons[name] = svg;
  iconsDirty = true;
  return svg;
}
function saveIcons() {
  if (iconsDirty) fs.writeFileSync(ICON_CACHE, JSON.stringify(icons, null, 0));
}
const I = (name, cls = '') => `<svg class="i ${cls}" viewBox="0 0 24 24">${iconNode(name)}</svg>`;

// ---------- art ----------
// Abstract artwork per album/video: no real covers are copied.
const ART = {
  elis: { c: ['#0E3B43', '#F2C14E', '#1F7A8C'], k: 'sun' },
  clube: { c: ['#3B2A1E', '#D98E04', '#8C3B1F'], k: 'rings' },
  transa: { c: ['#101820', '#E8E1D1', '#C0392B'], k: 'stripes' },
  portas: { c: ['#2B1055', '#FF6FB5', '#7597DE'], k: 'duo' },
  caju: { c: ['#5B1A0E', '#FF8C42', '#FFD166'], k: 'sun' },
  tabua: { c: ['#06402B', '#2ECC71', '#F4D03F'], k: 'rings' },
  construcao: { c: ['#1C1C1C', '#B0B0B0', '#E74C3C'], k: 'stripes' },
  refazenda: { c: ['#3E6B48', '#F6E7B0', '#9BC53D'], k: 'duo' },
  fatal: { c: ['#2E0F1F', '#E84A5F', '#FECEAB'], k: 'sun' },
  luz: { c: ['#0B132B', '#5BC0BE', '#F7B801'], k: 'duo' },
  racional: { c: ['#120D31', '#FFD23F', '#3BCEAC'], k: 'rings' },
  milcoisas: { c: ['#283618', '#DDA15E', '#FEFAE0'], k: 'stripes' },
  peixe: { c: ['#03256C', '#2541B2', '#7EC8E3'], k: 'duo' },
  baiana: { c: ['#3D0C02', '#F0A202', '#D81E5B'], k: 'stripes' },
  anavitoria: { c: ['#4A3B52', '#F2D7EE', '#A5668B'], k: 'sun' },
  ceu: { c: ['#0D1B2A', '#E0A458', '#778DA9'], k: 'rings' },
  // video scenes
  nosferatu: { c: ['#0B0B0B', '#5C5C5C', '#C9C9C9'], k: 'film' },
  metropolis: { c: ['#1A1405', '#C9A227', '#4D3B0A'], k: 'film' },
  general: { c: ['#1E1E1E', '#8C8C8C', '#E0D6C2'], k: 'film' },
  flash: { c: ['#06142E', '#E94560', '#1B98E0'], k: 'film' },
  kid: { c: ['#151515', '#A0A0A0', '#F0EAD6'], k: 'film' },
  charade: { c: ['#3A0CA3', '#F72585', '#4CC9F0'], k: 'film' },
  serra: { c: ['#0B3D2E', '#6BBF59', '#F4E285'], k: 'scene' },
  praia: { c: ['#03396C', '#F9C74F', '#6497B1'], k: 'scene' },
  show: { c: ['#10002B', '#E0AAFF', '#7B2CBF'], k: 'scene' },
  aula: { c: ['#1D3557', '#F1FAEE', '#E63946'], k: 'scene' },
  nasa: { c: ['#000814', '#003566', '#FFC300'], k: 'space' },
};
function artBg(key) {
  const a = ART[key] || ART.elis;
  const [b, f, t] = a.c;
  switch (a.k) {
    case 'sun': return `radial-gradient(circle at 50% 46%, ${f} 0 26%, transparent 27%), radial-gradient(120% 90% at 20% 100%, ${t} 0, transparent 60%), linear-gradient(160deg, ${b}, ${t}66)`;
    case 'rings': return `repeating-radial-gradient(circle at 70% 30%, ${f}CC 0 6%, transparent 6% 12%), radial-gradient(circle at 70% 30%, ${t}, ${b} 75%)`;
    case 'stripes': return `linear-gradient(90deg, transparent 0 58%, ${t} 58% 64%, transparent 64%), repeating-linear-gradient(0deg, ${f}22 0 8%, transparent 8% 16%), linear-gradient(135deg, ${b}, ${b} 55%, ${f}55)`;
    case 'duo': return `radial-gradient(60% 60% at 28% 30%, ${f}, transparent 70%), radial-gradient(70% 70% at 78% 76%, ${t}, transparent 70%), ${b}`;
    case 'film': return `linear-gradient(180deg, transparent 55%, #000000E6), radial-gradient(circle at 50% 34%, ${t} 0 17%, ${f}66 17.5% 19%, transparent 19.5%), linear-gradient(115deg, transparent 0 48%, ${f}99 48% 52%, transparent 52%), repeating-linear-gradient(90deg, ${f}14 0 2%, transparent 2% 9%), linear-gradient(180deg, ${f}55, ${b} 70%)`;
    case 'scene': return `radial-gradient(18% 22% at 72% 30%, ${t}, ${t}55 45%, transparent 70%), radial-gradient(80% 40% at 30% 72%, ${b}EE, transparent 70%), radial-gradient(70% 35% at 85% 80%, ${b}CC, transparent 70%), linear-gradient(172deg, transparent 0 52%, ${f}AA 60%, ${b} 82%), linear-gradient(180deg, ${b}99, ${f}66 50%, ${b})`;
    case 'space': return `radial-gradient(circle at 30% 120%, ${f} 0 45%, transparent 46%), radial-gradient(circle at 80% 20%, ${t}88 0 1%, transparent 2%), radial-gradient(circle at 20% 30%, #fff 0 .5%, transparent .8%), radial-gradient(circle at 60% 50%, #fff 0 .4%, transparent .7%), ${b}`;
  }
}
// cover(key, w, h?, extra classes, label)
function cover(key, w, h = w, cls = '', label = '') {
  return `<div class="cover ${cls}" style="width:${w}rem;height:${h}rem;background:${artBg(key)}">${label ? `<span class="lb">${label}</span>` : ''}</div>`;
}
// Art filling its positioned parent (video frames, heroes, previews).
function fill(key) {
  return `<div class="cover" style="position:absolute;inset:0;width:100%;height:100%;border-radius:0;box-shadow:none;background:${artBg(key)}"></div>`;
}
function wash(key) {
  const a = ART[key] || ART.elis;
  const [b, f, t] = a.c;
  return `<div class="wash bleed" style="background:radial-gradient(40% 50% at 20% 25%, ${f}, transparent 70%), radial-gradient(45% 50% at 80% 70%, ${t}, transparent 70%), radial-gradient(60% 60% at 50% 50%, ${b}, transparent)"></div><div class="veil bleed"></div>`;
}
// Channel / station monogram.
function logo(text, bg, size = 44, fg = '#fff', fs = 15) {
  return `<div class="cover" style="width:${size}rem;height:${size}rem;border-radius:${Math.round(size / 4)}rem;background:${bg};display:flex;align-items:center;justify-content:center;font-size:${fs}rem;font-weight:700;color:${fg};letter-spacing:-.01em;box-shadow:inset 0 0 0 1rem #FFFFFF1F">${text}</div>`;
}

// ---------- chrome ----------
function status() {
  return `<div class="status glass">${I('wifi')}<span class="nw">14:32</span><span class="bat"><span class="batt"><i style="width:86%"></i></span><span>87%</span></span></div>`;
}
const BTN_LABEL = { A: 'A', B: 'B', X: 'X', Y: 'Y' };
function glyph(btn, lit = false) {
  if (BTN_LABEL[btn]) return `<span class="btn-g${lit ? ' lit' : ''}">${btn}</span>`;
  if (btn === 'UD') return `<span class="btn-g">${I('arrow-up-down')}</span>`;
  if (btn === 'LR') return `<span class="btn-g">${I('arrow-left-right')}</span>`;
  if (btn === 'RIGHT') return `<span class="btn-g">${I('arrow-right')}</span>`;
  if (btn === 'DPAD') return `<span class="btn-g">${I('move')}</span>`;
  if (btn === 'L1R1') return `<span class="key">L1</span><span class="key">R1</span>`;
  if (btn === 'L2R2') return `<span class="key">L2</span><span class="key">R2</span>`;
  if (btn === 'L3R3') return `<span class="key">L3</span><span class="key">R3</span>`;
  return `<span class="key wide">${btn}</span>`;
}
function hints(list) {
  return `<div class="hints glass">${list.map(([b, l], i) => `<span class="hint" data-btn="${b}">${glyph(b, i === 0 && BTN_LABEL[b])}<span>${l}</span></span>`).join('')}</div>`;
}
function npChip(key = 'elis', title = 'Águas de Março') {
  return `<div class="np glass">${cover(key, 26, 26, 'cv')}<span class="eq"><i style="height:60%"></i><i style="height:100%"></i><i style="height:40%"></i></span><span class="t ell">${title}</span></div>`;
}
function tabs(items, active, keys = true) {
  const t = `<div class="tabs glass">${items.map((x, i) => {
    const [label, icon] = Array.isArray(x) ? x : [x];
    const ic = icon ? I(icon) : '';
    return `<span class="tb${i === active ? ' on' : ''}">${ic}${label ? `<span>${label}</span>` : ''}</span>`;
  }).join('')}</div>`;
  return keys ? `<div class="tabwrap"><span class="key">L1</span>${t}<span class="key">R1</span></div>` : `<div class="tabwrap">${t}</div>`;
}
function top({ crumb, title, center } = {}) {
  return `<header class="top">${crumb ? `<span class="crumb glass">${I('chevron-left')}<span>${crumb}</span></span>` : ''}${title ? `<span class="ttl nw">${title}</span>` : ''}${center || ''}${status()}</header>`;
}
// The whole screen. hints: [[btn,label],...]
function shell({ crumb, title, body, hints: h = [], np, bg = '', topExtra, overlay = '', noTop = false, noFoot = false, mainCls = '', mainStyle = '' }) {
  return `<div class="bg bleed">${bg}</div><div class="app${overlay ? ' has-ov' : ''}"><div class="layer${overlay ? ' under' : ''}" style="position:absolute;inset:0;display:flex;flex-direction:column">${noTop ? '' : top({ crumb, title, center: topExtra })}<main class="main ${mainCls}" style="${mainStyle}">${body}</main>${noFoot ? '' : `<footer class="foot">${np ? npChip(...(Array.isArray(np) ? np : [])) : ''}${overlay ? '' : hints(h)}</footer>`}</div>${overlay}</div>`;
}
// Overlay with its own footer hints (modal over a dimmed screen).
function overlay(inner, h) {
  return `<div class="scrim"></div>${inner}<footer class="foot" style="position:absolute;left:0;right:0;bottom:0">${hints(h)}</footer>`;
}
// list row helpers
function row({ t, s, v, ic, icBg, lead, trail, focus, cls = '', chev, num, playing }) {
  const icon = ic ? (icBg ? `<span class="tile-ic" style="background:${icBg}">${I(ic)}</span>` : `<span class="ic">${I(ic)}</span>`) : '';
  return `<div class="r${s ? ' two' : ''}${focus ? ' focus' : ''}${playing ? ' playing' : ''} ${cls}">${num !== undefined ? `<span class="num">${num}</span>` : ''}${lead || ''}${icon}<div class="tw"><span class="t ell">${t}</span>${s ? `<span class="s ell">${s}</span>` : ''}</div>${v !== undefined ? `<span class="v">${v}</span>` : ''}${trail || ''}${chev ? `<span class="chev">${I('chevron-right')}</span>` : ''}</div>`;
}
function eqBars(n = 4) {
  const hs = [60, 100, 45, 80, 30, 90];
  return `<span class="eq">${Array.from({ length: n }, (_, i) => `<i style="height:${hs[i % hs.length]}%"></i>`).join('')}</span>`;
}
function bar(pct, cls = '') { return `<div class="bar ${cls}"><i style="width:${pct}%"></i></div>`; }

// keyboard: rows of keys; focus = [row, col]
function keyboard(rows, focus, opts = {}) {
  return `<div class="kb">${rows.map((r, ri) => `<div class="kr">${r.map((k, ci) => {
    const [label, cls = '', flex = 1] = Array.isArray(k) ? k : [k];
    const isF = focus && focus[0] === ri && focus[1] === ci;
    return `<span class="k ${cls}${isF ? ' focus' : ''}" style="flex:${flex}">${label}</span>`;
  }).join('')}</div>`).join('')}</div>`;
}
// A yes/no question about something that cannot be undone (the player's
// ui::ask): the icon on the danger tint, the title, the text, Cancelar and
// the red action, which has the focus. Goes in overlay().
function ask(L, { icon, title, text, ok }) {
  return `<div class="dialog"><span class="dic" style="background:#FF453A29;color:var(--danger)">${I(icon)}</span><span class="dt">${title}</span><span class="dd">${text}</span><div class="btns"><span class="btn">Cancelar</span><span class="btn red focus">${ok}</span></div></div>`;
}
const KB_ALPHA = [
  ['1', '2', '3', '4', '5', '6', '7', '8', '9', '0'],
  ['q', 'w', 'e', 'r', 't', 'y', 'u', 'i', 'o', 'p'],
  ['a', 's', 'd', 'f', 'g', 'h', 'j', 'k', 'l', 'ç'],
  [['⇧', 'fn', 1.4], 'z', 'x', 'c', 'v', 'b', 'n', 'm', [I('delete'), 'fn', 1.4]],
];

module.exports = { I, cover, fill, wash, logo, status, glyph, hints, npChip, tabs, top, shell, overlay, row, eqBars, bar, keyboard, ask, KB_ALPHA, saveIcons, ART };
