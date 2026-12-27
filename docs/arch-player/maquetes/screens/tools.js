// S16, S18-S22, S24: files, smart home, Wi-Fi transfer, diagnostics,
// playlists, PIN, mini-player over a game.
'use strict';

// Deterministic QR-like matrix (SVG): three finder squares and modules.
function qr(px, seed = 7) {
  const n = 29;
  let x = seed;
  const rnd = () => ((x = (x * 1103515245 + 12345) & 0x7fffffff) / 0x7fffffff);
  const finder = (r, c) => (r < 7 && c < 7) || (r < 7 && c >= n - 7) || (r >= n - 7 && c < 7);
  let rects = '';
  for (let r = 0; r < n; r++) for (let c = 0; c < n; c++) {
    if (finder(r, c)) continue;
    if (rnd() > 0.52) rects += `<rect x="${c}" y="${r}" width="1" height="1"/>`;
  }
  const f = (r, c) => `<rect x="${c}" y="${r}" width="7" height="7"/><rect x="${c + 1}" y="${r + 1}" width="5" height="5" fill="#fff"/><rect x="${c + 2}" y="${r + 2}" width="3" height="3"/>`;
  return `<div class="qr" style="width:${px}rem;height:${px}rem"><svg viewBox="-2 -2 ${n + 4} ${n + 4}" width="100%" height="100%" shape-rendering="crispEdges"><rect x="-2" y="-2" width="${n + 4}" height="${n + 4}" fill="#fff"/><g fill="#000">${rects}${f(0, 0)}${f(0, n - 7)}${f(n - 7, 0)}</g></svg></div>`;
}
const PLS_CSS = `.pls{flex:1;min-height:0;display:grid;grid-template-columns:minmax(0,1fr) 196rem;gap:16rem}
.mos{display:grid;grid-template-columns:1fr 1fr;width:196rem;height:196rem;border-radius:16rem;overflow:hidden;box-shadow:0 12rem 30rem #000A}
.mos .cover{width:100% !important;height:100% !important;border-radius:0;box-shadow:none}
.pls .side{display:flex;flex-direction:column;gap:4rem;min-width:0}
.pls .side .h2{margin-top:6rem}
.sq .pls{grid-template-columns:minmax(0,1fr);grid-template-rows:auto minmax(0,1fr)}
.sq .pls .side{order:-1;flex-direction:row;align-items:center;gap:14rem}
.sq .mos{width:120rem;height:120rem}`;
// S21's list (Domingo no parque focused).
function playlists(L) {
  const pl = [['Domingo no parque', '18 faixas · 1 h 04 min'], ['Viagem para Ouro Preto', '32 faixas · 2 h 10 min'], ['Para estudar', '24 faixas · 1 h 38 min'], ['Samba de sábado', '15 faixas · 52 min'], ['Rádios do Brasil', '9 estações']];
  return { crumb: 'Opções', title: 'Playlists', body: `<div class="pls"><div class="list fit">${pl.map(([t, s], i) => L.row({ t, s, ic: 'list-music', icBg: '#FF375F', focus: i === 0 })).join('')}</div><div class="side"><div class="mos">${['elis', 'clube', 'tabua', 'refazenda'].map((k) => L.cover(k, 98)).join('')}</div><div class="col-f" style="gap:3rem"><span class="h2 ell">Domingo no parque</span><span class="sub">18 faixas · 1 h 04 min</span></div></div></div>` };
}
const QR_CSS = `.qr{border-radius:16rem;overflow:hidden;flex:none;box-shadow:0 10rem 30rem #000A}`;

