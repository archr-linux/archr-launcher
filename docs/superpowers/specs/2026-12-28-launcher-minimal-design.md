# Launcher mínimo — design (sem implementação)

Data: 2026-12-28 · Estado: proposta para o Douglas aprovar · Base: launcher 0.21.2

Pedido do Douglas: "Um launcher novo para o sistema, a versão mínima. Ele vai
coexistir com o atual, mas não aceita temas nem nenhum artifício visual. Tem
layout, mas só com linhas e texto. O usuário escolhe como opção; ligado, ele
desliga o atual e vice-versa. A tela se baseia nas telas do Game Boy, só na
estética e no estilo. Tem de consumir quase nada de RAM, sem perder as funções
do sistema. Só personalização e temas ficam desligados nele."

Maquetes: `docs/launcher-minimal/maquetes/` (galeria em `index.html`, PNGs em
`png/`, conferência automática em `check.txt`).

## 1. Resumo

- Um **binário novo e fino**, `archr-launcher-mini`, no mesmo workspace e no
  mesmo pacote do launcher atual. Ele usa **as mesmas máquinas de estado**
  (telas, menu Y, Configurações, módulos, loja, Wi-Fi, atualizações) e **troca
  só a pintura**: um renderizador de texto próprio, em software, com uma fonte
  bitmap embutida, 4 tons e linhas de 1 px, desenhando direto num buffer
  `wl_shm` do sway. Sem SDL_ttf, SDL_image, SDL_mixer, EGL, GLES nem libmali.
- **Medido hoje** (RK3326, R36S Clone, .22, launcher 0.21.2): **VmRSS 112 MB**,
  sendo ~44 MB de memória da GPU e ~30 MB do libmali mapeado.
  **Meta do mínimo: até 16 MB de VmRSS a 640×480, teto de 20 MB em qualquer
  tela e biblioteca, e zero de memória da GPU.**
- A troca é um ajuste nos dois launchers (Sistema › Tipo de launcher). A sessão
  lê esse ajuste a cada volta do laço e abre um ou outro; trocar leva ~1 s, sem
  reiniciar o console. Se o escolhido falhar 3 vezes seguidas, a sessão abre o
  outro e avisa.
- Paridade: dos 338 itens levantados (86 funções fora de Configurações e 252
  itens que cobrem as 274 linhas da árvore de Configurações; um link conta
  junto com a página que abre), **260 ficam iguais**, **37 ficam em
  forma de texto** e **41 saem** (todos de tema, aparência, arte, vídeo, som de
  menu ou animação). Tabela na seção 10.

## 2. Objetivos e não objetivos

### Objetivos

1. Todas as funções do sistema que o launcher atual oferece, sem exceção: jogar,
   bibliotecas, coleções, busca, menu Y, saves, conquistas, netplay, Moonlight,
   módulos e apps de módulos, loja de módulos, Wi-Fi, Bluetooth, USB,
   atualizações, diagnóstico, suporte remoto, energia, armazenamento, região.
2. Visual fixo, inspirado nas telas do Game Boy (DMG) **só na estética**:
   4 tons, fonte de pixel, bordas de linha dupla nos menus, cursor ▶, listas de
   texto. Nenhum logo, nome ou arte da Nintendo.
3. RAM quase nada (seção 5) e volta do jogo mais rápida: o launcher sai da
   memória a cada jogo (a sessão o fecha e abre o jogo; ele volta ao fim), então
   abrir rápido importa tanto quanto ocupar pouco.
4. Os dois launchers leem e escrevem os mesmos dados (biblioteca, favoritos,
   recentes, ajustes, módulos). Trocar não perde nada; voltar ao padrão traz o
   tema e a aparência exatamente como estavam.
5. As 4 resoluções: 640×480, 720×720, 480×320 e 1024×768; os 6 idiomas.

### Não objetivos

- Temas, Loja de temas, opções de tema, cores, fontes, peso, tamanho do texto
  (ver pergunta 2), animações, transições, arte de sistema, capas, galeria,
  vídeo de prévia, imagem de fundo, música do tema e sons de navegação.
- Imagens de qualquer tipo, com duas exceções que são **função** e se desenham
  com pixels de 2 tons: o código QR (login pelo celular, suporte) e, se o
  Douglas quiser, a captura de tela vista em 4 tons (pergunta 3).
- Mudar o archr-osd, o Archer Player ou o Arquivos: eles são processos à parte
  e seguem com a interface deles (perguntas 8 e 9).
- Mudar o protocolo de módulos de forma incompatível. Um campo novo e
  opcional no `initialize` (seção 8) é o máximo.

## 3. Medida de base (launcher atual)

Console .22, R36S Clone (RK3326, 1 GB, 640×480), launcher 0.21.2, sway,
sem jogo aberto, 2026-12-27 22:19, só leitura (`/proc/<pid>/status`,
`smaps`, `smaps_rollup`, `/sys/kernel/debug/mali0`).

| Medida | Valor |
|---|---|
| VmRSS | **112 056 kB** (VmHWM 112 080 kB) |
| RssAnon / RssFile / RssShmem | 22 264 / 89 780 / 12 kB |
| smaps_rollup Rss (sem os mapeamentos da GPU) | 66 292 kB (Pss 54 739) |
| Private_Dirty (o que é só dele) | 22 276 kB |
| Memória da GPU deste processo (`mali0/gpu_memory`, contexto do PID) | **11 206 páginas = 43,8 MB** |

De onde vem:

| Parte | MB | Observação |
|---|---|---|
| GPU (contexto Mali do launcher) | 43,8 | 144 alocações; 80 de 396 kB (31 MB: texturas de arte, ícones e texto), 3 de 1,2 MB (cadeia de quadros 640×480), o resto atlas e buffers do driver |
| `libmali.so` mapeado | 29,4 | páginas de arquivo (compartilháveis), mas contam no RSS |
| Heap + anônimo | 19,6 | estado, caches de texto e ícones, e alocações do próprio driver |
| `/usr/bin/archr-launcher` | 6,2 | binário de 9,4 MB |
| Outras bibliotecas | ~8 | SDL2 1,7 · libstdc++ 1,4 · libc 1,4 · freetype 0,5 · mixer, image, pulse, asound, dbus, systemd, udev, xkbcommon, vorbis |

Observações: o VmRSS conta os mapeamentos de `/dev/mali0` (RssFile), que o
`smaps_rollup` não mostra; por isso 112 contra 66 MB. Na mesma hora: sway
12,5 MB, archr-osd 5,5 MB, archr-playerd 37,7 MB. No RG43V (RK3562,
1024×768) o launcher fica em ~120–135 MB (medida anterior).

Conclusão: ~75% do que o launcher ocupa vem de ter um contexto de GPU
(libmali + texturas). Um "modo mínimo" dentro do binário atual continuaria
com ele.

## 4. Arquitetura

### 4.1 Opções

**A. Modo mínimo dentro do binário atual** (um "tema" fixo, sem arte).
Pouco código novo, mas o piso continua: SDL + EGL + libmali (~30 MB), contexto
da GPU com a cadeia de quadros (≥ 4–10 MB), SDL_ttf/freetype, binário de
6 MB. Piso estimado de 55–70 MB. **Não atinge a meta.**

**B. Binário novo e fino, mesmo estado, outra pintura** (recomendada).
`archr-launcher-mini` depende das crates sem interface (archr-io,
archr-config, archr-index, archr-scraper, archr-cheevos) e do **núcleo** de
archr-ui e archr-launcher (máquinas de estado e serviços), com a pintura
própria. Nenhuma regra de negócio é reescrita: o menu Y, as Configurações, os
módulos e a loja se comportam igual porque **são o mesmo código**.

**C. Launcher novo do zero**, estado próprio. Menor binário possível, mas
duplica centenas de regras (saves, conversão, compatibilidade, netplay, loja
com selo, módulos) e as duas versões divergem. **Rejeitada.**

### 4.2 O que a opção B pede do código atual (fase 0)

O levantamento mostra que a separação já está quase pronta:

- Em `archr-ui`, só a pintura usa SDL: `render*`, `settings/render*`, `text`,
  `icons`, `covers`, `badges`, `primitives`, `input`, `pad`, `controllers`,
  `blackbox`. As máquinas de estado (`state*`, `settings/*` exceto `render`,
  `i18n`, `keyboard`, `modules`, `apps`, `shortcuts`, `layout`) não usam.
- Em `archr-launcher` (lib), só `audio` e `preview` usam SDL; `modules`,
  `store`, `wifi`, `settings`, `handoff`, `library`, `saves`, `netplay`,
  `moonlight`, `resume`, `remove`, `restore`, `reports` não usam.

Passos:

1. Feature `sdl` (padrão ligada) em `archr-ui` e `archr-launcher`, que liga a
   pintura e os módulos acima. O padrão compila exatamente como hoje.
2. Tirar de `archr-launcher/src/main.rs` (2 411 linhas) a "cola" que não é
   pintura: tratar cada `Outcome`, ouvir os workers, aplicar ajustes, escrever o
   `handoff`. Vira um módulo `host` na lib, usado pelos dois binários, com uma
   interface `Painter` (desenhar, pedir redesenho, tamanho da tela) e uma
   `InputSource`.
3. Nova crate `crates/archr-mini` (binário `archr-launcher-mini`) com
   `archr-ui` e `archr-launcher` sem a feature `sdl`.
4. Uma árvore de Configurações própria do mínimo (`settings::minimal_tree`):
   as mesmas páginas, sem Aparência, com "Avisos" movido para Sistema (seção 10).
   Um teste garante que todo `Id` está na árvore do mínimo **ou** numa lista
   explícita `PERSONALIZACAO` (um `match` exaustivo: ajuste novo sem decisão não
   compila).

### 4.3 Peças do mínimo

```
archr-launcher-mini
├── host (compartilhado)  App, Settings, módulos, loja, workers, handoff
├── wl      cliente Wayland: wl_compositor, xdg_wm_base (app_id "archr-launcher"),
│           wl_shm com 2 buffers; sem EGL
├── paint   grade lógica de 2 bits/pixel, texto bitmap, linhas, caixas, ícones de linha
├── views   uma função por tela, lendo o estado (sistemas, jogos, menu Y, detalhes,
│           busca, saves, conquistas, Start, Configurações, apps, diálogos, avisos)
├── input   controle e teclado (seção 7)
└── font    Fusion Pixel 10/12 px embutida (latim, cirílico) + CJK em arquivo (zh_CN)
```

- **Grade lógica e escala inteira.** `s = max(2, floor(min(L/320, A/240)))`:

  | Tela | Escala | Grade lógica |
  |---|---|---|
  | 640×480 | 2 | 320×240 |
  | 720×720 | 2 | 360×360 |
  | 1024×768 | 3 | 341×256 |
  | 480×320 | 2 | 240×160 |

  Com 320 lógicos ou mais de largura, as telas têm lista à esquerda e painel de
  texto à direita; abaixo disso, uma linha de informação sob a lista.
- **4 tons**, 2 bits por pixel. Paleta proposta "Verde" (`#c8d89a`, `#8ba832`,
  `#3d6b35`, `#13301a`). Tom 0 fundo, 1 linhas fracas, 2 texto secundário,
  3 texto e linhas; seleção = barra no tom 3 com texto no tom 0.
