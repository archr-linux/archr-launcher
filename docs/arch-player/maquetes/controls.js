// Controls per screen, from the KPlayer inventory (section 3.3, "Tabela por
// tela") in Arch R's convention: the launcher confirms with A and goes back
// with B (golden screenshots: "A Abrir", "B Voltar"), so KPlayer's B
// (Enter, confirm) is A here and KPlayer's A (Backspace, back) is B; X, Y,
// L1/R1, L2/R2, START and SELECT keep KPlayer's roles. Where KPlayer used
// Left/Right for categories, L1/R1 now move between the tabs too (owner's
// direction, 08/12/2026), and search becomes a tab, so KPlayer's L1 search
// / R1 clear search live in that tab.
// The footer of every mock-up takes its labels from here (build.js checks
// that each hint exists in its screen's table).
'use strict';
module.exports = {
  splash: {},
  // Anywhere, games included (S04 lists it; archr-osd handles it).
  global: { L3R3: 'Abrir o Mini-Player' },
  welcome: { A: 'Começar', X: 'Começar', Y: 'Termos', UD: 'Escolher', LR: 'Mudar' },
  terms: { LR: 'Página', B: 'Voltar', Y: 'Voltar' },
  notice: { A: 'Aceitar', B: 'Voltar', Y: 'Termos' },
  notice18: { A: 'Desbloquear', B: 'Voltar', Y: 'Termos' },
  age: { A: 'Confirmar', B: 'Voltar', LR: 'Escolher', Y: 'Termos' },
  minip: { A: 'Ativar', B: 'Voltar' },
  minipOff: { A: 'Desativar', B: 'Voltar' },
  tutorial: { A: 'Continuar', B: 'Continuar', X: 'Continuar', Y: 'Continuar', LR: 'Página' },
  news_ver: { A: 'Fechar', B: 'Fechar', UD: 'Rolar' },
  home: { A: 'Abrir', X: 'Clima', Y: 'Opções', L1R1: 'Voltar ao player', SELECT: 'Opções', DPAD: 'Navegar' },
  library: { A: 'Tocar', B: 'Voltar', X: 'Player', Y: 'Atualizar', L1R1: 'Abas', LR: 'Abas', START: 'Pausar', SELECT: 'Opções' },
  libraryOpen: { A: 'Abrir', B: 'Voltar', X: 'Player', Y: 'Atualizar', L1R1: 'Abas', SELECT: 'Opções' },
  folder: { A: 'Abrir', B: 'Subir', X: 'Player', Y: 'Atualizar', L1R1: 'Abas', SELECT: 'Opções' },
  search: { A: 'Digitar', B: 'Voltar', X: 'Apagar', R1: 'Limpar', DPAD: 'Mover' },
  // R2 opens the visualizer (S08e): nothing led to it (walk on the .10, 16/12/2026).
  music: { START: 'Pausar', L1R1: 'Faixa', LR: '±10 s', X: 'Fila/Pasta', Y: 'Letras', R2: 'Visual', B: 'Voltar', SELECT: 'Opções', A: 'Pausar' },
  musicQueue: { A: 'Tocar', B: 'Voltar', X: 'Pasta', Y: 'Remover', L2R2: 'Mover', L1R1: 'Faixa', START: 'Pausar', SELECT: 'Opções' },
  musicFolder: { A: 'Tocar', B: 'Subir', X: 'Fila', Y: 'Letras', L1R1: 'Faixa', START: 'Pausar', SELECT: 'Opções' },
  lyrics: { A: 'Pausar', B: 'Voltar', X: 'Fila', UD: 'Rolar', L1R1: 'Faixa', START: 'Pausar', SELECT: 'Opções' },
  viz: { L1R1: 'Visualizador', X: 'Letras', Y: 'Relógio', START: 'Pausar', B: 'Sair' },
  // L1/R1 walk the sidebar's sections (owner, 16/12/2026: they could not
  // be reached on the console).
  options: { A: 'Alterar', B: 'Voltar', LR: 'Ajustar', L1R1: 'Seção', SELECT: 'Fechar', Y: 'Voltar' },
  picker: { A: 'Aplicar', B: 'Voltar', UD: 'Escolher', LR: 'Ajustar' },
  video: { A: 'Executar', B: 'Sair', X: 'Ocultar', Y: 'Opções', LR: '±10 s', L2R2: '±30 s', L1R1: 'Mídia', UD: 'Linha', START: 'Pausar', SELECT: 'Opções' },
  videoLocked: { X: 'Destravar', SELECT: 'Destravar' },
  radio: { A: 'Tocar', B: 'Voltar', X: 'Favoritar', Y: 'Atualizar', L1R1: 'Categoria', L2R2: 'Estação', LR: 'Categoria', START: 'Pausar', SELECT: 'Opções' },
  radioBusy: { START: 'Pausar', SELECT: 'Opções' },
  iptv: { A: 'Abrir', B: 'Voltar', X: 'Fonte', Y: 'Atualizar', L1R1: 'Fonte', LR: 'Fonte', SELECT: 'Opções' },
  // Right on a channel opens its guide (owner, 10/12/2026, decision 8).
  iptvChannel: { A: 'Assistir', RIGHT: 'Guia', B: 'Voltar', X: 'Favoritar', Y: 'Atualizar', L1R1: 'Fonte', SELECT: 'Opções' },
  iptvItems: { A: 'Assistir', B: 'Voltar', X: 'Favoritar', Y: 'Atualizar', L1R1: 'Fonte', SELECT: 'Opções' },
  iptvEpisodes: { A: 'Assistir', B: 'Voltar', Y: 'Atualizar', L1R1: 'Fonte', SELECT: 'Opções' },
  // X on an address of playlists.txt: Editar endereço, Renomear, Apagar
  // (0.21.0, proposal 27/12/2026: s12m-s12o).
  iptvUser: { A: 'Abrir', B: 'Voltar', X: 'Editar', Y: 'Atualizar', L1R1: 'Fonte', SELECT: 'Opções' },
  // +18 items: no Favoritar (no adult item in favourites, plan 3).
  iptvAdult: { A: 'Assistir', B: 'Voltar', Y: 'Atualizar', DPAD: 'Navegar', L1R1: 'Fonte', SELECT: 'Opções' },
  // Movie/series category with nothing yet (owner, 10/12/2026, decision 9).
  vodEmpty: { A: 'Minhas listas', B: 'Voltar', LR: 'Categoria', L1R1: 'Fonte', SELECT: 'Opções' },
  iptvLocked: { A: 'Desbloquear', B: 'Voltar', L1R1: 'Fonte', SELECT: 'Opções' },
  epg: { A: 'Assistir', B: 'Voltar', DPAD: 'Navegar', Y: 'Atualizar', L1R1: 'Fonte', SELECT: 'Opções' },
  urlkb: { A: 'Digitar', B: 'Voltar', X: 'Apagar', START: 'Salvar', DPAD: 'Mover' },
  news: { A: 'Ler', B: 'Voltar', X: 'Filtro', Y: 'Atualizar', L1R1: 'Placar', LR: 'Filtro', START: 'Vídeo', SELECT: 'Opções' },
  reader: { B: 'Voltar', X: 'Vídeo', Y: 'Atualizar', UD: 'Rolar', L1R1: 'Matéria', LR: 'Matéria' },
  // Plan 5: an optional service key by the phone (s10m, same buttons as s31b).
  keyPage: { A: 'Novo PIN', B: 'Voltar', Y: 'Digitar aqui' },
  scores: { A: 'Detalhes', B: 'Voltar', X: 'Filtro', Y: 'Atualizar', L1R1: 'Notícias', LR: 'Filtro', SELECT: 'Opções' },
  match: { B: 'Voltar', X: 'Aba', LR: 'Aba', Y: 'Atualizar', UD: 'Rolar' },
  weatherSetup: { A: 'Confirmar', B: 'Voltar', UD: 'Escolher' },
  weatherSearch: { A: 'Digitar', B: 'Voltar', X: 'Apagar', DPAD: 'Mover' },
  weather: { A: 'Atualizar', X: 'Atualizar', Y: 'Local', B: 'Voltar', SELECT: 'Opções' },
  files: { A: 'Abrir', B: 'Subir', X: 'Ações', Y: 'Marcar', L1: 'Atalhos', R1: 'Colar', L2R2: 'Pular 8', SELECT: 'Opções' },
  archive: { A: 'Abrir', B: 'Voltar', X: 'Ações', Y: 'Marcar', L2R2: 'Pular 8' },
  medialist: { A: 'Tocar', B: 'Voltar', UD: 'Escolher' },
  modal: { A: 'Selecionar', B: 'Fechar', UD: 'Escolher' },
  confirm: { A: 'Confirmar', B: 'Cancelar', LR: 'Escolher' },
  kbfm: { A: 'Digitar', B: 'Voltar', X: 'Apagar', START: 'OK', DPAD: 'Mover' },
  progress: { B: 'Cancelar' },
  screensaver: {},
  smart: { A: 'Ligar', B: 'Voltar', X: 'Ajustes', Y: 'Atualizar', L1R1: 'Filtro', L2: 'Código', R2: 'Sair da conta' },
  device: { A: 'Alternar', B: 'Voltar', LR: 'Ajustar', UD: 'Escolher' },
  smartCode: { A: 'Digitar', B: 'Voltar', X: 'Apagar', START: 'Gerar QR', DPAD: 'Mover' },
  smartQr: { B: 'Voltar' },
  wifi: { A: 'Novo PIN', B: 'Parar' },
  diag: { A: 'Executar', B: 'Voltar', UD: 'Escolher' },
  playlists: { A: 'Tocar', B: 'Voltar', Y: 'Apagar', UD: 'Escolher' },
  pin: { DPAD: 'Digitar', X: 'Apagar', B: 'Cancelar' },
  mini: { A: 'OK', B: 'Ocultar', LR: 'Volume', L2R2: 'Faixa', L3R3: 'Fechar', UD: 'Escolher' },
  miniRadio: { A: 'Tocar', B: 'Voltar', LR: 'Filtro', L2R2: 'Estação', UD: 'Escolher' },
  miniTuya: { A: 'Ligar', B: 'Voltar', Y: 'Atualizar', UD: 'Escolher' },
  // Spotify (plan 3, screens/spotify.js). Same roles as the local library and
  // player: A confirms, B goes back, L1/R1 tabs or tracks, START pauses,
  // SELECT options; Y opens the Spotify library or search, X the player.
  spOff: { A: 'Configurar', B: 'Voltar', Y: 'Saiba mais', L1R1: 'Abas', SELECT: 'Opções' },
  spSetup: { A: 'Continuar', B: 'Voltar', Y: 'Termos do Spotify' },
  spKeyQr: { A: 'Novo PIN', B: 'Voltar', Y: 'Digitar aqui' },
  spKeyKb: { A: 'Digitar', B: 'Voltar', X: 'Apagar', START: 'Salvar', DPAD: 'Mover' },
  spDone: { A: 'Continuar', B: 'Fechar' },
  spWait: { B: 'Voltar', X: 'Renomear', Y: 'Biblioteca', SELECT: 'Opções' },
  spMusic: { START: 'Pausar', A: 'Pausar', L1R1: 'Faixa', LR: '±10 s', X: 'Fila', Y: 'Biblioteca', B: 'Voltar', SELECT: 'Opções' },
  spLib: { A: 'Abrir', B: 'Voltar', X: 'Player', Y: 'Buscar', L1R1: 'Abas', L2R2: 'Seção', START: 'Pausar', SELECT: 'Opções' },
  spList: { A: 'Tocar', B: 'Voltar', X: 'Player', Y: 'Aleatório', L1R1: 'Abas', START: 'Pausar', SELECT: 'Opções' },
  spSearch: { A: 'Digitar', B: 'Voltar', X: 'Apagar', R1: 'Limpar', START: 'Buscar', DPAD: 'Mover' },
  spLink: { A: 'Novo PIN', B: 'Agora não', L1R1: 'Abas' },
  spPremium: { A: 'Outra chave', B: 'Voltar' },
  spBadKey: { A: 'Enviar de novo', B: 'Voltar', Y: 'Digitar aqui' },
  spOffline: { A: 'Tentar de novo', B: 'Voltar', L1R1: 'Abas' },
  spElsewhere: { A: 'Tocar aqui', B: 'Voltar', Y: 'Biblioteca', L1R1: 'Abas' },
  // Plan 4, Task 1: S30a's Y (s30b), S31a's Y (s31f), S32a's X (s32c, the
  // name keyboard: Salvar like s21c's).
  spInfo: { A: 'Configurar', B: 'Fechar' },
  spTerms: { B: 'Voltar' },
  spName: { A: 'Digitar', B: 'Voltar', X: 'Apagar', START: 'Salvar', DPAD: 'Mover' },
  // Account player round (11/12/2026, s33e-s33n). spLib gained L2/R2 "Seção"
  // (Playlists, Álbuns, Artistas, Recentes inside the Spotify tab). The artist
  // page: A plays from the focused song or opens the focused album (Down from
  // the songs reaches the shelf), Y shuffles the songs. Recentes: A plays.
  // Albums and playlists opened use spList; S33d's states use spLink/spOffline.
  spArtist: { A: 'Tocar', B: 'Voltar', X: 'Player', Y: 'Aleatório', DPAD: 'Navegar', START: 'Pausar', SELECT: 'Opções' },
  spRecent: { A: 'Tocar', B: 'Voltar', X: 'Player', Y: 'Buscar', L1R1: 'Abas', L2R2: 'Seção', START: 'Pausar', SELECT: 'Opções' },
};
