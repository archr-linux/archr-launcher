// S00-S06: splash, first run, notices, tutorial, what's new, home.
'use strict';

const brand = (L, size = 64) => `<div class="brand" style="width:${size}rem;height:${size}rem;border-radius:${Math.round(size * 0.27)}rem;font-size:${Math.round(size * 0.5)}rem">${L.I('audio-lines')}</div>`;
const BRAND_CSS = `.brand{display:flex;align-items:center;justify-content:center;color:#fff;flex:none;background:radial-gradient(80% 80% at 25% 20%,#5EB5FF,transparent 60%),linear-gradient(145deg,#0A84FF,#5E5CE6 55%,#BF5AF2);box-shadow:inset 0 1rem 0 #FFFFFF59,0 12rem 30rem #0A84FF55}
.brand svg{stroke-width:2.2}`;

// ---------- home (S06) ----------
const CARDS = [
  ['Músicas e Vídeos', 'music', '#FF375F', '1.284 faixas · 46 vídeos'],
  ['Arquivos', 'folder', '#30B0C7', '/storage/roms'],
  ['Rádio Online', 'radio', '#FF9F0A', 'Antena 1 · favorita'],
  ['IPTV', 'tv', '#0A84FF', 'TV Cultura ao vivo'],
  ['Notícias e Placar', 'newspaper', '#30D158', '12 novas · 3 jogos'],
  ['Casa Smart', 'house', '#BF5AF2', '6 dispositivos'],
];
function homeGrid(L, focus = 0) {
  return `<div class="hgrid">${CARDS.map(([t, ic, c, s], i) => `<div class="card hc glass lift${i === focus ? ' focus' : ''}"><span class="tile-ic" style="background:${c}">${L.I(ic)}</span><div class="col-f" style="gap:2rem;min-width:0"><span class="ct ell">${t}</span><span class="cs ell">${s}</span></div></div>`).join('')}</div>`;
}
function homeNow(L) {
  return `<div class="hnow glass panel">${L.cover('elis', 56, 56)}<div class="col-f grow" style="gap:3rem"><span class="caps" style="font-size:14rem">Tocando agora</span><span class="h2 ell">Águas de Março</span><span class="sub ell">Elis Regina e Tom Jobim</span>${L.bar(38)}</div></div>`;
}
function homeWeather(L, big) {
  const hours = [['15h', 'cloud-sun', '28°'], ['16h', 'cloud-sun', '27°'], ['17h', 'cloud-rain', '25°'], ['18h', 'cloud-rain', '23°']];
  return `<div class="hw glass panel${big ? ' big' : ''}"><span class="wi">${L.I('cloud-sun')}</span><div class="col-f" style="gap:2rem"><span class="wt">27°</span></div><div class="col-f grow" style="gap:2rem;min-width:0"><span class="h2 ell">Belo Horizonte</span><span class="sub ell">Parcialmente nublado · 29° / 18°</span></div>${big ? `<div class="hours">${hours.map(([h, ic, t]) => `<div class="hr"><span class="small">${h}</span>${L.I(ic)}<span class="ht">${t}</span></div>`).join('')}</div>` : ''}</div>`;
}
const HOME_CSS = `
.hhead{display:flex;gap:14rem;align-items:stretch;flex:none}
.greet{flex:1;min-width:0;display:flex;flex-direction:column;justify-content:center;gap:3rem}
.hnow{width:290rem;flex:none;display:flex;align-items:center;gap:12rem;padding:8rem 14rem 8rem 8rem}
.hnow .bar{margin-top:5rem}
.hgrid{display:grid;grid-template-columns:repeat(3,minmax(0,1fr));grid-template-rows:repeat(2,minmax(0,1fr));gap:12rem;flex:1;min-height:0;margin:10rem 0}
.hc{flex-direction:column;justify-content:space-between;padding:10rem 14rem;border-radius:18rem;min-height:0}
.hnow.grow,.hw.grow{flex:1;width:auto}
.hnow.slim{height:56rem;padding:6rem 14rem 6rem 8rem}
.hnow.slim .cover{width:42rem !important;height:42rem !important;border-radius:9rem}
.hnow.slim .caps{display:none}
.hnow.slim .col-f{display:grid !important;grid-template-columns:auto minmax(0,1fr);column-gap:12rem !important;row-gap:6rem !important;align-items:baseline}
.hnow.slim .bar{grid-column:1 / -1}
.sq .hnow.slim{height:auto}
.hc .tile-ic{width:32rem;height:32rem;border-radius:9rem;font-size:18rem}
.hw{display:flex;align-items:center;gap:12rem;padding:6rem 16rem;flex:none;height:56rem}
.hw .wi{font-size:30rem;color:#FFD60A;display:flex}
.hw .wt{font-size:30rem;font-weight:700;letter-spacing:-.03em}
.hw .hours{display:flex;gap:14rem}
.hw .hr{display:flex;flex-direction:column;align-items:center;gap:2rem;font-size:16rem}
.hw .hr .ht{font-size:15rem;font-weight:600}
.hw.big{height:auto}
.sq .hgrid{grid-template-columns:repeat(2,minmax(0,1fr));grid-template-rows:repeat(3,minmax(0,1fr))}
.sq .hc{flex-direction:row;align-items:center;justify-content:flex-start;gap:12rem}
`;
function homeBody(L, inverted) {
  const greet = `<div class="greet"><span class="caps">Segunda, 8 de dezembro</span><span class="lt">Boa tarde</span><span class="sub ell">Tarde nublada: que tal um samba?</span></div>`;
  if (!inverted) return `<div class="hhead">${greet}${homeNow(L)}</div>${homeGrid(L)}${homeWeather(L, false)}`;
  return `<div class="hhead">${homeWeather(L, true).replace('hw glass', 'hw glass grow')}</div>${homeGrid(L)}<div class="hhead">${homeNow(L).replace('hnow glass panel', 'hnow glass panel grow slim').replace("L.cover('elis', 56, 56)", '')}</div>`;
}

