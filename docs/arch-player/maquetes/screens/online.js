// S11-S15: radio, IPTV, news, football scores, weather.
'use strict';
const { options, OPT_CSS, OPT_SECTIONS } = require('./media');
const { PK_CSS, phoneKey, MENU_CSS, menu } = require('./tools');

// ---------- radio ----------
const STATIONS = [
  ['A1', '#1F6FEB', 'Antena 1', 'São Paulo · Pop adulto', 'MP3 128k'],
  ['RC', '#0F7B3F', 'Rádio Câmara', 'Brasília · Notícias e MPB', 'MP3 64k'],
  ['INC', '#B22222', 'Rádio Inconfidência', 'Belo Horizonte · MPB', 'AAC 64k'],
  ['NAC', '#004B87', 'Rádio Nacional', 'Rio de Janeiro · Variedades', 'MP3 96k'],
  ['USP', '#1D3557', 'Rádio USP', 'São Paulo · Cultura', 'MP3 128k'],
  ['MPB', '#C77D00', 'MPB FM', 'Rio de Janeiro · MPB', 'AAC 48k'],
  ['CB', '#6A1B9A', 'Cultura Brasil', 'São Paulo · MPB', 'MP3 128k'],
  ['RS', '#00695C', 'Rádio Senado', 'Brasília · Notícias', 'MP3 64k'],
  ['BN', '#263238', 'BandNews FM', 'São Paulo · Notícias', 'AAC 64k'],
];
const RADIO_TABS = [['Brasil'], ['Top'], ['Pop'], ['Rock'], ['Notícias'], ['Minhas'], ['Favoritas'], ['', 'search']];
const RADIO_CSS = `
.rd{flex:1;min-height:0;display:grid;grid-template-columns:minmax(0,1fr) 200rem;gap:16rem}
.rd .r .cover{box-shadow:none}
.np2{border-radius:22rem;padding:14rem;display:flex;flex-direction:column;justify-content:center;gap:8rem;align-items:center;text-align:center;min-width:0}
.np2 .cover{box-shadow:0 12rem 30rem #000A}
.np2 .col-f{align-items:center;min-width:0;max-width:100%}
.spin{width:28rem;height:28rem;border-radius:50%;border:3rem solid #FFFFFF2E;border-top-color:var(--accent)}
.sq .rd{grid-template-columns:minmax(0,1fr);grid-template-rows:auto minmax(0,1fr)}
.sq .np2{order:-1;flex-direction:row;text-align:left;align-items:center;justify-content:flex-start;gap:16rem}
.sq .np2 .col-f{align-items:flex-start}
`;
const stRow = (L, [m, c, n, s, v], i, focus, extra = {}) => L.row({ t: n, s, lead: L.logo(m, c, 40, '#fff', m.length > 2 ? 14 : 15), v, focus: i === focus, ...extra });
function radioNow(L, busy) {
  const inner = busy
    ? `<div class="spin"></div><div class="col-f" style="gap:2rem"><span class="h2 ell">Rádio Inconfidência</span><span class="sub">Conectando</span></div><span class="pill">Tentativa 1 de 3</span>`
    : `<div class="col-f" style="gap:3rem"><span class="pill live" style="align-self:center"><span class="dot"></span>AO VIVO</span><span class="h2 ell" style="margin-top:4rem">Antena 1</span><span class="sub ell">Djavan · Flor de Lis</span></div>${L.eqBars(5)}`;
  return `<div class="np2 glass">${L.logo(busy ? 'INC' : 'A1', busy ? '#B22222' : '#1F6FEB', 110, '#fff', 34)}${inner}</div>`;
}

// ---------- IPTV ----------
const IPTV_TABS = [['Canais'], ['Filmes'], ['Séries'], ['Minhas listas'], ['+18', 'lock'], ['', 'search']];
const CH = [
  ['TV Câmara', '#0F7B3F', 'CD', 'Plenário ao vivo', '14:00', 'Câmara Hoje', '16:00', 40],
  ['TV Cultura', '#E30613', 'TVC', 'Cartão Verde', '14:00', 'Roda Viva', '15:00', 55],
  ['France 24', '#1A3D8F', 'F24', 'The World This Week', '14:00', 'News', '14:30', 70],
  ['France 24 FR', '#1A3D8F', 'F24', 'Le Journal', '14:00', 'Le Débat', '14:15', 85],
  ['DW English', '#05A2E8', 'DW', 'DW News', '14:00', 'Focus on Europe', '14:30', 62],
  ['NASA TV', '#0B3D91', 'NASA', 'ISS Live', '14:00', 'Space Station Briefing', '16:00', 24],
  ['TV Senado', '#1B4F9C', 'TVS', 'Sessão Deliberativa', '14:00', 'Senado Notícias', '17:00', 30],
  ['TV Brasil', '#009C3B', 'TVB', 'Repórter Brasil', '13:30', 'Sem Censura', '15:00', 77],
];
const chLogo = (c, size = 40) => {
  const [, bg, m] = c;
  const fs = m.length > 4 ? 14 : m.length > 3 ? 14 : 15;
  const sz = Math.round(size * 1.4);
  return `<div class="cover" style="width:${sz}rem;height:${size}rem;border-radius:${Math.round(size / 4)}rem;background:${bg};display:flex;align-items:center;justify-content:center;font-size:${fs}rem;font-weight:700;color:#fff;box-shadow:inset 0 0 0 1rem #FFFFFF1F">${m}</div>`;
};
const IPTV_TABS_OPEN = IPTV_TABS.map((t) => (t[0] === '+18' ? ['+18', 'lock-open'] : t));
const ADULT_PROVIDERS = [['PH', 'PornHub', 'Categorias, busca e mais vistos'], ['XV', 'XVideos', 'Tags, melhores, novos e busca'], ['XH', 'xHamster', 'Categorias, melhores e busca'], ['SX', 'SxyPrn', 'Tags, mais vistos, novos e busca']];
const greyLogo = (m) => `<div class="cover" style="width:56rem;height:40rem;border-radius:10rem;background:#3A3A42;display:flex;align-items:center;justify-content:center;font-size:15rem;font-weight:700;color:#C7C7CC;box-shadow:inset 0 0 0 1rem #FFFFFF1F">${m}</div>`;
const ADULT_CSS = `
.adl{padding:12rem 14rem;border-radius:18rem;gap:8rem;align-self:start}
.sq .adl{flex-direction:column;align-items:stretch;gap:6rem;align-self:stretch}
.ai{flex:1;min-height:0;display:grid;grid-template-columns:158rem minmax(0,1fr);gap:14rem}
.cl{border-radius:18rem;padding:6rem;display:flex;flex-direction:column;gap:1rem;align-self:start}
.cl .r{min-height:38rem;padding:4rem 10rem;gap:9rem}
.cl .r .t{font-size:15rem}
.cl .r .ic{font-size:17rem}
.cl .r.cur{background:#FFFFFF1F}
.cl .r.cur .t{font-weight:600}
.ag{grid-template-columns:repeat(3,minmax(0,1fr));gap:10rem 12rem}
.ag .card{gap:5rem}
.ag .ph{position:relative;aspect-ratio:16/9;border-radius:10rem;background:#3A3A42;display:flex;align-items:center;justify-content:center;color:#FFFFFF33;font-size:24rem}
.ag .ph .pill{position:absolute;right:5rem;bottom:5rem;background:#000000A6}
.ag .card.focus{box-shadow:none !important}
.ag .card.focus .ph{box-shadow:0 0 0 2rem var(--ring),0 10rem 24rem #000}
`;
const IPTV_CSS = `
.ip{flex:1;min-height:0;display:grid;grid-template-columns:minmax(0,1fr) 220rem;gap:16rem}
.ip .r .cover{box-shadow:none}
.prev{display:flex;flex-direction:column;gap:8rem;min-width:0}
.prev .scr{width:220rem;aspect-ratio:16/9;border-radius:14rem;overflow:hidden;position:relative;box-shadow:0 12rem 30rem #000A}
.prev .scr .pill{position:absolute;left:8rem;top:8rem}
.epgl{display:flex;flex-direction:column;gap:4rem}
.epgl .ln{display:flex;gap:8rem;font-size:15rem;min-width:0}
.epgl .ln .tm{color:var(--text2);width:44rem;flex:none}
.epgr .bar{height:4rem;margin-top:3rem}
.sq .ip{grid-template-columns:minmax(0,1fr);grid-template-rows:auto minmax(0,1fr)}
.sq .prev{order:-1;flex-direction:row;gap:14rem;align-items:center}
.sq .prev .scr{width:240rem;flex:none}
.grid.fit{flex:1}
`;

