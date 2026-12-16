// S30-S35: Spotify in the Archer Player (plan 3). The console runs Spotify
// Soloist, the official Spotify Connect receiver, downloaded from Spotify's
// server on the user's console; the library comes from the Spotify Web API
// with the user's own Client ID. Facts behind these screens:
// /home/douglas/archr-build/tmp/spotify-research/relatorio.md.
//
// Brand: no Spotify logo or Spotify UI is copied here. The attribution is the
// word "Spotify" next to a dashed circle that only marks where the official
// logo goes (white monochrome on dark, at least 70 px wide with the name).
// Covers are never cropped, covered or blurred and keep 8 px corners, so the
// Spotify screens use the plain background, not the colour wash of S08.
'use strict';

const { LIB_TABS, LIB_CSS, PLAYER_CSS, TRANS, options, OPT_CSS, OPT_SECTIONS } = require('./media');
const BRAND = require('../brand/spotify');
const { qr, QR_CSS, MINI_CSS, GAME_BG, miniCard } = require('./tools');

const DEVICE = 'ArcherOS (R36S)';
const tabsSp = (L) => L.tabs([...LIB_TABS(L).slice(0, -1), ['Spotify'], LIB_TABS(L).slice(-1)[0]], 6);
const mark = (size) => `<span class="spm" style="width:${size}rem;height:${size}rem"></span>`;
const SPOT = (size = 18, cls = '') => `<span class="spat ${cls}">${mark(size)}<span>Spotify</span></span>`;

const TRACKS = [
  ['luz', 'Sina', 'Djavan', '4:12'],
  ['caju', 'Caju', 'Liniker', '5:16'],
  ['portas', 'Calma', 'Marisa Monte', '3:41'],
  ['refazenda', 'Refazenda', 'Gilberto Gil', '3:22'],
  ['baiana', 'Lucro', 'BaianaSystem', '3:58'],
  ['anavitoria', 'Trevo', 'Anavitória', '3:19'],
  ['ceu', 'Malemolência', 'Céu', '3:40'],
  ['milcoisas', 'Realmente Lindo', 'Tim Bernardes', '3:46'],
  ['racional', 'Imunização Racional', 'Tim Maia', '3:57'],
  ['tabua', 'Os Alquimistas Estão Chegando', 'Jorge Ben Jor', '2:51'],
];
const PLAYLISTS = [
  ['Viagem de carro', '64 músicas', ['caju', 'baiana', 'tabua', 'luz']],
  ['Samba de domingo', '38 músicas', ['refazenda', 'clube', 'racional', 'elis']],
  ['Para estudar', '51 músicas', ['milcoisas', 'ceu', 'anavitoria', 'peixe']],
  ['Pra correr', '27 músicas', ['baiana', 'fatal', 'caju', 'racional']],
  ['Anos 70', '112 músicas', ['transa', 'clube', 'elis', 'fatal']],
  ['Acústico', '19 músicas', ['anavitoria', 'portas', 'milcoisas', 'luz']],
];

const SP_CSS = `
.spm{display:inline-block;border-radius:50%;border:2rem dashed #FFFFFFB3;flex:none}
.spat{display:inline-flex;align-items:center;gap:6rem;font-size:15rem;font-weight:700;letter-spacing:-.01em;color:#fff;flex:none;white-space:nowrap}
.spat.big{gap:10rem;font-size:22rem}
.spc{border-radius:8rem !important}
.mos{display:grid;grid-template-columns:1fr 1fr;border-radius:8rem;overflow:hidden;flex:none;box-shadow:0 12rem 30rem #000A}
.mos .cover{width:100% !important;height:100% !important;border-radius:0;box-shadow:none}
.r .mos{box-shadow:none}
.spin{width:22rem;height:22rem;border-radius:50%;border:3rem solid #FFFFFF2E;border-top-color:var(--accent);flex:none}
.stp{display:flex;align-items:center;justify-content:center;gap:8rem;flex:none;margin-bottom:12rem}
.stp .st{display:inline-flex;align-items:center;gap:6rem;font-size:15rem;font-weight:600;color:var(--text2);white-space:nowrap}
.stp .st b{width:22rem;height:22rem;border-radius:50%;background:#FFFFFF1F;display:inline-flex;align-items:center;justify-content:center;font-size:14rem;font-weight:700;flex:none}
.stp .st.on{color:var(--text)}
.stp .st.on b{background:var(--accent);color:#fff}
.stp .st.done b{background:var(--success);color:#fff}
.stp .sl{width:18rem;height:2rem;border-radius:1rem;background:#FFFFFF29;flex:none}
.note{display:flex;align-items:center;gap:8rem;font-size:14rem;color:var(--text2)}
.note svg{font-size:16rem}
/* With Spotify the library has 8 tabs: each tab loses 4 px of side padding so
   the capsule and its L1/R1 keys still fit 640 px. */
.tabs .tb{padding:0 8rem}
`;
function mos(L, keys, size) {
  return `<div class="mos" style="width:${size}rem;height:${size}rem">${keys.map((k) => L.cover(k, size / 2)).join('')}</div>`;
}
function steps(L, cur) {
  const names = ['Requisitos', 'Chave', 'Baixar', 'Pronto'];
  return `<div class="stp">${names.map((t, i) => `${i ? '<i class="sl"></i>' : ''}<span class="st${i === cur ? ' on' : ''}${i < cur ? ' done' : ''}"><b>${i < cur ? L.I('check') : i + 1}</b><span>${t}</span></span>`).join('')}</div>`;
}

// ---------- S30 entry ----------
const ENTRY_CSS = `
.emp{flex:1;min-height:0;display:flex;align-items:center;justify-content:center}
.emp .box{display:flex;flex-direction:column;align-items:center;text-align:center;gap:8rem;max-width:440rem}
.emp .btn{margin-top:6rem}
.emp .row-f{justify-content:center}
`;

// ---------- S31 setup ----------
const SETUP_CSS = `
.su{flex:1;min-height:0;display:grid;grid-template-columns:200rem minmax(0,1fr);gap:18rem;align-items:center}
.su .hero{display:flex;flex-direction:column;gap:8rem;min-width:0}
.su .group .r{min-height:50rem}
.su .acts{display:flex;justify-content:flex-end;margin-top:10rem}
.sq .su{grid-template-columns:minmax(0,1fr);align-content:center;gap:14rem}
`;
const KEY_CSS = QR_CSS + `
.kq{flex:1;min-height:0;display:grid;grid-template-columns:auto minmax(0,1fr);gap:22rem;align-items:center}
.kq .in{display:flex;flex-direction:column;gap:8rem;min-width:0}
.kq ol{list-style:none;display:flex;flex-direction:column;gap:7rem}
.kq li{display:flex;gap:10rem;align-items:flex-start;font-size:15rem;line-height:1.3}
.kq li b{width:22rem;height:22rem;border-radius:50%;background:#FFFFFF1F;display:inline-flex;align-items:center;justify-content:center;font-size:14rem;flex:none}
.kq .pin{font-family:JBMono,monospace;font-weight:500;font-size:26rem;letter-spacing:.08em}
.sq .kq{grid-template-columns:minmax(0,1fr);justify-items:center;align-content:center}
.sq .kq .in{width:100%}
`;
const KB_CSS = `.se{flex:1;min-height:0;display:flex;flex-direction:column;gap:10rem;justify-content:flex-end;padding-bottom:4rem}
.se .hd{display:flex;align-items:center;gap:12rem}
.se .field .cnt{margin-left:auto;font-size:14rem;color:var(--text2)}`;
const PROG_CSS = `.pg{flex:1;min-height:0;display:flex;flex-direction:column;justify-content:center;gap:10rem;max-width:480rem;width:100%;align-self:center}
.pg .pct{font-size:34rem;font-weight:700;letter-spacing:-.02em}
.pg .group .r{min-height:42rem}`;

