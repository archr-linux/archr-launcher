// Telas das maquetes do launcher completo (Ellegance). Cada tela devolve o
// HTML de #screen na largura de referência (640) e na altura lógica que a
// tela dá (480 em 640x480, 640 em 720x720). Ícones: Lucide (ISC), o conjunto
// que o tema padrão instala (themes/default/icons/CREDITS).
'use strict';

// ---------- Armazenamento ----------
// O que existe hoje (ref/hoje-armazenamento-*.png) mais o pendrive, que o
// udevil monta em /var/media/<rótulo> e a página ainda não mostra.
function card(t, s, pct, o = {}) {
  const cls = ['row', o.focus && 'focus'].filter(Boolean).join(' ');
  return `<div class="group"><div class="${cls}"><div><div class="t">${t}</div><div class="s">${s}</div></div>${o.v ? `<div class="v">${o.v}</div>` : ''}</div></div>
<div class="meter"><div class="bar"><b style="width:${pct}%"></b></div><div class="p">${pct}% em uso</div></div>`;
}
function row(t, s, right, o = {}) {
  const cls = ['row', o.focus && 'focus', o.dim && 'dim'].filter(Boolean).join(' ');
  return `<div class="${cls}"><div><div class="t">${t}</div>${s ? `<div class="s">${s}</div>` : ''}</div>${right || ''}</div>`;
}
const toggle = (on) => `<div class="toggle${on ? ' on' : ''}"></div>`;

function storage(I, h, o = {}) {
  const focus = o.focus === undefined ? 'usb' : o.focus;
  const cards = [
    card('Cartão do sistema', 'ext4 · 3,4 GB de 15,6 GB', 21, { focus: focus === 'system' }),
    card('Segundo cartão (ROMS)', 'exfat · 41,2 GB de 119 GB', 35, { v: 'Ejetar ›', focus: focus === 'card2' }),
  ];
  if (o.usb !== false) cards.push(card('Pendrive (KINGSTON)', 'vfat · 3,2 GB de 14,9 GB', 21, { v: 'Ejetar ›', focus: focus === 'usb' }));
  // Com a tela mais alta, o resto da página aparece como no console.
  const options = `<div class="sec">Opções</div><div class="group">${row('Montar automaticamente', 'Segundo cartão ao inserir', toggle(true))}${row('Armazenamento unificado', 'Mostra os dois cartões como uma só biblioteca; cada jogo fica no seu cartão', toggle(false))}</div>`;
  const saves = `<div class="sec">Saves e backup</div><div class="group">${row('Sincronizar saves', 'Com o PC ou a nuvem', '<div class="v">Indisponível</div>')}${row('Fazer backup', 'Configurações, saves e temas', '<div class="v">›</div>')}${row('Restaurar backup', 'Nenhum backup encontrado', '<div class="v">›</div>', { dim: true })}</div>`;
  const hints = o.hints === undefined ? [['A', 'Ejetar', true], ['B', 'Voltar']] : o.hints;
  return `<div class="capsule back">‹ Configurações</div><div class="capsule clock">08:16</div><h1>Armazenamento</h1>
<div class="list" style="bottom:52px;overflow:hidden"><div class="sec">Cartões e pendrives</div>${cards.join('')}${options}${saves}</div>
${hintBar(hints)}`;
}
function hintBar(hints, bare) {
  if (!hints.length) return '';
  return `<div class="hints${bare ? ' bare' : ''}">${hints.map(([k, l, lit]) => `<span><span class="key${lit ? ' lit' : ''}">${k}</span>${l}</span>`).join('')}</div>`;
}
function dialog(I, o) {
  const icon = o.icon ? `<div class="ic ${o.tone}">${I(o.icon)}</div>` : '';
  const buttons = o.buttons && o.buttons.length ? `<div class="bts">${o.buttons.map(([l, p]) => `<div class="bt${p ? ' primary' : ''}">${l}</div>`).join('')}</div>` : '';
  return `<div class="scrim"></div><div class="dialog">${icon}<div class="tt">${o.title}</div>${o.body ? `<div class="bd">${o.body}</div>` : ''}${o.extra || ''}${buttons}</div>`;
}

