# Launcher Clássico — plano de implementação

> **Para agentes:** use superpowers:subagent-driven-development (recomendado)
> ou superpowers:executing-plans, tarefa por tarefa. Passos com caixas
> (`- [ ]`). Antes de explorar código, consulte o grafo
> (`/media/disco-local/ArchR/.tools/graphify/bin/graphify query "<pergunta>"
> --graph /media/disco-local/ArchR/graphify-out/graph.json`); ele indexa a
> cópia `archr-launcher/`, não `launcher-integration/`, então confirme cada
> achado no código deste repositório.

**Objetivo:** um segundo launcher, **Clássico** (binário
`archr-launcher-mini`), só texto e linhas em 4 tons no estilo das telas do
Game Boy, com todas as funções de sistema do launcher padrão, **≤ 16 MB de
VmRSS a 640×480** e zero de memória da GPU. O usuário escolhe um ou outro no
primeiro boot e em Configurações › Sistema, nos dois sentidos.

**Arquitetura:** o mesmo estado, outra pintura (opção B da spec).
`archr-ui` e `archr-launcher` ganham a feature `sdl` (padrão ligada); sem
ela, sobra o **núcleo** (máquinas de estado, serviços, workers). A cola do
laço principal sai de `archr-launcher/src/main.rs` para `archr_launcher::host`
(um `Host` dono do estado do laço e uma trait `Frontend` para o que é
pintura, som e arte). O estado de tela que não é pintura (idioma, aviso,
toasts, sessão de app, lobby, tela de descanso, leituras de estado) sai de
`Ui` para `archr_ui::shell::Shell`. O padrão vira um `Frontend` SDL; o
Clássico, um `Frontend` `wl_shm` em software (crate nova `crates/archr-mini`).

**Tecnologia:** Rust 2021 (workspace, SemVer único), SDL2 só no padrão;
no Clássico `smithay-client-toolkit` 0.19 sem features (o mesmo do
`archr-osd`), `wl_shm` com 2 buffers, fonte bitmap Fusion Pixel 10/12 px
(OFL 1.1) embutida, `poll()` sobre Wayland + entrada + `eventfd` + `timerfd`.
Controle na fase 1 com SDL2 só no subsistema `GAMECONTROLLER` (sem vídeo).

**Spec:** `docs/superpowers/specs/2026-12-28-launcher-minimal-design.md`,
inclusive "Decisões do Douglas (28/12/2026)". **Maquetes são contrato:**
`docs/launcher-minimal/maquetes/` (`index.html`, `png/`, `check.txt`,
`lib.js` é a referência do renderizador).

## Restrições globais

- Industrial e enxuto: nada de clone por quadro, caches com limite, medir
  memória (RSS ≥ 20 min antes de publicar). Nunca mais lento que hoje.
- Toda mudança sobe a versão do workspace (`Cargo.toml`, SemVer) e os
  docs com "hoje X.Y.Z" (`docs/modulos.md`, `docs/temas.md`).
- Nunca `cargo fmt -p`: `rustfmt --edition 2021 <arquivos mexidos>`.
- Testes: `cargo test --workspace` (pesado: com
  `systemd-run --user --scope -p MemoryMax=12G -p MemorySwapMax=0 choom -n 1000 --`).
- Commits: `git -c user.name="Douglas Teles" -c user.email="dga.teles@gmail.com" commit <caminhos explícitos>`,
  mensagem `X.Y.Z: <o que muda>`, sem atribuição de IA. Sem push, sem
  pacote de sistema, sem publicar (essas etapas são do Douglas).
- O padrão não muda de comportamento em nenhuma fase: capturas douradas
  (`crates/archr-ui/tests/golden/`) e todos os testes passam iguais.
- Nada visível cita Nintendo/Game Boy; o nome é "Clássico".
- Strings novas nos 6 idiomas (`locales/*.toml`: en, pt_BR, es, de, ru, zh_CN).

## Foco da revisão

1. Fase 0: diferença de comportamento zero no padrão (ordem das operações
   do laço preservada linha a linha; mesmas esperas; mesmos sons).
2. Núcleo sem SDL de verdade: `cargo tree -e normal` sem `sdl2` com
   `--no-default-features`.
3. Memória do Clássico: nenhum `Vec` crescendo por quadro, caches com teto,
   nada de `/dev/mali0`.
4. Paridade: o `match` exaustivo de `settings::Id` (Clássico ou
   `PERSONALIZACAO`) e as maquetes.

---

## Fase 0 — núcleo sem SDL (refatoração pura)

Termina testável: os testes de todas as crates passam como na linha de base,
as capturas douradas batem pixel a pixel, `cargo check --no-default-features`
das libs passa sem `sdl2` no grafo, o binário release tem o mesmo tamanho
(±1%).

### Tarefa 0.1 — linha de base

**Arquivos:** nenhum (notas em `/home/douglas/archr-build/tmp/classico-work/`).