- **Fonte**: Fusion Pixel Font (TakWolf, SIL OFL 1.1), 10 px para texto e 12 px
  para títulos, proporcional. Subconjunto embutido no binário: latim, Latin-1,
  Latin Extended-A, cirílico, pontuação, setas, caixas e formas (~914 glifos
  por tamanho, ~40 kB). Para zh_CN, um arquivo à parte
  (`/usr/share/archr-launcher/mini/cjk-10.bin` e `-12.bin`, ~7 000 glifos),
  lido por `mmap` só com o chinês ligado. Sem rasterização em tempo real, sem
  freetype.
- **Linhas e ícones**: tudo com retas de 1 px (bateria, barras do Wi-Fi,
  Bluetooth, cadeado, pasta, cursor ▶, caixas de borda dupla, barra de
  progresso, barra de rolagem). Nenhum PNG ou SVG é lido.
- **Desenha só quando muda.** O laço é um `poll()` sobre o socket Wayland, os
  dispositivos de entrada, um `eventfd` dos workers e um `timerfd` (relógio a
  cada minuto, bateria a cada 30 s, repetição de tecla enquanto segurada). Sem
  laço de quadros; o `frame callback` só limita a cadência enquanto se rola uma
  lista segurando o direcional. Nenhuma animação, nenhum cursor piscando.
- **Saída**: a grade inteira é refeita na memória (320×240 = 77 mil pixels, uma
  fração de milissegundo); só as linhas mudadas são convertidas e ampliadas
  para o buffer `wl_shm` (`damage_buffer` só nelas). XRGB8888 por padrão;
  RGB565 se o sway aceitar (metade da memória; medir na fase 1).

## 5. Orçamento de memória

Estimativa a 640×480, biblioteca de 2 000 jogos, idioma pt-BR:

| Parte | Hoje (padrão) | Mínimo | Como |
|---|---|---|---|
| GPU (contexto Mali) | 43,8 MB | **0** | sem EGL/GLES; `/dev/mali0` nunca aberto |
| libmali mapeado | 29,4 MB | **0** | não carregado |
| SDL2, ttf, image, mixer, freetype, png, jpeg, webp, pulse, asound | ~5 MB | 0–2 MB | sem nenhum; SDL2 só se a entrada pedir (seção 7) |
| Binário (páginas tocadas) | 6,2 MB | 2–3 MB | sem pintura SDL; o resto do código é o mesmo |
| libc, libm, libgcc, ld.so, wayland-client, ffi | ~2,5 MB | ~2 MB | |
| Buffers de tela | (na GPU) | 2,4 MB | 2 × 640×480×4; 1,2 MB em RGB565 |
| Grade lógica de 2 bits | — | 0,08 MB | |
| Fontes | (freetype + atlas) | 0,1 MB | 0,4 MB com zh_CN |
| Catálogo de idioma | | 0,3 MB | só as chaves do launcher, um idioma |
| Biblioteca (archr-index) | | 0,5–1,5 MB | ~150 B por jogo; por sistema, sob demanda |
| Estado (App, Settings, módulos, loja) e workers | | 1–2 MB | |
| Folga do alocador | | 1–2 MB | |
| **Total** | **112 MB** | **~10–14 MB** | |

Outras telas: 720×720 soma +1,7 MB de buffers; 1024×768 soma +3,9 MB.

**Metas** (para publicar):

- VmRSS em repouso ≤ **16 MB** a 640×480 (RK3326) e ≤ **20 MB** em qualquer
  tela e biblioteca de até 10 000 jogos.
- VmHWM ≤ 24 MB nos picos (coleta de dados, loja, app de módulo aberto).
- Zero de memória da GPU: nenhum contexto do PID em
  `/sys/kernel/debug/mali0/ctx/` e nenhum `/dev/mali0` em `/proc/<pid>/fd`.
- O sway sobe no máximo o tamanho de uma textura da tela (~1,2 MB a 640×480):
  medir `MemAvailable` do sistema antes e depois.
- Volta do jogo (fim do jogo até o primeiro quadro do launcher) mais rápida que
  a do padrão, nunca mais lenta (regra de nunca diminuir velocidade).

**Como verificar** (ferramenta a escrever na fase 6, `tools/mini-mem.sh`, nos
consoles .22 e .16, intercalando padrão e mínimo):

1. Em repouso 60 s depois de abrir: VmRSS, VmHWM, RssAnon, RssFile,
   `smaps_rollup`, `fd` sem mali, `gpu_memory` sem o PID.
2. 20 minutos parado (amostra a cada 30 s): inclinação ≤ 0 (sem vazamento;
   regra do RSS ≥ 20 min antes de publicar).
3. Rolar uma lista de 2 000 jogos do começo ao fim; abrir todas as páginas de
   Configurações; busca; app Itch.io aberto; coleta de 50 jogos.
4. Abrir e fechar um jogo 10 vezes: RSS e tempo até o primeiro quadro.
5. CSV por cenário, padrão contra mínimo, no relatório.

## 6. Trocar entre os launchers

- **Ajuste**: `launcher.ui` em `system.cfg`, `full` ou `minimal`; ausente =
  `full`. Mesmo dono de chave de sempre (archr-config, escrita atômica).
- **Onde**: Configurações › Sistema › **Tipo de launcher** ‹ Padrão | Mínimo ›,
  nos dois launchers, na seção do launcher (junto de Reiniciar o launcher).
  No padrão é uma linha `value` comum da página; no mínimo, maquete
  `m09-sistema`. Mudar abre a pergunta (`m09b-confirmar`, "Cancelar" no foco);
  "Trocar" grava a chave e sai com código 0 sem `next`, o mesmo caminho do
  "Reiniciar o launcher" de hoje.