// ---------- files ----------
const FM_CSS = `
.fm{flex:1;min-height:0;display:flex;flex-direction:column;gap:6rem}
.fm .path{display:flex;align-items:center;gap:6rem;font-size:15rem;color:var(--text2);flex:none;padding:0 4rem}
.fm .path b{color:var(--text);font-weight:600}
.fm .path .pill{margin-left:auto}
.fm .r .mk{width:22rem;height:22rem;border-radius:50%;border:2rem solid #FFFFFF40;flex:none;display:flex;align-items:center;justify-content:center;font-size:14rem}
.fm .r .mk.on{background:var(--accent);border-color:var(--accent);color:#fff}
.fm .r .mk svg{stroke-width:3}
`;
const FILES = [
  ['folder', '#FF9F0A', 'bgmusic', 'Pasta · 38 itens', ''],
  ['folder', '#FF9F0A', 'music', 'Pasta · 1.284 itens', ''],
  ['folder', '#FF9F0A', 'ports', 'Pasta · 62 itens', ''],
  ['folder', '#FF9F0A', 'videos', 'Pasta · 46 itens', ''],
  ['file-archive', '#8E8E93', 'Fotos 2025.zip', '312 MB · ontem', ''],
  ['file-text', '#0A84FF', 'Guia do ArcherOS.pdf', '4,2 MB · 2 dez', ''],
  ['file-code', '#30D158', 'abrir-videos.sh', '1 KB · hoje', ''],
  ['list-music', '#BF5AF2', 'Rádios favoritas.m3u', '2 KB · 28 nov', ''],
  ['file-video', '#0A84FF', 'Trilha Serra do Cipó.mkv', '652 MB · 3 dez', ''],
];
function fmBody(L, { focus = 0, marks = [], path = ['/storage/', 'roms'], pill = '' } = {}) {
  return `<div class="fm"><div class="path">${L.I('hard-drive')}<span>${path[0]}</span><b>${path[1]}</b>${pill}</div><div class="list fit">${FILES.map(([ic, c, t, s], i) => L.row({ t, s, ic, icBg: c, focus: i === focus, lead: `<span class="mk${marks.includes(i) ? ' on' : ''}">${marks.includes(i) ? L.I('check') : ''}</span>`, chev: ic === 'folder' })).join('')}</div></div>`;
}
const fmScreen = (L, o) => ({ crumb: 'Início', title: 'Arquivos', body: fmBody(L, o) });
const MENU_CSS = `.menu{right:16rem;top:60rem;width:280rem;max-height:calc(100% - 116rem)}
.menu .list{min-height:0}
.menu .r .t{font-size:16rem}
.sq .menu{top:70rem}`;
function menu(L, title, sub, items, focus) {
  return `<div class="menu"><div class="mh col-f" style="gap:2rem"><span class="h2 ell">${title}</span>${sub ? `<span class="small ell">${sub}</span>` : ''}</div><div class="list fit">${items.map(([t, ic, cls], i) => L.row({ t: cls ? `<span class="${cls}">${t}</span>` : t, ic, focus: i === focus })).join('')}</div></div>`;
}

// ---------- smart home ----------
const DEV = [
  ['lightbulb', 'Luz da sala', 'Sala · 80%', true],
  ['lightbulb', 'Abajur', 'Quarto · desligado', false],
  ['plug', 'Tomada da TV', 'Sala · ligada', true],
  ['air-vent', 'Ar-condicionado', 'Quarto · 23 °C', true],
  ['door-open', 'Porta da frente', 'Entrada · fechada', false],
  ['lightbulb', 'Varanda', 'Varanda · desligada', false],
];
const SM_CSS = `
.hg{--fx:14rem;--fy:12rem;display:grid;grid-template-columns:repeat(3,minmax(0,1fr));grid-auto-rows:96rem;gap:12rem;flex:1;min-height:0;align-content:start}
.dv{display:flex;flex-direction:column;justify-content:space-between;padding:12rem 14rem;border-radius:20rem;min-width:0}
.dv .di{width:34rem;height:34rem;border-radius:50%;display:flex;align-items:center;justify-content:center;font-size:18rem;background:#FFFFFF1F;color:var(--text2)}
.dv.on{background:#F5F5F7EB;color:#111;border:0;box-shadow:none}
.dv.on .di{background:#FFD60A;color:#111}
.dv.on .cs{color:#3C3C43B3}
.dv.on.focus{box-shadow:0 0 0 3rem #07070A,0 0 0 5rem var(--ring),0 10rem 24rem #000000B0 !important}
.dv .ct{font-size:15rem;font-weight:600}
.dv .cs{font-size:14rem;color:var(--text2)}
.sq .hg{grid-template-columns:repeat(2,minmax(0,1fr));grid-auto-rows:104rem}
`;