- [x] `cargo test --workspace --no-fail-fast` → guardar o total de testes
      por binário (`baseline-tests.log`).
- [x] `cargo build --release -p archr-launcher` → tamanho de
      `target/release/archr-launcher` (`stat -c %s`).
- [x] RSS do padrão no console .22: só leitura (`/proc/<pid>/status`); o
      binário novo não é instalado (fase 0 não toca no console).

### Tarefa 0.2 — feature `sdl` em `archr-ui`

**Arquivos:** `crates/archr-ui/Cargo.toml`, `crates/archr-ui/src/lib.rs`,
`pad.rs`, `input.rs`, `blackbox.rs`, `settings/mod.rs` (reexporta `render`),
testes unitários que usam SDL.

**Interface:**
```toml
[features]
default = ["sdl"]
sdl = ["dep:sdl2", "dep:image", "dep:ttf-parser"]
```
Módulos só com `sdl`: `render`, `settings::render`, `text`, `icons`,
`covers`, `badges`, `primitives`, `controllers`, `input` (as funções de
evento; `Repeat::press/poll/release/holding` ficam no núcleo),
`pad::{Pad::of, Pad::pressed}` e a parte de evento de `Remap`,
`blackbox::count`. O resto compila sem SDL.

- [x] Teste que falha primeiro: `cargo check -p archr-ui --lib --no-default-features` (falha: `sdl2` não existe).
- [x] Gating com `#[cfg(feature = "sdl")]`, sem mover código.
- [x] `cargo check -p archr-ui --lib --no-default-features` e
      `cargo test -p archr-ui --lib --no-default-features` passam;
      `cargo tree -p archr-ui --no-default-features -e normal | grep -c sdl2` = 0.
- [x] `cargo test -p archr-ui` (com SDL) igual à linha de base.

### Tarefa 0.3 — feature `sdl` em `archr-launcher`

**Arquivos:** `crates/archr-launcher/Cargo.toml`, `src/lib.rs`,
`src/audio.rs`, `src/preview.rs`.

**Interface:**
```toml
[features]
default = ["sdl"]
sdl = ["dep:sdl2", "archr-ui/sdl"]
[[bin]]
name = "archr-launcher"
required-features = ["sdl"]
```
`archr-ui = { path = "../archr-ui", default-features = false }`.
`audio::Audio` (SDL_mixer) e `preview` só com `sdl`; as funções de escolha
de som (`browse`, `settings`, `by_button`, `Mark`, `saved`, `saved_music`)
ficam no núcleo (o Clássico toca os bipes dele pelas mesmas regras).

- [x] Falha primeiro: `cargo check -p archr-launcher --lib --no-default-features`.
- [x] Gating; `cargo check`/`cargo test --lib --no-default-features` passam;
      `cargo tree -p archr-launcher --no-default-features -e normal | grep -c sdl2` = 0.
- [x] `cargo test -p archr-launcher` igual à linha de base.

### Tarefa 0.4 — `archr_ui::shell::Shell`

**Arquivos:** novo `crates/archr-ui/src/shell.rs`; `render.rs` e
`render/*.rs`, `settings/render*.rs` (acesso `self.shell.x`); chamadores em
`archr-launcher/src/{main,transition,roms_move}.rs` e nos testes
(`ui.shell.x`).

**Interface:**
```rust
/// O estado de tela que não é pintura: o mesmo nos dois launchers.
pub struct Shell {
    pub catalog: I18n,
    pub loading: bool,
    pub banner: Option<String>,
    pub dongle: Option<usb::Card>,
    pub toasts: toast::Toasts,
    pub screenshot: Option<PathBuf>,
    pub lobby: Option<netplay::Lobby>,
    pub transition: Option<String>,
    pub moonlight: Option<moonlight::State>,
    pub idle: Option<idle::View>,
    pub app: Option<apps::Session>,
    pub status: Option<status::Status>,
}
impl Shell {
    pub fn wifi_enabled(&self) -> bool; pub fn bluetooth_enabled(&self) -> bool;
    pub fn support(&self) -> Option<&support::Support>; pub fn online(&self) -> bool;
    pub fn radios(&self) -> status::Radios; pub fn take_wifi_change(&mut self) -> Option<bool>;
    pub fn wifi_network(&self) -> Option<String>; pub fn usb_seq(&self) -> u64;
    pub fn wifi_refresh_signal(&self) -> Option<impl FnOnce() + Send + 'static>;
}
// Ui { pub shell: Shell, ... }  (Ui mantém métodos que delegam, para não
// mudar a API pública usada pelos testes de captura)
```
- [x] Falha primeiro: teste unitário `shell::tests::a_new_shell_is_quiet`
      (sem `sdl`: `Shell::default()` sem aviso, sem app, sem status).
- [x] Mover os campos; o compilador acha cada acesso (renomeação mecânica).
- [x] `cargo test -p archr-ui` e capturas douradas iguais.

