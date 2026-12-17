// S07-S10, S17, S23: library, music, video, options, screensaver, search.
'use strict';

const LIB_TABS = (L) => [['Músicas'], ['Vídeos'], ['Artistas'], ['Álbuns'], ['Pastas'], ['Favoritas'], ['', 'search']];
const libTabs = (L, i) => L.tabs(LIB_TABS(L), i);

const SONGS = [
  ['elis', 'Águas de Março', 'Elis Regina e Tom Jobim', '3:32'],
  ['clube', 'Cais', 'Milton Nascimento e Lô Borges', '3:05'],
  ['transa', 'Nine Out of Ten', 'Caetano Veloso', '4:52'],
  ['portas', 'Calma', 'Marisa Monte', '3:41'],
  ['caju', 'Caju', 'Liniker', '5:16'],
  ['tabua', 'Os Alquimistas Estão Chegando', 'Jorge Ben Jor', '2:51'],
  ['refazenda', 'Refazenda', 'Gilberto Gil', '3:22'],
  ['luz', 'Sina', 'Djavan', '4:12'],
  ['fatal', 'Vapor Barato', 'Gal Costa', '6:43'],
  ['racional', 'Imunização Racional', 'Tim Maia', '3:57'],
  ['milcoisas', 'Realmente Lindo', 'Tim Bernardes', '3:46'],
];
const songRow = (L, [k, t, a, d], i, focus, extra = {}) => L.row({ t, s: a, lead: L.cover(k, 40, 40), v: d, focus: i === focus, ...extra });

const LIB_CSS = `
.lib{flex:1;min-height:0;display:grid;grid-template-columns:minmax(0,1fr) 196rem;gap:16rem}
.lib .list{min-height:0}
.lib .r .cover{border-radius:8rem;box-shadow:none}
.side{display:flex;flex-direction:column;gap:6rem;min-width:0}
.side .cover{width:196rem !important;height:196rem !important;border-radius:16rem}
.side .h2{margin-top:6rem}
.sq .lib{grid-template-columns:minmax(0,1fr);grid-template-rows:auto minmax(0,1fr)}
.sq .side{order:-1;flex-direction:row;align-items:center;gap:14rem}
.sq .side .cover{width:120rem !important;height:120rem !important}
.sq .side .h2{margin-top:0}
.grid.fit{flex:1}
`;
function songSide(L, k, t, a, meta) {
  return `<div class="side">${L.cover(k, 196)}<div class="col-f" style="gap:3rem;min-width:0"><span class="h2 ell">${t}</span><span class="sub">${a}</span><span class="small ell">${meta}</span></div></div>`;
}

// ---------- music player ----------
const PLAYER_CSS = `
.pl{flex:1;min-height:0;display:grid;grid-template-columns:236rem minmax(0,1fr);gap:20rem;align-items:center}
.pl .art .cover{width:236rem !important;height:236rem !important;border-radius:16rem;box-shadow:0 18rem 40rem #000000C0}
.pl .info{display:flex;flex-direction:column;gap:6rem;min-width:0}
.pl .meta{display:flex;gap:6rem;flex-wrap:wrap}
.trans{display:flex;align-items:center;justify-content:space-between;margin-top:6rem}
.trans .tbn{width:40rem;height:40rem;border-radius:50%;display:flex;align-items:center;justify-content:center;font-size:20rem;color:var(--text)}
.trans .tbn.dim{color:var(--text2)}
.trans .tbn.on{color:var(--accent)}
.trans .tbn.big{width:56rem;height:56rem;background:var(--text);color:#000;font-size:26rem}
.trans .tbn.big svg{fill:#000;stroke:#000}
.vol{display:flex;align-items:center;gap:10rem;font-size:16rem;color:var(--text2);margin-top:4rem}
.vol .bar{flex:1}
.sq .pl{grid-template-columns:minmax(0,1fr);grid-template-rows:auto auto;justify-items:center;align-content:center;gap:18rem}
.sq .pl .info{width:100%;align-items:center;text-align:center}
.sq .pl .meta{justify-content:center}
.sq .pl .info .col-f{align-self:stretch}
.sq .pl .art .cover{width:250rem !important;height:250rem !important}
/* split: compact column + panel */
.sp2{flex:1;min-height:0;display:grid;grid-template-columns:200rem minmax(0,1fr);gap:16rem}
.mini{display:flex;flex-direction:column;gap:5rem;min-width:0;justify-content:center}
.mini .cover{width:200rem !important;height:200rem !important;border-radius:14rem}
.mini .trans{margin-top:2rem}
.mini .trans .tbn{width:34rem;height:34rem;font-size:18rem}
.mini .trans .tbn.big{width:44rem;height:44rem;font-size:21rem}
.pane{display:flex;flex-direction:column;min-height:0;border-radius:20rem;padding:8rem}
.pane .tabwrap{margin-bottom:6rem}
.pane .tabs{height:32rem}
.pane .tabs .tb{height:24rem}
.sq .sp2{grid-template-columns:minmax(0,1fr);grid-template-rows:auto minmax(0,1fr)}
.sq .mini{flex-direction:row;align-items:center;gap:14rem}
.sq .mini .cover{width:132rem !important;height:132rem !important}
.sq .mini .mcol{flex:1;min-width:0;display:flex;flex-direction:column;gap:5rem}
.c .mini .mcol{display:contents}
.lyr{flex:1;min-height:0;display:flex;flex-direction:column;gap:12rem;padding:6rem 12rem;justify-content:center}
.lyr p{font-size:22rem;font-weight:700;letter-spacing:-.015em;line-height:1.2;color:#EBEBF54D}
.lyr p.now{color:var(--text)}
.lyr p.past{color:#EBEBF533}
.sq .lyr p{font-size:24rem}
`;
const TRANS = (L, shuffle = true, rep = false) => `<div class="trans"><span class="tbn ${shuffle ? 'on' : 'dim'}">${L.I('shuffle')}</span><span class="tbn">${L.I('skip-back')}</span><span class="tbn big focus">${L.I('pause')}</span><span class="tbn">${L.I('skip-forward')}</span><span class="tbn ${rep ? 'on' : 'dim'}">${L.I('repeat')}</span></div>`;
function miniCol(L, k, t, a, pct, cur, rem, focusPlay = false) {
  const tr = focusPlay ? TRANS(L) : TRANS(L).replace(' focus', '');
  return `<div class="mini">${L.cover(k, 200)}<div class="mcol"><span class="h2 ell">${t}</span><span class="sub ell">${a}</span>${L.bar(pct)}<div class="times"><span>${cur}</span><span>${rem}</span></div>${tr}</div></div>`;
}
function pane(L, active, inner) {
  return `<div class="pane glass">${L.tabs([['Letras', 'mic-vocal'], ['Fila', 'list-music'], ['Pasta', 'folder']], active, false)}${inner}</div>`;
}