// ---------- mini-player ----------
const GAME_BG = `<div class="game bleed"><div class="sky"></div><div class="sun"></div><div class="hill h1"></div><div class="hill h2"></div><div class="ground"></div><div class="hero"></div></div>`;
const MINI_CSS = `
.game{position:absolute;inset:0;image-rendering:pixelated}
.game .sky{position:absolute;inset:0;background:linear-gradient(180deg,#5C94FC,#9CC4FF 70%)}
.game .sun{position:absolute;right:12%;top:12%;width:9%;aspect-ratio:1;background:#FFE066;box-shadow:0 0 0 1vw #FFE06655}
.game .hill{position:absolute;bottom:22%;border-radius:50% 50% 0 0;background:#3AA34B}
.game .h1{left:-5%;width:45%;height:28%}.game .h2{left:45%;width:60%;height:20%;background:#2F8F3E}
.game .ground{position:absolute;left:0;right:0;bottom:0;height:22%;background:repeating-linear-gradient(90deg,#C84C0C 0 6.25%,#A63A06 6.25% 6.5%),#C84C0C;box-shadow:inset 0 0.6vw 0 #E09050}
.game .hero{position:absolute;left:22%;bottom:22%;width:5%;height:9%;background:linear-gradient(180deg,#E52521 0 30%,#F8B878 30% 55%,#2038EC 55%)}
.mc{position:absolute;left:50%;top:50%;transform:translate(-50%,-50%);width:576rem;height:372rem;border-radius:28rem;padding:12rem;display:flex;flex-direction:column;gap:10rem;background:#1C1C22CC;border:1rem solid #FFFFFF2E;box-shadow:inset 0 1rem 0 #FFFFFF33,var(--shadow);backdrop-filter:blur(30rem) saturate(1.6)}
.mc .mh{display:flex;align-items:center;gap:10rem;flex:none}
.mc .mh .tabs{height:34rem}
.mc .mh .tabs .tb{height:26rem}
.mc .mh .status{margin-left:auto}
.mc .mb{flex:1;min-height:0;display:grid;grid-template-columns:180rem minmax(0,1fr);gap:14rem}
.mc .now{display:flex;flex-direction:column;gap:5rem;min-width:0}
.mc .now .cover{width:180rem !important;height:150rem !important;border-radius:16rem}
.mc .list .r{min-height:38rem}
.mc .mf{display:flex;justify-content:flex-end;flex:none}
.mc .chips{display:flex;gap:6rem;flex:none;margin-bottom:6rem}
.mc .chips .pill{height:26rem;padding:0 10rem;background:#FFFFFF14;color:var(--text2)}
.mc .chips .pill.on{background:var(--text);color:#000}
.sq .mc{height:460rem}
.sq .mc .now .cover{height:180rem !important}
`;
function miniCard(L, h, active, inner) {
  return `<div class="mc"><div class="mh">${L.tabs([['Player', 'music'], ['Rádio', 'radio'], ['Casa', 'house']], active, false).replace('class="tabwrap"', 'class="tabwrap" style="margin:0"')}${L.status()}</div>${inner}<div class="mf">${L.hints(h)}</div></div>`;
}

// The phone key page of plan 5 (s10m, s18c): s31b's look without the Spotify
// steps: QR, address, PIN, and "ou digite aqui" on Y.
const PK_CSS = QR_CSS + `
.kq{flex:1;min-height:0;display:grid;grid-template-columns:auto minmax(0,1fr);gap:22rem;align-items:center}
.kq .in{display:flex;flex-direction:column;gap:8rem;min-width:0}
.kq ol{list-style:none;display:flex;flex-direction:column;gap:7rem}
.kq li{display:flex;gap:10rem;align-items:flex-start;font-size:15rem;line-height:1.3}
.kq li b{width:22rem;height:22rem;border-radius:50%;background:#FFFFFF1F;display:inline-flex;align-items:center;justify-content:center;font-size:14rem;flex:none}
.kq .pin{font-family:JBMono,monospace;font-weight:500;font-size:26rem;letter-spacing:.08em}
.kq .or{display:flex;align-items:center;gap:8rem;color:var(--text2);font-size:15rem}
.spin{width:22rem;height:22rem;border-radius:50%;border:3rem solid #FFFFFF2E;border-top-color:var(--accent);flex:none}
.sq .kq{grid-template-columns:minmax(0,1fr);justify-items:center;align-content:center}
.sq .kq .in{width:100%}
`;
function phoneKey(L, { title, steps, wait, pin = '482 917' }) {
  return `<div class="kq">${qr(176, 23)}<div class="in"><span class="h1">${title}</span><ol>${steps.map((t, i) => `<li><b>${i + 1}</b><span>${t}</span></li>`).join('')}</ol><div class="row-f" style="gap:14rem;margin-top:2rem"><div class="col-f" style="gap:2rem"><span class="caps">Endereço</span><span class="h2 mono">192.168.3.14:8080</span></div><div class="col-f" style="gap:2rem"><span class="caps">PIN</span><span class="pin">${pin}</span></div></div><div class="or">${L.glyph('Y')}<span>ou digite aqui, no console</span></div><div class="row-f"><span class="spin"></span><span class="sub">${wait}</span></div></div></div>`;
}

const PIN_CSS = `.lk{flex:1;display:flex;flex-direction:column;align-items:center;justify-content:center;gap:10rem}
.slots{display:flex;gap:12rem;justify-content:center}
.slot{width:48rem;height:48rem;border-radius:14rem;background:#00000059;border:1rem solid #FFFFFF26;display:flex;align-items:center;justify-content:center;font-size:22rem}
.slot.on{color:var(--text)}
.dpad{display:grid;grid-template-columns:repeat(3,30rem);grid-template-rows:repeat(3,30rem);gap:3rem;align-self:center;margin-top:4rem}
.dpad span{border-radius:8rem;background:#FFFFFF1F;display:flex;align-items:center;justify-content:center;font-size:16rem;color:var(--text2)}
.dpad span.c{background:transparent}`;