- **Sessão** (`archr-launcher-session`): a cada volta do laço, lê
  `launcher.ui`; se for `minimal` e `/usr/bin/archr-launcher-mini` existir,
  abre o mínimo; senão, o padrão. Também grava em `/tmp/.process-kill-data` o
  nome do processo certo (o `input_sense` mata pelo nome) e passa o tipo ao
  `archr-error-report launcher <tipo> <código>`.
- **Volta segura**: a sessão conta falhas seguidas por tipo. Com 3 saídas com
  erro seguidas do mínimo, grava `launcher.ui=full`, registra no log da sessão,
  deixa `/run/archr-launcher/fallback` com o motivo e abre o padrão, que mostra
  o aviso (maquete `m09c-falhou`, aqui do lado oposto). A lógica de "sem saída
  de vídeo" (10ª e 20ª falha) continua para os dois. Proposta extra: o padrão
  falhando 3 vezes abre o mínimo como bote salva-vidas (pergunta 5).
- **Sway**: o mínimo usa o mesmo `app_id` `archr-launcher`, então as regras de
  `111-sway-init` (foco, seat, telas duplas) e o `screen_switch` valem sem
  mudança.
- **Atualização**: os dois binários vêm no mesmo pacote `archr-launcher`, com a
  mesma versão (SemVer do workspace), então `min_launcher` dos módulos e o
  formato do cache da biblioteca valem para os dois. Nenhuma atualização mexe
  em `launcher.ui`. Um pacote sem o mínimo (volta de versão) cai no padrão pela
  checagem do binário. O próprio mínimo instala atualizações como hoje
  (Sistema › Atualizações).
- **Primeiro boot e imagens**: chave ausente = padrão. Nada muda nas imagens
  além do binário a mais (~3–4 MB).
- **Restaurar ajustes do launcher** e **Restaurar padrões de fábrica** apagam a
  chave (volta ao padrão).
- **Dados compartilhados**: `~/.cache/archr-launcher`, `/storage/.config/
  archr-launcher/*` (módulos, registro, `module-settings`, loja, ordem,
  ocultos), gamelists (favoritos, recentes, tempo jogado). O mínimo **nunca**
  escreve chaves de aparência, então voltar ao padrão traz tudo como estava.

## 7. Entrada e atalhos

- Os mesmos botões do launcher (Controles › Botões do menu: Confirmar, Voltar,
  Favorito, Menu rápido, Página anterior e próxima, Menu Start), os mesmos
  padrões e o mesmo arquivo; o mínimo lê e respeita a troca de botões.
- A, B, X, Y, START, L1/R1 (página ou letra), HOME (troca rápida de jogos,
  `resume.shortcut`), segurar o direcional repete. Atalhos de jogo (volume,
  brilho, sair, MangoHud, captura) são do `runemu`/`input_sense`: sem mudança.
- **Controle**: fase 1 com SDL2 só no subsistema de controle
  (`SDL_INIT_GAMECONTROLLER`, sem vídeo, sem áudio), lendo o mesmo
  `SDL_GAMECONTROLLERCONFIG_FILE`: o mapeamento é idêntico ao do padrão e não
  carrega GPU (~2 MB). Fase 2, se o orçamento pedir: evdev direto com o mesmo
  formato de mapeamento (GUID por `EVIOCGID`) e `inotify` em `/dev/input` para
  ligar e desligar controles.
- **Teclado USB**: `wl_keyboard` com códigos evdev para setas, Enter, Esc e
  texto da busca; `libxkbcommon` (já carregada pelo sway) só para o texto.
- **Teclado na tela**: o mesmo modelo de `archr_ui::keyboard` (layouts, ⇧,
  senha oculta), desenhado com teclas de linha (maquetes `m05`, `m07b`).
- Sem sons de navegação e sem vibração no menu.

## 8. Módulos e apps

O host de módulos é o mesmo código: processos, sandbox, permissões, selo da
loja, limites, protocolo. Só o desenho muda:

- **Páginas em Configurações**: todos os tipos de linha (`toggle`, `check`,
  `value`, `slider`, `action`, `text`, `keyboard`, `progress`, `page`, `list`)
  já são texto; `progress` vira barra de linha.
- **Start**: blocos, widgets e atalhos de módulo viram linhas de texto no menu
  Start (maquete `m11-start`), com o valor ao vivo (`ui.update` para
  `tile:`/`widget:`) à direita.
- **Itens do menu Y**: iguais.
- **Apps (API 4)**: a coleção vira lista de texto (título; subtítulo no painel
  ou na linha de informação; `badge` como texto à direita no tom do `tone`);
  `chips` viram abas de texto com L/R; o detalhe mostra título, subtítulo,
  `facts`, `text` com rolagem, botões e a espera (`transfer`: etapas em texto,
  barra de linha, "15,7 de 27,0 MB · 1,8 MB/s"). `image`, `gallery` e a arte do
  app **nunca são lidas** (menos E/S e memória). `screen.qr` é desenhado em
  pixels de 2 tons (módulo de 2 px lógicos). `screen.toast`, `screen.confirm`,
  `screen.busy` e `screen.offline` têm o equivalente em texto. Maquete
  `m08b-app`.
- **Campo novo, opcional, no `initialize`**: `display: {kind: "text", images:
  false}`, para o módulo poder deixar de mandar imagens. Módulos antigos
  funcionam sem saber dele. Ao implementar: `docs/modulos.md`, site e skill de
  módulos (regra da API de módulos).
- **Apps do sistema (Arquivos) e Archer Player**: o mínimo entrega a tela ao
  script como hoje (`game '/usr/bin/start_archfiles.sh'`); a interface deles é
  a de sempre.