// ---------- S32 player ----------
const NOW_CSS = PLAYER_CSS + `
.pl .art .cover{border-radius:8rem}
.pl .src{display:flex;align-items:center;gap:8rem;flex-wrap:wrap;margin-bottom:2rem}
.sq .pl .src{justify-content:center}
.sq .pl .vol{align-self:stretch}
.wt{flex:1;min-height:0;display:grid;grid-template-columns:minmax(0,1fr) 220rem;gap:20rem;align-items:center}
.wt .in{display:flex;flex-direction:column;gap:10rem;min-width:0}
.wt ol{list-style:none;display:flex;flex-direction:column;gap:8rem}
.wt li{display:flex;gap:10rem;align-items:center;font-size:16rem}
.wt li b{width:24rem;height:24rem;border-radius:50%;background:#FFFFFF1F;display:inline-flex;align-items:center;justify-content:center;font-size:14rem;flex:none}
.dev{border-radius:22rem;padding:18rem 14rem;display:flex;flex-direction:column;align-items:center;gap:8rem;text-align:center;min-width:0}
.dev .di{width:72rem;height:72rem;border-radius:50%;background:#FFFFFF1F;display:flex;align-items:center;justify-content:center;font-size:34rem}
.sq .wt{grid-template-columns:minmax(0,1fr);grid-template-rows:auto auto;align-content:center}
.dev .dc{gap:4rem;align-items:center;min-width:0}
.sq .dev{order:-1;flex-direction:row;text-align:left;padding:12rem 16rem}
.sq .dev .dc{align-items:flex-start}
.sq .dev .di{width:56rem;height:56rem;font-size:26rem}
`;

// ---------- S33 library ----------
const SLIB_CSS = LIB_CSS + `
.lib .r .cover{border-radius:6rem}
.side .mos{width:196rem !important;height:196rem !important}
.sq .side .mos{width:120rem !important;height:120rem !important}
.side .mos .cover,.sq .side .mos .cover{width:100% !important;height:100% !important;border-radius:0}
.side .spat{margin-top:4rem}
.sq .side .spat{margin-top:2rem}
.ab{flex:1;min-height:0;display:grid;grid-template-columns:200rem minmax(0,1fr);gap:18rem}
.ab .hero{display:flex;flex-direction:column;gap:6rem;min-width:0}
.ab .hero .like{width:200rem;height:200rem;border-radius:8rem;display:flex;align-items:center;justify-content:center;font-size:72rem;color:#fff;background:linear-gradient(140deg,#5E5CE6,#BF5AF2 60%,#FF375F);box-shadow:0 12rem 30rem #000A;flex:none}
.ab .hero .like svg{fill:#fff}
.ab .acts{display:flex;gap:8rem;margin-top:4rem}
.ab .acts .btn.pri{flex:1;padding:0 10rem}
.sq .ab{grid-template-columns:minmax(0,1fr);grid-template-rows:auto minmax(0,1fr)}
.sq .ab .hero{display:grid;grid-template-columns:130rem minmax(0,1fr);column-gap:16rem;row-gap:4rem;align-items:center}
.sq .ab .hero .like{width:130rem;height:130rem;font-size:48rem;grid-row:span 5}
.se{flex:1;min-height:0;display:flex;flex-direction:column;gap:8rem}
.se .res{display:grid;grid-template-columns:1fr 1fr;gap:6rem 10rem;flex:1;min-height:0;align-content:start}
.se .r{background:#FFFFFF0D}
.se .r .cover{border-radius:6rem;box-shadow:none}
.se .hd{display:flex;align-items:center;gap:10rem}
.se .hd .field{flex:1}
.sq .se .res{grid-template-columns:1fr}
.lk{flex:1;min-height:0;display:grid;grid-template-columns:auto minmax(0,1fr);gap:22rem;align-items:center}
.lk .in{display:flex;flex-direction:column;gap:8rem;min-width:0}
.lk .group .r{min-height:40rem}
.sq .lk{grid-template-columns:minmax(0,1fr);justify-items:center;align-content:center}
.sq .lk .in{width:100%}
`;
const plRow = (L, [t, s, keys], i, focus) => L.row({ t, s, lead: mos(L, keys, 40), focus: i === focus, chev: true });
const likedRow = (L, focus) => L.row({ t: 'Músicas curtidas', s: '248 músicas', lead: `<span class="tile-ic" style="width:40rem;height:40rem;border-radius:6rem;background:linear-gradient(140deg,#5E5CE6,#BF5AF2 60%,#FF375F)">${L.I('heart')}</span>`, focus, chev: true });
const trRow = (L, [k, t, a, d], i, focus, extra = {}) => L.row({ t, s: a, lead: L.cover(k, 40, 40, 'spc'), v: d, focus: i === focus, ...extra });