### Tarefa 0.5 — `archr_launcher::host`

**Arquivos:** novo `crates/archr-launcher/src/host.rs` (núcleo, sem SDL);
`src/main.rs` encolhe para o `Frontend` SDL e o laço de eventos.

**Interface:**
```rust
pub struct Options { pub windowed: bool, pub window_size: (u32, u32),
    pub roms_screen: bool, pub script: Option<String> }
pub enum Parsed { Run(Options), Done }
pub fn parse_args(args: impl Iterator<Item = String>, name: &str) -> Result<Parsed, String>;

/// O que o laço pede de quem desenha: pintura, som, arte e controles.
pub trait Frontend {
    fn shell(&mut self) -> &mut Shell;
    fn tick(&mut self) -> bool; fn animating(&self) -> bool; fn snap_animations(&mut self);
    fn theme_dir(&self) -> Option<&Path>;
    fn apply_look(&mut self, look: &Appearance, theme: &Theme,
        theme_dir: Option<PathBuf>, reload: bool) -> Result<(), String>;
    fn forget_art(&mut self, art: Forget);           // Covers | Rescraped | Shots
    fn set_remap(&mut self, remap: Remap, face_letters: [char; 4]);
    fn controller_configuration(&self) -> String;
    fn holding(&self) -> bool; fn is_held(&self, b: Button) -> bool;
    fn repeats(&self) -> u32; fn clear_repeat(&mut self);
    fn sound(&mut self, cue: Sound);
    fn configure_sounds(&mut self, on: bool, volume: u8, music: bool);
    fn sound_focus(&mut self, system: Option<&str>, now: Instant);
    fn hold_music(&mut self, held: bool); fn poll_sounds(&mut self); fn wake_sounds(&mut self);
}
pub struct Startup { theme, base, theme_dir, library, netplay, cheevos, mangohud, start }
pub fn open(paths, began, Startup, &mut Shell) -> Opening;   // antes do 1º quadro
impl Opening { pub fn start(&mut self, paths, language) -> (Modules, Option<SystemCfg>); }
pub struct Host { pub app, pub library, pub settings, pub modules, pub theme,
    pub dirty, pub deferred, /* … o estado do laço sem SDL … */ }
impl Host {
    pub fn new(paths, Opening, Modules, Option<SystemCfg>, size) -> Self;   // depois do som
    pub fn poll(&mut self, fe: &mut impl Frontend) -> Result<(), String>;
    pub fn idle_screen(&mut self, fe, scripted: bool) -> Vec<PathBuf>;
    pub fn app_screen(&mut self, shell: &Shell, pictures: bool) -> (Option<PathBuf>, Vec<PathBuf>, Option<PathBuf>);
    pub fn script_ready(&self, shell: &Shell) -> bool; pub fn place(&self, shell: &Shell) -> &'static str;
    pub fn wait_ms(&self, now: Instant) -> u32;
    pub fn after_input(&mut self, pressed: bool, button: &mut Option<Button>, fe);
    pub fn closing(&mut self, close_requested: bool, button: &mut Option<Button>, fe) -> bool;
    pub fn press(&mut self, button: Button, fe) -> Result<Option<Outcome>, String>;
    pub fn settle(&mut self, close: bool, outcome: Option<Outcome>) -> Option<Outcome>;
    pub fn before_handoff(&mut self, outcome: Option<&Outcome>, terminal: bool, shell: &mut Shell) -> HandOff;
    pub fn after_handoff(&mut self, handoff: HandOff, fe);
}
pub fn is_terminal(&Outcome) -> bool;
pub fn lobby_input(..); pub fn app_input(..); pub fn app_art(..);
pub fn details_art(..); pub fn badge_paths(..); pub fn cover_paths(..);
pub fn pause_hotkeys(..); pub fn init_logging(name: &str); pub fn unix_millis() -> u64;
```
A ordem das operações de cada passada do laço é a de hoje, linha a linha;
o que é SDL (capas, vídeo, `ui.draw_with_settings`, eventos, `transition`)
fica em `main.rs` e é chamado no mesmo ponto. `transition::apply` (flush do
Store, hand-off, systemctl) fica no binário nesta fase: os testes do binário
usam `#[cfg(test)]` para nunca chamar o systemctl de verdade, e essa costura
não passa para a lib sem trocar (tarefa 1.0).

- [x] Falha primeiro: `host::tests::parse_args_*` (os mesmos erros de hoje:
      `--window-size`, `--script` sem `--windowed`, argumento desconhecido) e
      `host::tests::lobby_input_closes_and_joins`.
- [x] Mover; `main.rs` usa `host`.
- [x] `cargo check -p archr-launcher --lib --no-default-features` (o `host`
      compila sem SDL); testes completos iguais à linha de base
      (inclusive `transition::tests`, que roda o laço de verdade, e
      `tests/windowed.rs`, que roda o binário com `--script`).