- **Loja de módulos**: lista e detalhe em texto, sem `preview.png`; a revisão
  de permissões (linhas âmbar viram texto no tom 3 com "!") é igual.

## 9. Idiomas

- O mesmo catálogo (`locales/*.toml`, en, pt_BR, es, de, ru, zh_CN) pelo mesmo
  `I18n`. Strings novas: só a troca (Tipo de launcher, Padrão, Mínimo, a
  pergunta, o aviso de volta segura), nos 6 idiomas.
- A fonte cobre todos os caracteres de pt, es, de e ru. Um teste confere que
  todo caractere de todo valor de `locales/*.toml` usado pelo launcher existe na
  fonte embutida ou no arquivo CJK.
- Larguras são medidas glifo a glifo (fonte proporcional); nomes longos (alemão,
  russo) cortam com "…" nas listas e quebram linha nos painéis. O chinês usa
  glifos de 10 px de largura; as listas comportam ~30 caracteres a 320 lógicos.

## 10. Paridade (exaustiva)

Situação: **igual** (mesma função, mesmo comportamento; já era texto) ·
**texto** (mesma função; a parte gráfica vira texto ou linhas) · **sai**
(personalização, tema, arte, vídeo, som de menu ou animação). A coluna *n*
conta itens (linhas de ajuste ou funções).

### 10.1 Telas e funções fora de Configurações

| Área | Função | n | Situação | No mínimo |
|---|---|---|---|---|
| Início | Sistemas (carrossel/grade do tema) | 1 | texto | lista com contagem e painel de texto (m01) |
| Início | Prateleiras com abas (Início, Biblioteca, Favoritos) | 1 | sai | layout de tema; o conteúdo está em Continuar, Coleções e Apps |
| Início | Continuar jogando (jogo mais recente) | 1 | texto | primeira linha dos sistemas (m01b) |
| Início | Coleções Favoritos e Recentes | 2 | igual | |
| Início | Coleção Moonlight | 1 | texto | |
| Início | Linha Módulos da biblioteca | 1 | texto | |
| Início | Linha de app de módulo (API 4) | 1 | texto | |
| Início | Arquivos (app do sistema, API 5) | 1 | igual | entrega a tela ao script |
| Início | Archer Player | 1 | igual | processo próprio |
| Início | Ferramentas | 1 | igual | |
| Início | Ocultar sistema / mostrar ocultos | 2 | igual | |
| Início | Mover sistema / restaurar ordem padrão | 2 | igual | |
| Jogos | Lista de jogos (capa, arte, informação) | 1 | texto | sem capa nem vídeo; painel de texto (m02) |
| Jogos | Pastas (listar por pasta) | 1 | igual | ícone de pasta em linhas |
| Jogos | Favoritos primeiro | 1 | igual | |
| Jogos | Página/letra com L1/R1 | 1 | igual | |
| Jogos | Buscar na lista + teclado | 1 | texto | (m05) |
| Menu Y | Jogar, Favorito | 2 | igual | (m03) |
| Menu Y | Detalhes | 1 | texto | (m04) |
| Menu Y | Saves: lista, jogar daqui, apagar | 1 | texto | sem miniatura (m12) |
| Menu Y | Screenshots: grade | 1 | texto | lista por data e tamanho, apagar |
| Menu Y | Screenshot em tela cheia | 1 | sai | pergunta 3 |
| Menu Y | Usar captura nos detalhes | 1 | sai | só serve à arte do padrão |
| Menu Y | Conquistas do jogo | 1 | texto | sem selos |
| Menu Y | Núcleo, Netplay, MangoHud, Upscaling IA, Resolução de saída, Compatibilidade do port | 6 | igual | |
| Menu Y | Restaurar ajustes deste jogo, Tirar dos recentes, Apagar jogo/port | 3 | igual | |
| Menu Y | Itens de módulos | 1 | igual | |
| Menu Y | Buscar, Mostrar pastas, Favoritos primeiro, Mover, Ocultar, Mostrar ocultos | 6 | igual | |
| Menu Y | Suspender, Reiniciar, Desligar | 3 | igual | |
| Detalhes | Descrição e fatos coletados | 1 | igual | |
| Detalhes | Capa, galeria, vídeo de prévia (Prévia) | 1 | sai | |
| Detalhes | Coletar de novo | 1 | igual | |
| Detalhes | Mais de {sistema} | 1 | texto | |
| Detalhes | Tempo jogado, último jogo, progresso | 1 | igual | |
| Retomar | Troca rápida de jogos (HOME) | 1 | texto | lista com "salvo há…" |
| Retomar | Retomar ao ligar | 1 | texto | |
| Retomar | Continuar do save / voltar ao jogo | 1 | igual | |
| Start | Blocos Recentes, Jogos, Ferramentas | 1 | texto | linhas "Ir para" (m11) |
| Start | Atalhos internos (Configurações, Atualização, Wi-Fi, Bluetooth, Níveis, Módulos, Suspender, Reiniciar, Desligar) | 1 | texto | ordem fixa |
| Start | Blocos, widgets e atalhos de módulos | 1 | texto | valor ao vivo como texto |
| Start | Arrumar os itens do Start | 1 | sai | personalização |
| Start | Atualizações de tema avisadas | 1 | sai | |
| Geral | Linha de estado (bateria, Wi-Fi, Bluetooth, relógio, suporte) | 1 | texto | ícones de linha |
| Geral | Avisos (toasts) | 1 | texto | caixa de linha (m10b) |
| Geral | Diálogos e perguntas | 1 | texto | caixa de borda dupla |
| Geral | Conversão de saves entre emuladores | 1 | igual | |
| Geral | Aviso de driver de GPU do port (trocar e reiniciar) | 1 | igual | |
| Geral | Aviso de compatibilidade de ports | 1 | igual | |
| Geral | Aviso de relatórios de erro (primeiro uso) | 1 | igual | |
| Geral | Mover ROMs (progresso) | 1 | texto | barra de linha |
| Geral | Função do cabo USB (tela) | 1 | texto | |
| Geral | Tela de descanso | 1 | texto | relógio e data (m13) |
| Geral | Abertura, transições, animações | 1 | sai | primeiro quadro fixo (m00) |
| Geral | Sons de navegação | 1 | sai | pergunta 10 |
| Geral | Música do tema | 1 | sai | |
| Geral | Suporte remoto (código, minutos) | 1 | igual | |
| Geral | OSD do sistema (archr-osd) | 1 | igual | processo à parte; pergunta 8 |
| Rede | Lobby de netplay | 1 | texto | |
| Rede | Moonlight (hosts, parear, jogos, transmitir) | 1 | texto | |
| Apps | Telas de app (coleção e detalhe) | 1 | texto | sem imagem e galeria (m08b) |
| Apps | QR na tela | 1 | igual | pixels de 2 tons |
| Apps | Espera de transferência (etapas, MB/s) | 1 | texto | barra de linha |
| Apps | Confirmar, aviso, espera, sem conexão | 4 | igual | |
| Loja | Loja de módulos (lista, detalhe, permissões, selo) | 1 | texto | sem preview.png |
| Loja | Loja de temas | 1 | sai | |

