// Telas das maquetes do launcher mínimo. Cada tela desenha na grade lógica
// (g.w x g.h) com os componentes de lib.js. Nomes de jogos: homebrew de
// Game Boy / Game Boy Color, só como texto de exemplo.
'use strict';
(function () {
  const SYSTEMS = [
    { t: 'Continuar: Tobu Tobu Girl Deluxe', r: 'GBC', info: ['Continuar de onde parou', 'Game Boy Color · salvo há 2 h', 'Slot automático'] },
    { sec: 'Coleções' },
    { t: 'Favoritos', r: '12' },
    { t: 'Recentes', r: '8' },
    { sec: 'Sistemas' },
    { t: 'Game Boy', r: '54' },
    { t: 'Game Boy Color', r: '31', info: ['Nintendo · 1998', '31 jogos · 4 favoritos', 'Último: Tobu Tobu Girl Deluxe', 'Jogado há 2 dias'] },
    { t: 'Game Boy Advance', r: '120' },
    { t: 'NES', r: '88' },
    { t: 'Super Nintendo', r: '140' },
    { t: 'Mega Drive', r: '77' },
    { t: 'PlayStation', r: '23' },
    { t: 'Nintendo 64', r: '15' },
    { t: 'PSP', r: '9' },
    { t: 'Ports', r: '40' },
    { t: 'Ferramentas', r: '6' },
    { sec: 'Apps' },
    { t: 'Arquivos', r: 'app' },
    { t: 'Archer Player', r: 'app' },
    { t: 'Moonlight', r: 'app' },
    { t: 'Itch.io', r: 'app' },
    { t: 'Módulos', r: '2' },
  ];
  const GAMES = [
    { folder: true, t: 'Hacks', r: '3' },
    { t: 'Black Castle' },
    { t: 'Cavern' },
    { t: 'Dangan GB' },
    { t: 'Deadeus', star: true },
    { t: 'Gelatinous: Humanity Lost' },
    { t: 'Into the Blue' },
    { t: 'Libbet and the Magic Floor', star: true },
    { t: 'µCity' },
    { t: 'Petris' },
    { t: 'Quartet' },
    { t: 'Sheep It Up!' },
    { t: 'Shock Lobster' },
    { t: 'Super JetPak DX' },
    { t: 'Tobu Tobu Girl Deluxe', star: true },
    { t: 'Tuff' },
  ];
  const TOBU = GAMES.findIndex((x) => x.t.startsWith('Tobu'));

  // Corpo comum: lista à esquerda e, com 320 lógicos ou mais, painel de texto
  // à direita separado por uma linha; abaixo de 320, uma linha de informação.
  function withPanel(g, UI, rows, sel, panel, o = {}) {
    const top = 18, bottom = g.h - 17;
    if (g.wide) {
      const split = Math.round(g.w * (o.ratio || 0.6));
      UI.list(g, rows, { top, bottom, sel, x1: split });
      g.vl(split, 16, bottom - 16, 3);
      let y = top + 2;
      for (const [i, l] of panel.entries()) {
        const lines = g.wrap(l, g.w - split - 14, i === 0 ? 12 : 10);
        for (const ln of lines) {
          if (y + 16 > bottom) break;
          g.text(split + 8, y, ln, { f: i === 0 ? 12 : 10, c: i === 0 ? 3 : 2 });
          y += i === 0 ? 17 : 13;
        }
        if (i === 0) { g.hl(split + 8, y, g.w - split - 16, 1); y += 4; }
      }
    } else {
      UI.list(g, rows, { top, bottom: bottom - 15, sel });
      g.dots(0, bottom - 15, g.w, 2);
      g.text(4, bottom - 14, panel.slice(1, 3).join(' · '), { c: 2, max: g.w - 8 });
    }
  }

  function systems(g, UI, sel = 6) {
    UI.status(g, 'ArcherOS');
    const s = SYSTEMS[sel];
    withPanel(g, UI, SYSTEMS, sel, [s.t.toUpperCase(), ...(s.info || [s.r + ' jogos'])]);
    UI.footer(g, [['A', 'Abrir'], ['Y', 'Menu'], ['START', 'Opções']]);
  }
  function games(g, UI, sel = TOBU) {
    UI.status(g, 'Game Boy Color');
    withPanel(g, UI, GAMES, sel, ['Tobu Tobu Girl Deluxe', 'Plataforma · 1 jogador', '2020 · Tangram Games', `${sel} de ${GAMES.length - 1}`, 'Jogado há 2 dias', 'Saves: 3 · Conquistas 12/30']);
    UI.footer(g, [['A', 'Jogar'], ['B', 'Voltar'], ['X', 'Favorito'], ['Y', 'Menu']]);
  }


  // Prateleira (Douglas, 28/12): os jogos em cartões só de texto, em 3
  // colunas (2 abaixo de 320 lógicos); o selecionado cheio no tom 3.
  function shelf(g, UI, ICON, items, sel, title, info) {
    UI.status(g, title);
    const top = 19, bottom = g.h - 17;
    const cols = g.w >= 320 ? 3 : 2, gap = 4, ch = 34;
    const cw = Math.floor((g.w - 8 - gap * (cols - 1)) / cols);
    const fit = Math.max(1, Math.floor((bottom - top - 15 + gap) / (ch + gap)));
    const lines = Math.ceil(items.length / cols);
    const first = Math.max(0, Math.min(Math.floor(sel / cols) - Math.floor(fit / 2), lines - fit));
    for (let i = first * cols; i < Math.min(items.length, (first + fit) * cols); i++) {
      const r = Math.floor(i / cols) - first, c = i % cols;
      const x = 4 + c * (cw + gap), y = top + r * (ch + gap);
      const it = items[i], on = i === sel, tone = on ? 0 : 3;
      if (on) g.fill(x, y, cw, ch, 3); else g.rect(x, y, cw, ch, 3);
      let lx = x + 4;
      if (it.folder) { ICON.folder(g, lx, y + 7, tone); lx += 13; }
      const words = g.wrap(it.t, x + cw - 4 - lx);
      const two = words.length > 2 ? [words[0], words.slice(1).join(' ')] : words;
      two.forEach((l, k) => g.text(lx, y + 3 + k * 13, l, { c: tone, max: x + cw - 4 - lx - (k === 1 && it.star ? 10 : 0) }));
      if (it.star) g.text(x + cw - 4, y + ch - 14, '★', { align: 'right', c: on ? 0 : 2 });
    }
    g.dots(0, bottom - 15, g.w, 2);
    g.text(4, bottom - 14, info, { c: 2, max: g.w - 8 });
    UI.footer(g, [['A', 'Jogar'], ['B', 'Voltar'], ['X', 'Favorito'], ['Y', 'Menu']]);
  }

  const SCREENS = [
    {
      id: 'm00-inicio', group: 'Início', name: 'Abertura (primeiro quadro, sem animação)',
      draw(g, UI) {
        const cx = Math.floor(g.w / 2), cy = Math.floor(g.h / 2);
        g.rect(cx - 70, cy - 26, 140, 46, 3);
        g.rect(cx - 68, cy - 24, 136, 42, 3);
        g.text(cx, cy - 18, 'ArcherOS', { f: 12, align: 'center' });
        g.text(cx, cy - 1, 'Clássico', { align: 'center', c: 2 });
        g.text(cx, g.h - 18, 'lendo a biblioteca…', { align: 'center', c: 2 });
        UI.bar(g, cx - 50, g.h - 30, 100, 40);
      },
    },
    { id: 'm01-sistemas', group: 'Início', name: 'Sistemas (tela inicial)', draw: (g, UI) => systems(g, UI) },
    { id: 'm01b-continuar', group: 'Início', name: 'Sistemas com foco em Continuar', draw: (g, UI) => systems(g, UI, 0) },
    { id: 'm02-jogos', group: 'Jogos', name: 'Lista de jogos de um sistema', draw: (g, UI) => games(g, UI) },
    { id: 'm02b-prateleira', group: 'Jogos', name: 'Jogos em prateleira (cartões de texto)', draw: (g, UI, ICON) => shelf(g, UI, ICON, GAMES, TOBU, 'Game Boy Color', `${TOBU} de ${GAMES.length - 1} · Plataforma · 2020`) },
    {
      id: 'm03-menu-y', group: 'Jogos', name: 'Menu do jogo (Y)',
      draw(g, UI) {
        games(g, UI);
        g.layer();
        const w = Math.min(g.w - 12, 230), x = g.w - w - 6, top = 20, h = g.h - 20 - 19;
        g.box(x, top, w, h, 'TOBU TOBU GIRL DELUXE');
        const rows = [
          { t: 'Jogar' }, { t: 'Favorito', toggle: true }, { t: 'Detalhes' },
          { t: 'Saves', r: '3 · há 2 d' }, { t: 'Screenshots', r: '5' }, { t: 'Conquistas', r: '12/30' },
          { t: 'Núcleo', value: 'Gambatte' }, { t: 'Netplay' }, { t: 'MangoHud', value: 'Como no sistema' },
          { t: 'Restaurar ajustes deste jogo' },
          { sec: 'Lista' }, { t: 'Buscar na lista' }, { t: 'Mostrar pastas', toggle: false }, { t: 'Favoritos primeiro', toggle: true },
          { t: 'Apagar jogo' },
          { sec: 'Console' }, { t: 'Suspender' }, { t: 'Reiniciar' }, { t: 'Desligar' },
        ];
        UI.list(g, rows, { top: top + 8, bottom: top + h - 6, sel: 6, x0: x + 4, x1: x + w - 4 });
      },
    },
    {
      id: 'm04-detalhes', group: 'Jogos', name: 'Detalhes do jogo (só texto)',
      draw(g, UI) {
        UI.status(g, 'Detalhes');
        let y = 19;
        g.text(6, y, 'Tobu Tobu Girl Deluxe', { f: 12, max: g.w - 12 }); y += 17;
        g.text(6, y, 'Game Boy Color · jogado há 2 dias · 3 h 12 min', { c: 2, max: g.w - 12 }); y += 15;
        g.hl(6, y, g.w - 12, 1); y += 3;
        const facts = [['Gênero', 'Plataforma'], ['Jogadores', '1'], ['Lançamento', '2020'], ['Desenvolvedora', 'Tangram Games'], ['Nota', '9,1']];
        if (g.wide) {
          const half = Math.ceil(facts.length / 2), cw = Math.floor((g.w - 12) / 2);
          UI.facts(g, 6, y, cw - 6, facts.slice(0, half));
          UI.facts(g, 6 + cw, y, cw - 6, facts.slice(half));
          y += half * 14;
        } else y = UI.facts(g, 6, y, g.w - 12, facts.slice(0, 3));
        g.hl(6, y + 1, g.w - 12, 1); y += 4;
        const desc = 'Tobu Tobu Girl é um jogo de plataforma vertical: ajude Tobu a subir pelos céus, pulando em inimigos e evitando cair, até encontrar o gato fujão no topo. A versão Deluxe traz cores, novos modos e músicas.';
        const bottom = g.h - 17 - 20;
        const lines = g.wrap(desc, g.w - 20);
        for (const l of lines) { if (y + 14 > bottom) break; g.text(6, y, l); y += 13; }
        const prog = ['Saves: 3 · último há 2 h', 'Conquistas: 12 de 30', 'Screenshots: 5'];
        if (y + 8 + prog.length * 13 <= bottom) {
          g.hl(6, y + 3, g.w - 12, 1); y += 7;
          for (const l of prog) { g.text(6, y, l, { c: 2 }); y += 13; }
        } else g.text(g.w - 6, bottom - 13, '▼', { align: 'right', c: 2 });
        UI.buttons(g, 6, g.h - 17 - 17, [['A', 'Jogar'], ['X', 'Favorito'], ['R', 'Coletar']], 0);
        UI.footer(g, [['B', 'Voltar'], ['↑↓', 'Rolar texto']]);
      },
    },
    {
      id: 'm05-busca', group: 'Jogos', name: 'Busca com teclado',
      draw(g, UI) {
        UI.status(g, 'Game Boy Color / Buscar');
        g.rect(6, 20, g.w - 12, 16, 3);
        const tw = g.text(10, 21, 'TOBU');
        g.fill(11 + tw, 23, 2, 11, 3);
        g.text(g.w - 10, 21, '1 de 31', { align: 'right', c: 2 });
        UI.list(g, [{ t: 'Tobu Tobu Girl Deluxe', star: true }], { top: 40, bottom: 54, sel: -1 });
        g.hl(0, 56, g.w, 1);
        const rows = ['1234567890', 'QWERTYUIOP', 'ASDFGHJKL-', 'ZXCVBNM.,!'];
        const kw = Math.floor((g.w - 12) / 10), kh = Math.max(13, Math.min(18, Math.floor((g.h - 60 - 19) / 5)));
        const x0 = Math.floor((g.w - kw * 10) / 2), y0 = 60;
        rows.forEach((row, r) => [...row].forEach((ch, c) => {
          const x = x0 + c * kw, y = y0 + r * kh, sel = r === 1 && c === 4;
          if (sel) g.fill(x + 1, y + 1, kw - 2, kh - 2, 3); else g.rect(x + 1, y + 1, kw - 2, kh - 2, 2);
          g.cap(x + kw / 2, y + kh / 2, ch, { c: sel ? 0 : 3 });
        }));
        const y = y0 + 4 * kh;
        const keys = [['Espaço', 4], ['Apagar', 3], ['OK', 3]];
        let x = x0;
        for (const [k, n] of keys) { g.rect(x + 1, y + 1, kw * n - 2, kh - 2, 2); g.cap(x + kw * n / 2, y + kh / 2, k); x += kw * n; }
        UI.footer(g, [['A', 'Digitar'], ['B', 'Apagar'], ['START', 'Ir à lista']]);
      },
    },
    {
      id: 'm06-configuracoes', group: 'Configurações', name: 'Configurações (raiz)',
      draw(g, UI) {
        UI.status(g, 'Configurações');
        const rows = [
          { t: 'Rede' }, { t: 'Som e tela' }, { t: 'Controles' }, { t: 'Jogos' }, { t: 'Biblioteca' }, { t: 'Conquistas' },
          { t: 'Bateria e energia' }, { t: 'Desempenho' }, { t: 'Armazenamento' }, { t: 'Região e idioma' }, { t: 'Sistema' },
        ];
        withPanel(g, UI, rows, 0, ['REDE', 'Wi-Fi, Bluetooth, acesso pelo computador e cabo USB.', 'Wi-Fi: Casa-5G', 'Bluetooth: desligado'], { ratio: 0.5 });
        UI.footer(g, [['A', 'Abrir'], ['B', 'Voltar']]);
      },
    },
    {
      id: 'm07-wifi', group: 'Configurações', name: 'Rede › Wi-Fi',
      draw(g, UI) {
        UI.status(g, 'Rede / Wi-Fi');
        const rows = [
          { t: 'Wi-Fi', toggle: true },
          { sec: 'Conectada' },
          { t: 'Casa-5G', r: '192.168.3.22', bars: 4, lock: true },
          { sec: 'Redes por perto' },
          { t: 'Vizinho_2G', bars: 3, lock: true },
          { t: 'Café da esquina', bars: 2 },
          { t: 'NET_VIRTUA_88', bars: 2, lock: true },
          { t: 'Escritório', bars: 1, lock: true },
          { t: 'Rede oculta…' },
          { t: 'Procurar de novo' },
        ];
        UI.list(g, rows, { top: 18, bottom: g.h - 17, sel: 4 });
        UI.footer(g, [['A', 'Conectar'], ['B', 'Voltar'], ['Y', 'Esquecer']]);
      },
    },
    {
      id: 'm07b-senha', group: 'Configurações', name: 'Wi-Fi: senha (teclado)',
      draw(g, UI) {
        UI.status(g, 'Wi-Fi / Vizinho_2G');
        g.text(6, 19, 'Senha', { c: 2 });
        g.rect(6, 33, g.w - 12, 16, 3);
        const tw = g.text(10, 34, '••••••••');
        g.fill(11 + tw, 36, 2, 11, 3);
        const rows = ['1234567890', 'qwertyuiop', 'asdfghjkl@', 'zxcvbnm.-_'];
        const kw = Math.floor((g.w - 12) / 10), kh = Math.max(13, Math.min(18, Math.floor((g.h - 54 - 19) / 5)));
        const x0 = Math.floor((g.w - kw * 10) / 2), y0 = 54;
        rows.forEach((row, r) => [...row].forEach((ch, c) => {
          const x = x0 + c * kw, y = y0 + r * kh, sel = r === 2 && c === 3;
          if (sel) g.fill(x + 1, y + 1, kw - 2, kh - 2, 3); else g.rect(x + 1, y + 1, kw - 2, kh - 2, 2);
          g.cap(x + kw / 2, y + kh / 2, ch, { c: sel ? 0 : 3 });
        }));
        const y = y0 + 4 * kh;
        let x = x0;
        for (const [k, n] of [['⇧', 2], ['Espaço', 4], ['Apagar', 2], ['OK', 2]]) { g.rect(x + 1, y + 1, kw * n - 2, kh - 2, 2); g.cap(x + kw * n / 2, y + kh / 2, k); x += kw * n; }
        UI.footer(g, [['A', 'Digitar'], ['B', 'Apagar'], ['X', 'Mostrar'], ['START', 'OK']]);
      },
    },
    {
      id: 'm08-modulos', group: 'Módulos e apps', name: 'Sistema › Módulos',
      draw(g, UI) {
        UI.status(g, 'Sistema / Módulos');
        const rows = [
          { t: 'Desempenho', r: '0.3.0 · ligado' },
          { t: 'Itch.io', r: '0.3.1 · app' },
          { t: 'Arquivos', r: 'sistema' },
          { t: 'Bateria detalhada', r: 'desligado', dim: true },
          { sec: 'Loja' },
          { t: 'Loja de módulos', r: '2 novidades' },
        ];
        withPanel(g, UI, rows, 1, ['ITCH.IO', 'Versão 0.3.1 · Loja · revisado', 'Tem telas próprias. Instala jogos em: Ports, Game Boy.', 'Rede: sim'], { ratio: 0.55 });
        UI.footer(g, [['A', 'Abrir'], ['B', 'Voltar'], ['Y', 'Detalhes']]);
      },
    },
    {
      id: 'm08b-app', group: 'Módulos e apps', name: 'App de módulo (API 4) em texto',
      draw(g, UI) {
        UI.status(g, 'Itch.io / Grátis');
        // chips viram abas de texto
        let x = 6;
        for (const [i, c] of ['Grátis', 'Populares', 'Novos', 'Minha conta'].entries()) {
          const w = g.measure(c) + 8;
          if (x + w > g.w - 6) break;
          if (i === 0) { g.fill(x, 18, w, 14, 3); g.text(x + 4, 18, c, { c: 0 }); } else g.text(x + 4, 18, c, { c: 2 });
          x += w + 2;
        }
        g.hl(0, 33, g.w, 1);
        const rows = [
          { t: 'Pixel Pilgrim', r: 'GRÁTIS' }, { t: 'Moonlit Garden', r: 'GRÁTIS' }, { t: 'Box Runner DX', r: 'INSTALADO' },
          { t: 'Tiny Dungeon 2', r: 'GRÁTIS' }, { t: 'Neon Snake', r: 'GRÁTIS' }, { t: 'Frog Hop', r: 'GRÁTIS' },
          { t: 'Retro Racer', r: 'GRÁTIS' }, { t: 'Starfall', r: 'GRÁTIS' }, { t: 'Sokoban Plus', r: 'GRÁTIS' },
          { t: 'Carregar mais…', dim: true },
        ];
        if (g.wide) {
          const split = Math.round(g.w * 0.6);
          UI.list(g, rows, { top: 36, bottom: g.h - 17, sel: 0, x1: split });
          g.vl(split, 34, g.h - 17 - 34, 3);
          g.text(split + 8, 38, 'PIXEL PILGRIM', { f: 12, max: g.w - split - 14 });
          g.hl(split + 8, 55, g.w - split - 16, 1);
          ['Mega Drive · 2,1 MB', 'por pixelpilgrim', 'Grátis', 'A abre o detalhe:', 'Instalar, Jogar'].forEach((l, i) => g.text(split + 8, 59 + i * 13, l, { c: 2, max: g.w - split - 14 }));
        } else {
          UI.list(g, rows, { top: 36, bottom: g.h - 17 - 15, sel: 0 });
          g.dots(0, g.h - 17 - 15, g.w, 2);
          g.text(4, g.h - 17 - 14, 'Mega Drive · 2,1 MB · por pixelpilgrim', { c: 2, max: g.w - 8 });
        }
        UI.footer(g, [['A', 'Abrir'], ['B', 'Sair'], ['L/R', 'Abas'], ['X', 'Buscar']]);
      },
    },
    {
      id: 'm09-sistema', group: 'Trocar de launcher', name: 'Sistema › Tipo de launcher',
      draw(g, UI) {
        UI.status(g, 'Sistema');
        const rows = [
          { t: 'Sobre o console' }, { t: 'Atualizações', r: '1 pacote' }, { t: 'Módulos', r: '3' }, { t: 'Diagnóstico' },
          { t: 'Relatórios de erro' }, { t: 'Suporte remoto' },
          { sec: 'Launcher' },
          { t: 'Tipo de launcher', value: 'Mínimo' },
          { t: 'Reiniciar o launcher' }, { t: 'Registro do launcher' }, { t: 'Versão do launcher', r: '0.22.0' },
          { t: 'Restaurar ajustes do launcher' }, { t: 'Restaurar padrões de fábrica' },
        ];
        withPanel(g, UI, rows, 7, ['TIPO DE LAUNCHER', 'Mínimo: só texto e linhas, quase sem memória. Padrão: temas, artes e vídeos.', 'Os dois leem a mesma biblioteca e os mesmos ajustes.'], { ratio: 0.58 });
        UI.footer(g, [['◀▶', 'Escolher'], ['B', 'Voltar']]);
      },
    },
    {
      id: 'm09b-confirmar', group: 'Trocar de launcher', name: 'Confirmar a troca',
      draw(g, UI) {
        SCREENS.find((s) => s.id === 'm09-sistema').draw(g, UI);
        UI.dialog(g, {
          title: 'Usar o launcher padrão?',
          body: 'O launcher fecha e o padrão abre em seguida, com o seu tema e as suas artes. Jogos, saves e ajustes continuam os mesmos.',
          buttons: ['Cancelar', 'Trocar'], focus: 0, w: 280,
        });
      },
    },
    {
      id: 'm09c-falhou', group: 'Trocar de launcher', name: 'Volta segura (o outro não abriu)',
      draw(g, UI) {
        systems(g, UI);
        UI.dialog(g, {
          title: 'O launcher padrão não abriu',
          body: 'Ele falhou 3 vezes seguidas, então o mínimo voltou. Um relatório de erro foi salvo.',
          buttons: ['OK'], focus: 0, w: 280,
        });
      },
    },
    {
      id: 'm10-bateria', group: 'Avisos', name: 'Bateria fraca',
      draw(g, UI) {
        UI.status(g, 'ArcherOS', { bat: 9 });
        const s = SYSTEMS[6];
        withPanel(g, UI, SYSTEMS, 6, [s.t.toUpperCase(), ...s.info]);
        UI.footer(g, [['A', 'Abrir'], ['Y', 'Menu'], ['START', 'Opções']]);
        UI.dialog(g, { title: 'Bateria em 9%', body: 'Conecte o carregador logo.', buttons: ['OK'], focus: 0, w: 220 });
      },
    },
    {
      id: 'm10b-aviso', group: 'Avisos', name: 'Aviso no canto (toast)',
      draw(g, UI) {
        games(g, UI);
        UI.toast(g, 'Wi-Fi conectado', 'Casa-5G');
      },
    },
    {
      id: 'm11-start', group: 'Menu Start', name: 'Menu Start em texto',
      draw(g, UI) {
        UI.status(g, 'Menu Start', { bt: true });
        const rows = [
          { sec: 'Ir para' }, { t: 'Jogos' }, { t: 'Recentes', r: '8' }, { t: 'Ferramentas', r: '6' },
          { sec: 'Atalhos' }, { t: 'Configurações' }, { t: 'Atualização', r: '1 pacote' },
          { t: 'Wi-Fi', r: 'Casa-5G' }, { t: 'Bluetooth', r: 'ligado' }, { t: 'Desempenho', r: 'módulo' },
          { sec: 'Console' }, { t: 'Suspender' }, { t: 'Reiniciar' }, { t: 'Desligar' },
        ];
        UI.list(g, rows, { top: 18, bottom: g.h - 17, sel: 6 });
        UI.footer(g, [['A', 'Abrir'], ['B', 'Fechar']]);
      },
    },
    {
      id: 'm12-saves', group: 'Jogos', name: 'Saves do jogo (sem miniaturas)',
      draw(g, UI) {
        UI.status(g, 'Tobu Tobu Girl / Saves');
        const rows = [
          { t: 'Automático', r: '27/12 · 12:40' }, { t: 'Slot 1', r: '25/12 · 21:05' }, { t: 'Slot 2', r: '20/12 · 09:12' },
        ];
        withPanel(g, UI, rows, 0, ['AUTOMÁTICO', 'Salvo em 27 dez 2026, 12:40 · há 2 h', 'Emulador: Gambatte', 'Tamanho: 34 KB', 'O jogo abre neste ponto. O save automático é gravado de novo ao sair.'], { ratio: 0.5 });
        UI.footer(g, [['A', 'Jogar daqui'], ['B', 'Voltar'], ['X', 'Apagar']]);
      },
    },
    {
      id: 'm13-descanso', group: 'Avisos', name: 'Tela de descanso',
      draw(g) {
        const cx = Math.floor(g.w / 2), cy = Math.floor(g.h / 2);
        g.text(cx, cy - 24, '14:32', { f: 12, align: 'center' });
        g.hl(cx - 40, cy - 6, 80, 2);
        g.text(cx, cy - 2, 'sábado, 27 de dezembro', { align: 'center', c: 2 });
        g.text(cx, cy + 14, 'Bateria 78% · Wi-Fi Casa-5G', { align: 'center', c: 2 });
      },
    },
    { id: 'p1-verde', group: 'Paletas (pergunta aberta)', name: 'Paleta Verde (padrão proposto)', pal: 'verde', draw: (g, UI) => systems(g, UI) },
    { id: 'p2-cinza', group: 'Paletas (pergunta aberta)', name: 'Paleta Cinza', pal: 'cinza', draw: (g, UI) => systems(g, UI) },
    { id: 'p3-ambar', group: 'Paletas (pergunta aberta)', name: 'Paleta Âmbar', pal: 'ambar', draw: (g, UI) => systems(g, UI) },
    { id: 'p4-contraste', group: 'Paletas (pergunta aberta)', name: 'Paleta Alto contraste', pal: 'contraste', draw: (g, UI) => systems(g, UI) },
  ];
  if (typeof window !== 'undefined') window.SCREENS = SCREENS;
  if (typeof module !== 'undefined') module.exports = SCREENS;
})();