### Tarefa 0.6 — versão, medida e commit

- [x] `Cargo.toml` 0.21.4; `docs/modulos.md` e `docs/temas.md` "hoje 0.21.4".
- [x] `cargo build --release -p archr-launcher`: tamanho ±1% da linha de base.
- [x] `rustfmt --edition 2021` só nos arquivos mexidos.
- [x] Commits `0.21.4: …` com caminhos explícitos.

---

**Resultado da fase 0 (27/12):** commits f549b7c9 e 4af8234d (0.21.4).
Testes do workspace iguais à linha de base (2 884 passam = 2 880 + 4 novos;
as mesmas 6 falhas de antes: 5 em `archr-player/tests/onboarding.rs`,
`novidades.toml` parado em 0.21.0, e 1 em `archr-ui/tests/settings.rs`, o
rodapé sem `A`); capturas douradas iguais; núcleo sem `sdl2` no grafo
(`archr-ui` 359 e `archr-launcher` 255 testes de lib sem SDL); binário
release 10 495 248 bytes contra 10 512 824 (−0,17%); RSS no PC (offscreen,
biblioteca vazia) 116,3–116,4 MB contra 116,2–118,1 MB.

## Fase 1 — esqueleto do `archr-launcher-mini`

Termina testável: no .22, sob o sway, o Clássico abre a lista de sistemas,
navega com o controle, lê o idioma, sai com B na raiz por SELECT+START como o
padrão; VmRSS medido; primeiro quadro medido; capturas determinísticas
batem com `m00`, `m01`, `m01b` (640×480).

### Tarefa 1.0 — hand-off no núcleo

**Arquivos:** `crates/archr-launcher/src/transition.rs` (binário) →
`host::handoff_outcome(library, outcome, controllers, env)` na lib.
O núcleo faz o flush do Store, o `library.handle` e as ações de energia; o
binário só solta o som, desenha o aviso e o erro. Os caminhos de teste do
`systemctl`, `001-functions` e `archr-fake-suspend` passam a vir de um
`PowerEnv` (produção: `Paths::at`; testes: as variáveis `ARCHR_TEST_*`),
nunca de `cfg(test)` da lib.

- [ ] Falha primeiro: teste de lib que roda `Suspend` com um `PowerEnv` de
      teste e confere o comando gravado (sem tocar no systemctl real).
- [ ] `transition::tests` do binário iguais.

### Tarefa 1.1 — crate `archr-mini`

**Arquivos:** `crates/archr-mini/{Cargo.toml,src/main.rs}`, membro do
workspace; dependências: `archr-launcher` e `archr-ui` com
`default-features = false`, `archr-io`, `archr-config`, `archr-index`,
`smithay-client-toolkit = { version = "0.19", default-features = false }`.
Binário `archr-launcher-mini`.

- [ ] Teste: `cargo tree -p archr-mini -e normal | grep -c "sdl2\|freetype\|mali"` = 0
      (exceto `sdl2` com a feature `pad`, tarefa 1.5).

### Tarefa 1.2 — `font`: Fusion Pixel 10/12 embutida

**Arquivos:** `crates/archr-mini/src/font.rs`, `crates/archr-mini/fonts/`
(`f10.bin`, `f12.bin`, `OFL.txt`), `tools/mini-font.js` (gera os `.bin` a
partir de `docs/launcher-minimal/maquetes/font/f10.json`/`f12.json`, o mesmo
subconjunto das maquetes).

**Interface:** `Font::get(size: Size, ch: char) -> Option<Glyph<'static>>`
(largura de avanço, bitmap 1 bit, deslocamento); `Font::width(&str)`;
`Font::ellipsize(&str, max) -> Cow<str>`; `include_bytes!`, busca binária
por `char`, sem alocação.

- [ ] Falha primeiro: `font::tests::every_locale_char_is_covered` (lê
      `locales/*.toml` exceto zh_CN; todo caractere existe na fonte; spec §9).
- [ ] `font::tests::widths_match_the_mockups` (larguras de 10 frases das
      maquetes, valores tirados de `lib.js`).
- [ ] CJK: `/usr/share/archr-launcher/mini/cjk-10.bin`/`-12.bin` por `mmap`
      só com zh_CN (`tools/subset-cjk.py` já existe; estender).

### Tarefa 1.3 — `paint`: grade lógica de 2 bits e paletas

**Arquivos:** `crates/archr-mini/src/paint.rs`, `palette.rs`.

**Interface:** `Grid { w, h, px: Vec<u8> }` (2 bits/pixel, empacotado);
`Grid::scale(w, h, large_text: bool) -> u32` = `max(2, floor(min(L/320, A/240)))`
(+1 com "Texto grande"); `fill`, `hline`, `vline`, `rect`, `double_box`,
`text(x, y, &str, Size, Tone)`, `bar(tone 3, texto no tom 0)`,
`blit_to(&mut [u8], stride, Format, Palette, dirty_rows)`;
`Palette::{Verde, Cinza, Ambar, Contraste}` com os 4 tons das maquetes p1–p4.
Linhas sujas por faixa (`dirty_rows`), conversão e ampliação só delas.