### 10.2 Configurações (todas as linhas da árvore atual)

Levantado de `ARCHR_SETTINGS_TREE` (teste `settings_tree`, 0.21.2): 274 linhas
(sem as vagas de opção de tema). A linha que abre uma página conta junto com
ela; cada linha de ajuste conta uma vez.

| Página | Linhas | n | Situação | No mínimo |
|---|---|---|---|---|
| Rede | Wi-Fi (página: interruptor, redes, rede oculta, senha) | 1 | texto | barras de sinal em linhas (m07, m07b) |
| Rede | Adaptador Wi-Fi interno | 1 | igual | |
| Rede | Bluetooth (página: interruptor, aparelhos, parear) | 1 | igual | |
| Rede | Adaptadores USB | 1 | igual | |
| Rede | Samba, HTTP, SSH, Senha de root | 4 | igual | |
| Rede | Função do cabo USB, compatibilidade, endereço, estado | 4 | igual | |
| Som e tela | Volume, Mudo, Saída de áudio, Brilho | 4 | igual | |
| Som e tela | Sons, Volume dos sons, Música do tema | 3 | sai | |
| Som e tela › Imagem | Gamma, Saturação, Temperatura de cor, Restaurar | 4 | igual | valem para os jogos |
| Controles › Botões do menu | Confirmar, Voltar, Favorito, Menu rápido, Página anterior, Próxima, Menu Start, Restaurar | 8 | igual | |
| Controles › Atalhos | Botão de atalho, Sair, MangoHud, Captura, Volume, Brilho, Atalhos do RetroArch | 7 | igual | |
| Controles | Testar o controle e calibrar analógicos | 1 | texto | círculos e marcas em linhas, valores em texto |
| Controles › Vibração | Ligada, Força, Testar | 3 | igual | |
| Controles › LEDs | Modo, Cor, Brilho | 3 | igual | |
| Jogos | Sistema, Emulador, Núcleo, Proporção, Filtro, Salvar ao sair, Slot, MangoHud, Renderizador, Upscaling IA, Resolução de saída | 11 | igual | |
| Jogos › Retomar | Ao ligar, Espera, Abrir em, Troca rápida, Atalho, Quantidade, Standalone | 7 | igual | |
| Jogos › Netplay | Ligado, Apelido, Host, Porta, Relay, Servidor, Só relay, Jogos faltando, Ad hoc, Jogador, Canal | 11 | igual | |
| Jogos | BIOS | 1 | igual | |
| Jogos › Compatibilidade de ports | Ligada, Terminal, Runtime, Baixar, Camada, Restaurar, Sem ports | 7 | igual | |
| Jogos › Importar do RetroArch | Config, Overrides, Shaders, Prévia (lista), Backup, Importar | 6 | igual | |
| Biblioteca | Ler de novo, Tirar os que sumiram | 2 | igual | |
| Biblioteca › Scraper | Fonte, Conta, Sistemas, Só os que faltam, Começar | 5 | igual | |
| Biblioteca › Scraper › Mídia | Caixa, Caixa 3D, Mix, Screenshot, Título, Logo, Vídeo, Manual | 8 | igual | pergunta 11 |
| Biblioteca | Limpar capas, Mostrar vazios, Sistemas ocultos, Limpar recentes | 4 | igual | |
| Aparência | Tema, Loja de temas, Visualização, Opções do tema (3 + página) | 6 | sai | |
| Aparência | Cor de destaque, Fundo, Cor do texto, Cor do texto escolhido, Cor secundária | 5 | sai | |
| Aparência | Fonte, Peso, Tamanho do texto, Animações | 4 | sai | pergunta 2 |
| Aparência | Arte do jogo, Largura da arte, Cantos da arte, Fundo do sistema, Cortina da troca rápida, Vídeo de prévia | 6 | sai | |
| Aparência | Itens do menu Start | 1 | sai | |
| Aparência › Avisos | Avisos ligados, Duração, Atualizações, Rede, Armazenamento, Erros | 6 | igual | vão para Sistema › Avisos |
| Aparência › Avisos | Posição | 1 | sai | posição fixa |
| Aparência | Porcentagem da bateria, Dicas em texto, Restaurar aparência | 3 | sai | o mínimo sempre mostra % e dicas em texto |
| Conquistas | Ligadas, Conta, Chave web, Tirar chave, Hardcore, Offline, Tentar de novo, Detalhado, Encore, Rich presence, Captura, Som, Sair | 13 | igual | |
| Bateria e energia | Crítica, Fraca, LED piscando, Suspender parado (menu), Suspender parado (jogo) | 5 | igual | |
| Bateria e energia › Tela de descanso | Depois de, Brilho, Relógio, Data, Estado | 5 | igual | |
| Bateria e energia › Tela de descanso | Clima, Último jogo | 2 | texto | em texto |
| Bateria e energia › Tela de descanso | Fundo (preto, capa, imagem), Música | 2 | sai | |
| Bateria e energia | Desligar depois de, Suspensão do kernel, Modo de suspensão, LED de energia, Cor do LED | 5 | igual | |
| Desempenho | Driver de GPU | 1 | igual | |
| Desempenho › MangoHud | Ligado, Mostrar, Layout, Itens (página), Posição, Tamanho, Transparência, Limite de FPS | 8 | igual | |
| Desempenho | Governador, Turbo, zram, RAM+, Guarda de memória | 5 | igual | |
| Desempenho › Durante o jogo | Wi-Fi, Bluetooth, Compartilhamento, SSH | 4 | igual | |
| Armazenamento | Cartão unificado, Cartão interno, microSD | 3 | texto | uso em barra de linha |
| Armazenamento › ROMs | Agora, No cartão, Nomes, Energia, Mover, Cancelar, Tentar de novo, Faltam | 8 | igual | |
| Armazenamento | Montar sozinho, Armazenamento unificado | 2 | igual | |
| Armazenamento › Sincronizar saves | Ligado, Ao ligar, Ao sair, Estados, Agora, Conflitos | 6 | igual | |
| Armazenamento › Sincronizar saves › Destino | PC, Nuvem, Endereço, Usuário, Senha, Testar | 6 | igual | |
| Armazenamento | Backup, Restaurar backup | 2 | igual | |
| Região e idioma | Idioma, Fuso, Formato do relógio, Teclado, Variante | 5 | igual | |
| Região e idioma › Data e hora | Dia, Mês, Ano, Hora, Minuto, Aplicar | 6 | igual | |
| Sistema | Sobre o console | 1 | texto | sem logo; grade em texto |
| Sistema › Atualizações | Instalar, Procurar, Do cartão, Ao ligar, Avisar | 5 | igual | progresso em barra de linha |
| Sistema | Módulos (lista, detalhe, ligar, remover, loja) | 1 | texto | (m08) |
| Sistema › Diagnóstico | Depuração, Travamentos, Relatório agora, Último, Enviar | 5 | igual | |
| Sistema › Relatórios de erro | Enviar, Fila, Hoje, ID do console, Últimos, Ver | 6 | igual | |
| Sistema › Suporte remoto | Começar, Rede | 2 | igual | |
| Sistema | Reiniciar o launcher, Registro, Versão, Restaurar ajustes, Padrões de fábrica | 5 | igual | |
| Sistema | **Tipo de launcher** (novo, nos dois) | — | novo | (m09) |