module.exports = [
  // ---------- S16 files ----------
  {
    id: 's16a-arquivos', group: 'Arquivos', name: 'Navegar (seleção múltipla)', ctl: 'files', hints: ['A', 'X', 'Y', 'L1', 'B'], css: FM_CSS,
    view: (L) => fmScreen(L, { focus: 5, marks: [4, 5], pill: `<span class="pill blue">${L.I('copy')}2 marcados</span>` }),
  },
  {
    id: 's16b-compactado', group: 'Arquivos', name: 'Arquivo compactado', ctl: 'archive', hints: ['A', 'X', 'Y', 'B'], css: FM_CSS,
    view: (L) => {
      const rows = [['folder', '#FF9F0A', 'Natal', '48 fotos', true], ['folder', '#FF9F0A', 'Praia', '112 fotos', true], ['file-image', '#30B0C7', 'IMG_0412.jpg', '3,1 MB', false], ['file-image', '#30B0C7', 'IMG_0413.jpg', '2,8 MB', false], ['file-image', '#30B0C7', 'IMG_0420.jpg', '3,4 MB', false], ['file-video', '#0A84FF', 'VID_0021.mp4', '84 MB', false], ['file-text', '#8E8E93', 'leia-me.txt', '1 KB', false]];
      return { crumb: 'Arquivos', title: 'Fotos 2025.zip', body: `<div class="fm"><div class="path">${L.I('file-archive')}<span>Fotos 2025.zip /</span><b>raiz</b><span class="pill">ZIP · 312 MB</span></div><div class="list fit">${rows.map(([ic, c, t, s, f], i) => L.row({ t, s, ic, icBg: c, focus: i === 0, chev: f })).join('')}</div></div>` };
    },
  },
  {
    id: 's16d-lista-de-midia', group: 'Arquivos', name: 'Lista de mídia (.m3u)', ctl: 'medialist', hints: ['A', 'UD', 'B'], css: FM_CSS,
    view: (L) => {
      const st = [['A1', '#1F6FEB', 'Antena 1', 'Rádio · MP3 128k'], ['INC', '#B22222', 'Rádio Inconfidência', 'Rádio · AAC 64k'], ['RC', '#0F7B3F', 'Rádio Câmara', 'Rádio · MP3 64k'], ['USP', '#1D3557', 'Rádio USP', 'Rádio · MP3 128k'], ['CB', '#6A1B9A', 'Cultura Brasil', 'Rádio · MP3 128k'], ['NAC', '#004B87', 'Rádio Nacional', 'Rádio · MP3 96k']];
      return { crumb: 'Arquivos', title: 'Rádios favoritas.m3u', body: `<div class="fm"><div class="path">${L.I('list-music')}<span>6 itens ·</span><b>M3U</b></div><div class="list fit">${st.map(([m, c, t, s], i) => L.row({ t, s, lead: L.logo(m, c, 40, '#fff', m.length > 2 ? 14 : 15), focus: i === 1 })).join('')}</div></div>` };
    },
  },
  {
    id: 's16f-acoes', group: 'Arquivos', name: 'Modal: ações', ctl: 'modal', hints: ['A', 'UD', 'B'], css: FM_CSS + MENU_CSS,
    view: (L, h) => ({ ...fmScreen(L, { focus: 5 }), overlay: L.overlay(menu(L, 'Guia do ArcherOS.pdf', '4,2 MB · PDF', [['Copiar', 'copy'], ['Mover', 'scissors'], ['Colar', 'clipboard-paste'], ['Compactar em .zip', 'archive'], ['Renomear', 'pencil'], ['Criar pasta', 'folder-plus'], ['Atalhos de pastas', 'folder-open'], ['Mostrar ocultos', 'eye'], ['Apagar', 'trash-2', 'bad']], 0), h) }),
  },
  {
    id: 's16g-apagar', group: 'Arquivos', name: 'Modal: confirmar apagar', ctl: 'confirm', hints: ['A', 'B'], css: FM_CSS,
    view: (L, h) => ({ ...fmScreen(L, { focus: 5, marks: [4, 5] }), overlay: L.overlay(`<div class="dialog"><span class="dic" style="background:#FF453A29;color:#FF453A">${L.I('trash-2')}</span><span class="dt">Apagar 2 itens?</span><span class="dd">Fotos 2025.zip e Guia do ArcherOS.pdf</span><div class="btns"><span class="btn">Cancelar</span><span class="btn red focus">Apagar</span></div></div>`, h) }),
  },
  {
    id: 's16h-teclado', group: 'Arquivos', name: 'Modal: teclado (renomear)', ctl: 'kbfm', hints: ['A', 'X', 'START', 'B'], css: FM_CSS + `.sheet{gap:10rem;padding-bottom:56rem}.sheet .hd{display:flex;align-items:center;justify-content:space-between}`,
    view: (L, h) => {
      const rows = [...L.KB_ALPHA, [['ABC', 'fn', 1.6], ['#+=', 'fn', 1.6], ['espaço', 'fn', 4], ['OK', 'go', 2]]];
      return { ...fmScreen(L, { focus: 4 }), overlay: L.overlay(`<div class="sheet"><div class="hd"><span class="h2">Renomear</span><span class="small">.zip</span></div><div class="field"><span>Fotos de 2025</span><span class="cur"></span></div>${L.keyboard(rows, [3, 6])}</div>`, h) };
    },
  },
  {
    id: 's16i-progresso', group: 'Arquivos', name: 'Modal: progresso da cópia', ctl: 'progress', hints: ['B'], css: FM_CSS + `.dialog .times{font-size:14rem}.dialog .pct{text-align:center;font-size:28rem;font-weight:700;letter-spacing:-.02em}`,
    noFocus: true,
    view: (L, h) => ({ ...fmScreen(L, { focus: 8 }), overlay: L.overlay(`<div class="dialog"><span class="dic" style="background:#0A84FF29;color:#0A84FF">${L.I('copy')}</span><span class="dt">Copiando 2 itens</span><span class="pct">64%</span>${L.bar(64, 'blue')}<div class="times"><span>418 MB de 652 MB</span><span>12,4 MB/s · 19 s</span></div><span class="dd ell">Trilha Serra do Cipó.mkv</span></div>`, h) }),
  },
  {
    id: 's16j-atalhos', group: 'Arquivos', name: 'Modal: atalhos de pastas', ctl: 'modal', hints: ['A', 'UD', 'B'], css: FM_CSS + MENU_CSS,
    view: (L, h) => ({ ...fmScreen(L, {}), overlay: L.overlay(menu(L, 'Ir para', '', [['/', 'hard-drive'], ['/storage/roms', 'folder'], ['/storage/roms/ports', 'folder'], ['/storage/roms/music', 'folder'], ['/storage/roms/videos', 'folder'], ['/roms2', 'folder'], ['/home', 'folder'], ['Pasta do Archer Player', 'folder']], 1), h) }),
  },
  {
    id: 's16k-executar', group: 'Arquivos', name: 'Modal: executar script', ctl: 'modal', hints: ['A', 'UD', 'B'], css: FM_CSS + MENU_CSS + `.menu{width:320rem}`,
    view: (L, h) => ({ ...fmScreen(L, { focus: 6 }), overlay: L.overlay(menu(L, 'abrir-videos.sh', 'Script · 1 KB', [['Executar com Mini-Player', 'play'], ['Executar sem Mini-Player', 'terminal'], ['Cancelar', 'x']], 0), h) }),
  },
  // ---------- S18 smart home ----------
  {
    id: 's18a-casa', group: 'Casa Smart', name: 'Dispositivos', ctl: 'smart', hints: ['A', 'X', 'Y', 'L1R1', 'B'], css: SM_CSS,
    view: (L) => ({
      crumb: 'Início', title: 'Casa Smart',
      body: `${L.tabs([['Todos'], ['Luzes'], ['Tomadas'], ['Clima'], ['Sensores']], 0)}<div class="hg fit">${DEV.map(([ic, t, s, on], i) => `<div class="dv glass lift${on ? ' on' : ''}${i === 0 ? ' focus' : ''}"><span class="di">${L.I(ic)}</span><div class="col-f" style="gap:1rem;min-width:0"><span class="ct ell">${t}</span><span class="cs ell">${s}</span></div></div>`).join('')}</div>`,
    }),
  },
  {
    id: 's18b-dispositivo', group: 'Casa Smart', name: 'Ajustes do dispositivo', ctl: 'device', hints: ['A', 'LR', 'B'],
    css: `.dvx{flex:1;min-height:0;display:grid;grid-template-columns:180rem minmax(0,1fr);gap:16rem}
.dvx .pv{display:flex;flex-direction:column;align-items:center;justify-content:center;gap:8rem;border-radius:22rem;text-align:center}
.dvx .pv .bulb{width:88rem;height:88rem;border-radius:50%;background:radial-gradient(circle,#FFE8A3,#FFD60A 60%,#FF9F0A);display:flex;align-items:center;justify-content:center;font-size:40rem;color:#1C1C1E;box-shadow:0 0 50rem #FFD60A88}
.sld{display:flex;align-items:center;gap:10rem;width:150rem}
.sld .bar{flex:1;height:8rem}
.sld .bar i{background:var(--text)}
.ctemp{width:150rem;height:8rem;border-radius:4rem;background:linear-gradient(90deg,#FFB340,#FFF4E0,#9CC9FF);position:relative}
.ctemp b{position:absolute;top:-5rem;width:18rem;height:18rem;border-radius:50%;background:#fff;box-shadow:0 2rem 6rem #0008}
.sq .dvx{grid-template-columns:minmax(0,1fr);grid-template-rows:180rem minmax(0,1fr)}`,
    view: (L) => ({
      crumb: 'Casa Smart', title: 'Luz da sala',
      body: `<div class="dvx"><div class="pv glass"><span class="bulb">${L.I('lightbulb')}</span><span class="h2">Ligada</span><span class="sub">Sala</span></div><div class="group fit" style="align-self:start">${L.row({ t: 'Ligada', trail: '<span class="tog on"></span>' })}${L.row({ t: 'Brilho', focus: true, trail: `<span class="sld">${L.bar(80)}<span class="v">80%</span></span>` })}${L.row({ t: 'Cor da luz', trail: '<span class="ctemp"><b style="left:38%"></b></span>' })}${L.row({ t: 'Desligar em', trail: '<span class="v">30 min</span>' })}${L.row({ t: 'Mostrar no Mini-Player', trail: '<span class="tog on"></span>' })}</div></div>`,
    }),
  },
  {
    id: 's18c-codigo', group: 'Casa Smart', name: 'Código do usuário (teclado)', ctl: 'smartCode', hints: ['A', 'X', 'START', 'B'],
    css: `.se{flex:1;min-height:0;display:flex;flex-direction:column;gap:10rem;justify-content:flex-end;padding-bottom:4rem}.se .hd{display:flex;align-items:center;gap:12rem}`,
    view: (L) => {
      const rows = [['1', '2', '3', '4', '5', '6', '7', '8', '9', '0'], ['Q', 'W', 'E', 'R', 'T', 'Y', 'U', 'I', 'O', 'P'], ['A', 'S', 'D', 'F', 'G', 'H', 'J', 'K', 'L', '-'], [['aA', 'fn', 1.4], 'Z', 'X', 'C', 'V', 'B', 'N', 'M', [L.I('delete'), 'fn', 1.4]], [['Limpar', 'fn', 2], ['Gerar QR', 'go', 2.4]]];
      return { crumb: 'Casa Smart', title: 'Vincular conta', body: `<div class="se"><div class="hd"><span class="tile-ic" style="background:#BF5AF2;width:40rem;height:40rem;border-radius:11rem">${L.I('key-round')}</span><div class="col-f" style="gap:2rem"><span class="h2">Código do usuário</span><span class="sub">Smart Life › Eu › Configurações › Conta</span></div></div><div class="field"><span class="mono">SL7Q2</span><span class="cur"></span></div>${L.keyboard(rows, [2, 7])}</div>` };
    },
  },
  {
    id: 's18d-qr', group: 'Casa Smart', name: 'QR do Smart Life', ctl: 'smartQr', hints: ['B'], noFocus: true,
    css: QR_CSS + `.qq{flex:1;display:flex;align-items:center;justify-content:center;gap:28rem}
.qq .tx{display:flex;flex-direction:column;gap:10rem;max-width:300rem}
.spin{width:22rem;height:22rem;border-radius:50%;border:3rem solid #FFFFFF2E;border-top-color:var(--accent);flex:none}
.sq .qq{flex-direction:column;text-align:center}
.sq .qq .tx{align-items:center}`,
    view: (L) => ({ crumb: 'Casa Smart', title: 'Vincular conta', body: `<div class="qq">${qr(210, 11)}<div class="tx"><span class="h1">Escaneie com o Smart Life</span><span class="sub">Código SL7Q2</span><div class="row-f"><span class="spin"></span><span class="sub">Aguardando confirmação</span></div></div></div>` }),
  },
  // ---------- S19 Wi-Fi transfer ----------
  {
    id: 's19-wifi-transfer', group: 'Transferência, diagnóstico e playlists', name: 'Transferir via Wi-Fi', ctl: 'wifi', hints: ['A', 'B'],
    css: QR_CSS + `.wt{flex:1;min-height:0;display:grid;grid-template-columns:auto minmax(0,1fr);gap:22rem;align-items:center}
.wt .in{display:flex;flex-direction:column;gap:8rem;min-width:0}
.wt .pin{font-family:JBMono,monospace;font-weight:500;font-size:34rem;letter-spacing:.08em}
.wt .group .r{min-height:40rem}
.sq .wt{grid-template-columns:minmax(0,1fr);justify-items:center}
.sq .wt .in{width:100%}`,
    view: (L) => ({
      crumb: 'Opções', title: 'Transferir via Wi-Fi',
      body: `<div class="wt">${qr(190, 5)}<div class="in"><span class="caps">Endereço</span><span class="h2 mono">http://192.168.3.14:8080</span><span class="caps" style="margin-top:4rem">PIN</span><span class="pin focus" style="align-self:flex-start;padding:0 10rem;border-radius:12rem">482 917</span><span class="caps" style="margin-top:4rem">Recebidos</span><div class="group">${L.row({ t: 'Caju.flac', ic: 'file-music', v: '38 MB' })}${L.row({ t: 'Ensaio.mp4', ic: 'file-video', v: '182 MB' })}</div></div></div>`,
    }),
  },
  // ---------- S20 diagnostics ----------
  {
    id: 's20-diagnostico', group: 'Transferência, diagnóstico e playlists', name: 'Diagnóstico e backup', ctl: 'diag', hints: ['A', 'UD', 'B'],
    css: `.dg{flex:1;min-height:0;display:grid;grid-template-columns:minmax(0,1fr) 210rem;gap:16rem}
.dg .group{display:flex;flex-direction:column;min-height:0}
.dg .group .r{min-height:40rem}
.dg .acts{display:flex;flex-direction:column;gap:8rem}
.dg .acts .btn{justify-content:flex-start;height:48rem;border-radius:16rem}
.sq .dg{grid-template-columns:minmax(0,1fr);grid-template-rows:minmax(0,1fr) auto}
.sq .dg .acts{display:grid;grid-template-columns:1fr 1fr}`,
    view: (L) => ({
      crumb: 'Opções', title: 'Diagnóstico',
      body: `<div class="dg"><div class="group fit">${L.row({ t: 'Mini-Player', ic: 'gamepad-2', v: '<span class="ok">Ativo</span>' })}${L.row({ t: 'Áudio', ic: 'volume-2', v: 'PipeWire' })}${L.row({ t: 'Wi-Fi', ic: 'wifi', v: 'Casa · 192.168.3.14' })}${L.row({ t: 'Bateria', ic: 'battery-full', v: '87% · 3,98 V' })}${L.row({ t: 'CPU', ic: 'cpu', v: '1296 MHz · 52 °C' })}${L.row({ t: 'Brilho', ic: 'sun', v: '80%' })}${L.row({ t: 'Espaço livre', ic: 'hard-drive', v: '21,4 de 58 GB' })}</div><div class="acts"><span class="btn focus">${L.I('volume-2')}Teste de som</span><span class="btn">${L.I('refresh-cw')}Atualizar</span><span class="btn">${L.I('archive')}Criar backup</span><span class="btn">${L.I('rotate-ccw')}Restaurar</span></div></div>`,
    }),
  },
  // ---------- S21 playlists ----------
  {
    id: 's21-playlists', group: 'Transferência, diagnóstico e playlists', name: 'Playlists salvas', ctl: 'playlists', hints: ['A', 'Y', 'B'],
    css: PLS_CSS,
    view: (L) => playlists(L),
  },
  {
    id: 's21b-apagar-playlist', group: 'Transferência, diagnóstico e playlists', name: 'Apagar playlist (Y em S21)', ctl: 'confirm', hints: ['A', 'LR', 'B'], css: PLS_CSS,
    view: (L, h) => ({ ...playlists(L), overlay: L.overlay(L.ask(L, { icon: 'trash-2', title: 'Apagar a playlist?', text: '“Domingo no parque” sai deste aparelho; as músicas ficam.', ok: 'Apagar' }), h) }),
  },
  // ---------- S22 PIN ----------
  {
    id: 's22-pin', group: 'Transferência, diagnóstico e playlists', name: 'PIN da seção +18', ctl: 'pin', hints: ['DPAD', 'X', 'B'],
    css: PIN_CSS,
    view: (L, h) => {
      const dlg = `<div class="dialog"><span class="dic" style="background:#FF453A29;color:#FF453A">${L.I('lock-keyhole')}</span><span class="dt">Digite o PIN</span><div class="slots"><span class="slot on">${L.I('chevron-up')}</span><span class="slot on">${L.I('chevron-up')}</span><span class="slot focus"></span><span class="slot"></span></div><div class="dpad"><span class="c"></span><span>${L.I('chevron-up')}</span><span class="c"></span><span>${L.I('chevron-left')}</span><span class="c"></span><span>${L.I('chevron-right')}</span><span class="c"></span><span>${L.I('chevron-down')}</span><span class="c"></span></div></div>`;
      return { crumb: 'Início', title: 'IPTV', body: `<div class="lk"><span class="h1">Seção +18</span></div>`, overlay: L.overlay(dlg, h) };
    },
  },
  // S22b: defining the PIN (Options › IPTV › PIN da seção +18 turned on),
  // then the same four directions again to confirm (F103).
  ...[['definir', 'Defina o PIN', 'Quatro direções do direcional.', 3, 3], ['confirmar', 'Confirme o PIN', 'Repita as mesmas quatro direções.', 1, 1]].map(([k, title, sub, filled, focus]) => ({
    id: `s22b-pin-${k}`, group: 'Transferência, diagnóstico e playlists', name: `PIN da seção +18: ${title.toLowerCase()} (Opções › IPTV)`, ctl: 'pin', hints: ['DPAD', 'X', 'B'],
    css: PIN_CSS,
    view: (L, h) => {
      const dirs = ['chevron-up', 'chevron-left', 'chevron-down', 'chevron-right'];
      const slots = dirs.map((d, i) => `<span class="slot${i < filled ? ' on' : ''}${i === focus ? ' focus' : ''}">${i < filled ? L.I(d) : ''}</span>`).join('');
      const dlg = `<div class="dialog"><span class="dic" style="background:#FF453A29;color:#FF453A">${L.I('lock-keyhole')}</span><span class="dt">${title}</span><span class="dd">${sub}</span><div class="slots">${slots}</div><div class="dpad"><span class="c"></span><span>${L.I('chevron-up')}</span><span class="c"></span><span>${L.I('chevron-left')}</span><span class="c"></span><span>${L.I('chevron-right')}</span><span class="c"></span><span>${L.I('chevron-down')}</span><span class="c"></span></div></div>`;
      return { crumb: 'Opções', title: 'IPTV', body: `<div class="lk"><span class="h1">Seção +18</span></div>`, overlay: L.overlay(dlg, h) };
    },
  })),
  // ---------- S24 mini-player over a game ----------
  {
    id: 's24a-mini-player', group: 'Mini-Player sobre o jogo', name: 'Painel Player', ctl: 'mini', hints: ['A', 'LR', 'L2R2', 'B'], css: MINI_CSS,
    view: (L, h) => ({
      noTop: true, noFoot: true, bg: GAME_BG, body: '',
      overlay: `<div class="scrim" style="background:#00000040"></div>` + miniCard(L, h, 0, `<div class="mb"><div class="now">${L.cover('elis', 180, 150)}<span class="h2 ell">Águas de Março</span><span class="sub ell">Elis Regina e Tom Jobim</span>${L.bar(38)}<div class="times"><span>1:21</span><span>-2:11</span></div></div><div class="list fit">${L.row({ t: 'Pausar', ic: 'pause' })}${L.row({ t: 'Volume', ic: 'volume-2', focus: true, trail: `<span class="stepper">${L.I('chevron-left')}<span>70%</span>${L.I('chevron-right')}</span>` })}${L.row({ t: 'Próxima', ic: 'skip-forward' })}${L.row({ t: 'Anterior', ic: 'skip-back' })}${L.row({ t: 'Aleatório', ic: 'shuffle', trail: '<span class="tog on"></span>' })}${L.row({ t: 'Repetir', ic: 'repeat', v: 'Fila' })}${L.row({ t: 'Rádio', ic: 'radio', chev: true })}${L.row({ t: 'Casa Smart', ic: 'house', chev: true })}${L.row({ t: 'Ocultar', ic: 'eye' })}</div></div>`),
    }),
  },
  {
    id: 's24b-mini-radio', group: 'Mini-Player sobre o jogo', name: 'Painel Rádio', ctl: 'miniRadio', hints: ['A', 'LR', 'L2R2', 'B'], css: MINI_CSS,
    view: (L, h) => {
      const st = [['A1', '#1F6FEB', 'Antena 1', 'São Paulo'], ['INC', '#B22222', 'Rádio Inconfidência', 'Belo Horizonte'], ['RC', '#0F7B3F', 'Rádio Câmara', 'Brasília'], ['USP', '#1D3557', 'Rádio USP', 'São Paulo'], ['CB', '#6A1B9A', 'Cultura Brasil', 'São Paulo'], ['NAC', '#004B87', 'Rádio Nacional', 'Rio de Janeiro']];
      return {
        noTop: true, noFoot: true, bg: GAME_BG, body: '',
        overlay: `<div class="scrim" style="background:#00000040"></div>` + miniCard(L, h, 1, `<div class="col-f" style="flex:1;min-height:0"><div class="chips"><span class="pill on">Todas</span><span class="pill">Favoritas</span><span class="pill">Minhas</span><span class="pill">Brasil</span></div><div class="list fit">${st.map(([m, c, t, s], i) => L.row({ t, s, lead: L.logo(m, c, 36, '#fff', 14), focus: i === 1, playing: i === 0, trail: i === 0 ? L.eqBars(3) : '' })).join('')}</div></div>`),
      };
    },
  },
  {
    id: 's24c-mini-casa', group: 'Mini-Player sobre o jogo', name: 'Painel Casa Smart', ctl: 'miniTuya', hints: ['A', 'Y', 'B'], css: MINI_CSS,
    view: (L, h) => ({
      noTop: true, noFoot: true, bg: GAME_BG, body: '',
      overlay: `<div class="scrim" style="background:#00000040"></div>` + miniCard(L, h, 2, `<div class="list fit" style="flex:1">${DEV.slice(0, 4).map(([ic, t, s, on], i) => L.row({ t, s, ic, icBg: on ? '#FF9F0A' : '#48484A', focus: i === 1, trail: `<span class="tog${on ? ' on' : ''}"></span>` })).join('')}${L.row({ t: 'Atualizar', ic: 'refresh-cw' })}${L.row({ t: 'Ocultar painel', ic: 'eye' })}</div>`),
    }),
  },
];
// Shared with screens/spotify.js.
Object.assign(module.exports, { qr, QR_CSS, PK_CSS, phoneKey, MINI_CSS, GAME_BG, miniCard, MENU_CSS, menu });