// ---------- menu Start ----------
// Hoje: Recentes, Jogos, Ferramentas e a fileira de atalhos
// (ref/hoje-menu-start-640x480.png). Proposta: Ejetar entra na fileira, antes
// de Suspender, só enquanto há algo removível montado.
function hub(I, o = {}) {
  const row = ['settings', 'download', 'palette', 'puzzle', ...(o.eject ? ['hard-drive-upload'] : []), 'moon', 'rotate-cw', 'power'];
  const step = 65.7, first = 320 - (step * (row.length - 1)) / 2;
  const dots = row.map((n, k) => {
    const focus = o.eject && n === 'hard-drive-upload' && o.focusEject;
    const size = focus ? 58 : 52;
    const cls = ['dot', n === 'power' && 'red', focus && 'focus', n === 'hard-drive-upload' && !focus && 'new'].filter(Boolean).join(' ');
    return `<div class="${cls}" style="left:${Math.round(first + k * step - size / 2)}px">${I(n)}</div>`;
  }).join('');
  const jogosFocus = !o.focusEject;
  const label = o.focusEject ? `Ejetar pendrive<span class="sb">KINGSTON · 16 GB</span>` : `Jogos<span class="sb">7 sistemas · 33 jogos</span>`;
  return `<div class="hub"></div><div class="big">08:16</div><div class="os">ArcherOS</div>
<div class="card" style="left:32px">${I('history')}<div class="n">Recentes</div></div>
<div class="card${jogosFocus ? ' focus' : ''}" style="left:${jogosFocus ? 224 : 229}px">${I('gamepad-2')}<div class="n">Jogos</div></div>
<div class="card" style="left:426px">${I('wrench')}<div class="n">Ferramentas</div></div>
${dots}<div class="label">${label}</div>${o.hints === false ? '' : hintBar([['A', o.focusEject ? 'Ejetar' : 'Abrir', true], ['B', 'Voltar']], true)}`;
}

const SCREENS = [
  {
    id: 'm24-ejetar-armazenamento', name: 'Armazenamento: o pendrive ganha a sua linha com Ejetar, como o segundo cartão já tem',
    draw: (I) => storage(I),
  },
  {
    id: 'm24b-ejetar-pergunta', name: 'Ejetar o pendrive? (A ejeta, B cancela)',
    draw: (I) => storage(I, 0, { hints: [['A', 'Ejetar', true], ['B', 'Cancelar']] }) + dialog(I, {
      icon: 'hard-drive-upload', tone: 'info', title: 'Ejetar o pendrive?',
      body: 'KINGSTON · 16 GB. Os arquivos dele saem de Arquivos e do acesso pelo computador até você ligá-lo de novo.',
      buttons: [['Cancelar'], ['Ejetar', true]],
    }),
  },
  {
    id: 'm24c-ejetar-andamento', name: 'Ejetando: grava o que falta (sync) e desmonta; nenhum botão até acabar',
    draw: (I) => storage(I, 0, { hints: [] }) + dialog(I, {
      icon: 'loader-circle', tone: 'info', title: 'Ejetando o pendrive…',
      body: 'Terminando de gravar. Não tire ainda.',
    }),
  },
  {
    id: 'm24d-ejetar-pronto', name: 'Pronto: a linha some e a faixa diz que pode tirar (como o segundo cartão hoje)',
    draw: (I) => storage(I, 0, { usb: false, focus: 'card2', hints: [['A', 'Ejetar', true], ['B', 'Voltar']] }) +
      `<div class="banner">Pode remover o pendrive KINGSTON.</div>`,
  },
  {
    id: 'm24e-ejetar-em-uso', name: 'Em uso: diz quem está usando; nada é desmontado',
    draw: (I) => storage(I, 0, { hints: [['A', 'OK', true]] }) + dialog(I, {
      icon: 'triangle-alert', tone: 'warn', title: 'O pendrive está em uso',
      body: 'O Archer Player está tocando uma música dele. Pare a música e tente de novo.',
      buttons: [['OK', true]],
    }),
  },
  {
    id: 'm24f-ejetar-start', name: 'Menu Start: Ejetar entra na fileira (antes de Suspender) só com algo removível ligado',
    draw: (I) => hub(I, { eject: true, focusEject: true }),
  },
  {
    id: 'm24g-ejetar-start-escolha', name: 'Menu Start com pendrive e segundo cartão: A pergunta qual ejetar',
    draw: (I) => hub(I, { eject: true, focusEject: true, hints: false }) + dialog(I, {
      icon: 'hard-drive-upload', tone: 'info', title: 'Ejetar o quê?',
      extra: `<div class="pick"><div class="group">${row('Pendrive (KINGSTON)', 'vfat · 16 GB', '<div class="v">›</div>', { focus: true })}${row('Segundo cartão (ROMS)', 'exfat · 128 GB', '<div class="v">›</div>')}</div></div>`,
    }) + hintBar([['A', 'Ejetar', true], ['B', 'Cancelar']]),
  },
  {
    id: 'm24h-ejetar-start-pronto', name: 'Ejetado pelo menu Start: aviso no alto (toast do tema), o ícone sai da fileira',
    draw: (I) => hub(I, { eject: false }) +
      `<div class="toast"><div class="ic ok" style="background:rgba(48,209,88,.2);color:#30D158">${I('circle-check')}</div><div><div class="tt">Pode remover o pendrive</div><div class="sb">KINGSTON</div></div></div>`,
  },
];
module.exports = SCREENS;