### 10.3 Contagem

| Situação | 10.1 | 10.2 | Total |
|---|---|---|---|
| igual | 48 | 212 | **260** |
| texto | 28 | 9 | **37** |
| sai | 10 | 31 | **41** |
| **Total** | 86 | 252 | **338** |

Todo item que sai é de tema, aparência, arte, vídeo, som de menu ou
animação. Nenhuma função de sistema sai.

## 11. Telas (maquetes)

`docs/launcher-minimal/maquetes/`: `node build.js` gera `html/<id>.html` e
`png/<id>-<L>x<A>.png` em 640×480, 720×720, 1024×768 e 480×320, a galeria
`index.html` e `check.txt`. O renderizador das maquetes (`lib.js`) imita o
proposto: grade lógica com escala inteira, 4 tons, a fonte bitmap real
(`font/f10.json`, `font/f12.json`, extraídas da Fusion Pixel por
`font/extract.js`), linhas de 1 px. A conferência acusa glifo que falta, texto
fora da tela, texto sobreposto, dicas que não cabem e **PNG com mais de 4
cores**. Hoje: 24 telas, 96 imagens, 0 problemas.

| id | Tela |
|---|---|
| m00-inicio | Primeiro quadro (sem animação) |
| m01-sistemas | Sistemas (tela inicial) |
| m01b-continuar | Sistemas com foco em Continuar |
| m02-jogos | Lista de jogos |
| m03-menu-y | Menu do jogo (Y) |
| m04-detalhes | Detalhes só em texto |
| m05-busca | Busca com teclado |
| m06-configuracoes | Configurações (raiz, sem Aparência) |
| m07-wifi | Rede › Wi-Fi |
| m07b-senha | Wi-Fi: senha |
| m08-modulos | Sistema › Módulos |
| m08b-app | App de módulo em texto |
| m09-sistema | Sistema › Tipo de launcher |
| m09b-confirmar | Confirmar a troca |
| m09c-falhou | Volta segura |
| m10-bateria | Bateria fraca |
| m10b-aviso | Aviso no canto |
| m11-start | Menu Start |
| m12-saves | Saves sem miniatura |
| m13-descanso | Tela de descanso |
| p1–p4 | Paletas Verde, Cinza, Âmbar, Alto contraste (pergunta 1) |

As maquetes são o contrato: antes de publicar, cada captura do console é
comparada com a maquete da mesma tela.

## 12. Fases

0. Separar pintura e estado (feature `sdl`, módulo `host`). O padrão não muda:
   os testes atuais e as capturas douradas passam iguais; o padrão é medido
   antes e depois (nem mais lento, nem mais pesado).