// ---------- S33e-S33n: the account player (owner, 2026-12-11) ----------
// Spotify in the Archer Player is a full player with the user's account: browse
// and play everything on the console. Names, titles and pictures below are
// neutral placeholders (no real artist, album or cover art). Facts from the
// Web API as of February 2026 (developer.spotify.com, "February 2026
// changes"): artist `followers`/`popularity` and the artist's top tracks are
// gone, followed playlists list no tracks, search returns 10 per type; saved
// albums (/me/albums), followed artists (/me/following) and recently played
// (/me/player/recently-played) remain. The official logo (variant a,
// approved 11/12) marks every Spotify screen.
const LOGO = () => `<span class="spat">${BRAND.full(20, BRAND.GREEN)}</span>`;
const ARTISTS = [
  ['ceu', 'Lua Serena', '9 lançamentos'],
  ['tabua', 'Banda Maré Alta', '6 lançamentos'],
  ['fatal', 'Nina Vento', '4 lançamentos'],
  ['peixe', 'Quarteto Aurora', '12 lançamentos'],
  ['baiana', 'Os Ladrilhos', '7 lançamentos'],
  ['anavitoria', 'Clara Brisa', '3 lançamentos'],
  ['racional', 'Trio Areia', '5 lançamentos'],
  ['refazenda', 'Rio Vermelho', '8 lançamentos'],
];
const ALBUMS = [
  ['peixe', 'Horizonte Baixo', 'Quarteto Aurora', '2023'],
  ['caju', 'Fruta do Quintal', 'Clara Brisa', '2021'],
  ['tabua', 'Maré de Março', 'Banda Maré Alta', '2019'],
  ['luz', 'Noite Clara', 'Lua Serena', '2024'],
  ['transa', 'Linha Torta', 'Os Ladrilhos', '2018'],
  ['clube', 'Esquina Azul', 'Trio Areia', '2022'],
  ['milcoisas', 'Varal', 'Nina Vento', '2020'],
];
const FTRACKS = [
  ['luz', 'Farol do Morro', 'Lua Serena', '3:48'],
  ['caju', 'Quintal de Domingo', 'Clara Brisa', '4:05'],
  ['tabua', 'Vento Sul', 'Banda Maré Alta', '3:12'],
  ['peixe', 'Horizonte Baixo', 'Quarteto Aurora', '5:01'],
  ['transa', 'Ladrilho Solto', 'Os Ladrilhos', '2:58'],
  ['milcoisas', 'Roupa no Varal', 'Nina Vento', '3:33'],
  ['clube', 'Esquina Azul', 'Trio Areia', '4:21'],
  ['refazenda', 'Correnteza', 'Rio Vermelho', '3:40'],
  ['ceu', 'Lua de Papel', 'Lua Serena', '3:27'],
];
const SP2_CSS = `
.spc.rd,.r .cover.rd{border-radius:50% !important}
.chw{display:flex;align-items:center;gap:8rem;flex:none;margin:0 0 8rem}
.chips{display:flex;gap:6rem;min-width:0;flex:0 1 auto;overflow:hidden}
.sq .chw{justify-content:center}
.chips .ch{height:28rem;padding:0 9rem;flex:none;border-radius:14rem;display:inline-flex;align-items:center;font-size:15rem;font-weight:600;color:var(--text2);background:#FFFFFF12;white-space:nowrap}
.chips .ch.on{background:var(--text);color:#000}
.chw .key{height:22rem}
.lcol{display:flex;flex-direction:column;min-height:0;min-width:0}
.lcol .list.fit{flex:1}
.side .cover.spc.rd{border-radius:50% !important}
.ab .hero > .cover{width:200rem !important;height:200rem !important;box-shadow:0 12rem 30rem #000A}
.ab .hero .mos{width:200rem !important;height:200rem !important}
.ab .hero .small{line-height:1.3}
.sq .ab .hero > .cover,.sq .ab .hero > .mos{width:130rem !important;height:130rem !important;grid-row:span 6}
.art2{display:flex;flex-direction:column;min-height:0;min-width:0;gap:6rem}
.art2 .caps{flex:none;margin:0 4rem}
.art2 .list.fit{flex:1}
.shelf{display:flex;gap:12rem;flex:none;overflow:hidden}
.shelf .card{gap:2rem;width:88rem;flex:none;padding:3rem}
.shelf .ct{font-size:14rem}
.shelf .cover{width:76rem !important;height:76rem !important;border-radius:8rem;box-shadow:none}
.whole{display:flex;flex-direction:column;align-items:center;justify-content:center;text-align:center;gap:8rem;min-height:0;padding:0 16rem;border-radius:16rem;background:#FFFFFF0A;border:1rem dashed #FFFFFF26}
.whole .tile-ic{width:52rem;height:52rem;border-radius:50%;background:#FFFFFF1F;color:var(--text2);font-size:26rem}
.whole .sub{max-width:330rem}
.lk .wait{display:flex;align-items:center;gap:10rem;font-size:15rem}
`;
const chips = (on) => `<div class="chw"><span class="key">L2</span><div class="chips">${['Playlists', 'Álbuns', 'Artistas', 'Recentes'].map((c, i) => `<span class="ch${i === on ? ' on' : ''}">${c}</span>`).join('')}</div><span class="key">R2</span></div>`;
function libSection(L, on, rows, side) {
  return `${tabsSp(L)}<div class="lib"><div class="lcol">${chips(on)}<div class="list fit">${rows}</div></div><div class="side">${side}</div></div>`;
}
const sideCard = (art, t, s, extra = '') => `${art}<div class="col-f" style="gap:3rem;min-width:0"><span class="h2 ell">${t}</span><span class="sub ell">${s}</span>${extra}${LOGO()}</div>`;

// ---------- S34 errors ----------
const ERR_CSS = SETUP_CSS + KEY_CSS + ENTRY_CSS;
function keyQrBody(L, { pin = '482 917', wait = true } = {}) {
  return `${steps(L, 1)}<div class="kq">${qr(176, 23)}<div class="in"><span class="h1">Envie a chave pelo celular</span><ol><li><b>1</b><span>Leia o código com a câmera do celular ou do computador.</span></li><li><b>2</b><span>Crie a chave em developer.spotify.com (Soloist).</span></li><li><b>3</b><span>Cole a chave na página e toque em Enviar.</span></li></ol><div class="row-f" style="gap:14rem;margin-top:2rem"><div class="col-f" style="gap:2rem"><span class="caps">Endereço</span><span class="h2 mono">192.168.3.14:8080</span></div><div class="col-f" style="gap:2rem"><span class="caps">PIN</span><span class="pin">${pin}</span></div></div>${wait ? `<div class="row-f"><span class="spin"></span><span class="sub">Aguardando a chave</span></div>` : ''}</div></div>`;
}

// ---------- plan 4, Task 1: the brand mark in two variants ----------
// v undefined: the approved dashed circle (s30a-s35 until the owner chooses);
// 'a': Spotify's official full logo (icon + wordmark, unchanged,
// brand/spotify.js): green on the black background, white on the grey
// dialogs (`onGrey`); 'b': a neutral Lucide icon (disc-3) and the word.
function MARK(L, v, big = false, onGrey = false) {
  if (v === 'a') return `<span class="spat">${BRAND.full(big ? 32 : 20, onGrey ? BRAND.WHITE : BRAND.GREEN)}</span>`;
  if (v === 'b') return `<span class="spat nb${big ? ' big' : ''}">${L.I('disc-3')}<span>Spotify</span></span>`;
  return SPOT(big ? 40 : 18, big ? 'big' : '');
}
const MARK_CSS = `
.spat.nb svg{font-size:20rem}
.spat.nb.big svg{font-size:36rem}
`;
function offBody(L, v) {
  return `${tabsSp(L)}<div class="emp"><div class="box">${MARK(L, v, true)}<span class="h1">Sua conta do Spotify no console</span><span class="sub">Toque suas músicas pelo Archer Player e controle pelo console ou pelo celular.</span><div class="row-f"><span class="pill" style="background:#FF9F0A29;color:#FFB340">Não configurado</span><span class="pill">${L.I('crown')}Precisa do Premium</span></div><span class="btn pri focus">${L.I('settings')}Configurar</span></div></div>`;
}
function reqBody(L, v) {
  return `${steps(L, 0)}<div class="su"><div class="hero">${MARK(L, v, true)}<span class="h1">Antes de começar</span><span class="sub">Leva uns 5 minutos e só precisa ser feito uma vez.</span></div><div class="col-f"><div class="group">${L.row({ t: 'Spotify Premium', s: 'Na conta que vai criar a chave', ic: 'crown', icBg: '#FF9F0A' })}${L.row({ t: 'Celular ou computador', s: 'Para criar a chave no site do Spotify', ic: 'smartphone', icBg: '#0A84FF' })}${L.row({ t: 'Mesma rede Wi-Fi', s: 'Console e celular na mesma rede', ic: 'wifi', icBg: '#30B0C7' })}${L.row({ t: 'Download do Spotify', s: 'O console baixa direto do Spotify', ic: 'download', icBg: '#30D158' })}</div><div class="acts"><span class="btn pri focus">Continuar${L.I('chevron-right')}</span></div></div></div>`;
}