// ---------- video ----------
const VIDEO_CSS = `
.vf{position:absolute;inset:0}
.vtop{position:absolute;left:0;right:0;top:0;height:120rem;background:linear-gradient(180deg,#000000CC,transparent)}
.vbot{position:absolute;left:0;right:0;bottom:0;height:200rem;background:linear-gradient(0deg,#000000E6,transparent)}
.osd{position:absolute;left:var(--m);right:var(--m);bottom:4rem;display:flex;flex-direction:column;gap:10rem}
.osd .times{font-size:15rem}
.dock{align-self:center;display:flex;gap:6rem;padding:6rem;border-radius:26rem}
.dock .d{width:44rem;height:44rem;border-radius:22rem;display:flex;align-items:center;justify-content:center;font-size:20rem;color:var(--text)}
.dock .d.focus{background:var(--text);color:#000}
.dock .d.on{color:var(--accent)}
.dock .d.off{opacity:.3}
.dock .d:first-child svg{fill:currentColor}
.vhead{display:flex;align-items:center;gap:10rem;min-width:0;flex:1}
.vhead .col-f{min-width:0}
.pop{position:absolute;bottom:116rem;min-width:200rem;border-radius:20rem;padding:8rem;display:flex;flex-direction:column;gap:2rem;background:#26262EDE;border:1rem solid #FFFFFF26;box-shadow:inset 0 1rem 0 #FFFFFF33,var(--shadow);backdrop-filter:blur(30rem)}
.pop .r{min-height:36rem;padding:4rem 12rem}
.pop .ph{padding:4rem 12rem 6rem}
.chk{color:var(--accent);font-size:18rem;display:inline-flex}
.pop .r .br{color:var(--text2)}
.pop .r .v{font-size:15rem;color:var(--text2)}
.pop.pq .r{min-height:34rem}
.pop .pn{white-space:nowrap;padding:5rem 12rem 3rem;border-top:1rem solid #FFFFFF1F;margin-top:2rem;line-height:1.3}
.toast{position:absolute;left:50%;top:64rem;transform:translateX(-50%);display:flex;align-items:center;gap:10rem;height:44rem;padding:0 18rem 0 8rem;border-radius:22rem;font-size:16rem;font-weight:600;white-space:nowrap}
.toast .tile-ic{width:30rem;height:30rem;border-radius:50%}
`;
// Dock: Pausar, Velocidade, Tela, Áudio, Legendas, Qualidade, Brilho,
// Repetição, Travar. Qualidade (owner, 11/12/2026: "seletor de qualidade de
// reprodução" for IPTV, public-domain films/series and +18) sits with the
// stream's tracks, after Legendas. With one variant only (every local file,
// a stream without a master playlist) it is greyed (off) and the focus
// skips it, so the dock never changes length or order. Nine actions take
// 456 of the 608 reference px at 640x480: no action had to move.
const DOCK_QUALITY = 5;
function videoScreen(L, h, { art = 'serra', title = 'Trilha Serra do Cipó', sub = 'MKV · 1280×720 · H.264', badge = '<span class="pill">VÍDEO</span>', dockFocus = 0, pop = '', pct = 34, cur = '12:08', rem = '-23:31', live = false, hideOsd = false, toast = '', dockOn = [], variants = false }) {
  const icons = [['pause'], ['gauge'], ['ratio'], ['languages'], ['captions'], ['hd'], ['sun-dim'], ['repeat-2'], ['lock']];
  const dock = `<div class="dock glass">${icons.map(([ic], i) => `<span class="d${i === dockFocus ? ' focus' : ''}${dockOn.includes(i) ? ' on' : ''}${i === DOCK_QUALITY && !variants ? ' off' : ''}">${L.I(ic)}</span>`).join('')}</div>`;
  const prog = live ? `<div class="row-f"><span class="pill live"><span class="dot"></span>AO VIVO</span><div class="grow">${L.bar(100, 'blue')}</div></div>` : `<div class="col-f" style="gap:6rem">${L.bar(pct)}<div class="times"><span>${cur}</span><span>${rem}</span></div></div>`;
  return {
    bg: `<div class="vf bleed">${L.fill(art)}</div>${hideOsd ? '' : '<div class="vtop bleed"></div><div class="vbot bleed"></div>'}`,
    noTop: hideOsd, noFoot: hideOsd && !h.length,
    topExtra: hideOsd ? '' : `<div class="vhead">${badge}<div class="col-f"><span class="h2 ell">${title}</span><span class="small ell">${sub}</span></div></div>`,
    body: hideOsd ? toast : `<div class="osd">${prog}${dock}</div>${pop}${toast}`,
  };
}
function popList(L, title, items, sel, focus, left) {
  return `<div class="pop" style="left:${left}rem"><span class="caps ph">${title}</span>${items.map((t, i) => L.row({ t, focus: i === focus, trail: i === sel ? `<span class="chk">${L.I('check')}</span>` : '' })).join('')}</div>`;
}
// Qualidade: Automática first, then the stream's variants, highest first
// ([height, bitrate or '']). auto = the variant Automática plays now.
function popQuality(L, variants, sel, focus, auto, left) {
  const items = [['Automática', auto ? `<span class="v">agora ${auto}</span>` : ''], ...variants.map(([p, b]) => [b ? `${p}<span class="br"> · ${b}</span>` : p, ''])];
  return `<div class="pop pq" style="left:${left}rem"><span class="caps ph">Qualidade</span>${items.map(([t, v], i) => L.row({ t, focus: i === focus, trail: v + (i === sel ? `<span class="chk">${L.I('check')}</span>` : '') })).join('')}<span class="small pn">Automática escolhe pela tela e pela rede.</span></div>`;
}
const Q_LIVE = [['1080p', '4,2 Mb/s'], ['720p', '2,1 Mb/s'], ['480p', '1,0 Mb/s'], ['360p', '']];
const Q_FILM = [['1080p', '3,8 Mb/s'], ['720p', '1,9 Mb/s'], ['480p', '0,9 Mb/s']];