- [ ] Falha primeiro: `paint::tests::scale_table` (640×480→2/320×240,
      720×720→2/360×360, 1024×768→3/341×256, 480×320→2/240×160; com texto
      grande +1, nunca menos que 160 lógicos de largura).
- [ ] `paint::tests::blit_has_four_colors` e `golden_m01` (PNG de referência
      gerado pelo próprio renderizador, comparado com `png/m01-*.png` das
      maquetes: mesmo pixel; diferenças documentadas e aprovadas).

### Tarefa 1.4 — `wl`: janela `wl_shm` sob o sway

**Arquivos:** `crates/archr-mini/src/wl.rs` (modelo: `crates/archr-osd/src/main.rs`).

**Interface:** `Window::open(app_id = "archr-launcher") -> (Window, EventQueue)`;
xdg toplevel em tela cheia; 2 buffers `SlotPool`; `present(&Grid, dirty)`
com `damage_buffer` só nas linhas mudadas; XRGB8888, RGB565 se o sway
anunciar (medir); `frame callback` só enquanto o direcional repete.

- [ ] Teste manual no .22 (cópia do binário em `/storage/tmp`, sessão parada
      só com ok do Douglas; ver "Riscos"): abre, nenhum `/dev/mali0` em
      `/proc/<pid>/fd`.

### Tarefa 1.5 — entrada e laço

**Arquivos:** `crates/archr-mini/src/{input.rs,main.rs}`.

- Controle: SDL2 só `GAMECONTROLLER` (feature `pad` da crate, padrão), o
  mesmo `SDL_GAMECONTROLLERCONFIG_FILE`, `pad::Remap` do núcleo
  (Controles › Botões do menu); `Repeat` sem SDL (hoje `archr_ui::input::Repeat` guarda `Keycode` do SDL: separar a contagem da origem do evento).
- Teclado: `wl_keyboard` (setas, Enter, Esc, Backspace; texto pelo xkb do sway).
- Laço: `poll()` sobre o fd do Wayland, o `eventfd` dos workers e um
  `timerfd` (relógio por minuto, bateria a cada 30 s, repetição). Sem laço
  de quadros. Implementa `host::Frontend` (fase 0) e chama `Host::poll` /
  `Host::press` como o padrão.

- [ ] Falha primeiro: `input::tests::held_down_repeats_like_the_full_launcher`
      (mesmos 300 ms/intervalos de `archr_ui::input::Repeat`).
- [ ] `tests/mini_script.rs`: `--script` + `--capture` gravam PNGs
      determinísticos sem Wayland (backend de memória), como o `--script`
      do padrão.

### Tarefa 1.6 — medida da fase

- [ ] No .22: VmRSS em repouso, `smaps_rollup`, primeiro quadro (ms desde o
      `exec`), sway antes/depois (`MemAvailable`). Decidir RGB565 e evdev
      direto (se SDL de controle passar de 2 MB). CSV em
      `/home/douglas/archr-build/tmp/classico-work/`.
- [ ] Versão 0.22.0 (binário novo = recurso novo).

---

**Resultado da fase 1 (28/12, 0.21.5):** commits d4343954 (hand-off no
núcleo), 5e7b44c4 (crate `archr-mini`). No .22 (R36S Clone, 640×480), em
lugar da sessão por 60 s: primeiro quadro em 118 ms, **VmRSS 15,5 MB**
(RssAnon 6,7, RssFile 6,4, RssShmem 2,4; Pss 12,8), nenhum `/dev/mali0`,
nenhum contexto Mali do PID; o padrão na mesma hora: 109 MB. As 12
capturas (m00, m01, m01b × 4 resoluções) batem pixel a pixel com as
maquetes. Desvios: controle por evdev direto (não SDL: os nomes de
controle do launcher já são os do evdev, e o archr-osd já lê assim), grade
de 1 byte por pixel (77 kB a 320×240, mais simples que 2 bits), "Continuar"
como primeira linha ficou para a 2.1, o GUID SDL dos controles para o jogo
(sem o CRC do nome) falta conferir contra o padrão, binário de 7,3 MB
(aarch64; o núcleo traz scraper, conquistas e módulos), sem `--script` ainda
(tarefa 1.5, teste de roteiro, passa para a fase 2), glifos de `‹ ›` como
`< >` e "简体中文" à espera dos glifos CJK.

## Fase 2 — telas de jogo

Termina testável: capturas de `m01`–`m05`, `m11`, `m12`, `m13` em 4
resoluções batem com as maquetes; fluxo completo jogar → voltar no .22.