// ---------- news & scores ----------
const NS_CSS = `
.chips{display:flex;gap:6rem;flex:none;margin-bottom:10rem;flex-wrap:nowrap}
.chips .pill{height:28rem;padding:0 12rem;font-size:14rem;background:#FFFFFF14;color:var(--text2)}
.chips .pill.on{background:var(--text);color:#000}
.nws .r{align-items:flex-start;padding:6rem 12rem}
.nws .r .cover{border-radius:10rem;box-shadow:none}
.nws .th{position:relative;flex:none}
.nws .th .vb{position:absolute;left:5rem;bottom:5rem;width:22rem;height:22rem;border-radius:50%;background:#000000A6;display:flex;align-items:center;justify-content:center;font-size:12rem}
.nws .t{white-space:normal;font-weight:600;line-height:1.25}
.nws .tw{gap:4rem}
`;
const NEWS = [
  ['aula', 'Inmet prevê chuva forte no Sudeste até quarta-feira', 'Agência Brasil · há 12 min', false, 'Urgente'],
  ['nasa', 'Missão Artemis III conclui teste do módulo de pouso', 'Agência Brasil · há 35 min', true],
  ['show', 'Festival de inverno de Ouro Preto divulga programação', 'Agência Minas · há 1 h', false],
  ['serra', 'Parque da Serra do Cipó reabre trilhas após obras', 'Agência Minas · há 2 h', true],
  ['praia', 'Temporada de verão começa com alerta de ressaca no litoral', 'Agência Brasil · há 3 h', false],
  ['show', 'Orquestra Ouro Preto anuncia turnê pelo interior', 'Agência Minas · há 4 h', false],
];
const TEAMS = { FLA: ['#C8102E', '#000'], PAL: ['#006437', '#fff'], COR: ['#111', '#fff'], SAO: ['#E30613', '#fff'], GRE: ['#0D80BF', '#000'], INT: ['#E30613', '#fff'], CAM: ['#111', '#fff'], CRU: ['#003DA5', '#fff'], RMA: ['#FEBE10', '#00529F'], BAR: ['#A50044', '#004D98'], ARS: ['#EF0107', '#fff'], LIV: ['#C8102E', '#00B2A9'], BAY: ['#DC052D', '#fff'], BVB: ['#FDE100', '#000'] };
const crest = (k, s = 30) => { const [a, b] = TEAMS[k]; return `<span class="crest" style="width:${s}rem;height:${s}rem;background:linear-gradient(135deg,${a} 0 55%,${b} 55%)"></span>`; };

// ---------- weather ----------
const W_CSS = `
.wx{flex:1;min-height:0;display:grid;grid-template-columns:248rem minmax(0,1fr);gap:14rem}
.wx .hero{display:flex;flex-direction:column;gap:8rem;min-width:0}
.wx .big{display:flex;align-items:center;gap:12rem}
.wx .big .ic{font-size:52rem;color:#FFD60A;display:flex}
.wx .big .tp{font-size:60rem;font-weight:700;letter-spacing:-.04em;line-height:1.2}
.mt{display:grid;grid-template-columns:1fr 1fr;gap:8rem}
.mt .m{border-radius:14rem;padding:7rem 10rem;display:flex;flex-direction:column;gap:1rem;min-width:0}
.mt .m .k{font-size:14rem;color:var(--text2);display:flex;align-items:center;gap:5rem}
.mt .m .k svg{font-size:14rem}
.mt .m .vv{font-size:17rem;font-weight:600}
.wcol{display:flex;flex-direction:column;gap:10rem;min-width:0;min-height:0}
.hrs{display:flex;justify-content:space-between;border-radius:18rem;padding:10rem 12rem}
.hrs .h{display:flex;flex-direction:column;align-items:center;gap:4rem;font-size:15rem}
.hrs .h svg{font-size:20rem;color:#FFD60A}
.hrs .h .rain{color:#64D2FF}
.hrs .h b{font-weight:600}
.days{border-radius:18rem;padding:6rem;display:flex;flex-direction:column;flex:1;min-height:0}
.days .r{min-height:36rem;gap:10rem}
.days .r .ic{font-size:18rem;color:#FFD60A}
.rng{width:90rem;height:5rem;border-radius:3rem;background:#FFFFFF24;position:relative;flex:none}
.rng i{position:absolute;top:0;bottom:0;border-radius:3rem;background:linear-gradient(90deg,#64D2FF,#FFD60A,#FF9F0A)}
.sq .wx{grid-template-columns:minmax(0,1fr);grid-template-rows:auto minmax(0,1fr)}
.sq .mt{grid-template-columns:repeat(3,minmax(0,1fr))}
.mt .m .k,.mt .m .vv{white-space:nowrap}
`;

// S12f's rows (0.21.0: a provider's link read through its panel, and an
// address that did not open says so).
function mineRows(L, focus) {
  return [
    L.row({ t: 'Adicionar endereço', ic: 'plus', icBg: '#0A84FF', focus: focus === 0 }),
    L.row({ t: 'Meu provedor', s: 'tv.exemplo.com · 2.116 canais', ic: 'list-video', icBg: '#30B0C7', chev: true, focus: focus === 1 }),
    L.row({ t: 'Canais do Brasil', s: 'iptv-org · 182 canais', ic: 'list-video', icBg: '#30B0C7', chev: true, focus: focus === 2 }),
    L.row({ t: 'Lista antiga', s: 'lista.exemplo.org · não abriu (fora do ar ou maior que 16 MB)', ic: 'list-video', icBg: '#30B0C7', chev: true, focus: focus === 3 }),
    L.row({ t: 'Lista da família.m3u', s: '/storage/roms/iptv · 42 canais', ic: 'file-text', icBg: '#8E8E93', chev: true, focus: focus === 4 }),
  ].join('');
}
const MINE = (L) => ({ crumb: 'Início', title: 'IPTV', body: `${L.tabs(IPTV_TABS, 3)}<div class="list fit">${mineRows(L, 1)}</div>` });