// ---------- options ----------
const OPT_SECTIONS = [
  ['Geral', 'settings', '#8E8E93'], ['Vídeo', 'film', '#0A84FF'], ['Música', 'music', '#FF375F'], ['IPTV', 'tv', '#30B0C7'], ['Rádio', 'radio', '#FF9F0A'],
  ['Clima', 'cloud-sun', '#5E5CE6'], ['Protetor de tela', 'monitor-play', '#BF5AF2'], ['Sobre', 'info', '#636366'],
];
// Options › Atualização was dropped by the owner (10/12/2026, decision 6: the
// player is updated with the system). Only s10g, kept for the record, still
// shows it.
const OPT_SECTIONS_S10G = [...OPT_SECTIONS.slice(0, 6), ['Atualização', 'download', '#30D158'], ...OPT_SECTIONS.slice(6)];
const OPT_CSS = `
.opt{flex:1;min-height:0;display:grid;grid-template-columns:196rem minmax(0,1fr);gap:16rem;padding-bottom:2rem}
.sb{border-radius:22rem;padding:10rem 6rem;display:flex;flex-direction:column;gap:1rem;min-height:0}
.sb .r{min-height:35rem;padding:3rem 8rem;gap:9rem}
.sb .r .t{font-size:15rem}
.sb .tile-ic{width:24rem;height:24rem;border-radius:7rem;font-size:14rem}
.sb .r.cur{background:#FFFFFF1F}
.oc{display:flex;flex-direction:column;gap:8rem;min-height:0}
.oc .group{flex:1;min-height:0;display:flex;flex-direction:column}
.oc .r{min-height:42rem}
.sq .sb .r{min-height:40rem}
.sq .sb .tile-ic{width:28rem;height:28rem;font-size:16rem}
`;
const chev = (L) => `<span class="chev">${L.I('chevron-right')}</span>`;
const tog = (on) => `<span class="tog${on ? ' on' : ''}"></span>`;
const step = (L, v) => `<span class="stepper">${L.I('chevron-left')}<span>${v}</span>${L.I('chevron-right')}</span>`;
const S10C_ROWS = [['Aleatório', 'tog', true], ['Equalizador', 'go', 'Rock'], ['Favoritar faixa', 'go'], ['Minhas favoritas', 'go'], ['Salvar fila como playlist', 'go'], ['Carregar playlist salva', 'go'], ['Apagar tela (modo bolso)', 'go'], ['Brilho da tela', 'val', '80%'], ['Repetição', 'val', 'Repetir fila'], ['Retomar mídia', 'go'], ['Velocidade', 'val', '1,00×'], ['Protetor de tela', 'go'], ['Timer de sono', 'val', 'Desativado'], ['Configurações gerais', 'go']];
// A section's icon may be ready-made markup (starts with "<": the Spotify
// mark of s10k) instead of a Lucide name on a coloured tile. A row may carry a
// second line (4th item), and `foot` goes under the rows (s10k's note).
function options(L, sec, rows, focus = 0, sections = OPT_SECTIONS, foot = '') {
  const sb = `<div class="sb glass">${sections.map(([t, ic, c], i) => `<div class="r${i === sec ? ' cur' : ''}">${ic.startsWith('<') ? ic : `<span class="tile-ic" style="background:${c}">${L.I(ic)}</span>`}<span class="t ell">${t}</span></div>`).join('')}</div>`;
  const rs = rows.map(([t, kind, v, s], i) => {
    let trail = '';
    if (kind === 'tog') trail = tog(v);
    else if (kind === 'step') trail = i === focus ? step(L, v) : `<span class="v">${v}</span>`;
    else if (kind === 'go') trail = (v ? `<span class="v">${v}</span>` : '') + chev(L);
    else if (kind === 'val') trail = `<span class="v">${v}</span>`;
    else if (kind === 'danger') return L.row({ t: `<span class="bad">${t}</span>`, focus: i === focus });
    return L.row({ t, s, focus: i === focus, trail });
  }).join('');
  return { crumb: 'Tocando', title: 'Opções', body: `<div class="opt">${sb}<div class="oc"><span class="h1">${sections[sec][0]}</span><div class="group fit">${rs}</div>${foot}</div></div>` };
}