// s30b: S30a's Y "Saiba mais".
const INFO_CSS = `
.dialog.si{width:430rem;gap:10rem}
.dialog .lgo{align-self:center;display:flex;align-items:center;padding:2rem 0}
.dialog.si .r{min-height:44rem}
`;
function infoDialog(L, v) {
  const rows = [
    ['speaker', '#0A84FF', 'Spotify Soloist', 'O receptor oficial do Spotify'],
    ['crown', '#FF9F0A', 'Precisa do Premium', 'Na conta que vai criar a chave'],
    ['download', '#30D158', 'Vem do Spotify', 'O ArcherOS não distribui o Soloist'],
    ['power', '#8E8E93', 'Só quando você usa', 'Com o player aberto ou tocando'],
  ].map(([ic, icBg, t, s]) => L.row({ t, s, ic, icBg })).join('');
  return `<div class="dialog si"><span class="lgo">${MARK(L, v, false, true)}</span><span class="dt">Como funciona</span><div class="group">${rows}</div><div class="btns"><span class="btn">Fechar</span><span class="btn pri focus">Configurar</span></div></div>`;
}

// s31f: S31a's Y "Termos do Spotify". The sentence is Soloist's required
// notice in the user's language; the QR opens Spotify's terms.
const TERMS_CSS = QR_CSS + `
.dialog.tm{width:520rem;gap:12rem}
.dialog.tm .tb{display:grid;grid-template-columns:auto minmax(0,1fr);gap:16rem;align-items:center}
.dialog.tm .tx{display:flex;flex-direction:column;gap:8rem;min-width:0}
.dialog.tm .lead{font-size:17rem;font-weight:600;line-height:1.3}
.dialog.tm .url{overflow-wrap:anywhere}
`;
function termsDialog(L, v) {
  return `<div class="dialog tm"><span class="lgo">${MARK(L, v, false, true)}</span><span class="dt">Termos do Spotify</span><div class="tb">${qr(132, 41)}<div class="tx"><span class="lead">Ao usar o Spotify Soloist, você aceita os Termos e Condições de Uso do Spotify.</span><span class="small">Para ler o texto completo, aponte a câmera do celular para o código.</span><span class="small mono url">spotify.com/legal/end-user-agreement</span></div></div></div>`;
}

// s32c: S32a's X "Renomear" (s21c's name keyboard, whole screen).
const NAME_CSS = `
.rn{flex:1;min-height:0;display:flex;flex-direction:column;gap:10rem;justify-content:flex-end;padding-bottom:4rem}
.rn .hd{display:flex;align-items:center;gap:12rem}
.rn .field .cnt{margin-left:auto;font-size:14rem;color:var(--text2)}
.rn .kr:nth-child(2){padding:0 calc(5% + .3rem)}
`;
function nameBody(L, v) {
  const kb = [
    ['q', 'w', 'e', 'r', 't', 'y', 'u', 'i', 'o', 'p'],
    [...'asdfghjkl'],
    [['⇧', 'fn', 1.4], 'z', 'x', 'c', 'v', 'b', 'n', 'm', [L.I('delete'), 'fn', 1.4]],
    [['123', 'fn', 1.4], ['espaço', 'fn', 6], ['Padrão', 'fn', 1.9], ['Salvar', 'go', 3]],
  ];
  return `<div class="rn"><div class="hd"><span class="tile-ic" style="background:#0A84FF;width:40rem;height:40rem;border-radius:11rem">${L.I('speaker')}</span><div class="col-f grow" style="gap:2rem;min-width:0"><span class="h2">Nome no Spotify</span><span class="sub">Como o console aparece em Dispositivos</span></div>${MARK(L, v)}</div><div class="field"><span>${DEVICE}</span><span class="cur"></span><span class="cnt">13 de 32</span></div>${L.keyboard(kb, [3, 3])}</div>`;
}

// s10k: SELECT on the Spotify screens. The Spotify section sits after Rádio
// and only shows once Spotify is set up (s10a-s10i stay as approved).
const OPTS_CSS = OPT_CSS + `
.sb .spi{width:24rem;height:24rem;display:inline-flex;align-items:center;justify-content:center;flex:none}
.sq .sb .spi{width:28rem;height:28rem}
.oc .note{flex:none;align-items:flex-start;line-height:1.3}
.oc .note svg{flex:none;margin-top:1rem}
`;
function spOptions(L, v) {
  const sec = v === 'a' ? ['Spotify', `<span class="spi">${BRAND.icon(22)}</span>`] : ['Spotify', 'disc-3', '#A2845E'];
  const sections = [...OPT_SECTIONS.slice(0, 5), sec, ...OPT_SECTIONS.slice(5)];
  const rows = [
    ['Nome no Spotify', 'go', DEVICE],
    ['Continuar tocando nos jogos', 'tog', false, 'Desligado: pausa ao abrir um jogo'],
    ['Biblioteca do Spotify', 'go', 'Conectada'],
    ['Renovar agora', 'go'],
    ['Versão do Soloist', 'val', 'vale até 9 mar 2027'],
    ['Esquecer chave e desligar', 'danger'],
  ];
  const foot = `<span class="note">${L.I('gauge')}<span>Pode afetar o desempenho dos jogos: tocando, usa cerca de 73 MB de memória e 8% de um núcleo.</span></span>`;
  return { ...options(L, 5, rows, 1, sections, foot), crumb: 'Spotify' };
}

const GROUP4 = 'Spotify: plano 4 (a = logo oficial, b = ícone neutro)';
const VARIANTS = [['a', '', 'a: logo oficial'], ['b', '-neutro', 'b: ícone neutro']];
const PLAN4 = [];
for (const [v, suf, tag] of VARIANTS) {
  PLAN4.push(
    {
      id: `s30b-spotify-saiba-mais${suf}`, group: GROUP4, name: `Saiba mais (Y em S30a) · ${tag}`, ctl: 'spInfo', hints: ['A', 'B'], css: SP_CSS + MARK_CSS + LIB_CSS + ENTRY_CSS + INFO_CSS,
      view: (L, h) => ({ crumb: 'Início', title: 'Biblioteca', body: offBody(L, v), overlay: L.overlay(infoDialog(L, v), h) }),
    },
    {
      id: `s31f-spotify-termos${suf}`, group: GROUP4, name: `Termos do Spotify (Y em S31a) · ${tag}`, ctl: 'spTerms', hints: ['B'], css: SP_CSS + MARK_CSS + SETUP_CSS + INFO_CSS + TERMS_CSS, noFocus: true,
      view: (L, h) => ({ crumb: 'Biblioteca', title: 'Configurar Spotify', body: reqBody(L, v), overlay: L.overlay(termsDialog(L, v), h) }),
    },
    {
      id: `s32c-spotify-renomear${suf}`, group: GROUP4, name: `Renomear (X em S32a; padrão “ArcherOS (modelo)”) · ${tag}`, ctl: 'spName', hints: ['A', 'X', 'START', 'B'], css: SP_CSS + MARK_CSS + NAME_CSS,
      view: (L) => ({ crumb: 'Spotify', title: 'Renomear', body: nameBody(L, v) }),
    },
    {
      id: `s10k-opcoes-spotify${suf}`, group: GROUP4, name: `Opções › Spotify (SELECT nas telas do Spotify) · ${tag}`, ctl: 'options', hints: ['A', 'LR', 'B'], css: SP_CSS + MARK_CSS + OPTS_CSS,
      view: (L) => spOptions(L, v),
    },
  );
}