// ---------- notices (S03) over the home ----------
function notice(L, h, { icon, color, title, text, cancel = 'Voltar', ok, okCls = 'pri', extra = '' }) {
  const dlg = `<div class="dialog"><span class="dic" style="background:${color}29;color:${color}">${L.I(icon)}</span><span class="dt">${title}</span><span class="dd">${text}</span>${extra}<div class="btns"><span class="btn">${cancel}</span><span class="btn ${okCls} focus">${ok}</span></div></div>`;
  return { title: 'Arch Player', body: homeBody(L, false), bg: '', overlay: L.overlay(dlg, h) };
}

module.exports = [
  {
    id: 's00-splash', group: 'Abertura e primeira execução', name: 'Abertura', ctl: 'splash', hints: [], noFocus: true,
    css: BRAND_CSS + `.sp{flex:1;display:flex;flex-direction:column;align-items:center;justify-content:center;gap:14rem}
.sp .nm{font-size:32rem;font-weight:700;letter-spacing:-.025em}
.sp .prog{width:280rem;display:flex;flex-direction:column;gap:8rem;align-items:center;margin-top:10rem}
.sp .prog .bar{width:100%}
.chips{display:flex;gap:8rem;flex-wrap:wrap;justify-content:center;margin-top:6rem}
.chips .pill{height:28rem;padding:0 12rem;font-size:14rem}
.chips .pill.lit{background:#0A84FF33;color:#8FC7FF}`,
    view: (L) => ({
      noTop: true, noFoot: true,
      bg: `<div class="wash bleed" style="background:radial-gradient(35% 35% at 50% 40%,#0A84FF55,transparent 70%),radial-gradient(30% 30% at 60% 60%,#BF5AF244,transparent 70%)"></div>`,
      body: `<div class="sp">${brand(L, 88)}<span class="nm">Arch Player</span><span class="pill">1.0.0</span><div class="prog">${L.bar(62, 'blue')}<span class="sub">Preparando rádios e IPTV</span></div><div class="chips"><span class="pill lit">${L.I('check')}Biblioteca</span><span class="pill lit">${L.I('check')}Rádio</span><span class="pill">IPTV</span><span class="pill">Placar</span></div></div>`,
    }),
  },
  {
    id: 's01-boas-vindas', group: 'Abertura e primeira execução', name: 'Boas-vindas', ctl: 'welcome', hints: ['A', 'Y', 'UD'],
    css: BRAND_CSS + `.wl{flex:1;display:flex;flex-direction:column;justify-content:center;gap:16rem;max-width:520rem;width:100%;margin:0 auto}
.wl .hd{display:flex;align-items:center;gap:16rem}
.wl .group{display:flex;flex-direction:column;gap:2rem}`,
    view: (L) => ({
      body: `<div class="wl"><div class="hd">${brand(L, 64)}<div class="col-f" style="gap:4rem"><span class="lt">Boas-vindas</span><span class="sub">Música, vídeo, rádio e TV no seu console.</span></div></div>
<div class="group">${L.row({ t: 'Idioma', ic: 'languages', icBg: '#5E5CE6', v: 'Português (Brasil)', chev: true, focus: true })}${L.row({ t: 'Tema', ic: 'palette', icBg: '#BF5AF2', v: 'Ellegance', chev: true })}</div>
<div class="row-f" style="gap:10rem"><span class="btn pri">Começar</span><span class="btn">Termos de uso</span></div></div>`,
    }),
  },
  {
    id: 's02-termos', group: 'Abertura e primeira execução', name: 'Termos de uso (página 2 de 5)', ctl: 'terms', hints: ['LR', 'B'], noFocus: true,
    css: `.tm{flex:1;display:flex;flex-direction:column;gap:10rem;min-height:0;padding:16rem 20rem;border-radius:22rem;margin-bottom:4rem}
.tm p{font-size:16rem;line-height:1.42;color:#EBEBF5D9}
.pg{display:flex;align-items:center;justify-content:center;gap:6rem;flex:none;margin-top:auto}
.pg i{width:7rem;height:7rem;border-radius:4rem;background:#FFFFFF40}.pg i.on{width:20rem;background:var(--text)}
.sq .tm p{font-size:17rem}`,
    view: (L) => ({
      crumb: 'Opções', title: 'Termos de uso',
      body: `<div class="tm glass"><div class="row-f"><span class="caps">Página 2 de 5</span></div><span class="h1">Transparência: IPTV e Rádio</span>
<p>O Arch Player não hospeda canais nem rádios. Ele toca endereços públicos: os canais abertos que as próprias emissoras publicam, listas públicas como a iptv-org e o diretório Radio Browser.</p>
<p>Listas e endereços que você adicionar ficam só no seu console e são de sua responsabilidade.</p>
<p>Canais e rádios podem sair do ar ou mudar de endereço sem aviso. A lista embutida é revista a cada versão do Arch R.</p>
<div class="pg"><i></i><i class="on"></i><i></i><i></i><i></i></div></div>`,
    }),
  },
  {
    id: 's03a-aviso-radio', group: 'Avisos e consentimento', name: 'Aviso de transparência: Rádio', ctl: 'notice', hints: ['A', 'Y', 'B'], css: HOME_CSS,
    view: (L, h) => notice(L, h, { icon: 'radio', color: '#FF9F0A', title: 'Rádio Online', text: 'As estações vêm do diretório público Radio Browser. O Arch Player não hospeda nem controla as transmissões.', ok: 'Aceitar' }),
  },
  {
    id: 's03b-aviso-iptv', group: 'Avisos e consentimento', name: 'Aviso de transparência: IPTV', ctl: 'notice', hints: ['A', 'Y', 'B'], css: HOME_CSS,
    view: (L, h) => notice(L, h, { icon: 'tv', color: '#0A84FF', title: 'IPTV', text: 'Canais abertos publicados pelas emissoras e listas públicas. Listas que você adicionar são de sua responsabilidade.', ok: 'Aceitar' }),
  },
  {
    id: 's03c-consentimento-18', group: 'Avisos e consentimento', name: 'Desbloquear seção +18 (consentimento)', ctl: 'notice18', hints: ['A', 'Y', 'B'], css: HOME_CSS,
    view: (L, h) => notice(L, h, { icon: 'lock', color: '#FF453A', title: 'Seção +18', text: 'Conteúdo adulto de serviços externos. Fica oculto até você declarar que tem 18 anos ou mais.', ok: 'Continuar' }),
  },
  {
    id: 's03d-confirmar-idade', group: 'Avisos e consentimento', name: 'Declaração de idade 18+', ctl: 'age', hints: ['A', 'LR', 'B'], css: HOME_CSS + `.dialog .group{padding:2rem}`,
    view: (L, h) => notice(L, h, {
      icon: 'shield-check', color: '#FF9F0A', title: 'Confirme sua idade', text: 'Você declara ter 18 anos ou mais.',
      extra: `<div class="group">${L.row({ t: 'Tenho 18 anos ou mais', trail: '<span class="tog on"></span>' })}${L.row({ t: 'Pedir PIN ao abrir', trail: '<span class="tog"></span>' })}</div>`, ok: 'Confirmar',
    }),
  },
  {
    id: 's03e-miniplayer-ativar', group: 'Avisos e consentimento', name: 'Ativar Mini-Player no sistema', ctl: 'minip', hints: ['A', 'B'], css: HOME_CSS,
    view: (L, h) => notice(L, h, { icon: 'gamepad-2', color: '#30D158', title: 'Mini-Player nos jogos', text: 'L3 + R3 abre o Mini-Player em qualquer tela, inclusive durante o jogo.', ok: 'Ativar' }),
  },
  {
    id: 's03f-miniplayer-remover', group: 'Avisos e consentimento', name: 'Desativar Mini-Player no sistema', ctl: 'minipOff', hints: ['A', 'B'], css: HOME_CSS,
    view: (L, h) => notice(L, h, { icon: 'gamepad-2', color: '#FF453A', title: 'Desativar o Mini-Player?', text: 'L3 + R3 deixa de abrir o Mini-Player sobre os jogos.', ok: 'Desativar', okCls: 'red' }),
  },
  {
    id: 's04-comandos', group: 'Abertura e primeira execução', name: 'Tutorial de comandos', ctl: 'tutorial', hints: ['A'],
    css: `.tut{display:grid;grid-template-columns:1fr 1fr;gap:6rem 12rem;align-content:start;margin-top:4rem}
.tut .r{min-height:52rem;background:#FFFFFF0D;border:1rem solid #FFFFFF14}
.tut .gl{width:64rem;display:flex;justify-content:center;gap:3rem;flex:none}
.sq .tut{grid-template-columns:1fr;gap:6rem}`,
    view: (L) => {
      const rows = [['DPAD', 'Navegar e ajustar'], ['A', 'Confirmar e tocar'], ['B', 'Voltar'], ['X', 'Favoritar e fila'], ['Y', 'Atualizar e letras'], ['L1R1', 'Abas e faixas'], ['START', 'Tocar e pausar'], ['SELECT', 'Opções'], ['L3R3', 'Mini-Player']];
      return {
        title: 'Comandos',
        body: `<div class="tut">${rows.map(([b, t], i) => `<div class="r${i === 0 ? ' focus' : ''}"><span class="gl">${L.glyph(b)}</span><span class="t ell">${t}</span></div>`).join('')}</div>`,
      };
    },
  },
  {
    id: 's05-novidades', group: 'Abertura e primeira execução', name: 'Novidades da versão', ctl: 'news_ver', hints: ['A', 'UD'],
    css: BRAND_CSS + `.nv{flex:1;display:flex;flex-direction:column;gap:12rem;min-height:0}
.nv .hd{display:flex;align-items:center;gap:14rem;flex:none}
.nv .list{flex:1}
.nv .r{background:#FFFFFF0D}`,
    view: (L) => {
      const items = [['library', '#FF375F', 'Artistas, álbuns e capas de todo formato'], ['mic-vocal', '#BF5AF2', 'Letras sincronizadas'], ['audio-lines', '#0A84FF', 'Visualizadores que seguem o som'], ['tv', '#30B0C7', 'IPTV com guia de programação'], ['gamepad-2', '#30D158', 'Mini-Player com L3 + R3'], ['palette', '#FF9F0A', 'Tema e idioma do sistema']];
      return {
        title: 'Novidades',
        body: `<div class="nv"><div class="hd">${brand(L, 48)}<div class="col-f" style="gap:2rem"><span class="h1">Arch Player 1.0.0</span><span class="sub">8 de dezembro de 2026</span></div></div><div class="list fit">${items.map(([ic, c, t], i) => L.row({ t, ic, icBg: c, focus: i === 0 })).join('')}</div></div>`,
      };
    },
  },
  {
    id: 's06a-inicio', group: 'Início', name: 'Início (clima embaixo)', ctl: 'home', hints: ['A', 'X', 'Y', 'L1R1'], css: HOME_CSS,
    view: (L) => ({ title: 'Arch Player', body: homeBody(L, false) }),
  },
  {
    id: 's06b-inicio-invertido', group: 'Início', name: 'Início (layout invertido)', ctl: 'home', hints: ['A', 'X', 'Y', 'L1R1'], css: HOME_CSS,
    view: (L) => ({ title: 'Arch Player', body: homeBody(L, true) }),
  },
];
module.exports.homeBody = homeBody;
module.exports.HOME_CSS = HOME_CSS;