module.exports = [
  // ---------- S07 library ----------
  {
    id: 's07a-biblioteca-musicas', group: 'Biblioteca', name: 'Músicas', ctl: 'library', hints: ['A', 'X', 'Y', 'B'], css: LIB_CSS, np: true,
    view: (L) => ({
      crumb: 'Início', title: 'Biblioteca', np: true,
      body: `${libTabs(L, 0)}<div class="lib"><div class="list fit">${SONGS.map((s, i) => songRow(L, s, i, 0, i === 0 ? { playing: true, trail: L.eqBars(3) } : {})).join('')}</div>${songSide(L, 'elis', 'Elis & Tom', 'Elis Regina e Tom Jobim', 'MPB · 1974 · FLAC')}</div>`,
    }),
  },
  {
    id: 's07b-biblioteca-videos', group: 'Biblioteca', name: 'Vídeos', ctl: 'library', hints: ['A', 'X', 'Y', 'B'],
    css: LIB_CSS + `.vg{grid-template-columns:repeat(3,minmax(0,1fr))}
.vg .cover{width:100% !important;height:auto !important;aspect-ratio:16/9;border-radius:12rem}
.vg .dur{position:absolute;right:6rem;bottom:6rem;height:20rem;padding:0 6rem;border-radius:6rem;background:#000000B3;font-size:14rem;font-weight:600;display:flex;align-items:center}
.vg .rb{position:absolute;left:8rem;right:8rem;bottom:4rem;height:4rem}
.vg .th{position:relative;border-radius:12rem}
.vg .card.focus .th{box-shadow:0 0 0 2rem var(--ring)}
.vg .card.focus{box-shadow:none !important}`,
    view: (L) => {
      const v = [['serra', 'Trilha Serra do Cipó', '35:39', 34], ['praia', 'Praia de Trancoso', '8:12', 0], ['show', 'Show em Ouro Preto', '1:12:40', 0], ['aula', 'Aula de violão 03', '22:05', 80], ['metropolis', 'Metropolis (1927)', '2:28:00', 0], ['kid', 'O Garoto (1921)', '1:08:12', 0], ['charade', 'Charada (1963)', '1:53:00', 0], ['general', 'A General (1926)', '1:18:00', 0], ['nosferatu', 'Nosferatu (1922)', '1:34:00', 0]];
      return {
        crumb: 'Início', title: 'Biblioteca',
        body: `${libTabs(L, 1)}<div class="grid vg fit">${v.map(([k, t, d, p], i) => `<div class="card${i === 0 ? ' focus' : ''}"><div class="th">${L.cover(k, 10, 10)}<span class="dur">${d}</span>${p ? `<div class="bar blue rb"><i style="width:${p}%"></i></div>` : ''}</div><span class="ct ell">${t}</span></div>`).join('')}</div>`,
      };
    },
  },
  {
    id: 's07c-biblioteca-artistas', group: 'Biblioteca', name: 'Artistas', ctl: 'libraryOpen', hints: ['A', 'X', 'Y', 'B'],
    css: LIB_CSS + `.ag{grid-template-columns:repeat(4,minmax(0,1fr));justify-items:center}
.ag .card{align-items:center;text-align:center;width:100%}
.ag .cover{width:100rem !important;height:100rem !important}
.ag .card.focus{box-shadow:none !important}
.ag .card.focus .cover{box-shadow:0 0 0 3rem var(--ring),0 10rem 24rem #000}`,
    view: (L) => {
      const a = [['transa', 'Caetano Veloso', '42 faixas'], ['elis', 'Elis Regina', '18 faixas'], ['fatal', 'Gal Costa', '25 faixas'], ['refazenda', 'Gilberto Gil', '31 faixas'], ['tabua', 'Jorge Ben Jor', '22 faixas'], ['caju', 'Liniker', '14 faixas'], ['portas', 'Marisa Monte', '36 faixas'], ['clube', 'Milton Nascimento', '28 faixas'], ['luz', 'Djavan', '19 faixas'], ['racional', 'Tim Maia', '12 faixas'], ['milcoisas', 'Tim Bernardes', '11 faixas'], ['ceu', 'Céu', '16 faixas']];
      return { crumb: 'Início', title: 'Biblioteca', body: `${libTabs(L, 2)}<div class="grid ag fit">${a.map(([k, t, s], i) => `<div class="card${i === 7 ? ' focus' : ''}">${L.cover(k, 100, 100, 'circle')}<span class="ct ell">${t}</span><span class="cs">${s}</span></div>`).join('')}</div>` };
    },
  },
  {
    id: 's07d-biblioteca-albuns', group: 'Biblioteca', name: 'Álbuns', ctl: 'libraryOpen', hints: ['A', 'X', 'Y', 'B'],
    css: LIB_CSS + `.alg{grid-template-columns:repeat(5,minmax(0,1fr));row-gap:12rem}
.alg .card{gap:4rem}
.alg .cover{width:100% !important;height:auto !important;aspect-ratio:1;border-radius:10rem}
.alg .card.focus{box-shadow:none !important}
.alg .card.focus .cover{box-shadow:0 0 0 2rem var(--ring),0 10rem 24rem #000}`,
    view: (L) => {
      const a = [['elis', 'Elis & Tom', 'Elis Regina'], ['clube', 'Clube', 'Milton e Lô'], ['transa', 'Transa', 'Caetano Veloso'], ['portas', 'Portas', 'Marisa Monte'], ['caju', 'Caju', 'Liniker'], ['tabua', 'A Tábua', 'Jorge Ben Jor'], ['refazenda', 'Refazenda', 'Gilberto Gil'], ['luz', 'Luz', 'Djavan'], ['fatal', 'Fa-Tal', 'Gal Costa'], ['racional', 'Racional', 'Tim Maia'], ['construcao', 'Construção', 'Chico Buarque'], ['milcoisas', 'Mil Coisas', 'Tim Bernardes'], ['baiana', 'OxeAxeExu', 'BaianaSystem'], ['anavitoria', 'Cor', 'Anavitória'], ['ceu', 'Vagarosa', 'Céu']];
      return { crumb: 'Início', title: 'Biblioteca', body: `${libTabs(L, 3)}<div class="grid alg fit">${a.map(([k, t, s], i) => `<div class="card${i === 1 ? ' focus' : ''}">${L.cover(k, 10, 10)}<span class="ct ell">${t}</span><span class="cs ell">${s}</span></div>`).join('')}</div>` };
    },
  },
  {
    id: 's07e-album', group: 'Biblioteca', name: 'Álbum aberto', ctl: 'library', hints: ['A', 'X', 'Y', 'B'],
    css: LIB_CSS + `.ab{flex:1;min-height:0;display:grid;grid-template-columns:200rem minmax(0,1fr);gap:18rem}
.ab .hero{display:flex;flex-direction:column;gap:6rem;min-width:0}
.ab .hero .cover{width:200rem !important;height:200rem !important;border-radius:16rem}
.ab .acts{display:flex;gap:8rem;margin-top:6rem}
.ab .acts .btn.pri{flex:1;padding:0 10rem}
.sq .ab{grid-template-columns:minmax(0,1fr);grid-template-rows:auto minmax(0,1fr)}
.sq .ab .hero{display:grid;grid-template-columns:150rem minmax(0,1fr);column-gap:16rem;row-gap:4rem;align-items:center}
.sq .ab .hero .cover{width:150rem !important;height:150rem !important;grid-row:span 5}`,
    view: (L) => {
      const t = [['Tudo Que Você Podia Ser', '2:57'], ['Cais', '3:05'], ['O Trem Azul', '4:01'], ['Saídas e Bandeiras nº 1', '0:47'], ['Nuvem Cigana', '3:03'], ['Cravo e Canela', '2:32'], ['Dos Cruces', '4:00'], ['Um Girassol da Cor de Seu Cabelo', '4:12'], ['San Vicente', '2:49'], ['Estrelas', '0:28']];
      return {
        crumb: 'Álbuns', title: '',
        body: `<div class="ab"><div class="hero">${L.cover('clube', 200)}<span class="h1">Clube da Esquina</span><span class="sub">Milton Nascimento e Lô Borges</span><span class="small">MPB · 1972 · 21 faixas</span><div class="acts"><span class="btn pri">${L.I('play')}Tocar</span><span class="btn round">${L.I('shuffle')}</span></div></div><div class="list fit">${t.map(([n, d], i) => L.row({ t: n, num: i + 1, v: d, focus: i === 1 })).join('')}</div></div>`,
      };
    },
  },
  {
    id: 's07f-pastas', group: 'Biblioteca', name: 'Pastas', ctl: 'folder', hints: ['A', 'B', 'Y', 'X'],
    css: LIB_CSS + `.path{display:flex;align-items:center;gap:6rem;font-size:15rem;color:var(--text2);margin:0 4rem 8rem;flex:none}.path b{color:var(--text);font-weight:600}`,
    view: (L) => {
      const rows = [['folder', '#FF9F0A', 'Clube da Esquina (1972)', '21 faixas'], ['folder', '#FF9F0A', 'Elis & Tom (1974)', '14 faixas'], ['folder', '#FF9F0A', 'Transa (1972)', '7 faixas'], ['list-music', '#BF5AF2', 'Domingo no parque.m3u', 'Lista · 18 itens'], ['file-music', '#FF375F', 'Águas de Março.flac', '3:32 · 24,1 MB'], ['file-music', '#FF375F', 'Chega de Saudade.mp3', '2:00 · 4,6 MB'], ['file-music', '#FF375F', 'Garota de Ipanema.m4a', '5:24 · 7,9 MB'], ['file-video', '#0A84FF', 'Ensaio.mp4', '6:10 · 182 MB']];
      return { crumb: 'Início', title: 'Biblioteca', body: `${libTabs(L, 4)}<div class="path">${L.I('hard-drive')}<span>/storage/roms/music/</span><b>MPB</b></div><div class="list fit">${rows.map(([ic, c, t, s], i) => L.row({ t, s, ic, icBg: c, focus: i === 0, chev: ic === 'folder' })).join('')}</div>` };
    },
  },
  {
    id: 's07g-locais', group: 'Biblioteca', name: 'Locais', ctl: 'libraryOpen', hints: ['A', 'Y', 'B'],
    css: LIB_CSS,
    view: (L) => {
      const rows = [['music', '#FF375F', 'Músicas', '/storage/roms/music'], ['disc-3', '#BF5AF2', 'Músicas do menu', '/storage/roms/bgmusic'], ['film', '#0A84FF', 'Vídeos', '/storage/roms/videos'], ['hard-drive', '#30B0C7', 'Segundo cartão', '/roms2'], ['folder-open', '#8E8E93', 'Explorar o aparelho', '/']];
      return { crumb: 'Início', title: 'Biblioteca', body: `${libTabs(L, 4)}<div class="list fit">${rows.map(([ic, c, t, s], i) => L.row({ t, s, ic, icBg: c, focus: i === 0, chev: true })).join('')}</div>` };
    },
  },
  {
    id: 's07h-favoritas', group: 'Biblioteca', name: 'Favoritas', ctl: 'library', hints: ['A', 'X', 'Y', 'B'], css: LIB_CSS,
    view: (L) => {
      const fav = [SONGS[1], SONGS[4], SONGS[3], SONGS[7], SONGS[9], SONGS[5], SONGS[0], SONGS[2]];
      const heart = `<span class="chk" style="color:#FF375F">${L.I('heart')}</span>`;
      return { crumb: 'Início', title: 'Biblioteca', body: `${libTabs(L, 5)}<div class="lib"><div class="list fit">${fav.map((s, i) => songRow(L, s, i, 0, { trail: heart })).join('')}</div>${songSide(L, 'clube', 'Cais', 'Milton Nascimento e Lô Borges', 'Clube da Esquina · 1972')}</div>` };
    },
  },
  {
    id: 's07i-busca', group: 'Biblioteca', name: 'Busca com teclado (S23)', ctl: 'search', hints: ['A', 'X', 'R1', 'B'],
    css: LIB_CSS + `.se{flex:1;min-height:0;display:flex;flex-direction:column;gap:8rem}
.se .res{display:grid;grid-template-columns:1fr 1fr;gap:6rem 10rem;flex:1;min-height:0;align-content:start}
.se .r{background:#FFFFFF0D}
.sq .se .res{grid-template-columns:1fr}`,
    view: (L) => {
      const rows = [...L.KB_ALPHA, [['espaço', 'fn', 4], ['Limpar', 'fn', 2], ['Buscar', 'go', 2.4]]];
      const res = [SONGS[0], ['elis', 'Atrás da Porta', 'Elis Regina', '3:07'], ['elis', 'Como Nossos Pais', 'Elis Regina', '4:39'], ['elis', 'O Bêbado e a Equilibrista', 'Elis Regina', '3:45']];
      return {
        crumb: 'Biblioteca', title: 'Buscar',
        body: `<div class="se"><div class="field">${L.I('search')}<span>elis</span><span class="cur"></span></div><div class="res fit">${res.map(([k, t, a, d]) => L.row({ t, s: a, lead: L.cover(k, 36, 36) })).join('')}</div>${L.keyboard(rows, [2, 3])}</div>`,
      };
    },
  },
  // ---------- S08 music ----------
  {
    id: 's08a-tocando', group: 'Reprodutor de música', name: 'Tocando agora', ctl: 'music', hints: ['START', 'L1R1', 'X', 'Y', 'R2', 'B'], css: PLAYER_CSS + '.foot .hints{gap:9rem}',
    view: (L) => ({
      crumb: 'Biblioteca', title: '', bg: L.wash('elis'),
      body: `<div class="pl"><div class="art">${L.cover('elis', 236)}</div><div class="info"><span class="caps">Elis & Tom · 1974</span><span class="lt ell">Águas de Março</span><span class="sub ell" style="font-size:17rem">Elis Regina e Tom Jobim</span><div class="meta"><span class="pill">FLAC</span><span class="pill">44,1 kHz</span><span class="pill">16 bit</span><span class="pill">Estéreo</span></div><div class="col-f" style="gap:6rem;margin-top:8rem">${L.bar(38)}<div class="times"><span>1:21</span><span>-2:11</span></div></div>${TRANS(L)}<div class="vol">${L.I('volume-2')}${L.bar(70)}</div></div></div>`,
    }),
  },
  {
    id: 's08b-letras', group: 'Reprodutor de música', name: 'Letras sincronizadas', ctl: 'lyrics', hints: ['START', 'L1R1', 'X', 'UD', 'B'], css: PLAYER_CSS,
    view: (L) => ({
      crumb: 'Biblioteca', title: '', bg: L.wash('peixe'),
      body: `<div class="sp2">${miniCol(L, 'peixe', 'Peixe Vivo', 'Cantigas de Minas', 46, '1:02', '-1:13', true)}${pane(L, 0, `<div class="lyr"><p class="past">Como pode o peixe vivo</p><p class="past">viver fora da água fria?</p><p class="now">Como poderei viver</p><p>sem a tua, sem a tua,</p><p>sem a tua companhia?</p></div>`)}</div>`,
    }),
  },
  {
    id: 's08c-fila', group: 'Reprodutor de música', name: 'Fila', ctl: 'musicQueue', hints: ['A', 'Y', 'L2R2', 'X', 'B'], css: PLAYER_CSS + `.pane .r .cover{border-radius:7rem;box-shadow:none}`,
    view: (L) => ({
      crumb: 'Biblioteca', title: '', bg: L.wash('elis'),
      body: `<div class="sp2">${miniCol(L, 'elis', 'Águas de Março', 'Elis Regina e Tom Jobim', 38, '1:21', '-2:11')}${pane(L, 1, `<div class="list fit">${SONGS.slice(0, 9).map((s, i) => songRow(L, s, i, 2, i === 0 ? { playing: true, trail: L.eqBars(3) } : {})).join('')}</div>`)}</div>`,
    }),
  },
  {
    id: 's08d-pasta', group: 'Reprodutor de música', name: 'Pasta', ctl: 'musicFolder', hints: ['A', 'X', 'Y', 'B'], css: PLAYER_CSS,
    view: (L) => {
      const rows = [['folder', '#FF9F0A', 'Bossa Nova', '12 faixas'], ['folder', '#FF9F0A', 'Clube da Esquina (1972)', '21 faixas'], ['file-music', '#FF375F', 'Águas de Março.flac', '3:32'], ['file-music', '#FF375F', 'Chega de Saudade.mp3', '2:00'], ['file-music', '#FF375F', 'Garota de Ipanema.m4a', '5:24'], ['file-music', '#FF375F', 'Wave.ogg', '2:51'], ['file-music', '#FF375F', 'Corcovado.opus', '4:15']];
      return {
        crumb: 'Biblioteca', title: '', bg: L.wash('elis'),
        body: `<div class="sp2">${miniCol(L, 'elis', 'Águas de Março', 'Elis Regina e Tom Jobim', 38, '1:21', '-2:11')}${pane(L, 2, `<div class="list fit">${rows.map(([ic, c, t, s], i) => L.row({ t, s, ic, icBg: c, focus: i === 2, playing: i === 2 })).join('')}</div>`)}</div>`,
      };
    },
  },
  {
    id: 's08e-visualizador', group: 'Reprodutor de música', name: 'Visualizador', ctl: 'viz', hints: ['L1R1', 'X', 'Y', 'B'], noFocus: true,
    css: `.vz{flex:1;min-height:0;display:flex;flex-direction:column;justify-content:flex-end;gap:14rem;padding-bottom:6rem}
.spec{flex:1;min-height:0;display:flex;align-items:flex-end;gap:5rem;padding:0 4rem}
.spec i{flex:1;border-radius:4rem 4rem 2rem 2rem;background:linear-gradient(0deg,#0A84FF,#5E5CE6 55%,#FF375F)}
.vzi{display:flex;align-items:center;gap:12rem;flex:none}
.vzi .cover{border-radius:10rem}`,
    view: (L) => {
      const hs = [22, 38, 55, 72, 90, 84, 66, 78, 95, 70, 52, 61, 80, 92, 74, 58, 44, 63, 71, 49, 36, 52, 40, 28, 33, 21, 26, 18];
      return {
        crumb: 'Tocando', title: '', bg: L.wash('elis'),
        body: `<div class="vz"><div class="spec">${hs.map((h) => `<i style="height:${h}%"></i>`).join('')}</div><div class="vzi">${L.cover('elis', 52)}<div class="col-f grow" style="gap:2rem"><span class="h2 ell">Águas de Março</span><span class="sub ell">Elis Regina e Tom Jobim</span></div><span class="pill">4/11 · Espectro</span></div></div>`,
      };
    },
  },
  {
    id: 's08f-equalizador', group: 'Reprodutor de música', name: 'Equalizador', ctl: 'picker', hints: ['A', 'UD', 'B'],
    css: PLAYER_CSS + `.eqp{position:absolute;left:50%;top:50%;transform:translate(-50%,-52%);width:560rem;height:330rem;border-radius:26rem;padding:16rem;display:grid;grid-template-columns:200rem minmax(0,1fr);gap:16rem;background:#26262EE0;border:1rem solid #FFFFFF26;box-shadow:inset 0 1rem 0 #FFFFFF33,var(--shadow);backdrop-filter:blur(30rem)}
.eqp .list .r{min-height:36rem}
.curve{display:flex;flex-direction:column;gap:8rem;min-width:0}
.bands{flex:1;display:flex;gap:6rem;align-items:stretch}
.band{flex:1;display:flex;flex-direction:column;align-items:center;gap:6rem;min-width:0}
.band .trk{flex:1;width:6rem;border-radius:3rem;background:#FFFFFF24;position:relative}
.band .trk i{position:absolute;left:-5rem;width:16rem;height:16rem;border-radius:50%;background:#fff;box-shadow:0 2rem 6rem #0008}
.band .trk b{position:absolute;left:0;right:0;border-radius:3rem;background:var(--accent)}
.band span{font-size:14rem;color:var(--text2)}
.sq .eqp{height:420rem;width:600rem}`,
    view: (L, h) => {
      const presets = ['Desativado', 'Plano', 'Clássica', 'Clube', 'Dance', 'Graves', 'Graves e agudos', 'Agudos', 'Fones de ouvido', 'Salão', 'Ao vivo', 'Festa', 'Pop', 'Reggae', 'Rock', 'Ska', 'Suave', 'Soft rock', 'Techno'];
      const curve = [65, 60, 45, 38, 42, 50, 60, 66, 68, 68];
      const lab = ['60', '170', '310', '600', '1k', '3k', '6k', '12k', '14k', '16k'];
      const bands = curve.map((v, i) => `<div class="band"><div class="trk"><b style="bottom:50%;height:${Math.max(0, v - 50)}%"></b><b style="top:50%;height:${Math.max(0, 50 - v)}%"></b><i style="bottom:calc(${v}% - 8rem)"></i></div><span>${lab[i]}</span></div>`).join('');
      const panel = `<div class="eqp"><div class="col-f" style="gap:6rem;min-height:0"><span class="h2">Equalizador</span><div class="list fit">${presets.slice(12).map((t, i) => L.row({ t, focus: t === 'Rock', trail: t === 'Rock' ? `<span class="chk">${L.I('check')}</span>` : '' })).join('')}</div></div><div class="curve"><span class="caps">Rock</span><div class="bands">${bands}</div><span class="small" style="text-align:center">Hz</span></div></div>`;
      return { crumb: 'Biblioteca', title: '', bg: L.wash('elis'), body: `<div class="pl"><div class="art">${L.cover('elis', 236)}</div><div></div></div>`, overlay: L.overlay(panel, h) };
    },
  },
  {
    id: 's08g-timer-sono', group: 'Reprodutor de música', name: 'Timer de sono', ctl: 'picker', hints: ['A', 'LR', 'B'],
    css: PLAYER_CSS + `.dialog .list .r{min-height:38rem}.dialog{width:380rem}.seg{display:flex;padding:3rem;border-radius:16rem;background:#00000040;gap:3rem}.seg span{flex:1;height:30rem;border-radius:13rem;display:flex;align-items:center;justify-content:center;font-size:15rem;font-weight:600;color:var(--text2)}.seg span.on{background:#FFFFFF2E;color:var(--text)}`,
    view: (L, h) => {
      const opts = ['Desativado', '15 minutos', '30 minutos', '45 minutos', '60 minutos', '90 minutos', '120 minutos'];
      const dlg = `<div class="dialog"><span class="dt">Timer de sono</span><div class="list fit" style="max-height:var(--tl)">${opts.map((t, i) => L.row({ t, focus: i === 2, trail: i === 2 ? `<span class="chk">${L.I('check')}</span>` : '' })).join('')}</div><div class="seg"><span class="on">Pausar</span><span>Desligar console</span></div></div>`;
      return { crumb: 'Biblioteca', title: '', bg: L.wash('elis'), body: '', overlay: L.overlay(dlg.replace('style="max-height:var(--tl)"', 'style="max-height:200rem"'), h) };
    },
  },
  // ---------- S09 video ----------
  {
    id: 's09a-video', group: 'Reprodutor de vídeo', name: 'Vídeo com controles', ctl: 'video', hints: ['A', 'X', 'Y', 'L2R2', 'B'], css: VIDEO_CSS,
    view: (L, h) => videoScreen(L, h, {}),
  },
  {
    id: 's09b-video-tela', group: 'Reprodutor de vídeo', name: 'Formato da imagem', ctl: 'picker', hints: ['A', 'UD', 'B'], css: VIDEO_CSS,
    view: (L, h) => videoScreen(L, h, { dockFocus: 2, pop: popList(L, 'Tela', ['Original', 'Preencher', 'Esticar'], 0, 1, 125) }),
  },
  {
    id: 's09c-video-velocidade', group: 'Reprodutor de vídeo', name: 'Velocidade', ctl: 'picker', hints: ['A', 'UD', 'B'], css: VIDEO_CSS,
    view: (L, h) => videoScreen(L, h, { dockFocus: 1, pop: popList(L, 'Velocidade', ['0,75×', '1,00×', '1,25×', '1,50×', '2,00×'], 1, 2, 75) }),
  },
  {
    id: 's09d-video-legendas', group: 'Reprodutor de vídeo', name: 'Legendas', ctl: 'picker', hints: ['A', 'UD', 'B'], css: VIDEO_CSS,
    view: (L, h) => videoScreen(L, h, { art: 'metropolis', title: 'Metropolis', sub: 'Internet Archive · 1927 · 2:28:00', dockFocus: 4, variants: true, pct: 12, cur: '17:40', rem: '-2:10:20', pop: popList(L, 'Legendas', ['Desativadas', 'Português', 'English', 'Español'], 1, 1, 235) }),
  },
  {
    id: 's09e-video-audio', group: 'Reprodutor de vídeo', name: 'Faixa de áudio', ctl: 'picker', hints: ['A', 'UD', 'B'], css: VIDEO_CSS,
    view: (L, h) => videoScreen(L, h, { art: 'show', title: 'Show em Ouro Preto', sub: 'MP4 · 1920×1080 · H.265', dockFocus: 3, pct: 61, cur: '44:10', rem: '-28:30', pop: popList(L, 'Áudio', ['Português · Estéreo', 'Português · 5.1', 'Comentário'], 0, 0, 175) }),
  },
  {
    id: 's09f-video-ao-vivo', group: 'Reprodutor de vídeo', name: 'IPTV ao vivo', ctl: 'video', hints: ['A', 'L1R1', 'X', 'Y', 'B'], css: VIDEO_CSS,
    view: (L, h) => videoScreen(L, h, { art: 'nasa', title: 'NASA TV', sub: 'Agora: ISS Live · 14:00 – 16:00', badge: L.logo('NASA', '#0B3D91', 46, '#fff', 14), live: true, variants: true }),
  },
  {
    id: 's09h-video-qualidade', group: 'Reprodutor de vídeo', name: 'Qualidade (canal ao vivo)', ctl: 'picker', hints: ['A', 'UD', 'B'], css: VIDEO_CSS,
    view: (L, h) => videoScreen(L, h, { art: 'nasa', title: 'NASA TV', sub: 'Agora: ISS Live · 14:00 – 16:00', badge: L.logo('NASA', '#0B3D91', 46, '#fff', 14), live: true, variants: true, dockFocus: DOCK_QUALITY, pop: popQuality(L, Q_LIVE, 0, 2, '480p', 220) }),
  },
  {
    id: 's09i-video-qualidade-filme', group: 'Reprodutor de vídeo', name: 'Qualidade (filme de domínio público, escolhida à mão)', ctl: 'picker', hints: ['A', 'UD', 'B'], css: VIDEO_CSS,
    view: (L, h) => videoScreen(L, h, { art: 'metropolis', title: 'Metropolis', sub: 'Internet Archive · 1927 · 2:28:00', variants: true, dockFocus: DOCK_QUALITY, pct: 12, cur: '17:40', rem: '-2:10:20', pop: popQuality(L, Q_FILM, 3, 3, '', 220) }),
  },
  {
    id: 's09g-video-travado', group: 'Reprodutor de vídeo', name: 'Controles travados', ctl: 'videoLocked', hints: ['X'], css: VIDEO_CSS, noFocus: true,
    view: (L, h) => videoScreen(L, h, { hideOsd: true, toast: `<div class="toast glass"><span class="tile-ic" style="background:#FF9F0A">${L.I('lock')}</span>Controles travados</div>` }),
  },
  // ---------- S10 options ----------
  {
    id: 's10a-opcoes-geral', group: 'Opções', name: 'Geral', ctl: 'options', hints: ['A', 'LR', 'B'], css: OPT_CSS,
    view: (L) => options(L, 0, [['Brilho da tela', 'step', '80%'], ['Timer de sono', 'val', 'Desativado'], ['Ação do timer de sono', 'val', 'Pausar'], ['Adaptação de tela', 'val', 'Automática'], ['Layout da tela inicial', 'val', 'Clima embaixo'], ['Mini-Player nos jogos', 'tog', true], ['Sons das teclas', 'tog', true], ['Idioma', 'go', 'Sistema'], ['Tema', 'go', 'Sistema'], ['Clima e localização', 'go'], ['Contas e chaves', 'go'], ['Transferir via Wi-Fi', 'go'], ['Diagnóstico do sistema', 'go'], ['Backup e restauração', 'go'], ['Rever comandos', 'go'], ['Termos de uso', 'go'], ['Sair', 'danger']]),
  },
  {
    id: 's10b-opcoes-video', group: 'Opções', name: 'Vídeo', ctl: 'options', hints: ['A', 'LR', 'B'], css: OPT_CSS,
    view: (L) => options(L, 1, [['Velocidade', 'step', '1,00×'], ['Formato da imagem', 'val', 'Original'], ['Faixa de áudio', 'val', 'Português'], ['Legendas', 'val', 'Desativadas'], ['Brilho da tela', 'val', '80%'], ['Travar controles', 'tog', false], ['Repetição', 'val', 'Desativada'], ['Retomar mídia', 'go'], ['Timer de sono', 'val', 'Desativado'], ['Configurações gerais', 'go']]),
  },
  {
    // Proposal (owner's request, 11/12/2026): the device default for
    // Qualidade. Automática / Até 720p / Até 480p; the R36S (RK3326,
    // software H.264) ships with "Até 480p" to keep 30+ fps.
    id: 's10b-opcoes-video-qualidade', group: 'Opções', name: 'Vídeo (proposta: qualidade padrão)', ctl: 'options', hints: ['A', 'LR', 'B'], css: OPT_CSS,
    view: (L) => options(L, 1, [['Velocidade', 'step', '1,00×'], ['Formato da imagem', 'val', 'Original'], ['Qualidade padrão', 'step', 'Até 480p'], ['Faixa de áudio', 'val', 'Português'], ['Legendas', 'val', 'Desativadas'], ['Brilho da tela', 'val', '80%'], ['Travar controles', 'tog', false], ['Repetição', 'val', 'Desativada'], ['Retomar mídia', 'go'], ['Timer de sono', 'val', 'Desativado'], ['Configurações gerais', 'go']], 2),
  },
  {
    id: 's10c-opcoes-musica', group: 'Opções', name: 'Música', ctl: 'options', hints: ['A', 'LR', 'B'], css: OPT_CSS,
    view: (L) => options(L, 2, S10C_ROWS),
  },
  {
    id: 's21c-substituir-playlist', group: 'Opções', name: 'Substituir playlist (salvar fila, S10c)', ctl: 'confirm', hints: ['A', 'LR', 'B'],
    css: OPT_CSS + `.nm{position:absolute;inset:0 0 48rem;padding:14rem var(--m) 0;display:flex;flex-direction:column;gap:10rem}
.nm .ttl{font-size:20rem;font-weight:700;letter-spacing:-.01em}
.nm .field{padding:0 16rem}
.nm .kb{margin-top:auto}
.nm .kr:nth-child(2){padding:0 calc(5% + .3rem)}
.app>.layer.under{visibility:hidden}`,
    view: (L, h) => {
      // The name keyboard over S10c (the launcher's letters layer, Salvar),
      // the question over it. The keyboard covers S10c whole (owner,
      // 09/12): only the dimmed background is behind it, so "Opções" never
      // mixes with "Nome da playlist".
      const kb = [
        ['q', 'w', 'e', 'r', 't', 'y', 'u', 'i', 'o', 'p'],
        [...'asdfghjkl'],
        [['⇧', 'fn', 1.4], 'z', 'x', 'c', 'v', 'b', 'n', 'm', [L.I('delete'), 'fn', 1.4]],
        [['123', 'fn', 1.4], ['espaço', 'fn', 6.5], ['.com', 'fn', 1.4], ['Salvar', 'go', 3]],
      ];
      const sheet = `<div class="nm under"><span class="ttl">Nome da playlist</span><div class="field"><span>Domingo no parque</span><span class="cur"></span></div>${L.keyboard(kb, [0, 0])}</div>`;
      const q = L.ask(L, { icon: 'triangle-alert', title: 'Substituir a playlist?', text: 'Já existe uma playlist “Domingo no parque”; a fila atual fica no lugar dela.', ok: 'Substituir' });
      return { ...options(L, 2, S10C_ROWS, 4), overlay: L.overlay(`${sheet}<div class="scrim"></div>${q}`, h) };
    },
  },
  {
    id: 's10d-opcoes-iptv', group: 'Opções', name: 'IPTV', ctl: 'options', hints: ['A', 'LR', 'B'], css: OPT_CSS,
    view: (L) => options(L, 3, [['Pesquisar canais', 'go'], ['Limpar pesquisa', 'go'], ['Fonte', 'step', 'Canais'], ['Atualizar listas e guia', 'go'], ['Adicionar lista M3U', 'go'], ['Seção +18', 'val', 'Bloqueada'], ['PIN da seção +18', 'tog', false], ['Termos de uso', 'go'], ['Configurações gerais', 'go']], 2),
  },
  {
    id: 's10e-opcoes-radio', group: 'Opções', name: 'Rádio', ctl: 'options', hints: ['A', 'LR', 'B'], css: OPT_CSS,
    view: (L) => options(L, 4, [['Favoritar estação atual', 'go'], ['Categoria', 'step', 'Brasil'], ['Atualizar estações', 'go'], ['Apagar tela (modo bolso)', 'go'], ['Brilho da tela', 'val', '80%'], ['Protetor de tela', 'go'], ['Timer de sono', 'val', 'Desativado'], ['Termos de uso', 'go'], ['Configurações gerais', 'go']], 1),
  },
  {
    id: 's10f-opcoes-clima', group: 'Opções', name: 'Clima', ctl: 'options', hints: ['A', 'B'], css: OPT_CSS,
    view: (L) => options(L, 5, [['Abrir o Clima', 'go'], ['Usar localização do meu IP', 'go'], ['Pesquisar cidade', 'go', 'Belo Horizonte'], ['Cidade na barra de status', 'tog', false], ['Limpar localização salva', 'go']]),
  },
  {
    id: 's10g-opcoes-atualizacao', group: 'Opções', name: 'Atualização (pelo sistema) — RETIRADA pelo dono em 10/12/2026: o player se atualiza com o sistema; fica só como registro', ctl: 'options', hints: ['A', 'B'], css: OPT_CSS,
    view: (L) => options(L, 6, [['Atualizações do sistema', 'go'], ['Versão instalada', 'val', '1.0.0'], ['Pacote', 'val', 'arch-player']], 0, OPT_SECTIONS_S10G),
  },
  {
    id: 's10h-opcoes-protetor', group: 'Opções', name: 'Protetor de tela', ctl: 'options', hints: ['A', 'LR', 'B'], css: OPT_CSS,
    view: (L) => options(L, 6, [['Tempo para ativar', 'step', '30 s'], ['Visualizador', 'val', 'Automático'], ['Relógio, data e clima', 'tog', true], ['Letras sobre o visualizador', 'tog', true], ['Iniciar agora', 'go']]),
  },
  {
    id: 's10i-opcoes-sobre', group: 'Opções', name: 'Sobre', ctl: 'options', hints: ['A', 'B'], css: OPT_CSS,
    view: (L) => options(L, 7, [['Archer Player', 'val', '1.0.0'], ['Baseado no KPlayer', 'val', 'kaiaum01'], ['Licença', 'val', 'GPL-2.0'], ['Créditos e licenças', 'go']]),
  },
  {
    id: 's10j-creditos', group: 'Opções', name: 'Créditos e licenças (de Sobre)', ctl: 'terms', hints: ['B'], noFocus: true,
    css: `.tm{flex:1;display:flex;flex-direction:column;gap:8rem;min-height:0;padding:16rem 20rem;border-radius:22rem;margin-bottom:4rem}
.cr{display:flex;flex-direction:column;gap:8rem}
.cr .ci{display:flex;flex-direction:column;gap:1rem}
.cr .cn{font-size:15rem;font-weight:600}
.cr .cd{font-size:15rem;line-height:1.3;color:#EBEBF5D9}
.sq .cr{gap:14rem}
.sq .cr .cn,.sq .cr .cd{font-size:16rem}`,
    view: (L) => {
      const items = [
        ['KPlayer, de kaiaum01 · GPL-2.0', 'O Archer Player recria o KPlayer para o ArcherOS, com a mesma licença. github.com/kaiaum01/KPlayer'],
        ['libmpv e FFmpeg · GPL e LGPL', 'Tocam músicas, vídeos, rádios e canais.'],
        ['iptv-org', 'Listas públicas de canais abertos.'],
        ['Radio Browser', 'Diretório comunitário de rádios online.'],
        ['Internet Archive', 'Filmes e séries em domínio público.'],
        ['Open-Meteo · CC BY 4.0', 'Dados da previsão do tempo.'],
      ];
      return {
        crumb: 'Sobre', title: 'Créditos e licenças',
        body: `<div class="tm glass"><span class="h1">Archer Player 1.0.0 · GPL-2.0</span><div class="cr">${items.map(([n, t]) => `<div class="ci"><span class="cn">${n}</span><span class="cd">${t}</span></div>`).join('')}</div></div>`,
      };
    },
  },
  // ---------- S17 screensaver ----------
  {
    id: 's17-protetor', group: 'Protetor de tela', name: 'Protetor de tela (visualizador, letras, relógio)', ctl: 'screensaver', hints: [], noFocus: true,
    css: `.ss{position:absolute;inset:0;display:flex;flex-direction:column;padding:22rem 24rem 18rem}
.aur{position:absolute;inset:0;background:radial-gradient(60% 40% at 30% 70%,#0A84FF99,transparent 70%),radial-gradient(50% 35% at 70% 60%,#BF5AF299,transparent 70%),radial-gradient(70% 30% at 50% 85%,#30D15866,transparent 70%),#030308;filter:blur(20rem)}
.ss .clk{font-size:56rem;font-weight:700;letter-spacing:-.03em;line-height:1.15}
.ss .ly{flex:1;display:flex;align-items:center;justify-content:center;text-align:center;font-size:26rem;font-weight:700;letter-spacing:-.015em}
.ss .strip{display:flex;align-items:center;gap:12rem;height:64rem;padding:0 14rem 0 8rem;border-radius:22rem}
.ss .strip .cover{border-radius:10rem}`,
    view: (L) => ({
      noTop: true, noFoot: true, bg: '<div class="aur bleed"></div>',
      body: `<div class="ss"><div class="row-f" style="align-items:flex-start"><div class="col-f" style="gap:4rem"><span class="clk">14:32</span><span class="sub">Segunda, 8 de dezembro</span></div><span class="grow"></span><div class="row-f" style="gap:8rem"><span style="font-size:26rem;color:#FFD60A;display:flex">${L.I('cloud-sun')}</span><div class="col-f"><span class="h2">27°</span><span class="small">Belo Horizonte</span></div></div></div><div class="ly">Como poderei viver sem a tua companhia?</div><div class="strip glass">${L.cover('peixe', 48)}<div class="col-f grow" style="gap:2rem"><span class="h2 ell">Peixe Vivo</span><span class="sub ell">Cantigas de Minas</span></div>${L.eqBars(5)}<span class="pill">7/10 · Aurora</span></div></div>`,
    }),
  },
];
// Shared with screens/spotify.js.
Object.assign(module.exports, { LIB_TABS, LIB_CSS, PLAYER_CSS, TRANS, SONGS, songRow, options, OPT_CSS, OPT_SECTIONS });