module.exports = [
  // ---------- S30 entry ----------
  {
    id: 's30a-spotify-nao-configurado', group: 'Spotify: entrada e configuração', name: 'Aba Spotify na Biblioteca (não configurado)', ctl: 'spOff', hints: ['A', 'Y', 'B'], css: SP_CSS + LIB_CSS + ENTRY_CSS,
    view: (L) => ({ crumb: 'Início', title: 'Biblioteca', body: offBody(L) }),
  },
  // ---------- S31 setup ----------
  {
    id: 's31a-spotify-requisitos', group: 'Spotify: entrada e configuração', name: 'Passo 1: o que é preciso', ctl: 'spSetup', hints: ['A', 'Y', 'B'], css: SP_CSS + SETUP_CSS,
    view: (L) => ({ crumb: 'Biblioteca', title: 'Configurar Spotify', body: reqBody(L) }),
  },
  {
    id: 's31b-spotify-chave-qr', group: 'Spotify: entrada e configuração', name: 'Passo 2: chave pelo celular (QR)', ctl: 'spKeyQr', hints: ['Y', 'A', 'B'], css: SP_CSS + KEY_CSS, noFocus: true,
    view: (L) => ({ crumb: 'Biblioteca', title: 'Configurar Spotify', body: keyQrBody(L) }),
  },
  {
    id: 's31c-spotify-chave-teclado', group: 'Spotify: entrada e configuração', name: 'Passo 2: digitar a chave no console', ctl: 'spKeyKb', hints: ['A', 'X', 'START', 'B'], css: SP_CSS + KB_CSS,
    view: (L) => {
      const rows = [['1', '2', '3', '4', '5', '6', '7', '8', '9', '0'], ['q', 'w', 'e', 'r', 't', 'y', 'u', 'i', 'o', 'p'], ['a', 's', 'd', 'f', 'g', 'h', 'j', 'k', 'l', '-'], [['aA', 'fn', 1.4], 'z', 'x', 'c', 'v', 'b', 'n', 'm', [L.I('delete'), 'fn', 1.4]], [['Limpar', 'fn', 2], ['Salvar', 'go', 2.4]]];
      return { crumb: 'Biblioteca', title: 'Configurar Spotify', body: `${steps(L, 1)}<div class="se"><div class="hd"><span class="tile-ic" style="background:#FF9F0A;width:40rem;height:40rem;border-radius:11rem">${L.I('key-round')}</span><div class="col-f" style="gap:2rem"><span class="h2">Chave do Soloist</span><span class="sub">Copie com calma: letras minúsculas e números</span></div></div><div class="field"><span class="mono">7f3a9c04e1b2</span><span class="cur"></span><span class="cnt">12 caracteres</span></div>${L.keyboard(rows, [2, 3])}</div>` };
    },
  },
  {
    id: 's31d-spotify-baixando', group: 'Spotify: entrada e configuração', name: 'Passo 3: baixando o Soloist do Spotify', ctl: 'progress', hints: ['B'], css: SP_CSS + PROG_CSS, noFocus: true,
    view: (L) => ({
      crumb: 'Biblioteca', title: 'Configurar Spotify',
      body: `${steps(L, 2)}<div class="pg"><div class="row-f"><span class="h1 grow">Baixando do servidor do Spotify</span><span class="pct">64%</span></div>${L.bar(64, 'blue')}<div class="times"><span>Spotify Soloist</span><span>falta pouco</span></div><div class="group">${L.row({ t: 'Chave recebida', ic: 'circle-check', v: '<span class="ok">ok</span>' })}${L.row({ t: 'Baixando o Soloist', ic: 'download', v: '64%' })}${L.row({ t: 'Conferir e instalar', ic: 'shield-check', v: 'a seguir' })}</div><span class="note">${L.I('info')}O ArcherOS não distribui o Soloist: ele vem direto do Spotify.</span></div>`,
    }),
  },
  {
    id: 's31e-spotify-pronto', group: 'Spotify: entrada e configuração', name: 'Passo 4: pronto', ctl: 'spDone', hints: ['A', 'B'], css: SP_CSS + SETUP_CSS,
    view: (L) => ({
      crumb: 'Biblioteca', title: 'Configurar Spotify',
      body: `${steps(L, 3)}<div class="su"><div class="hero"><span class="tile-ic" style="width:64rem;height:64rem;border-radius:50%;background:var(--success);font-size:34rem">${L.I('check')}</span><span class="h1">Tudo pronto</span><span class="sub">O console já aparece no app do Spotify.</span></div><div class="col-f"><div class="group">${L.row({ t: 'Nome no Spotify', ic: 'speaker', v: DEVICE })}${L.row({ t: 'Versão do Soloist', ic: 'badge-check', v: 'vale até 9 mar 2027' })}${L.row({ t: 'Renovação', ic: 'refresh-cw', v: 'automática' })}${L.row({ t: 'Biblioteca do Spotify', ic: 'list-music', v: 'opcional' })}</div><div class="acts"><span class="btn pri focus">Conectar pelo celular${L.I('chevron-right')}</span></div></div></div>`,
    }),
  },
  // ---------- S32 connect + now playing ----------
  {
    id: 's32a-spotify-aguardando', group: 'Spotify: conexão e reprodução', name: 'Escolha o ArcherOS no app do Spotify', ctl: 'spWait', hints: ['Y', 'X', 'B'], css: SP_CSS + NOW_CSS, noFocus: true,
    view: (L) => ({
      crumb: 'Biblioteca', title: 'Spotify',
      body: `<div class="wt"><div class="in"><span class="h1">Escolha o ArcherOS no app do Spotify</span><ol><li><b>1</b><span>Abra o Spotify no celular ou no computador.</span></li><li><b>2</b><span>Toque em Dispositivos, perto do botão de tocar.</span></li><li><b>3</b><span>Escolha <b style="all:unset;font-weight:700;color:var(--text)">${DEVICE}</b>.</span></li></ol><div class="row-f" style="margin-top:4rem"><span class="spin"></span><span class="sub">Aguardando · Wi-Fi Casa</span></div></div><div class="dev glass"><span class="di">${L.I('speaker')}</span><div class="col-f dc"><span class="h2 ell">${DEVICE}</span><span class="sub">Pronto para tocar</span>${SPOT(18)}</div></div></div>`,
    }),
  },
  {
    id: 's32b-spotify-tocando', group: 'Spotify: conexão e reprodução', name: 'Tocando agora (Spotify)', ctl: 'spMusic', hints: ['START', 'L1R1', 'X', 'Y', 'B'], css: SP_CSS + NOW_CSS,
    view: (L) => ({
      crumb: 'Biblioteca', title: '',
      body: `<div class="pl"><div class="art">${L.cover('luz', 236, 236, 'spc')}</div><div class="info"><div class="src">${SPOT(18)}<span class="small">· no ${DEVICE}</span></div><span class="caps ell">Luz · 1982</span><span class="lt ell">Sina</span><span class="sub ell" style="font-size:17rem">Djavan</span><div class="col-f" style="gap:6rem;margin-top:8rem">${L.bar(52)}<div class="times"><span>2:11</span><span>-2:01</span></div></div>${TRANS(L)}<div class="vol">${L.I('volume-2')}${L.bar(70)}</div></div></div>`,
    }),
  },
  // ---------- S33 library (Web API) ----------
  {
    id: 's33a-spotify-playlists', group: 'Spotify: biblioteca', name: 'Playlists e curtidas', ctl: 'spLib', hints: ['A', 'Y', 'X', 'B'], css: SP_CSS + SLIB_CSS, np: true,
    view: (L) => ({
      crumb: 'Início', title: 'Biblioteca', np: ['luz', 'Sina'],
      body: `${tabsSp(L)}<div class="lib"><div class="list fit">${likedRow(L, false)}${PLAYLISTS.map((p, i) => plRow(L, p, i, 0)).join('')}</div><div class="side">${mos(L, PLAYLISTS[0][2], 196)}<div class="col-f" style="gap:3rem;min-width:0"><span class="h2 ell">${PLAYLISTS[0][0]}</span><span class="sub">Playlist · ${PLAYLISTS[0][1]}</span>${SPOT(18)}</div></div></div>`,
    }),
  },
  {
    id: 's33b-spotify-curtidas', group: 'Spotify: biblioteca', name: 'Músicas curtidas aberta', ctl: 'spList', hints: ['A', 'Y', 'X', 'B'], css: SP_CSS + SLIB_CSS,
    view: (L) => ({
      crumb: 'Spotify', title: '',
      body: `<div class="ab"><div class="hero"><span class="like">${L.I('heart')}</span><span class="h1">Músicas curtidas</span><span class="sub">248 músicas</span>${SPOT(18)}<div class="acts"><span class="btn pri">${L.I('play')}Tocar</span><span class="btn round">${L.I('shuffle')}</span></div></div><div class="list fit">${TRACKS.map((t, i) => trRow(L, t, i, 1, i === 0 ? { playing: true, trail: L.eqBars(3) } : {})).join('')}</div></div>`,
    }),
  },
  {
    id: 's33c-spotify-busca', group: 'Spotify: biblioteca', name: 'Buscar no Spotify', ctl: 'spSearch', hints: ['A', 'START', 'X', 'B'], css: SP_CSS + SLIB_CSS,
    view: (L) => {
      const rows = [...L.KB_ALPHA, [['espaço', 'fn', 4], ['Limpar', 'fn', 2], ['Buscar', 'go', 2.4]]];
      const res = [['ceu', 'Malemolência', 'Céu · música'], ['peixe', 'Vagarosa', 'Céu · álbum'], ['luz', 'Céu', 'Artista'], ['anavitoria', 'Varanda Suspensa', 'Céu · música']];
      return {
        crumb: 'Spotify', title: 'Buscar',
        body: `<div class="se"><div class="hd"><div class="field">${L.I('search')}<span>céu</span><span class="cur"></span></div>${SPOT(18)}</div><div class="res fit">${res.map(([k, t, a]) => L.row({ t, s: a, lead: L.cover(k, 36, 36, a === 'Artista' ? 'circle' : 'spc') })).join('')}</div>${L.keyboard(rows, [2, 7])}</div>`,
      };
    },
  },
  {
    id: 's33d-spotify-conectar-biblioteca', group: 'Spotify: biblioteca', name: 'Conectar a biblioteca (opcional)', ctl: 'spLink', hints: ['A', 'B'], css: SP_CSS + SLIB_CSS + QR_CSS,
    view: (L) => ({
      crumb: 'Início', title: 'Biblioteca',
      body: `${tabsSp(L)}<div class="lk">${qr(160, 31)}<div class="in"><span class="h1">Ver playlists e buscar aqui</span><span class="sub">Opcional. Use o Client ID do seu app no developer.spotify.com e entre na sua conta pelo celular.</span><div class="group">${L.row({ t: 'Endereço', ic: 'link', v: '<span class="mono">192.168.3.14:8080</span>' })}${L.row({ t: 'PIN', ic: 'key-round', v: '<span class="mono">305 664</span>', focus: true })}</div><span class="note">${L.I('clock')}O Spotify pede para entrar de novo a cada 6 meses.</span></div></div>`,
    }),
  },
  // ---------- S33e-S33n: the account player (mock-up round of 11/12) ----------
  {
    id: 's33e-spotify-artista', group: 'Spotify: player com a conta (proposta 11/12)', name: 'Página do artista (da busca, de uma música ou de Artistas)', ctl: 'spArtist', hints: ['A', 'Y', 'X', 'B'], css: SP_CSS + SLIB_CSS + SP2_CSS,
    view: (L) => ({
      crumb: 'Spotify', title: '',
      body: `<div class="ab"><div class="hero">${L.cover('ceu', 200, 200, 'spc rd')}<span class="h1 ell">Lua Serena</span><span class="sub">Artista · 9 lançamentos</span>${LOGO()}<div class="acts"><span class="btn pri">${L.I('play')}Tocar</span><span class="btn round">${L.I('shuffle')}</span></div></div><div class="art2"><span class="caps">Músicas</span><div class="list fit">${[['luz', 'Farol do Morro', 'Noite Clara', '3:48'], ['ceu', 'Lua de Papel', 'Noite Clara', '3:27'], ['peixe', 'Maré Mansa', 'Agosto', '4:10'], ['milcoisas', 'Janela Aberta', 'Agosto', '3:02'], ['fatal', 'Último Bonde', 'Bonde', '2:49']].map((t, i) => trRow(L, t, i, 0)).join('')}</div><span class="caps">Álbuns e singles</span><div class="shelf">${[['luz', 'Noite Clara', '2024'], ['peixe', 'Agosto', '2022'], ['fatal', 'Bonde', 'Single'], ['ceu', 'Primeira', '2019']].map(([k, t, y]) => `<div class="card">${L.cover(k, 10, 10, 'spc')}<span class="ct ell">${t}</span><span class="cs ell">${y}</span></div>`).join('')}</div></div></div>`,
    }),
  },
  {
    id: 's33f-spotify-album', group: 'Spotify: player com a conta (proposta 11/12)', name: 'Álbum aberto', ctl: 'spList', hints: ['A', 'Y', 'X', 'B'], css: SP_CSS + SLIB_CSS + SP2_CSS,
    view: (L) => {
      const t = [['Horizonte Baixo', '5:01'], ['Linha d’Água', '3:44'], ['Barco de Papel', '4:18'], ['Neblina', '3:09'], ['Cais Vazio', '4:36'], ['Ressaca', '2:57'], ['Areia Fina', '3:51'], ['Volta', '4:02']];
      return {
        crumb: 'Spotify', title: '',
        body: `<div class="ab"><div class="hero">${L.cover('peixe', 200, 200, 'spc')}<span class="h1 ell">Horizonte Baixo</span><span class="sub ell">Quarteto Aurora</span><span class="small">Álbum · 2023 · 11 músicas, 44 min</span>${LOGO()}<div class="acts"><span class="btn pri">${L.I('play')}Tocar</span><span class="btn round">${L.I('shuffle')}</span></div></div><div class="list fit">${t.map(([n, d], i) => L.row({ t: n, num: i + 1, v: d, focus: i === 2, playing: i === 0, trail: i === 0 ? L.eqBars(3) : '' })).join('')}</div></div>`,
      };
    },
  },
  {
    id: 's33g-spotify-biblioteca-playlists', group: 'Spotify: player com a conta (proposta 11/12)', name: 'Biblioteca: seção Playlists (S33a com as seções L2/R2)', ctl: 'spLib', hints: ['A', 'L2R2', 'Y', 'B'], css: SP_CSS + SLIB_CSS + SP2_CSS, np: true,
    view: (L) => ({
      crumb: 'Início', title: 'Biblioteca', np: ['luz', 'Farol do Morro'],
      body: libSection(L, 0, likedRow(L, false) + PLAYLISTS.map((p, i) => plRow(L, p, i, 0)).join(''), sideCard(mos(L, PLAYLISTS[0][2], 196), PLAYLISTS[0][0], `Playlist · ${PLAYLISTS[0][1]}`)),
    }),
  },
  {
    id: 's33h-spotify-albuns', group: 'Spotify: player com a conta (proposta 11/12)', name: 'Biblioteca: Álbuns salvos', ctl: 'spLib', hints: ['A', 'L2R2', 'Y', 'B'], css: SP_CSS + SLIB_CSS + SP2_CSS, np: true,
    view: (L) => ({
      crumb: 'Início', title: 'Biblioteca', np: ['luz', 'Farol do Morro'],
      body: libSection(L, 1, ALBUMS.map(([k, t, a, y], i) => L.row({ t, s: `${a} · ${y}`, lead: L.cover(k, 40, 40, 'spc'), focus: i === 0, chev: true })).join(''), sideCard(L.cover('peixe', 196, 196, 'spc'), 'Horizonte Baixo', 'Álbum · Quarteto Aurora', '<span class="small">2023 · 11 músicas</span>')),
    }),
  },
  {
    id: 's33i-spotify-artistas', group: 'Spotify: player com a conta (proposta 11/12)', name: 'Biblioteca: Artistas seguidos', ctl: 'spLib', hints: ['A', 'L2R2', 'Y', 'B'], css: SP_CSS + SLIB_CSS + SP2_CSS, np: true,
    view: (L) => ({
      crumb: 'Início', title: 'Biblioteca', np: ['luz', 'Farol do Morro'],
      body: libSection(L, 2, ARTISTS.map(([k, t, n], i) => L.row({ t, s: `Artista · ${n}`, lead: L.cover(k, 40, 40, 'spc rd'), focus: i === 0, chev: true })).join(''), sideCard(L.cover('ceu', 196, 196, 'spc rd'), 'Lua Serena', 'Artista · 9 lançamentos')),
    }),
  },
  {
    id: 's33j-spotify-recentes', group: 'Spotify: player com a conta (proposta 11/12)', name: 'Biblioteca: Tocadas recentemente', ctl: 'spRecent', hints: ['A', 'L2R2', 'Y', 'B'], css: SP_CSS + SLIB_CSS + SP2_CSS, np: true,
    view: (L) => {
      const when = ['agora', 'há 4 min', 'há 9 min', 'há 1 h', 'ontem', 'ontem', 'há 2 dias'];
      return {
        crumb: 'Início', title: 'Biblioteca', np: ['luz', 'Farol do Morro'],
        body: libSection(L, 3, FTRACKS.slice(0, 7).map(([k, t, a], i) => L.row({ t, s: `${a} · ${when[i]}`, lead: L.cover(k, 40, 40, 'spc'), v: FTRACKS[i][3], focus: i === 1, playing: i === 0 })).join(''), sideCard(L.cover('caju', 196, 196, 'spc'), 'Quintal de Domingo', 'Clara Brisa', '<span class="small">Tocada há 4 min</span><span class="small">de Viagem de carro</span>')),
      };
    },
  },
  {
    id: 's33k-spotify-playlist-seguida', group: 'Spotify: player com a conta (proposta 11/12)', name: 'Playlist seguida (de outra pessoa): toca inteira, sem lista de músicas', ctl: 'spList', hints: ['A', 'Y', 'X', 'B'], css: SP_CSS + SLIB_CSS + SP2_CSS,
    view: (L) => ({
      crumb: 'Spotify', title: '',
      body: `<div class="ab"><div class="hero">${L.cover('portas', 200, 200, 'spc')}<span class="h1 ell">Sábado de Manhã</span><span class="sub ell">Playlist de Rádio Aurora</span><span class="small">Para acordar devagar, com café e janela aberta.</span>${LOGO()}<div class="acts"><span class="btn pri focus">${L.I('play')}Tocar</span><span class="btn round">${L.I('shuffle')}</span></div></div><div class="whole"><span class="tile-ic">${L.I('list-music')}</span><span class="h2">Esta playlist toca inteira</span><span class="sub">O Spotify só mostra as músicas das playlists criadas por você. As outras tocam do começo ou em ordem aleatória.</span></div></div>`,
    }),
  },
  {
    id: 's33l-spotify-playlist', group: 'Spotify: player com a conta (proposta 11/12)', name: 'Playlist sua aberta (layout de S33b com a imagem da playlist)', ctl: 'spList', hints: ['A', 'Y', 'X', 'B'], css: SP_CSS + SLIB_CSS + SP2_CSS,
    view: (L) => ({
      crumb: 'Spotify', title: '',
      body: `<div class="ab"><div class="hero">${mos(L, PLAYLISTS[0][2], 200)}<span class="h1 ell">Viagem de carro</span><span class="sub">Sua playlist · 64 músicas</span>${LOGO()}<div class="acts"><span class="btn pri">${L.I('play')}Tocar</span><span class="btn round">${L.I('shuffle')}</span></div></div><div class="list fit">${FTRACKS.map((t, i) => trRow(L, t, i, 1, i === 0 ? { playing: true, trail: L.eqBars(3) } : {})).join('')}</div></div>`,
    }),
  },
  {
    id: 's33m-spotify-conectar-aguardando', group: 'Spotify: player com a conta (proposta 11/12)', name: 'Conectar a conta: Client ID recebido, esperando o login no celular', ctl: 'spLink', hints: ['B'], css: SP_CSS + SLIB_CSS + QR_CSS + SP2_CSS, noFocus: true,
    view: (L) => ({
      crumb: 'Início', title: 'Biblioteca',
      body: `${tabsSp(L)}<div class="lk">${qr(160, 31)}<div class="in"><span class="h1">Conecte sua conta do Spotify</span><span class="sub">Use o Client ID do seu app no developer.spotify.com e entre na sua conta pelo celular.</span><div class="group">${L.row({ t: 'Client ID', ic: 'circle-check', v: '<span class="ok">recebido</span>' })}${L.row({ t: 'Login no Spotify', ic: 'smartphone', v: 'no celular' })}</div><span class="wait"><span class="spin"></span><span>Entre na sua conta do Spotify no celular</span></span><span class="note">${L.I('clock')}O código vale por 10 minutos.</span></div></div>`,
    }),
  },
  {
    id: 's33n-spotify-conectar-sem-rede', group: 'Spotify: player com a conta (proposta 11/12)', name: 'Conectar a conta: sem rede para o celular', ctl: 'spOffline', hints: ['A', 'B'], css: SP_CSS + LIB_CSS + ENTRY_CSS + SP2_CSS,
    view: (L) => ({
      crumb: 'Início', title: 'Biblioteca',
      body: `${tabsSp(L)}<div class="emp"><div class="box"><span class="tile-ic" style="width:56rem;height:56rem;border-radius:50%;background:#FFFFFF1F;color:var(--text2);font-size:28rem">${L.I('wifi-off')}</span><span class="h1">Sem rede para o celular</span><span class="sub">Para entrar na sua conta, o console e o celular precisam estar no mesmo Wi-Fi. Conecte o Wi-Fi e tente de novo.</span>${LOGO()}<span class="btn pri focus">${L.I('refresh-cw')}Tentar de novo</span></div></div>`,
    }),
  },
  // ---------- S34 errors and states ----------
  {
    id: 's34a-spotify-sem-premium', group: 'Spotify: avisos e erros', name: 'Conta sem Premium', ctl: 'spPremium', hints: ['A', 'B'], css: SP_CSS + ERR_CSS,
    view: (L, h) => ({
      crumb: 'Biblioteca', title: 'Configurar Spotify', body: keyQrBody(L, { wait: false }),
      overlay: L.overlay(`<div class="dialog"><span class="dic" style="background:#FF9F0A29;color:#FF9F0A">${L.I('crown')}</span><span class="dt">Precisa do Spotify Premium</span><span class="dd">A conta que criou esta chave não é Premium. Crie a chave com uma conta Premium e envie de novo.</span><div class="btns"><span class="btn">Voltar</span><span class="btn pri focus">Outra chave</span></div></div>`, h),
    }),
  },
  {
    id: 's34b-spotify-chave-invalida', group: 'Spotify: avisos e erros', name: 'Chave não aceita', ctl: 'spBadKey', hints: ['A', 'Y', 'B'], css: SP_CSS + ERR_CSS,
    view: (L, h) => ({
      crumb: 'Biblioteca', title: 'Configurar Spotify', body: keyQrBody(L, { wait: false }),
      overlay: L.overlay(`<div class="dialog"><span class="dic" style="background:#FF453A29;color:#FF453A">${L.I('key-round')}</span><span class="dt">Chave não aceita</span><span class="dd">O Spotify recusou esta chave. Confira se copiou a chave inteira, sem espaços, ou crie uma nova.</span><div class="btns"><span class="btn">Voltar</span><span class="btn pri focus">Enviar de novo</span></div></div>`, h),
    }),
  },
  {
    id: 's34c-spotify-renovando', group: 'Spotify: avisos e erros', name: 'Versão vencida: renovando', ctl: 'progress', hints: ['B'], css: SP_CSS + PROG_CSS, noFocus: true,
    view: (L) => ({
      crumb: 'Biblioteca', title: 'Spotify',
      body: `<div class="pg"><div class="row-f"><span class="tile-ic" style="background:#0A84FF;width:40rem;height:40rem;border-radius:11rem">${L.I('refresh-cw')}</span><span class="h1 grow">Atualizando o Spotify</span><span class="pct">38%</span></div>${L.bar(38, 'blue')}<div class="times"><span>Baixando do servidor do Spotify</span><span>menos de 1 min</span></div><span class="sub">O Spotify exige uma versão nova do Soloist a cada 90 dias. Sua chave e o pareamento continuam salvos.</span><div class="group">${L.row({ t: 'Versão anterior', ic: 'hourglass', v: 'venceu hoje' })}${L.row({ t: 'Nova versão', ic: 'badge-check', v: 'vale até 9 mar 2027' })}</div></div>`,
    }),
  },
  {
    id: 's34d-spotify-sem-rede', group: 'Spotify: avisos e erros', name: 'Sem internet', ctl: 'spOffline', hints: ['A', 'B'], css: SP_CSS + LIB_CSS + ENTRY_CSS,
    view: (L) => ({
      crumb: 'Início', title: 'Biblioteca',
      body: `${tabsSp(L)}<div class="emp"><div class="box"><span class="tile-ic" style="width:56rem;height:56rem;border-radius:50%;background:#FFFFFF1F;color:var(--text2);font-size:28rem">${L.I('wifi-off')}</span><span class="h1">Sem internet</span><span class="sub">O Spotify precisa do Wi-Fi. Quando a rede voltar, o Archer Player reconecta o Spotify sozinho.</span>${SPOT(18)}<span class="btn pri focus">${L.I('refresh-cw')}Tentar de novo</span></div></div>`,
    }),
  },
  {
    id: 's34e-spotify-outro-aparelho', group: 'Spotify: avisos e erros', name: 'Tocando em outro aparelho', ctl: 'spElsewhere', hints: ['A', 'Y', 'B'], css: SP_CSS + NOW_CSS,
    view: (L) => ({
      crumb: 'Biblioteca', title: 'Spotify',
      body: `<div class="pl"><div class="art">${L.cover('caju', 236, 236, 'spc')}</div><div class="info"><div class="src">${SPOT(18)}<span class="small">· no Celular de Ana</span></div><span class="lt ell">Caju</span><span class="sub ell" style="font-size:17rem">Liniker</span><div class="col-f" style="gap:6rem;margin-top:8rem">${L.bar(30)}<div class="times"><span>1:35</span><span>-3:41</span></div></div><div class="row-f" style="margin-top:8rem;gap:8rem"><span class="pill">${L.I('smartphone')}Tocando em outro aparelho</span></div><div class="row-f" style="margin-top:6rem"><span class="btn pri focus">${L.I('speaker')}Tocar aqui</span></div></div></div>`,
    }),
  },
  // ---------- S35 mini-player ----------
  {
    id: 's35-spotify-mini-player', group: 'Spotify: conexão e reprodução', name: 'Mini-Player sobre o jogo (Spotify)', ctl: 'mini', hints: ['A', 'LR', 'L2R2', 'B'], css: SP_CSS + MINI_CSS + `.mc .now .cover.spc{width:120rem !important;height:120rem !important}
.sq .mc .now .cover.spc{width:176rem !important;height:176rem !important}`,
    view: (L, h) => ({
      noTop: true, noFoot: true, bg: GAME_BG, body: '',
      overlay: `<div class="scrim" style="background:#00000040"></div>` + miniCard(L, h, 0, `<div class="mb"><div class="now">${L.cover('luz', 120, 120, 'spc')}${SPOT(18)}<span class="h2 ell">Sina</span><span class="sub ell">Djavan</span>${L.bar(52)}<div class="times"><span>2:11</span><span>-2:01</span></div></div><div class="list fit">${L.row({ t: 'Pausar', ic: 'pause' })}${L.row({ t: 'Volume', ic: 'volume-2', focus: true, trail: `<span class="stepper">${L.I('chevron-left')}<span>70%</span>${L.I('chevron-right')}</span>` })}${L.row({ t: 'Próxima', ic: 'skip-forward' })}${L.row({ t: 'Anterior', ic: 'skip-back' })}${L.row({ t: 'Aleatório', ic: 'shuffle', trail: '<span class="tog on"></span>' })}${L.row({ t: 'Repetir', ic: 'repeat', v: 'Playlist' })}${L.row({ t: 'Rádio', ic: 'radio', chev: true })}${L.row({ t: 'Casa Smart', ic: 'house', chev: true })}${L.row({ t: 'Ocultar', ic: 'eye' })}</div></div>`),
    }),
  },
  // ---------- plan 4, Task 1 (each in variants a and b, side by side) ----------
  ...PLAN4.sort((x, y) => x.id.localeCompare(y.id)),
];