module.exports = [
  // ---------- S11 radio ----------
  {
    id: 's11a-radio', group: 'Rádio Online', name: 'Rádio Online', ctl: 'radio', hints: ['A', 'X', 'Y', 'L2R2', 'B'], css: RADIO_CSS,
    view: (L) => ({
      crumb: 'Início', title: 'Rádio',
      body: `${L.tabs(RADIO_TABS, 0)}<div class="rd"><div class="list fit">${STATIONS.map((s, i) => stRow(L, s, i, 0, i === 0 ? { playing: true, trail: `<span class="chk" style="color:#FF375F">${L.I('heart')}</span>` } : {})).join('')}</div>${radioNow(L, false)}</div>`,
    }),
  },
  {
    id: 's11b-radio-conectando', group: 'Rádio Online', name: 'Conectando', ctl: 'radioBusy', hints: ['START', 'SELECT'], css: RADIO_CSS,
    view: (L) => ({
      crumb: 'Início', title: 'Rádio',
      body: `${L.tabs(RADIO_TABS, 0)}<div class="rd"><div class="list fit">${STATIONS.map((s, i) => stRow(L, s, i, 2)).join('')}</div>${radioNow(L, true)}</div>`,
    }),
  },
  {
    id: 's11c-radio-busca', group: 'Rádio Online', name: 'Busca de estações', ctl: 'search', hints: ['A', 'X', 'R1', 'B'],
    css: RADIO_CSS + `.se{flex:1;min-height:0;display:flex;flex-direction:column;gap:8rem}.se .res{display:grid;grid-template-columns:1fr 1fr;gap:6rem 10rem;flex:1;min-height:0;align-content:start}.se .r{background:#FFFFFF0D}.sq .se .res{grid-template-columns:1fr}`,
    view: (L) => {
      const rows = [...L.KB_ALPHA, [['espaço', 'fn', 4], ['Limpar', 'fn', 2], ['Buscar', 'go', 2.4]]];
      const res = [STATIONS[5], STATIONS[6], STATIONS[2], ['MPB', '#8E24AA', 'Rádio MPB Brasil', 'Curitiba · MPB', 'MP3 128k']];
      return { crumb: 'Rádio', title: 'Buscar', body: `<div class="se"><div class="field">${L.I('search')}<span>mpb</span><span class="cur"></span></div><div class="res fit">${res.map(([m, c, n, s]) => L.row({ t: n, s, lead: L.logo(m, c, 36, '#fff', 14) })).join('')}</div>${L.keyboard(rows, [3, 7])}</div>` };
    },
  },
  // ---------- S12 IPTV ----------
  {
    id: 's12a-iptv-grupos', group: 'IPTV', name: 'Grupos', ctl: 'iptv', hints: ['A', 'X', 'Y', 'B'], css: IPTV_CSS + `.gg{display:grid;grid-template-columns:1fr 1fr;gap:8rem}`,
    view: (L) => {
      const g = [['star', '#FF9F0A', 'Favoritos', '3 canais'], ['newspaper', '#0A84FF', 'Notícias', '9 canais'], ['landmark', '#30D158', 'Legislativo', '3 canais'], ['graduation-cap', '#BF5AF2', 'Educação', '5 canais'], ['telescope', '#5E5CE6', 'Ciência', '2 canais'], ['palette', '#FF375F', 'Cultura', '4 canais'], ['globe', '#30B0C7', 'Internacional', '12 canais']];
      return {
        crumb: 'Início', title: 'IPTV',
        body: `${L.tabs(IPTV_TABS, 0)}<div class="ip"><div class="list fit">${g.map(([ic, c, t, s], i) => L.row({ t, s, ic, icBg: c, focus: i === 1, chev: true })).join('')}</div><div class="prev"><span class="caps">Notícias</span><div class="gg">${[CH[2], CH[4], CH[0], CH[5]].map((c) => `<div class="col-f" style="gap:4rem;align-items:center">${chLogo(c, 50).replace(/width:\d+rem/, 'width:100%')}<span class="small ell" style="max-width:100%">${c[0]}</span></div>`).join('')}</div></div></div>`,
      };
    },
  },
  {
    id: 's12b-iptv-canais', group: 'IPTV', name: 'Canais com agora e a seguir', ctl: 'iptvChannel', hints: ['A', 'X', 'Y', 'B'], css: IPTV_CSS,
    view: (L) => {
      const f = 1;
      const c = CH[f];
      return {
        crumb: 'IPTV', title: 'Notícias',
        body: `${L.tabs(IPTV_TABS, 0)}<div class="ip"><div class="list fit">${CH.map((ch, i) => L.row({ t: ch[0], s: `${ch[4]} ${ch[3]}`, lead: chLogo(ch), focus: i === f, trail: i === 2 ? `<span class="chk" style="color:#FF9F0A">${L.I('star')}</span>` : '' })).join('')}</div>
<div class="prev"><div class="scr">${L.fill('aula')}<span class="pill live"><span class="dot"></span>AO VIVO</span></div><div class="col-f epgl" style="min-width:0"><span class="h2 ell">${c[0]}</span><div class="epgr">${L.bar(c[7], 'blue')}</div><div class="ln"><span class="tm">${c[4]}</span><span class="ell">${c[3]}</span></div><div class="ln" style="color:var(--text2)"><span class="tm">${c[6]}</span><span class="ell">${c[5]}</span></div></div></div></div>`,
      };
    },
  },
  {
    id: 's12c-iptv-guia', group: 'IPTV', name: 'Guia de programação', ctl: 'epg', hints: ['A', 'DPAD', 'Y', 'B'],
    css: IPTV_CSS + `.epg{flex:1;min-height:0;display:flex;flex-direction:column;gap:6rem}
.epg .ru{display:grid;grid-template-columns:56rem repeat(4,minmax(0,1fr));font-size:14rem;color:var(--text2);flex:none}
.epg .ru span{padding-left:6rem;border-left:1rem solid #FFFFFF24}
.epg .rows{display:flex;flex-direction:column;gap:6rem;flex:1;min-height:0}
.epg .er{display:grid;grid-template-columns:56rem minmax(0,1fr);gap:6rem;height:44rem;flex:none}
.epg .chn{display:flex;align-items:center;gap:8rem;min-width:0}
.epg .chn .cover{box-shadow:none}
.epg .pr{position:relative;min-width:0}
.epg .pb{position:absolute;z-index:1;top:0;bottom:0;border-radius:10rem;background:#1C1C22;border:1rem solid #FFFFFF14;padding:4rem 8rem;display:flex;flex-direction:column;justify-content:center;min-width:0;overflow:hidden}
.epg .pb .t{font-size:15rem;font-weight:600}
.epg .pb .s{font-size:14rem;color:var(--text2)}
.epg .pb.now{background:#2A2A33}
.epg .pb.focus{background:#3A3A44}
.epg .nowr{position:relative}
.epg .nowm{position:absolute;left:4rem;top:-1rem;height:20rem;padding:0 6rem;border-radius:10rem;background:var(--danger);color:#fff;font-weight:700;font-size:14rem;display:flex;align-items:center}
.epg .nowl{position:absolute;z-index:0;top:-6rem;bottom:-6rem;width:2rem;background:var(--danger);border-radius:1rem}`,
    view: (L) => {
      // window 14:00-16:00; 120 min; columns of 30 min
      const P = [
        [['Plenário ao vivo', 0, 120, true]],
        [['Cartão Verde', 0, 60, true], ['Roda Viva', 60, 120]],
        [['The World This Week', 0, 60, true], ['News', 60, 90], ['Focus', 90, 120]],
        [['DW News', 0, 30, true], ['Focus on Europe', 30, 90], ['DW News', 90, 120]],
        [['ISS Live', 0, 120, true]],
        [['Sessão Deliberativa', 0, 120, true]],
        [['Repórter Brasil', 0, 60, true], ['Sem Censura', 60, 120]],
      ];
      const chs = [CH[0], CH[1], CH[2], CH[4], CH[5], CH[6], CH[7]];
      const pct = (m) => (m / 120 * 100).toFixed(3);
      const rows = chs.map((c, i) => `<div class="er"><div class="chn">${chLogo(c, 36)}</div><div class="pr">${P[i].map(([t, a, b, now], j) => `<div class="pb${now ? ' now' : ''}${i === 1 && j === 1 ? ' focus' : ''}" style="left:calc(${pct(a)}% + 2rem);width:calc(${pct(b - a)}% - 4rem)"><span class="t ell">${t}</span></div>`).join('')}</div></div>`).join('');
      return {
        crumb: 'IPTV', title: 'Guia',
        body: `${L.tabs(IPTV_TABS, 0)}<div class="epg"><div class="ru"><span style="border:0;padding:0">Hoje</span><span>14:00</span><span class="nowr"><b class="nowm">14:32</b></span><span>15:00</span><span>15:30</span></div><div class="rows fit">${rows}</div></div>`,
      };
    },
  },
  {
    id: 's12d-iptv-filmes', group: 'IPTV', name: 'Filmes (domínio público)', ctl: 'iptvItems', hints: ['A', 'X', 'Y', 'B'],
    css: IPTV_CSS + `.mv{flex:1;min-height:0;display:flex;flex-direction:column;gap:12rem}
.mv .hero{position:relative;height:128rem;border-radius:20rem;overflow:hidden;flex:none;display:flex;align-items:flex-end;padding:14rem 16rem}
.mv .hero .bgc{position:absolute;inset:0}
.mv .hero .shade{position:absolute;inset:0;background:linear-gradient(90deg,#000000D9,#00000040 70%,transparent)}
.mv .hero .in{position:relative;display:flex;flex-direction:column;gap:4rem;max-width:62%}
.mv .shelf{display:grid;grid-template-columns:repeat(6,minmax(0,1fr));gap:10rem;flex:1;min-height:0;align-content:start}
.mv .shelf .cover{width:100% !important;height:auto !important;aspect-ratio:2/3;border-radius:10rem}
.mv .shelf .card{gap:4rem}
.mv .shelf .card.focus{box-shadow:none !important}
.mv .shelf .card.focus .cover{box-shadow:0 0 0 2rem var(--ring),0 10rem 24rem #000}
.sq .mv .hero{height:210rem}
.sq .mv .shelf{grid-template-columns:repeat(4,minmax(0,1fr))}`,
    view: (L) => {
      const m = [['metropolis', 'Metropolis', '1927'], ['nosferatu', 'Nosferatu', '1922'], ['general', 'A General', '1926'], ['kid', 'O Garoto', '1921'], ['charade', 'Charada', '1963'], ['nasa', 'Plano 9', '1959']];
      return {
        crumb: 'IPTV', title: 'Filmes',
        body: `${L.tabs(IPTV_TABS, 1)}<div class="mv"><div class="hero">${L.fill('metropolis')}<div class="shade"></div><div class="in"><span class="caps">Internet Archive · domínio público</span><span class="h1">Metropolis</span><span class="sub">1927 · Ficção científica · 2 h 28 min</span></div></div><div class="shelf fit">${m.map(([k, t, y], i) => `<div class="card${i === 0 ? ' focus' : ''}">${L.cover(k, 10, 10)}<span class="ct ell">${t}</span></div>`).join('')}</div></div>`,
      };
    },
  },
  {
    id: 's12e-iptv-episodios', group: 'IPTV', name: 'Série: episódios', ctl: 'iptvEpisodes', hints: ['A', 'Y', 'B'],
    css: IPTV_CSS + `.ep{flex:1;min-height:0;display:grid;grid-template-columns:170rem minmax(0,1fr);gap:16rem}
.ep .po{display:flex;flex-direction:column;gap:6rem;min-width:0}
.ep .po .cover{width:170rem !important;height:auto !important;aspect-ratio:2/3;border-radius:14rem}
.ep .r .cover{border-radius:8rem;box-shadow:none}
.sq .ep{grid-template-columns:minmax(0,1fr);grid-template-rows:auto minmax(0,1fr)}
.sq .ep .po{display:grid;grid-template-columns:110rem minmax(0,1fr);column-gap:14rem;align-items:center}
.sq .ep .po .cover{width:110rem !important;grid-row:span 3}`,
    view: (L) => {
      const e = [['O Planeta do Perigo', '20 min'], ['O Túnel do Terror', '19 min'], ['Capturado pelos Homens-Tubarão', '18 min'], ['Batalha no Mar', '19 min'], ['A Besta Terrível', '19 min'], ['A Onda de Destruição', '18 min'], ['No Fogo', '19 min'], ['A Torre da Tortura', '18 min']];
      return {
        crumb: 'Séries', title: '',
        body: `${L.tabs(IPTV_TABS, 2)}<div class="ep"><div class="po">${L.cover('flash', 170, 255)}<span class="h2">Flash Gordon</span><span class="small">1936 · 13 capítulos</span></div><div class="list fit">${e.map(([t, d], i) => L.row({ t, s: `Capítulo ${i + 1} · ${d}`, lead: L.cover('flash', 64, 36), focus: i === 2, trail: i < 2 ? `<span class="chk">${L.I('circle-check')}</span>` : '' })).join('')}</div></div>`,
      };
    },
  },
  {
    id: 's12f-iptv-minhas-listas', group: 'IPTV', name: 'Minhas listas (fontes do usuário)', ctl: 'iptvUser', hints: ['A', 'X', 'Y', 'B'], css: IPTV_CSS,
    view: (L) => ({ crumb: 'Início', title: 'IPTV', body: `${L.tabs(IPTV_TABS, 3)}<div class="list fit">${mineRows(L, 1)}</div>` }),
  },
  {
    id: 's12g-iptv-endereco', group: 'IPTV', name: 'Teclado de endereço (URL)', ctl: 'urlkb', hints: ['A', 'X', 'START', 'B'],
    css: `.ue{flex:1;min-height:0;display:flex;flex-direction:column;gap:8rem;justify-content:flex-end;padding-bottom:4rem}
.ue .field{font-size:16rem}
.ue .kb .k{height:32rem}
.sq .ue .kb .k{height:40rem}`,
    view: (L) => {
      const rows = [
        // 22/12: provider links carry ?, = and &, a 0 and capitals
        // (get.php?username=…&password=…): digits on their own row, those
        // symbols beside the letters, a one-shot ⇧, and / : . - _ moved to
        // the last row with the actions.
        [['https://', 'fn', 2], ['http://', 'fn', 2], ['.m3u8', 'fn', 1.5], ['.m3u', 'fn', 1.3], ['.txt', 'fn', 1.2]],
        ['1', '2', '3', '4', '5', '6', '7', '8', '9', '0'],
        ['q', 'w', 'e', 'r', 't', 'y', 'u', 'i', 'o', 'p'],
        ['a', 's', 'd', 'f', 'g', 'h', 'j', 'k', 'l', '?'],
        [['⇧', 'fn', 1.4], 'z', 'x', 'c', 'v', 'b', 'n', 'm', '=', '&'],
        ['/', ':', '.', '-', '_', ['Apagar', 'fn', 1.7], ['Limpar', 'fn', 1.7], ['Voltar', 'fn', 1.7], ['Salvar', 'go', 2]],
      ];
      return { crumb: 'Minhas listas', title: 'Adicionar', body: `<div class="ue"><span class="caps">Endereço da lista</span><div class="field"><span class="ell">http://tv.exemplo.com/get.php?username=Ana&amp;password=</span><span class="cur"></span></div>${L.keyboard(rows, [0, 3])}</div>` };
    },
  },
  // 0.21.0 (proposal 27/12/2026): X on an address of S12f. The menu is
  // s16f's card, the name s16h's sheet, the question s16g's dialog.
  {
    id: 's12m-iptv-lista-acoes', group: 'IPTV', name: 'Minhas listas: ações de um endereço (X)', ctl: 'modal', hints: ['A', 'UD', 'B'], css: IPTV_CSS + MENU_CSS,
    view: (L, h) => ({ ...MINE(L), overlay: L.overlay(menu(L, 'Meu provedor', 'tv.exemplo.com · 2.116 canais', [['Editar endereço', 'link'], ['Renomear', 'pencil'], ['Apagar', 'trash-2', 'bad']], 0), h) }),
  },
  {
    id: 's12n-iptv-lista-renomear', group: 'IPTV', name: 'Minhas listas: renomear um endereço', ctl: 'kbfm', hints: ['A', 'X', 'START', 'B'], css: IPTV_CSS + `.sheet{gap:10rem;padding-bottom:56rem}.sheet .hd{display:flex;align-items:center;justify-content:space-between}`,
    view: (L, h) => {
      const rows = [...L.KB_ALPHA, [['ABC', 'fn', 1.6], ['#+=', 'fn', 1.6], ['espaço', 'fn', 4], ['OK', 'go', 2]]];
      return { ...MINE(L), overlay: L.overlay(`<div class="sheet"><div class="hd"><span class="h2">Nome da lista</span></div><div class="field"><span>Meu provedor</span><span class="cur"></span></div>${L.keyboard(rows, [3, 6])}</div>`, h) };
    },
  },
  {
    id: 's12o-iptv-lista-apagar', group: 'IPTV', name: 'Minhas listas: apagar um endereço', ctl: 'confirm', hints: ['A', 'LR', 'B'], css: IPTV_CSS,
    view: (L, h) => ({ ...MINE(L), overlay: L.overlay(L.ask(L, { icon: 'trash-2', title: 'Apagar a lista?', text: '“Meu provedor” sai de Minhas listas; os canais dela deixam de aparecer.', ok: 'Apagar' }), h) }),
  },
  {
    id: 's12h-iptv-18-bloqueado', group: 'IPTV', name: 'Seção +18 bloqueada', ctl: 'iptvLocked', hints: ['A', 'B'],
    css: `.lk{flex:1;display:flex;flex-direction:column;align-items:center;justify-content:center;gap:10rem;text-align:center}
.lk .ic{width:64rem;height:64rem;border-radius:50%;background:#FF453A29;color:var(--danger);display:flex;align-items:center;justify-content:center;font-size:30rem}`,
    view: (L) => ({ crumb: 'Início', title: 'IPTV', body: `${L.tabs(IPTV_TABS, 4)}<div class="lk"><span class="ic">${L.I('lock')}</span><span class="h1">Seção +18 bloqueada</span><span class="sub">Disponível para maiores de 18 anos.</span><span class="btn pri focus" style="margin-top:6rem">Desbloquear</span></div>` }),
  },
  // ---------- S12 IPTV, plan 3 ----------
  // +18 unlocked (after S03c/S03d and the optional PIN). No adult imagery in
  // the mock-ups: neutral grey placeholders and neutral words only.
  {
    id: 's12i-iptv-18-provedor', group: 'IPTV', name: 'Seção +18 desbloqueada: escolha do provedor', ctl: 'iptv', hints: ['A', 'Y', 'B'], css: IPTV_CSS + ADULT_CSS,
    view: (L) => {
      const rows = ADULT_PROVIDERS.map(([m, n, s], i) => L.row({ t: n, s, lead: greyLogo(m), focus: i === 0, chev: true })).join('');
      return {
        crumb: 'Início', title: 'IPTV',
        body: `${L.tabs(IPTV_TABS_OPEN, 4)}<div class="ip"><div class="list fit">${rows}</div><div class="prev adl glass"><span class="caps">Seção +18</span><span class="sub">Conteúdo de serviços externos, fora do ArcherOS.</span><span class="sub">Nada desta seção aparece em outras abas, na busca, nos favoritos ou no Mini‑Player.</span><div class="row-f" style="gap:6rem;flex-wrap:wrap"><span class="pill green">${L.I('lock-open')}Desbloqueada</span><span class="pill">${L.I('lock-keyhole')}PIN ativo</span></div></div></div>`,
      };
    },
  },
  {
    id: 's12j-iptv-18-itens', group: 'IPTV', name: 'Seção +18: categorias e vídeos de um provedor', ctl: 'iptvAdult', hints: ['A', 'DPAD', 'Y', 'B'], css: IPTV_CSS + ADULT_CSS,
    view: (L) => {
      const cats = [['Mais vistos', 'flame'], ['Novos', 'sparkles'], ['Mais votados', 'thumbs-up'], ['Categorias', 'layout-grid'], ['Buscar', 'search']];
      const durs = ['12:40', '8:15', '21:03', '6:52', '15:30', '9:47', '18:11', '7:26', '11:58'];
      const items = durs.map((d, i) => `<div class="card it${i === 0 ? ' focus' : ''}"><div class="ph">${L.I('image')}<span class="pill">${d}</span></div><span class="ct ell">Vídeo ${i + 1}</span></div>`).join('');
      return {
        crumb: 'IPTV', title: 'PornHub',
        body: `${L.tabs(IPTV_TABS_OPEN, 4)}<div class="ai"><div class="cl glass">${cats.map(([t, ic], i) => `<div class="r${i === 0 ? ' cur' : ''}"><span class="ic">${L.I(ic)}</span><span class="t ell">${t}</span></div>`).join('')}</div><div class="grid ag fit">${items}</div></div>`,
      };
    },
  },
  {
    id: 's12k-iptv-busca', group: 'IPTV', name: 'Busca de canais', ctl: 'search', hints: ['A', 'X', 'R1', 'B'],
    css: IPTV_CSS + `.se{flex:1;min-height:0;display:flex;flex-direction:column;gap:8rem}.se .res{display:grid;grid-template-columns:1fr 1fr;gap:6rem 10rem;flex:1;min-height:0;align-content:start}.se .r{background:#FFFFFF0D}.sq .se .res{grid-template-columns:1fr}`,
    view: (L) => {
      const rows = [...L.KB_ALPHA, [['espaço', 'fn', 4], ['Limpar', 'fn', 2], ['Buscar', 'go', 2.4]]];
      const res = [[CH[1], 'Cultura'], [CH[0], 'Legislativo'], [CH[6], 'Legislativo'], [CH[7], 'Notícias']];
      return { crumb: 'IPTV', title: 'Buscar', body: `<div class="se"><div class="field">${L.I('search')}<span>tv</span><span class="cur"></span></div><div class="res fit">${res.map(([c, g]) => L.row({ t: c[0], s: `${g} · ${c[3]}`, lead: chLogo(c, 32) })).join('')}</div>${L.keyboard(rows, [3, 4])}</div>` };
    },
  },
  {
    // Owner, 10/12/2026 (decision 9): a category with no public-domain
    // content stays visible and says how to fill it.
    id: 's12l-vod-vazio', group: 'IPTV', name: 'Filmes: categoria ainda vazia (Animes)', ctl: 'vodEmpty', hints: ['A', 'LR', 'B'],
    css: IPTV_CSS + NS_CSS + `.chips{justify-content:center}
.ve{flex:1;display:flex;flex-direction:column;align-items:center;justify-content:center;gap:8rem;text-align:center;max-width:460rem;margin:0 auto}
.ve .ic{width:60rem;height:60rem;border-radius:50%;background:#0A84FF29;color:var(--accent);display:flex;align-items:center;justify-content:center;font-size:28rem;margin-bottom:2rem}
.ve .mono{font-size:15rem;color:var(--text)}`,
    view: (L) => {
      const cats = ['Destaques', 'Animes', 'Doramas', 'Kids', 'Novelas', 'Gêneros', 'A-Z'];
      return {
        crumb: 'IPTV', title: 'Filmes',
        body: `${L.tabs(IPTV_TABS, 1)}<div class="chips">${cats.map((c, i) => `<span class="pill${i === 1 ? ' on' : ''}">${c}</span>`).join('')}</div><div class="ve"><span class="ic">${L.I('clapperboard')}</span><span class="h1">Nada em Animes ainda</span><span class="sub">O catálogo de domínio público não tem animes. Para ver os seus, ponha uma lista .m3u na pasta</span><span class="mono">/storage/roms/iptv/</span><span class="sub">ou adicione o endereço dela em Minhas listas.</span><span class="btn pri focus" style="margin-top:6rem">Abrir Minhas listas</span></div>`,
      };
    },
  },
  // ---------- S13 news ----------
  {
    id: 's13a-noticias', group: 'Notícias e Placar', name: 'Notícias', ctl: 'news', hints: ['A', 'X', 'Y', 'L1R1', 'B'], css: NS_CSS,
    view: (L) => ({
      crumb: 'Início', title: 'Notícias',
      body: `${L.tabs([['Notícias', 'newspaper'], ['Placar', 'trophy']], 0)}<div class="chips"><span class="pill on">Todas</span><span class="pill">Urgente</span><span class="pill">Mundo</span><span class="pill">Polícia</span><span class="pill">Entret.</span><span class="pill">Esportes</span></div><div class="list fit nws">${NEWS.map(([k, t, s, v, u], i) => L.row({ t, s: u ? `<span class="bad" style="font-weight:600">${u}</span> · ${s}` : s, lead: `<div class="th">${L.cover(k, 96, 54)}${v ? `<span class="vb">${L.I('play')}</span>` : ''}</div>`, focus: i === 0 })).join('')}</div>`,
    }),
  },
  {
    id: 's13b-materia', group: 'Notícias e Placar', name: 'Leitor de matéria', ctl: 'reader', hints: ['UD', 'L1R1', 'X', 'B'], noFocus: true,
    css: NS_CSS + `.rdr{flex:1;min-height:0;display:flex;flex-direction:column;gap:8rem;padding:14rem 18rem;border-radius:22rem;overflow:hidden}
.rdr .hi{height:120rem;border-radius:14rem;flex:none;overflow:hidden;position:relative}
.rdr p{font-size:16rem;line-height:1.45;color:#EBEBF5D9}
.sq .rdr .hi{height:200rem}
.sq .rdr p{font-size:17rem}`,
    view: (L) => ({
      crumb: 'Notícias', title: '',
      body: `<div class="rdr glass"><div class="hi">${L.fill('nasa')}<span class="pill" style="position:absolute;left:10rem;bottom:10rem;background:#000000A6">${L.I('play')}Vídeo · 2:14</span></div><span class="small">Agência Brasil · 8 dez 2026, 14:05</span><span class="h1">Missão Artemis III conclui teste do módulo de pouso</span><p>A agência espacial americana concluiu nesta segunda-feira o teste integrado do módulo que levará astronautas à superfície da Lua. A próxima etapa é a revisão de segurança da tripulação.</p><p>O teste durou seis horas e simulou a descida, o pouso e a volta à órbita lunar.</p></div>`,
    }),
  },
  // ---------- S14 scores ----------
  {
    id: 's14a-placar', group: 'Notícias e Placar', name: 'Placar da Bola', ctl: 'scores', hints: ['A', 'X', 'Y', 'L1R1', 'B'],
    css: NS_CSS + `.crest{display:inline-block;border-radius:50%;box-shadow:inset 0 0 0 2rem #FFFFFF33;flex:none}
.mts{display:flex;flex-direction:column;gap:4rem}
.mt2{display:grid;grid-template-columns:62rem minmax(0,1fr) 58rem minmax(0,1fr);align-items:center;gap:8rem;min-height:46rem;padding:4rem 12rem;border-radius:12rem;flex:none}
.mt2.focus{background:var(--focus-fill)}
.mt2 .tm{display:flex;align-items:center;gap:8rem;min-width:0;font-size:16rem}
.mt2 .tm.r2{justify-content:flex-end;text-align:right}
.mt2 .sc{text-align:center;font-size:19rem;font-weight:700;letter-spacing:.02em}
.mt2 .st{font-size:14rem;color:var(--text2)}
.mt2 .st.live{color:var(--danger);font-weight:700}
.lg{font-size:14rem;font-weight:600;letter-spacing:.1em;text-transform:uppercase;color:var(--text2);padding:6rem 12rem 2rem;flex:none}`,
    view: (L) => {
      const m = (a, sa, sb, b, st, live, f) => `<div class="mt2${f ? ' focus' : ''}"><span class="st${live ? ' live' : ''}">${st}</span><span class="tm r2"><span class="ell">${a.n}</span>${crest(a.k)}</span><span class="sc">${sa} – ${sb}</span><span class="tm">${crest(b.k)}<span class="ell">${b.n}</span></span></div>`;
      const T = (k, n) => ({ k, n });
      return {
        crumb: 'Início', title: 'Placar',
        body: `${L.tabs([['Notícias', 'newspaper'], ['Placar', 'trophy']], 1)}<div class="chips"><span class="pill on">Todos</span><span class="pill">Ao vivo</span><span class="pill">Brasil</span><span class="pill">Europa</span></div><div class="mts fit"><span class="lg">Brasileirão · 38ª rodada</span>${m(T('FLA', 'Flamengo'), 2, 1, T('PAL', 'Palmeiras'), 'Fim', false, true)}${m(T('COR', 'Corinthians'), 0, 0, T('SAO', 'São Paulo'), 'Fim')}${m(T('CAM', 'Atlético-MG'), 1, 1, T('CRU', 'Cruzeiro'), "67'", true)}${m(T('GRE', 'Grêmio'), 3, 1, T('INT', 'Internacional'), 'Fim')}<span class="lg">Bundesliga</span>${m(T('BAY', 'Bayern'), 1, 0, T('BVB', 'Dortmund'), "54'", true)}<span class="lg">Premier League</span>${m(T('ARS', 'Arsenal'), 1, 0, T('LIV', 'Liverpool'), 'Fim')}<span class="lg">La Liga</span>${m(T('RMA', 'Real Madrid'), 2, 2, T('BAR', 'Barcelona'), '17:00')}</div>`,
      };
    },
  },
  {
    id: 's14b-partida', group: 'Notícias e Placar', name: 'Partida: estatísticas', ctl: 'match', hints: ['X', 'UD', 'Y', 'B'],
    css: NS_CSS + `.crest{display:inline-block;border-radius:50%;box-shadow:inset 0 0 0 2rem #FFFFFF33;flex:none}
.mh{display:grid;grid-template-columns:minmax(0,1fr) auto minmax(0,1fr);align-items:center;gap:10rem;flex:none;border-radius:20rem;padding:10rem 14rem}
.mh .tm{display:flex;flex-direction:column;align-items:center;gap:4rem;min-width:0;text-align:center}
.mh .sc{font-size:34rem;font-weight:700;letter-spacing:-.02em;text-align:center}
.mh .st{text-align:center}
.venue{text-align:center;margin:8rem 0 6rem;flex:none}
.stt{display:flex;flex-direction:column;gap:2rem}
.sr{display:grid;grid-template-columns:44rem minmax(0,1fr) 44rem;align-items:center;gap:10rem;min-height:38rem;padding:2rem 12rem;border-radius:12rem;flex:none}
.sr.focus{background:var(--focus-fill)}
.sr .v{font-size:16rem;font-weight:600;text-align:center}
.sr .mid{display:flex;flex-direction:column;gap:4rem;align-items:center}
.sr .mid span{font-size:14rem;color:var(--text2)}
.sr .bb{display:flex;gap:3rem;width:100%}
.sr .bb i{height:5rem;border-radius:3rem}`,
    view: (L) => {
      const rows = [['Posse de bola', 58, 42, '%'], ['Finalizações', 14, 9], ['No gol', 6, 3], ['Escanteios', 7, 4], ['Faltas', 11, 15], ['Cartões amarelos', 2, 3]];
      return {
        crumb: 'Placar', title: '',
        body: `<div class="mh glass"><div class="tm">${crest('FLA', 44)}<span class="h2">Flamengo</span></div><div class="col-f" style="align-items:center"><span class="sc">2 – 1</span><span class="pill">Encerrado</span></div><div class="tm">${crest('PAL', 44)}<span class="h2">Palmeiras</span></div></div><span class="small venue">Maracanã · Público 62.418</span>${L.tabs([['Estatísticas'], ['Eventos'], ['Escalações']], 0, false)}<div class="stt fit">${rows.map(([t, a, b, u = ''], i) => `<div class="sr${i === 0 ? ' focus' : ''}"><span class="v">${a}${u}</span><div class="mid"><span>${t}</span><div class="bb"><i style="flex:${a};background:#C8102E"></i><i style="flex:${b};background:#2E9E5B"></i></div></div><span class="v">${b}${u}</span></div>`).join('')}</div>`,
      };
    },
  },
  {
    id: 's14c-partida-escalacoes', group: 'Notícias e Placar', name: 'Partida: escalações', ctl: 'match', hints: ['X', 'UD', 'Y', 'B'],
    css: NS_CSS + `.crest{display:inline-block;border-radius:50%;box-shadow:inset 0 0 0 2rem #FFFFFF33;flex:none}
.lu{flex:1;min-height:0;display:grid;grid-template-columns:1fr 1fr;gap:12rem}
.lu .col{border-radius:18rem;padding:8rem;display:flex;flex-direction:column;min-height:0}
.lu .hd{display:flex;align-items:center;gap:8rem;padding:2rem 6rem 6rem;flex:none}
.lu .r{min-height:32rem;padding:2rem 8rem}
.lu .r .t{font-size:15rem}
.lu .r .num{font-size:14rem}`,
    view: (L) => {
      const fla = [[1, 'Rossi'], [2, 'Varela'], [3, 'Léo Ortiz'], [4, 'Léo Pereira'], [6, 'Alex Sandro'], [21, 'Jorginho'], [5, 'Pulgar'], [10, 'Arrascaeta'], [7, 'Luiz Araújo'], [9, 'Pedro'], [27, 'Bruno Henrique']];
      const pal = [[21, 'Weverton'], [4, 'Giay'], [15, 'Gustavo Gómez'], [26, 'Murilo'], [22, 'Piquerez'], [5, 'Aníbal Moreno'], [8, 'Ríos'], [23, 'Raphael Veiga'], [17, 'Facundo Torres'], [9, 'Vitor Roque'], [42, 'Flaco López']];
      const col = (k, n, f, list, foc) => `<div class="col glass"><div class="hd">${crest(k, 26)}<span class="h2 grow ell">${n}</span><span class="pill">${f}</span></div><div class="list fit">${list.map(([nn, p], i) => L.row({ t: p, num: nn, focus: foc && i === 0 })).join('')}</div></div>`;
      return { crumb: 'Placar', title: 'Flamengo 2 – 1 Palmeiras', body: `${L.tabs([['Estatísticas'], ['Eventos'], ['Escalações']], 2, false)}<div class="lu">${col('FLA', 'Flamengo', '4-3-3', fla, true)}${col('PAL', 'Palmeiras', '4-2-3-1', pal, false)}</div>` };
    },
  },
  // ---------- S15 weather ----------
  {
    id: 's15a-clima-local', group: 'Clima', name: 'Escolha da localização', ctl: 'weatherSetup', hints: ['A', 'UD', 'B'],
    css: `.wl2{flex:1;display:flex;flex-direction:column;justify-content:center;gap:12rem;max-width:480rem;width:100%;margin:0 auto}
.opc{display:flex;align-items:center;gap:14rem;padding:14rem 16rem;border-radius:20rem}
.opc .tile-ic{width:44rem;height:44rem;border-radius:12rem;font-size:22rem}`,
    view: (L) => ({
      crumb: 'Início', title: 'Clima',
      body: `<div class="wl2"><span class="h1" style="text-align:center">Onde você está?</span><div class="opc glass focus"><span class="tile-ic" style="background:#0A84FF">${L.I('locate-fixed')}</span><div class="col-f grow" style="gap:2rem"><span class="h2">Usar a localização do meu IP</span><span class="sub ell">Belo Horizonte, MG</span></div></div><div class="opc glass"><span class="tile-ic" style="background:#5E5CE6">${L.I('search')}</span><div class="col-f grow" style="gap:2rem"><span class="h2">Pesquisar cidade</span><span class="sub">Escolha qualquer cidade</span></div></div></div>`,
    }),
  },
  {
    id: 's15b-clima-busca', group: 'Clima', name: 'Pesquisa de cidade', ctl: 'weatherSearch', hints: ['A', 'X', 'B'],
    css: `.se{flex:1;min-height:0;display:flex;flex-direction:column;gap:8rem}.se .res{display:grid;grid-template-columns:1fr 1fr;gap:6rem 10rem;flex:1;min-height:0;align-content:start}.se .r{background:#FFFFFF0D}.sq .se .res{grid-template-columns:1fr}`,
    view: (L) => {
      const rows = [...L.KB_ALPHA, [['espaço', 'fn', 4], ['Limpar', 'fn', 2], ['Buscar', 'go', 2.4]]];
      const res = [['Belo Horizonte', 'Minas Gerais, Brasil'], ['Belo Jardim', 'Pernambuco, Brasil'], ['Belo Oriente', 'Minas Gerais, Brasil'], ['Belo Vale', 'Minas Gerais, Brasil']];
      return { crumb: 'Clima', title: 'Pesquisar cidade', body: `<div class="se"><div class="field">${L.I('search')}<span>belo</span><span class="cur"></span></div><div class="res fit">${res.map(([t, s], i) => L.row({ t, s, ic: 'map-pin', focus: false })).join('')}</div>${L.keyboard(rows, [1, 4])}</div>` };
    },
  },
  {
    id: 's15c-clima-previsao', group: 'Clima', name: 'Previsão', ctl: 'weather', hints: ['A', 'Y', 'B'], css: W_CSS,
    view: (L) => {
      const m = [['droplets', 'Umidade', '62%'], ['wind', 'Vento', '12 km/h'], ['gauge', 'Pressão', '1014 hPa'], ['sun', 'Índice UV', '7 alto'], ['sunrise', 'Nascer', '5:17'], ['sunset', 'Pôr do sol', '18:38']];
      const hrs = [['Agora', 'cloud-sun', '27°'], ['15h', 'cloud-sun', '28°'], ['16h', 'cloud-sun', '27°'], ['17h', 'cloud-rain', '25°'], ['18h', 'cloud-rain', '23°'], ['19h', 'cloud-rain', '22°']];
      const days = [['Hoje', 'cloud-sun', 18, 29], ['Ter', 'cloud-rain', 17, 25], ['Qua', 'cloud-rain', 16, 23], ['Qui', 'cloud-sun', 17, 27], ['Sex', 'sun', 18, 30]];
      return {
        crumb: 'Início', title: 'Belo Horizonte',
        body: `<div class="wx"><div class="hero"><div class="col-f" style="gap:2rem"><div class="big"><span class="ic">${L.I('cloud-sun')}</span><span class="tp">27°</span></div><span class="h2">Parcialmente nublado</span><span class="sub">Sensação 29° · Máx. 29° Mín. 18°</span></div><div class="mt">${m.map(([ic, k, v]) => `<div class="m glass"><span class="k">${L.I(ic)}${k}</span><span class="vv">${v}</span></div>`).join('')}</div></div><div class="wcol"><div class="hrs glass">${hrs.map(([h, ic, t]) => `<div class="h"><span class="small">${h}</span><span class="${ic === 'cloud-rain' ? 'rain' : ''}" style="display:flex">${L.I(ic)}</span><b>${t}</b></div>`).join('')}</div><div class="days glass"><div class="list fit">${days.map(([d, ic, a, b], i) => L.row({ t: d, focus: i === 0, lead: `<span class="ic" style="color:${ic === 'cloud-rain' ? '#64D2FF' : '#FFD60A'}">${L.I(ic)}</span>`, trail: `<span class="v">${a}°</span><span class="rng"><i style="left:${(a - 15) * 6}%;right:${(31 - b) * 6}%"></i></span><span class="v" style="color:var(--text)">${b}°</span>` })).join('')}</div></div></div></div>`,
      };
    },
  },
  // ---------- plan 5 (owner's rule 2026-12-16): the user's own service keys ----------
  {
    id: 's10l-opcoes-contas', group: 'Opções', name: 'Contas e chaves', ctl: 'options', hints: ['A', 'LR', 'B'], css: OPT_CSS + `.oc .note{flex:none;align-items:flex-start;line-height:1.3;gap:8rem}
.oc .note svg{flex:none;margin-top:1rem}`,
    view: (L) => {
      const sections = [...OPT_SECTIONS.slice(0, 6), ['Contas e chaves', 'key-round', '#FF9F0A'], ...OPT_SECTIONS.slice(6)];
      const foot = `<span class="note">${L.I('key-round')}<span>Sem chave, Notícias e Placar usam as fontes padrão. As chaves são suas e ficam só neste console.</span></span>`;
      return options(L, 6, [['Notícias (NewsData, opcional)', 'go', '', 'Não configurada'], ['Placar (API-Football, opcional)', 'go', '', 'Não configurada']], 0, sections, foot);
    },
  },
  {
    id: 's10m-chave', group: 'Opções', name: 'Chave de um serviço pelo celular (de Contas e chaves)', ctl: 'keyPage', hints: ['Y', 'A', 'B'], css: PK_CSS, noFocus: true,
    view: (L) => ({
      crumb: 'Contas e chaves', title: 'Placar (API-Football, opcional)',
      body: phoneKey(L, {
        title: 'Envie a chave pelo celular',
        steps: ['Leia o código com a câmera do celular ou do computador.', 'Crie a chave gratuita em api-football.com.', 'Cole a chave na página e toque em Enviar.'],
        wait: 'Aguardando a chave',
      }),
    }),
  },
];