1. Protótipo no .22: janela `wl_shm`, fonte, lista de sistemas, entrada.
   Medir RSS e tempo do primeiro quadro; decidir RGB565 e SDL só para controle.
2. Telas de jogo (sistemas, jogos, menu Y, detalhes, busca, saves, conquistas,
   troca rápida, Start, avisos, diálogos).
3. Configurações (árvore do mínimo, teste exaustivo de `Id`).
4. Módulos, apps, loja de módulos, Moonlight, netplay.
5. Troca na sessão e volta segura; linha nova no padrão.
6. Testes: quadros dourados do mínimo (o renderizador é determinístico, PNG
   pequeno), `tools/mini-mem.sh`, imagem gravada e testada.
7. Publicar como update (launcher sobe a versão; docs com "hoje X.Y.Z";
   changelog do site).

## 13. Riscos

- **Fase 0 mexe no padrão.** A cola de `main.rs` sai para a lib; risco de
  regressão. Mitigação: os 472 testes de hoje, capturas douradas, medida antes
  e depois.
- **Dois launchers para manter.** Toda função nova precisa da versão em texto.
  Mitigação: o `match` exaustivo de `Id` (seção 4.2) e a mesma regra para
  `QuickItem` e `Screen`; a revisão de cada mudança inclui a maquete do mínimo.
- **Entrada.** Mapear controles sem o SDL pode diferir em consoles com quirks;
  por isso a fase 1 usa SDL só para controle.
- **sway e `wl_shm`.** Formatos aceitos, escala com o `archr-output-scale`
  (meia resolução nos jogos) e a textura que o sway cria. Medir na fase 1.
- **Fonte.** Cobertura do zh_CN e larguras do alemão e do russo; o teste da
  seção 9 pega glifo faltando, as maquetes de cada idioma pegam corte.
- **Imagem com 4 tons.** Ajustar Gamma, Saturação e Temperatura de cor olhando
  uma tela de 4 tons não mostra o efeito; a página avisa que vale para os jogos.
- **archr-osd por cima do mínimo** tem o visual rico de hoje; fica estranho ao
  lado da tela de 4 tons (pergunta 8).
- **Expectativa de RAM.** Durante o jogo o launcher já não está na memória; o
  ganho do mínimo é no menu, nos apps e na volta do jogo. O texto de ajuda
  diz isso sem prometer jogo mais rápido.

## 14. Perguntas para o Douglas

1. **Paleta**: só a Verde, fixa, ou a escolha entre 4 paletas (Verde, Cinza,
   Âmbar, Alto contraste) como única opção visual do mínimo? (maquetes p1–p4)
2. **Tamanho do texto**: um só (escala automática), ou um "Texto grande"
   (uma escala a mais) para quem enxerga mal?
3. **Screenshots**: só a lista (data, tamanho, apagar), ou ver a captura em
   4 tons pontilhados, no estilo da câmera do Game Boy?
4. **Onde fica a troca no padrão**: só em Sistema › Tipo de launcher (proposta)
   ou também no topo de Aparência, onde o usuário procura?
5. **Bote salva-vidas**: se o padrão falhar 3 vezes seguidas, abrir o mínimo?
6. **Nome visível**: "Mínimo", "Clássico" ou "Modo texto"? E o nome do binário,
   `archr-launcher-mini`.
7. **Primeiro boot e flasher**: oferecer a escolha na primeira vez, ou só nas
   Configurações (proposta)?
8. **archr-osd** (volume, brilho, bateria, relatório): ganha um visual de 4 tons
   quando o mínimo está ligado?
9. **Archer Player e Arquivos** seguem com a interface deles, ou entram no
   plano um modo texto para eles depois?
10. **Sons**: nenhum (proposta) ou um "bip" opcional de navegação?
11. **Scraper no mínimo**: manter as caixas de mídia (para quando voltar ao
    padrão) ou coletar só texto enquanto o mínimo está ligado?
12. **Interruptores** mostrados como "Ligado / Desligado" em texto (como nas
    maquetes) em vez do desenho de chave: aprovado?
13. **Continuar** como primeira linha dos sistemas (m01b): aprovado?

## Decisões do Douglas (28/12/2026)

1. Paleta: escolha entre as 4 (Verde, Cinza, Âmbar, Alto contraste) — única opção visual.
2. Texto grande: sim (uma escala a mais).
3. Screenshots: só a lista.
4. No launcher padrão, a troca fica só em Sistema.
5. Se o padrão falhar 3 vezes seguidas, abrir o Clássico como salva-vidas: sim.
6. Nome visível: **Clássico** (binário `archr-launcher-mini`).
7. Escolha no primeiro boot e nas Configurações, nos dois sentidos (normal ↔ Clássico).
   Revisto em 28/12: a pergunta do primeiro boot é só para instalação nova.
   Console já instalado (o cache `/storage/.cache/archr-launcher` ou algo do
   launcher em `/storage/.config/archr-launcher`) recebe `launcher.ui=full`
   em silêncio; o Clássico fica só em Configurações › Sistema.
8. archr-osd ganha os 4 tons quando o Clássico está ligado: sim.
9. Archer Player e Arquivos ganham um modo texto depois: sim (fase posterior).
10. Sons: efeitos curtos no estilo dos portáteis antigos (bipes sintetizados, originais; nenhum som copiado), com opção de desligar.
11. Scraper no Clássico: buscar só texto.
12. Interruptores "Ligado / Desligado": aprovado.
13. "Continuar" como primeira linha: aprovado.
14. Novo: listas de jogos em dois modos, **lista** ou **prateleira** (prateleira em texto: linhas de "lombadas"/cartões só com texto), escolha do usuário.