- **2.1 `views::systems`** (m01, m01b): lista com contagem e painel de texto
  à direita (≥ 320 lógicos) ou linha de informação; **"Continuar" é a
  primeira linha** (último jogo, `resume::switcher` com 1); coleções,
  Moonlight, Módulos, apps, Arquivos, Archer Player, Ferramentas; ocultar,
  mover, restaurar ordem.
- **2.2 `views::games`** em dois modos: **lista** (m02) e **prateleira**
  (linhas de "lombadas"/cartões só com texto). Ajuste novo
  `launcher.mini.games_view = list|shelf` (dono: archr-config; aparece no
  Clássico em Sistema › Clássico, nunca no padrão). Pastas (ícone de pasta
  em linhas), favoritos primeiro, L1/R1 página/letra. Teste: o modo vem do
  ajuste e sobrevive a sair e voltar.
- **2.3 `views::menu_y`** (m03): os mesmos `QuickItem` do núcleo;
  Screenshots **só lista** (data, tamanho, apagar), sem tela cheia e sem
  "Usar captura".
- **2.4 `views::details`** (m04): descrição com rolagem (`details_overflow`
  devolvido ao `App` como no padrão), fatos, tempo jogado, "Mais de…".
- **2.5 `views::search` e teclado** (m05): `archr_ui::keyboard` com teclas de
  linha; senha oculta (m07b, reaproveitado na fase 3).
- **2.6 saves, conquistas (sem selos), troca rápida (HOME), retomar ao
  ligar, Start (m11), avisos (m10b), diálogos de borda dupla, tela de
  descanso (m13)**.
- Teste que falha primeiro em cada view: captura determinística
  (`tests/mini_golden.rs`, PNG em `crates/archr-mini/tests/golden/`) contra
  um `FakeData` de `archr-ui/tests/common`; a conferência das maquetes
  (`check.txt`: sem glifo faltando, sem texto fora/sobreposto, ≤ 4 cores)
  vira teste Rust sobre a grade.

**Resultado da fase 2 (28/12, 0.21.6):** commits bfaa3749, d50ec2c3,
f27b36f9, 9bb4ce21. Continuar como 1ª linha, listas em lista ou prateleira
(maquete m02b nova, a aprovar), detalhes sem fatos sem a segunda linha, menu Y, detalhes, busca com teclado,
`--headless`/`--script`/SNAPSHOT. Maquetes m00–m05 (32 telas) iguais pixel
a pixel. No .22 o hand-off do mesmo jogo saiu idêntico ao do padrão
(mesmo `-p1guid`); VmRSS 15,7 MB. Ficaram para depois (2.6): saves,
conquistas, troca rápida, Start, descanso e diálogos.

## Fase 3 — Configurações

Termina testável: toda página abre, toda linha muda e grava o mesmo
`system.cfg` que o padrão; m06, m07, m07b, m09 batem com as maquetes.

- **3.1 `settings::minimal_tree`** em `archr-ui` (núcleo): mesma árvore, sem
  Aparência; "Avisos" em Sistema; Sistema › **Clássico** com Paleta (4),
  Texto grande, Sons (Ligado/Desligado), Modo das listas (lista/prateleira).
  Teste que falha primeiro: `every_id_is_minimal_or_personalization`, um
  `match` exaustivo sobre `Id` (ajuste novo sem decisão não compila).
- **3.2 `views::settings`**: linhas `toggle` como "Ligado/Desligado",
  `value ‹ ›`, `slider` em barra de linha, `progress`, `keyboard`, `page`.
  Wi-Fi (barras de sinal em linhas), Bluetooth, armazenamento (uso em barra),
  testar o controle (círculos em linhas), Imagem (aviso "vale para os jogos").
- **3.3 Scraper no Clássico só texto**: com `launcher.ui=minimal`, as caixas
  de Mídia ficam desligadas para a coleta (sem apagar a escolha do padrão);
  teste no `archr-launcher::settings` (núcleo).

**Resultado da fase 3 (28/12, 0.21.7):** `Settings::minimal` (raiz sem
Aparência; Sistema com Clássico e Avisos; `Id::personalization`, um `match`
sem `_` sobre os 283 Ids), página Sistema › Clássico (Paleta, Texto grande,
Bipes, Listas de jogos, gravados em `launcher.mini.*` e aplicados na hora),
Configurações em texto (raiz m06, páginas de linhas com painel m09, Wi-Fi
m07, teclado m07b, listas abertas), coleta só de texto com
`launcher.ui=minimal`. Maquetes m06, m07, m07b, m09 iguais pixel a pixel.
Ficam com o aviso "chega numa próxima versão": Sobre o console (grade),
loja de temas/módulos, módulos, MangoHud, testar controle, calibrar,
atualizações (pacotes), relatórios, BIOS, importação do RetroArch, ROMs,
Bluetooth (aparelhos), diálogos de confirmação.

## Fase 4 — módulos, apps, loja, avisos, OSD e sons

Termina testável: Itch.io aberto em texto (m08b), loja de módulos com
permissões, bateria fraca (m10), avisos, OSD em 4 tons, bipes.

- **4.1 Apps (API 4)** em texto: coleção, `chips` como abas L/R, detalhe,
  `transfer`, `screen.qr` em pixels de 2 tons (`qrcodegen`, já no
  `archr-ui`), `toast/confirm/busy/offline`. `image`/`gallery` nunca lidas.
  Campo opcional `initialize.display = {kind: "text", images: false}`
  (docs/modulos.md, site, skill de módulos; testes em `tests/apps.rs`).
- **4.2 Loja de módulos** (m08): lista e detalhe sem `preview.png`.
- **4.3 Bateria fraca e avisos** (m10, m10b), Moonlight e lobby de netplay em texto.
- **4.4 archr-osd em 4 tons**: com `launcher.ui=minimal`, o host publica a
  paleta escolhida em `appearance::publish_osd_theme` (o arquivo que o OSD
  já lê) com 4 cores e sem cantos; teste em `crates/archr-osd` (look).
- **4.5 Sons**: bipes curtos **sintetizados** (onda quadrada/pulso com
  envelope, gerados em código, nenhum som copiado), um por `sounds::Event`
  usado pelo padrão (as mesmas regras `audio::browse/settings/by_button`
  do núcleo); saída por ALSA/PipeWire sem SDL_mixer (medir: abrir a saída
  só ao tocar e fechar após 2 s parado). Ajuste "Sons" Ligado/Desligado.
  Teste: `sounds::tests::every_cue_is_short_and_original` (duração ≤ 120 ms,
  amostras geradas pela função, determinísticas).

## Fase 5 — troca de launcher e volta segura

Termina testável: `session/test-session.sh` cobre as trocas e as 3 falhas
nos dois sentidos; no .22, trocar leva ~1 s sem reiniciar.

- **5.1 Ajuste `launcher.ui`** (`full|minimal`, ausente = `full`) em
  `archr-config` (mesmo dono, escrita atômica); Restaurar ajustes e padrões
  de fábrica apagam a chave.
- **5.2 Linha nos dois launchers**: Sistema › Tipo de launcher
  ‹ Padrão | Clássico › (no padrão, linha `value` em Sistema, nada em
  Aparência — decisão 4), pergunta m09b ("Cancelar" no foco), "Trocar"
  grava e sai com 0 sem `next` (caminho do "Reiniciar o launcher").
- **5.3 Sessão** (`session/archr-launcher-session`, neste repositório):
  escolhe o binário por `launcher.ui` a cada volta (com
  `/usr/bin/archr-launcher-mini` presente); grava o nome certo no arquivo de
  kill do `input_sense`; `archr-error-report launcher <tipo> <código>`;
  conta falhas seguidas **por tipo**; **3 falhas do escolhido → abre o
  outro, nos dois sentidos** (decisão 5), grava a chave, deixa
  `/run/archr-launcher/fallback` e o outro mostra o aviso (m09c). A lógica
  das 10ª/20ª falhas sem vídeo continua. Testes em `session/test-session.sh`
  (falha primeiro: "três saídas com erro do mínimo abrem o padrão").
- **5.4 Primeiro boot** (decisão 7): pergunta única "Padrão ou Clássico" na
  primeira abertura dos dois launchers (marca em `/storage/.config/
  archr-launcher/`); teste no núcleo (`state`), maquete nova antes do código
  (regra das maquetes). Revisto em 28/12 (0.21.13): só em instalação nova;
  a sessão grava `launcher.ui=full` e a marca sem perguntar quando um
  launcher já rodou ali (cache ou pasta do launcher com algo dele).
- **5.5 Pacote**: os dois binários no mesmo pacote `archr-launcher` (o
  `package.mk` fica em `distribution/`, fora deste repositório: anotar para
  o Douglas; não construir pacote).

**Resultado das fases 4 e 5 (28/12, 0.21.8 e 0.21.9):** commits da851d85
(maquetes m14–m21, propostas), 64cb0583 (apps API 4 em texto com QR,
lojas, Sobre, MangoHud, testar/calibrar controle, pacotes, Bluetooth,
lobby, Moonlight, avisos, bateria fraca, OSD em 4 tons, bipes
sintetizados), 91c6f999 e 66a60e58 (launcher.ui nos dois, pergunta de
primeiro boot m21, volta segura nos dois sentidos na sessão, m09c). Fora
do feito: o campo `initialize.display` do protocolo de módulos (docs de
módulos), o tipo do launcher no `archr-error-report` (o script é do
`distribution/`), apagar `launcher.ui` em Restaurar padrões de fábrica,
o `package.mk` com o segundo binário. Maquetes: m00–m21, 63 telas iguais
pixel a pixel. .22: VmRSS 15,9 MB.

## Fase 6 — verificação de memória e paridade

Termina testável: CSV padrão × Clássico no relatório; metas da spec §5.

- **6.1 `tools/mini-mem.sh`**: em repouso 60 s (VmRSS, VmHWM, RssAnon,
  RssFile, `smaps_rollup`, `fd` sem mali, `gpu_memory` sem o PID); 20 min
  parado com amostra a cada 30 s (inclinação ≤ 0); rolar 2 000 jogos; abrir
  todas as páginas de Configurações; busca; Itch.io; coleta de 50 jogos;
  abrir e fechar jogo 10×. Intercalar padrão e Clássico no .22 e no .16.
- **6.2 Metas**: ≤ 16 MB a 640×480; ≤ 20 MB em qualquer tela/biblioteca até
  10 000 jogos; VmHWM ≤ 24 MB; zero GPU; volta do jogo nunca mais lenta.
- **6.3 Paridade**: tabela da spec §10 conferida item a item; capturas do
  console comparadas com as maquetes (contrato).
- **6.4 Imagem gravada e testada do zero** antes de publicar (regra).
  Publicar como update é do Douglas (changelog do site, docs "hoje X.Y.Z").

**Resultado da fase 6 (28/12, 0.21.10–0.21.12, só no .22):**
`tools/mini-mem.sh` (cenas por roteiro numa raiz-sandbox com 2 000 jogos;
nada do console é tocado), padrão 0.21.3 × padrão 0.21.10 × Clássico,
intercalados, duas rodadas, e 20 min parado de cada um.

- Padrão antes × depois da refatoração (média de 2 rodadas): VmRSS em
  repouso 68,5 × 68,8 MB (+0,5 %), rolando 78,1 × 79,2, Configurações
  77,6 × 73,8, busca 77,4 × 77,7; 20 min 76,1 × 75,9 MB, inclinação 410 ×
  403 kB/min (as duas iguais: cresce em RssFile, páginas do libmali e
  das fontes, não em anon). Quadro: média 14,6 × 14,5 ms rolando, 20,5 ×
  20,5 em Configurações; p95 dentro do ruído. Primeiro quadro 393 × 387 ms.
- Clássico 0.21.10: 16,2 MB parado, mas 17,2–17,9 MB depois de abrir uma
  lista, Configurações ou busca (uma arena de malloc por thread). 0.21.11
  (uma arena, trim a 128 KiB): 11,8 MB parado, 12,7 MB pico, 12,0 MB após
  20 min (inclinação 3 kB/min), 0 fd do Mali, primeiro quadro ~115 ms.
  10 000 jogos: VmHWM 19,3 MB (a varredura), 13,9 MB depois.
  Outras telas (sem Wayland + 2 buffers XRGB): 720×720 ≈ 14,4 MB,
  1024×768 ≈ 16,4 MB, 480×320 ≈ 11,5 MB.
- Fora: o .16 (sem botões nele), Itch.io, coleta de 50 jogos e abrir/fechar
  jogo 10× (roteiro no .22 não aperta A em jogo); paridade item a item
  (6.3) e imagem gravada (6.4).
- Lado do sistema (builders RK3326 ef9eb5db46, RK3562 222ace0965):
  `archr-launcher` compila e instala `archr-launcher-mini`; archr-error-report
  nomeia o launcher (ARCHR_LAUNCHER_UI da sessão, senão `launcher.ui`);
  archr-report põe `launcher:` no estado; hotplug HDMI e boot rápido veem
  os dois; "Restaurar ajustes do launcher" apaga `launcher.ui` (0.21.12) e
  os padrões de fábrica já apagam o system.cfg inteiro.

## Estimativa (dias de trabalho, com testes no console)

| Fase | Dias | O que pesa |
|---|---|---|
| 1 | 2–3 | hand-off no núcleo, `wl_shm`, fonte e grade, entrada, medida no .22 |
| 2 | 3–4 | sistemas, jogos (lista e prateleira), menu Y, detalhes, busca, saves, Start, descanso; dourados em 4 resoluções |
| 3 | 2–3 | árvore do Clássico com `match` exaustivo, ~250 linhas em texto, Wi-Fi, testar controle |
| 4 | 2–3 | apps API 4 em texto, QR, loja, OSD em 4 tons, bipes sintetizados e saída de som |
| 5 | 1–2 | `launcher.ui`, sessão com volta segura nos dois sentidos, primeiro boot (maquete antes) |
| 6 | 1–2 | `tools/mini-mem.sh`, 20 min em 2 consoles, CSV, paridade |
| **Total** | **11–17** | |

## Riscos e pontos em aberto

- Fase 1+ no console: rodar um segundo launcher sob o sway exige parar a
  sessão ou rodar ao lado; fazer com backup e rollback, no .22 (dono
  liberou testes por script no .10/.14, nunca no .16).
- Modo texto do Archer Player e do Arquivos (decisão 9) fica para depois da
  fase 6, num plano próprio.
- `package.mk` do pacote `archr-launcher` vive em `distribution/`, fora deste
  repositório.
