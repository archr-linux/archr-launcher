# Arch Player: parity checklist

Source: KPlayer v2.2.1 inventory (kaiaum01, GPL-2.0), 08/12/2026. Rule: no KPlayer feature may be removed. `done` needs evidence seen on a console; `replaced` only for the deviations decided in `docs/superpowers/specs/2026-12-08-arch-player-design.md`. Check with `python3 tools/arch-player/check_parity.py docs/arch-player/paridade.md`.

## Status

| ID | Feature | Screen | Status | Evidence |
|---|---|---|---|---|
| F001 | Boot splash com barra de progresso, 4 chips e versão (S00). | S00 | doing | 2026-12-11 (plan 3, Task 18, PC only): S00 as the mock-up at three sizes: mark, version, bar and KPlayer's stage texts, chips Biblioteca/Rádio/IPTV lit as their warm-ups (disk only) end, Placar with the last; no minimum time, at most 3 s; `--open FILE` skips it. Console timing pending (Task 20). 2026-12-11 (plan 3, Task 20): 0.15.17 installed on .14 and .16; .14/.16: the start reaches the home as fast as plan 2's entry (window 660 / 428 ms), the splash too short for a screen grab (warm-ups read kept files); needs the owner's checklist (teste.md row 25). |
| F002 | Boas-vindas: idioma 2x3 (6 idiomas) e seletor de tema ao vivo (S01). [Arch Player: languages are the system's; no theme picker] | S01 | doing | 2026-12-11 (plan 3, Task 18, PC only): S01 on the first run until Começar; Idioma and Tema show the system's language and theme, A/Left/Right on them say "Muda nas Configurações do Arch R"; Y the terms; X starts. 2026-12-11 (plan 3, Task 20): 0.15.17 installed on .14 and .16; .14/.16: with no preferences.json the app opens on S01 (grabbed at 875-918 / 595 ms); needs the owner's checklist (teste.md row 25). |
| F003 | Termos de uso em 5 páginas (S02). | S02 | doing | 2026-12-11 (plan 3, Task 18, PC only): five pages (KPlayer's titles, texts told for the Arch Player), Left/Right round, B/Y back to the caller; from S01, S03a/b and S10d/e (page 2), S03c/S03d (page 5), S10a. 2026-12-11 (plan 3, Task 20): 0.15.17 installed on .14 and .16; needs the owner's checklist (teste.md row 25). |
| F004 | Aviso de transparência antes de Rádio e IPTV (S03, alvos 7 e 8). | S03 | doing | 2026-12-11 (plan 3, Task 7, PC only): S03a/S03b over the home as the mock-ups at three sizes; asked once per version of the text (`NOTICE_VERSION` in `preferences.json`, owner decision 2; KPlayer asked every run); A accepts (Rádio Online/IPTV say "Em breve" until S11a/S12a exist), B back home with nothing saved, Y Termos "Em breve" until S02 (Task 18). 2026-12-11 (plan 3, Task 20): 0.15.17 installed on .14 and .16; needs the owner's checklist (teste.md row 29, 36, 37). |
| F005 | Aviso e desbloqueio da Seção +18 (S03, alvo 18). | S03 | doing | 2026-12-11 (plan 3, Task 20): 0.15.17 installed on .14 and .16; needs the owner's checklist (teste.md row 36) (and row 24 on the owner's console). |
| F006 | Aviso e confirmação para instalar/remover o Mini-Player de sistema, com reinício (S03, alvos 27 e 28) (!). | S03 | doing | 2026-12-11 (plan 3, Task 15, PC only): Opções › Geral "Mini-Player nos jogos" (ligado por padrão) pergunta S03e para ligar e S03f para desligar; `preferences.json` `mini_player`, lido pelo archr-osd a cada L3+R3, sem reinício (owner's decision 4; a injeção é F140 `replaced`). 2026-12-11 (plan 3, Task 20): 0.15.17 installed on .14 and .16; the player's archr-osd on .14 only; needs the owner's checklist (teste.md row 37). |
| F007 | Tutorial de comandos (8 linhas), na 1ª execução e em "Rever comandos" (S04). | S04 | doing | 2026-12-11 (plan 3, Task 18, PC only): owner's decision 8: every command of every screen on 16 pages (s04b-comandos-01..16 from controls.js, plus the empty lists' Y Tentar de novo); first run once, again from Opções › Geral › Rever comandos (back there). 2026-12-11 (plan 3, Task 20): 0.15.17 installed on .14 and .16; needs the owner's checklist (teste.md row 25). |
| F008 | Novidades da versão, uma vez por versão, com rolagem (S05). | S05 | doing | 2026-12-11 (plan 3, Task 18, PC only): data/novidades.toml inside the app, shown once per version (seen_version), Up/Down move, A/B close. 2026-12-11 (plan 3, Task 20): 0.15.17 installed on .14 and .16; needs the owner's checklist (teste.md row 25). |
| F009 | Início com 6 cards (estilo Original), saudação reativa ao clima, mini-player e card de clima grande, invertíveis (S06). | S06 | doing | 2026-12-11 (plan 3, Task 6, PC only): S06a/S06b drawn as the mock-ups at three sizes; the app opens on the home (`--open`/`--screen` open over it); Arquivos, Notícias e Placar and Casa Smart say "Em breve" (phase 6), Rádio Online and IPTV too until S11a/S12a are registered. 2026-12-11 (plan 3, Task 20): 0.15.17 installed on .14 and .16; .14/.16: S06a on screen at start (grabbed), window 755 / 461 ms with --screen S06a; needs the owner's checklist (teste.md row 27). |
| F010 | Início redesenhado com 8 cards para os 4 temas secretos (S06). | S06 | replaced | spec: system themes (the 4 secret layouts were theme styles) |
| F011 | Biblioteca de Músicas e Vídeos: vista automática em cache, vista Locais, vista Pasta, favoritas, filtro Todos/Músicas/Vídeos (S07). | S07 | doing | 2026-12-09 .10 (Task 18): S07a lists roms/music (a subfolder included) with covers and the side card; capture matches the mock-up layout; the rest needs the owner's checklist (teste.md). |
| F012 | Busca por teclado virtual na Biblioteca (S07, S23). | S07,S23 | doing | 2026-12-09 (Task 18): needs the owner's checklist (teste.md) on a console. |
| F013 | Player de música com abas Letras / Fila / Pasta (S08). | S08 | doing | 2026-12-09 .10 (Task 18): S08a (start_archplayer.sh FILE): cover, album · year, title, artist, pills, progress; capture matches the mock-up; the rest needs the owner's checklist (teste.md). |
| F014 | Player de vídeo com OSD, dock de 8 ações e toasts (S09). | S09 | doing | 2026-12-09 .10 (Task 18): S09a over a playing MKV: top bar, progress and dock drawn on the layer over mpv's window (capture), hidden again after ~3 s; the rest needs the owner's checklist (teste.md). |
| F015 | Opções em 9 seções contextuais (S10). | S10 | doing | 2026-12-09 (plan 2, Task 13, PC only): Vídeo (S10b) and Música (S10c) built with the mock-ups' rows; the other seven sections are plan 3. Rows shown that open nothing yet (todo): Protetor de tela (S10h, plan 3), Configurações gerais (S10a, plan 3). Carregar playlist salva opens S21 since Task 14 (PC only). 2026-12-11 (plan 3, Task 15, PC only): Geral (S10a) built with its 16 rows; "Configurações gerais" of S10b-S10e and the home's Y/SELECT open it. 2026-12-11 (Task 16, PC only): Sobre (S10i: version, Baseado no KPlayer, Licença, Créditos e licenças) built, reached from S10a's "Sobre o Arch Player" row (before Sair, where KPlayer's root had "Verificar atualizações"); Créditos e licenças opens S10j (two pages; `data/CREDITS` has the full text). Atualização (S10g) is not built (owner's decision 6). 2026-12-11 (plan 3, Task 17, PC only): Protetor de tela (S10h: Tempo para ativar, Visualizador, Relógio data e clima, Letras, Iniciar agora) built; Protetor de tela of S10c/S10e opens it. 2026-12-11 (plan 3, Task 20): 0.15.17 installed on .14 and .16; .14/.16: S10a opens (window 718 / 491 ms), S10c's frame time as 0.14.1 (p95 8.2-9.6 ms); needs the owner's checklist (teste.md row 40). |
| F016 | Rádio Online com 7 abas, busca, logos, "tocando agora" (S11). | S11 | doing | 2026-12-11 (plan 3 Task 8): S11a-c, S10e and the S21 radio row built, tests and captures on the PC; needs console evidence. 2026-12-11 (plan 3, Task 20): 0.15.17 installed on .14 and .16; .14: radio stations reach playing through the installed daemon (Jovem Pan 2126 ms, Rádio Câmara 982 ms, 9 / 6 % CPU, 25 MB) and S11a opens (window 690 ms; .16 501 ms); needs the owner's checklist (teste.md row 30-32). |
| F017 | IPTV com Categorias, Itens, Episódios, teclado de URL e de busca (S12). | S12 | doing | 2026-12-11 (plan 3 Task 11): S12a groups, S12b channels with now/next, S12c guide, S12f user lists, S12g address keyboard, S12k search built (+18 locked until Task 13); Task 12: Filmes/Séries S12d shelf, S12e episodes, s12l empty category; tests and captures on the PC; needs console evidence. 2026-12-11 (plan 3, Task 20): 0.15.17 installed on .14 and .16; .14: TV Cultura and France 24 play as owned streams through the installed daemon (5735 / 3528 ms), S12a and S12c open and fetch lists and guide (windows 715 / 729 ms; .16 430 / 466 ms); needs the owner's checklist (teste.md row 22, 23, 34, 35). |
| F018 | Seletor de provedor da aba +18 (PornHub / XVideos) (S12) (!). | S12 | doing | 2026-12-11 (plan 3 Task 14): S12i lists PornHub and XVideos once the gate is open, A opens a provider (S12j); tests and captures on the PC with neutral fixtures; no console run (no adult content on the test consoles): needs the owner's checklist. 2026-12-11 (plan 3, Task 20): 0.15.17 installed on .14 and .16; only on the owner's console (no adult content on the test consoles): needs the owner's checklist (teste.md row 24). |
| F019 | Notícias: lista com miniaturas, 6 filtros e leitor de matéria (S13). | S13 | doing | 2026-12-16 (plan 5 Task 4, 0.17.3): S13a and S13b built, the home card opens them, Options › Notícias (S10n) has one switch per source; tests and captures on the PC; needs console evidence (Task 18). |
| F020 | Placar da Bola: lista com 4 filtros e detalhe com 3 abas (S14). | S14 | doing | 2026-12-16 (plan 5 Task 6, 0.17.5): S14a list (league headers, status column, crests, four chips), S14b Estatísticas and Eventos, S14c Escalações; the news tab's L1/R1 reach it; tests and captures on the PC; needs console evidence (Task 18). |
| F021 | Clima: setup (IP/manual), busca por teclado, previsão (S15). | S15 | doing | 2026-12-16 (plan 5 Task 7, 0.17.6): S15a (IP or search), S15b (keyboard, START or Buscar, up to 8 cities, A saves by hand), S15c (hero, six metrics, 6 hours from "Agora", 5 days with range bars; A or X refresh, Y back to S15a); the home's X and weather card and S10f's "Abrir o Clima" and "Pesquisar cidade" open them; tests and captures on the PC; needs console evidence (Task 18). |
| F022 | Gerenciador de Arquivos: navegar, arquivo compactado, lista de mídia (S16). [editor e PDF removidos pelo dono em 2026-12-16] | S16 | doing | Part removed by owner 2026-12-16: the text editor (s16c) and the PDF reader (s16e); the rest stays. 2026-12-16 (plan 5 Task 10, 0.17.9): S16a lists a folder on a worker (folders first, 4096 cap, counts, hidden on demand), marks with Y, L2/R2 jump 8, B goes up and from `/` home, R1 pastes or returns to the player, SELECT opens Options, the home's Arquivos card opens it at `/storage/roms`; archives, scripts, lists and media open with Tasks 11 and 12 ("Em breve" until then); tests and captures on the PC; needs console evidence (Task 18). |
| F023 | Modais do gerenciador: ações, apagar, teclado, progresso, atalhos de pastas, executar (S16). [menu do editor, sair do editor e escolha de PDF removidos pelo dono em 2026-12-16] | S16 | doing | Parts removed by owner 2026-12-16: the editor menu (s16l), leaving the editor (s16m), "abrir PDF com" (s16n) and the actions "Abrir PDF" and "Abrir no PdfCraft"; the rest stays. 2026-12-16 (plan 5 Task 10, 0.17.9): S16f (Copiar, Mover, Colar, Compactar em .zip, Renomear, Criar pasta, Atalhos de pastas, Mostrar/Ocultar ocultos, Apagar), S16g (asks with the names, Apagar focused), S16h (name keyboard keeping the extension), S16i (progress with percent, bytes, speed, time left; B cancels) run on the engine's job thread; the engine's refusals show its reason; "executar" (s16k) is Task 12; tests and captures on the PC; needs console evidence (Task 18). |
| F024 | Protetor de tela com 10 visualizadores + Auto e HUD (S17). | S17 | doing | 2026-12-11 (plan 3, Task 17, PC only): S17 built (11 styles + Automático, clock/date/weather, lyric line, strip with cover, title/artist or Rádio Online · Ao vivo, live eq bars, badge n/11 · name); captures match s17 at 3 sizes; console run: medidas-plano3.md. 2026-12-11 (plan 3, Task 20): 0.15.17 installed on .14 and .16; .14: S17 with music, window 892 ms, 287-290 frames in 10 s, p95 4.6 ms, 13 % CPU; needs the owner's checklist (teste.md row 41). |
| F025 | Casa Smart: lista, configuração do dispositivo, teclado de código, QR (S18). | S18 | doing | 2026-12-16 (plan 5, 0.17.19): S18a list, S18b device, S18c user-code keyboard and S18d QR built (Tasks 15-17); fixtures hand-made from KPlayer's flow; the owner has no Smart Life account, so it stays `doing` until users' feedback after the release; see ledger-plan5.md. |
| F026 | Wi-Fi Transfer com QR, PIN e lista de recebidos (S19). | S19 | doing | 2026-12-16 (plan 5 Task 13, 0.17.12): Options › Transferir via Wi-Fi opens S19: QR (address with the PIN after the `#`), address, PIN, the last five files received; A new PIN, B stops; no network says "Conecte o Wi-Fi", the idle stop says so and A starts again; needs console evidence (Task 18). |
| F027 | Diagnóstico do Sistema e Backup/Restauração (S20). | S20 | doing | 2026-12-16 (plan 5 Task 14, 0.17.13): Options › Diagnóstico do sistema and Backup e restauração both open S20: seven rows read off the render thread ("—" for what the system does not report), Teste de som, Atualizar, Criar backup, Restaurar (asks with the date first); tests and captures on the PC; needs console evidence (Task 18). |
| F028 | Playlists salvas (S21). | S21 | doing | 2026-12-09 (plan 2, Task 14, PC only): S21 lists /storage/roms/music/playlists (A plays, Y deletes after a question); console check pending. 2026-12-09 (Task 18): needs the owner's checklist (teste.md) on a console. |
| F029 | Modal de PIN de 4 direções (S22). | S22 | doing | 2026-12-11 (plan 3, Task 20): 0.15.17 installed on .14 and .16; needs the owner's checklist (teste.md row 36) (and row 24 on the owner's console). |
| F030 | Teclados virtuais por tela (S23). | S23 | todo |  |
| F031 | Mini-Player global com 3 painéis: Player, Rádio, Tuya (S24) (!). | S24 | doing | 2026-12-09 (Task 18): needs the owner's checklist (teste.md) on a console. |
| F032 | Varredura de mídia em segundo plano (7 raízes, profundidade 8, >= 50 KB, 4096 itens). | - | doing | 2026-12-09 .10 (Task 18): the scan listed the songs under roms/music, a subfolder included; the rest needs the owner's checklist (teste.md). |
| F033 | Extensões de áudio: mp3, flac, ogg, wav, m4a, aac, opus; de vídeo: mp4, mkv, avi, mov, webm, m4v, mpg, mpeg, ts, flv, wmv. | - | doing | 2026-12-09 (Task 18): needs the owner's checklist (teste.md) on a console. |
| F034 | Tags ID3v2.2/2.3/2.4 e ID3v1; capa embutida APIC/PIC; letra USLT/ULT em UTF-8/Latin-1/UTF-16. | - | doing | 2026-12-09 .10 (Task 18): FLAC Vorbis tags with an embedded picture and MP3 ID3v2 tags shown; USLT/ULT not checked; the rest needs the owner's checklist (teste.md). |
| F035 | Título/artista/álbum por metadados do player para formatos sem ID3. | - | doing | 2026-12-09 (Task 18): needs the owner's checklist (teste.md) on a console. |
| F036 | Capa externa por nome do arquivo e por `cover/folder/front` (.jpg/.png), com prioridade sobre a embutida. | - | doing | 2026-12-09 (Task 18): needs the owner's checklist (teste.md) on a console. |
| F037 | Letras `.lrc` com multi-marcas e `[offset:]`, destaque da linha atual, letras "plain" roláveis. | - | doing | 2026-12-09 (Task 18): needs the owner's checklist (teste.md) on a console. |
| F038 | Taxa de amostragem, canais, bitrate (com estimativa por tamanho) e formato em maiúsculas. | - | done | 2026-12-09 .10 (Task 18): S08a shows FLAC · 44,1 kHz · 16 bit · Mono for a 16-bit FLAC (mpv_live flac_reports_bit_depth passed). |
| F039 | Fila automática da pasta, reordenar (L2/R2) e remover item (Y). | - | doing | 2026-12-09 (Task 18): needs the owner's checklist (teste.md) on a console. |
| F040 | Repetição em 3 estados (off, faixa, fila). | - | doing | 2026-12-09 (Task 18): needs the owner's checklist (teste.md) on a console. |
| F041 | Aleatório sem repetição por ciclo. | - | doing | 2026-12-09 (Task 18): needs the owner's checklist (teste.md) on a console. |
| F042 | Favoritos por hash do caminho (até 2048) e visão "Minhas favoritas". | - | doing | 2026-12-09 (Task 18): needs the owner's checklist (teste.md) on a console. |
| F043 | Salvar fila como `.m3u` em `playlists/` e carregar playlists salvas, apagar playlist. | - | doing | 2026-12-09 (plan 2, Task 14, PC only): S10c saves the queue under the typed name (atomic write, relative paths), loads through S21, deletes there; console check pending. 2026-12-09 (Task 18): needs the owner's checklist (teste.md) on a console. |
| F044 | Abrir `.m3u/.m3u8` local pela Biblioteca e pelo gerenciador (só caminhos locais de áudio). | - | doing | 2026-12-09 (Task 18): needs the owner's checklist (teste.md) on a console. |
| F045 | Timer de sono (7 valores) com ação Pausar ou Desligar console. | - | doing | 2026-12-09 (Task 18): needs the owner's checklist (teste.md) on a console. |
| F046 | Equalizador por presets (18 do VLC 3, 10 bandas) aplicado ao player. | - | doing | 2026-12-09 .10 (Task 18): mpv_live eq_preset_applies passed (preset reaches mpv); audible check pending; the rest needs the owner's checklist (teste.md). |
| F047 | Velocidade 0.5x a 2.0x persistente. | - | doing | 2026-12-09 (Task 18): needs the owner's checklist (teste.md) on a console. |
| F048 | Retomar última mídia (`resume.cfg`, gravada a cada 10 s e ao parar). | - | doing | 2026-12-09 (Task 18): needs the owner's checklist (teste.md) on a console. |
| F049 | Aba Pasta do player: navegação de pastas do áudio, tocar e subir nível. | - | doing | 2026-12-09 (Task 18): needs the owner's checklist (teste.md) on a console. |
| F050 | Avanço automático ao fim da faixa respeitando aleatório e repetição. | - | doing | 2026-12-09 (Task 18): needs the owner's checklist (teste.md) on a console. |
| F051 | Gerador de espectro sintético com batida (seed pelo título) e pico com decaimento. | - | todo |  |
| F052 | Visualizador 1: Barras e Ondas. | - | doing | 2026-12-09 .10 (Task 18): style 1 moves with the real audio on S08e (p95 5.8 ms); the other styles need L1/R1; the rest needs the owner's checklist (teste.md). |
| F053 | Visualizador 2: Alquimia. | - | doing | 2026-12-09 (Task 18): needs the owner's checklist (teste.md) on a console. |
| F054 | Visualizador 3: Bateria / Pulso. | - | doing | 2026-12-09 (Task 18): needs the owner's checklist (teste.md) on a console. |
| F055 | Visualizador 4: Plenitude. | - | doing | 2026-12-09 (Task 18): needs the owner's checklist (teste.md) on a console. |
| F056 | Visualizador 5: Ambience / Cosmos. | - | doing | 2026-12-09 (Task 18): needs the owner's checklist (teste.md) on a console. |
| F057 | Visualizador 6: Túnel Neon. | - | doing | 2026-12-09 (Task 18): needs the owner's checklist (teste.md) on a console. |
| F058 | Visualizador 7: Chuva Matrix. | - | doing | 2026-12-09 (Task 18): needs the owner's checklist (teste.md) on a console. |
| F059 | Visualizador 8: Chama / Fogo. | - | doing | 2026-12-09 (Task 18): needs the owner's checklist (teste.md) on a console. |
| F060 | Visualizador 9: Prisma 3D. | - | doing | 2026-12-09 (Task 18): needs the owner's checklist (teste.md) on a console. |
| F061 | Visualizador 10: Galáxia Espiral. | - | doing | 2026-12-09 (Task 18): needs the owner's checklist (teste.md) on a console. |
| F062 | Modo Auto (troca a cada 18 s) e troca ao vivo com L1/R1. | - | doing | 2026-12-09 (Task 18): needs the owner's checklist (teste.md) on a console. 2026-12-11 (plan 3, Task 17, PC only): S17's Automático walks the 11 styles every 18 s; L1/R1 on S17 walk Automático + 11 and save. 2026-12-11 (plan 3, Task 20): 0.15.17 installed on .14 and .16; .14: S17 with music, window 892 ms, 287-290 frames in 10 s, p95 4.6 ms, 13 % CPU; needs the owner's checklist (teste.md row 41). |
| F063 | Relógio, data por extenso e selo de clima sobre o protetor. | - | doing | 2026-12-11 (plan 3, Task 17, PC only): clock, long date (player.home.date) and the weather badge (saved place only, Cx::forecast, refreshed by S17 itself past its TTL); Y toggles, saved. 2026-12-11 (plan 3, Task 20): 0.15.17 installed on .14 and .16; .14: S17 with music, window 892 ms, 287-290 frames in 10 s, p95 4.6 ms, 13 % CPU; needs the owner's checklist (teste.md row 41). |
| F064 | Letras sincronizadas sobre o protetor. | - | doing | 2026-12-11 (plan 3, Task 17, PC only): the playing .lrc line in the middle (two lines at most), "Aguardando a letra…" before the first, plain lyrics' first four lines; X toggles, saved. 2026-12-11 (plan 3, Task 20): 0.15.17 installed on .14 and .16; .14: S17 with music, window 892 ms, 287-290 frames in 10 s, p95 4.6 ms, 13 % CPU; needs the owner's checklist (teste.md row 41). |
| F065 | Ativação por ociosidade (Desativado, 30 s, 60 s, 2 min, 5 min) só com áudio/rádio tocando. | - | doing | 2026-12-11 (plan 3, Task 17, PC only): app loop's Idle: Desativado/30 s/60 s/2 min/5 min (S10h, default 30 s), music or radio playing and not paused, never over video, itself, the pocket mode or a full stack; the loop wakes only when it could come. 2026-12-11 (plan 3, Task 20): 0.15.17 installed on .14 and .16; .14: S17 with music, window 892 ms, 287-290 frames in 10 s, p95 4.6 ms, 13 % CPU; needs the owner's checklist (teste.md row 41). |
| F066 | Início manual do protetor pelas Opções. | - | doing | 2026-12-11 (plan 3, Task 17, PC only): S10h "Iniciar agora" pushes S17 (also with nothing playing). 2026-12-11 (plan 3, Task 20): 0.15.17 installed on .14 and .16; .14: S17 with music, window 892 ms, 287-290 frames in 10 s, p95 4.6 ms, 13 % CPU; needs the owner's checklist (teste.md row 41). |
| F067 | Reprodução de vídeo com decodificação por callbacks, escalonada ao dispositivo (teto 1080p). | - | done | 2026-12-09 .10 (Task 18): the daemon played H.264 480p/720p and H.265 720p full screen through libmpv, 3 runs each (bench-player.sh). |
| F068 | Aspecto: original, preencher com corte, esticar. | - | doing | 2026-12-09 (Task 18): needs the owner's checklist (teste.md) on a console. |
| F069 | Faixa de áudio: ciclar faixas. | - | doing | 2026-12-09 .10 (Task 18): mpv_live video_reports_tracks passed; the picker needs a person; the rest needs the owner's checklist (teste.md). |
| F070 | Legenda: ciclar faixas. | - | doing | 2026-12-09 .10 (Task 18): mpv_live video_reports_tracks passed; the picker needs a person; the rest needs the owner's checklist (teste.md). |
| F071 | Velocidade na dock e nas Opções. | - | doing | 2026-12-09 (Task 18): needs the owner's checklist (teste.md) on a console. |
| F072 | Loop A-B. | - | doing | 2026-12-09 .10 (Task 18): mpv_live ab_loop_sets_both_points passed; the dock needs a person; the rest needs the owner's checklist (teste.md). |
| F073 | Bloquear/desbloquear controles do vídeo. | - | doing | 2026-12-09 (Task 18): needs the owner's checklist (teste.md) on a console. |
| F074 | Brilho pela dock (passos de 20%). | - | doing | 2026-12-09 (Task 18): needs the owner's checklist (teste.md) on a console. |
| F075 | Busca ±10 s (D-pad) e ±30 s (L2/R2), com toast. | - | doing | 2026-12-09 (Task 18): needs the owner's checklist (teste.md) on a console. |
| F076 | OSD com ocultar/mostrar, auto-ocultar em ~3 s, fixo se pausado, relógio e bateria. | - | doing | 2026-12-09 (Task 18): needs the owner's checklist (teste.md) on a console. |
| F077 | Histórico "Continuar assistindo" (32 vídeos, zera aos 95%, retoma a partir de 5 s). | - | doing | 2026-12-09 (Task 18): needs the owner's checklist (teste.md) on a console. |
| F078 | Troca de mídia anterior/próxima na fila de vídeo (L1/R1) e, no IPTV, de canal/episódio. | - | doing | 2026-12-09 (Task 18): needs the owner's checklist (teste.md) on a console; 2026-12-11 (plan 3 Task 11): S09f L1/R1 step through the list a channel was watched from, wrapping. 2026-12-11 (plan 3, Task 20): 0.15.17 installed on .14 and .16; needs the owner's checklist (teste.md row 34) (channels) and row 16 (videos). |
| F079 | Modo "Apagar tela" (áudio continua, qualquer tecla religa). | - | doing | 2026-12-09 .10 (Task 18): a client armed with Pocket and killed with SIGKILL: the daemon set the backlight back (archr-levels 5 -> 73); SIGTERM/SIGINT/panic restores passed (tests/pocket.rs) on the console; the rest needs the owner's checklist (teste.md). |
| F080 | Falha de reprodução: aviso e retorno à tela de origem (Rádio, Notícias, IPTV, Início). | - | doing | 2026-12-09 (Task 18): needs the owner's checklist (teste.md) on a console. 2026-12-11 (plan 3, Task 20): 0.15.17 installed on .14 and .16; needs the owner's checklist (teste.md row 19). |
| F081 | Radio-Browser: país regional por idioma (BR, US, ES, RU, FR, DE). | - | doing | 2026-12-11 (plan 3 Task 8): S11a-c, S10e and the S21 radio row built, tests and captures on the PC; needs console evidence. 2026-12-11 (plan 3, Task 20): 0.15.17 installed on .14 and .16; .14/.16: S11a fetched and drew the directory tabs (screens-console.sh plan3); needs the owner's checklist (teste.md row 30). |
| F082 | Radio-Browser: Brasil fixo, Mais ouvidas, Pop, Rock, Notícias. | - | doing | 2026-12-11 (plan 3 Task 8): S11a-c, S10e and the S21 radio row built, tests and captures on the PC; needs console evidence. 2026-12-11 (plan 3, Task 20): 0.15.17 installed on .14 and .16; .14/.16: S11a fetched and drew the directory tabs (screens-console.sh plan3); needs the owner's checklist (teste.md row 30). |
| F083 | Registro do clique `/json/url/<uuid>`. | - | doing | 2026-12-11 (plan 3 Task 8): S11a-c, S10e and the S21 radio row built, tests and captures on the PC; needs console evidence. 2026-12-11 (plan 3, Task 20): 0.15.17 installed on .14 and .16; .14/.16: S11a fetched and drew the directory tabs (screens-console.sh plan3); needs the owner's checklist (teste.md row 30). |
| F084 | Failover entre 4 hosts do Radio-Browser, timeout 7 s, limite 512 KB. | - | doing | 2026-12-11 (plan 3 Task 8): S11a-c, S10e and the S21 radio row built, tests and captures on the PC; needs console evidence. 2026-12-11 (plan 3, Task 20): 0.15.17 installed on .14 and .16; .14/.16: S11a fetched and drew the directory tabs (screens-console.sh plan3); needs the owner's checklist (teste.md row 30). |
| F085 | Rádios do usuário em `radios_usuario/` (`.pls .asx .m3u .m3u8`, 64 KB). | - | doing | 2026-12-11 (plan 3 Task 8): S11a-c, S10e and the S21 radio row built, tests and captures on the PC; needs console evidence. 2026-12-11 (plan 3, Task 20): 0.15.17 installed on .14 and .16; .14/.16: S11a fetched and drew the directory tabs (screens-console.sh plan3); needs the owner's checklist (teste.md row 30). |
| F086 | Favoritas em `radio-favorites.tsv` (até 40). | - | doing | 2026-12-11 (plan 3 Task 8): S11a-c, S10e and the S21 radio row built, tests and captures on the PC; needs console evidence. 2026-12-11 (plan 3, Task 20): 0.15.17 installed on .14 and .16; .14/.16: S11a fetched and drew the directory tabs (screens-console.sh plan3); needs the owner's checklist (teste.md row 30). |
| F087 | Busca local por nome, tags e país. | - | doing | 2026-12-11 (plan 3 Task 8): S11a-c, S10e and the S21 radio row built, tests and captures on the PC; needs console evidence. 2026-12-11 (plan 3, Task 20): 0.15.17 installed on .14 and .16; .14/.16: S11a fetched and drew the directory tabs (screens-console.sh plan3); needs the owner's checklist (teste.md row 30). |
| F088 | Logo da estação (<= 2 MB, JPEG/PNG) e "tocando agora" por metadados. | - | doing | 2026-12-11 (plan 3 Task 8): S11a-c, S10e and the S21 radio row built, tests and captures on the PC; needs console evidence. 2026-12-11 (plan 3, Task 20): 0.15.17 installed on .14 and .16; .14/.16: S11a fetched and drew the directory tabs (screens-console.sh plan3); needs the owner's checklist (teste.md row 30). |
| F089 | Reconexão automática (3 tentativas, 3/6/12 s, zera após 30 s estável). | - | doing | 2026-12-11 (plan 3 Task 8): S11a-c, S10e and the S21 radio row built, tests and captures on the PC; needs console evidence. 2026-12-11 (plan 3, Task 20): 0.15.17 installed on .14 and .16; needs the owner's checklist (teste.md row 31). |
| F090 | Cache `radio-cache.tsv` (gravado; leitura não implementada no original). | - | doing | 2026-12-11 (plan 3 Task 8): S11a-c, S10e and the S21 radio row built, tests and captures on the PC; needs console evidence. 2026-12-11 (plan 3, Task 20): 0.15.17 installed on .14 and .16; needs the owner's checklist (teste.md row 31). |
| F091 | Canais: catálogo Saimo + lista Ramys + iptv-org, fusão e dedupe (!). [Arch Player: free-to-air official + iptv-org + public-domain + user sources; no Saimo/Ramys] | - | doing | 2026-12-11 (plan 3 Task 11): channels = built-in official list + iptv-org + user lists, merged (Task 9) and shown in S12a/S12b; tests and captures on the PC; needs console evidence. 2026-12-11 (plan 3, Task 20): 0.15.17 installed on .14 and .16; .14: TV Cultura and France 24 play as owned streams through the installed daemon (5735 / 3528 ms), S12a and S12c open and fetch lists and guide (windows 715 / 729 ms; .16 430 / 466 ms); needs the owner's checklist (teste.md row 22, 23, 34, 35). |
| F092 | Categorias de canais por idioma, Brasil, grupos, Mundial e Todos (!). | - | doing | 2026-12-11 (plan 3 Task 11): S12a lists Favoritos, the group-titles by size, Mundial, Todos; tests and captures on the PC; needs console evidence. 2026-12-11 (plan 3, Task 20): 0.15.17 installed on .14 and .16; .14: TV Cultura and France 24 play as owned streams through the installed daemon (5735 / 3528 ms), S12a and S12c open and fetch lists and guide (windows 715 / 729 ms; .16 430 / 466 ms); needs the owner's checklist (teste.md row 22, 23, 34, 35). |
| F093 | Parser M3U (tvg-id, tvg-logo, group-title, nome), apenas URLs http(s). | - | doing | 2026-12-11 (plan 3 Task 11): only http(s) channels reach S12b/S12k (Task 9 parser); tests and captures on the PC; needs console evidence. 2026-12-11 (plan 3, Task 20): 0.15.17 installed on .14 and .16; .14: TV Cultura and France 24 play as owned streams through the installed daemon (5735 / 3528 ms), S12a and S12c open and fetch lists and guide (windows 715 / 729 ms; .16 430 / 466 ms); needs the owner's checklist (teste.md row 22, 23, 34, 35). |
| F094 | EPG XMLTV (2 fontes, cache 3 h) com Agora/Próximo por canal (!). | - | doing | 2026-12-11 (plan 3 Task 11): S12b now/next per channel (the focused one looked up >= 350 ms apart), S12c two-hour grid, S09f "Agora"; times on the console clock; guide = the lists' own url-tvg (the user's included) then KPlayer's two; tests and captures on the PC; needs console evidence. 2026-12-11 (plan 3, Task 20): 0.15.17 installed on .14 and .16; .14: TV Cultura and France 24 play as owned streams through the installed daemon (5735 / 3528 ms), S12a and S12c open and fetch lists and guide (windows 715 / 729 ms; .16 430 / 466 ms); needs the owner's checklist (teste.md row 22, 23, 34, 35). |
| F095 | Filmes: estantes, categorias especiais (Animes, Doramas, Kids, Novelas), gêneros, A-Z (!). [Arch Player: Internet Archive public-domain catalogue (dominio-publico.toml, 42 films) + the user's lists; no Saimo] | - | doing | 2026-12-11 (plan 3 Task 12): S12d chips Destaques/Animes/Doramas/Kids/Novelas/Gêneros/A-Z, hero + poster shelf, genres and letters as lists, empty categories show s12l (decision 9), user lists fill Animes/Doramas/Kids/Novelas by group; tests and captures on the PC; .14: Metropolis' chosen file (H.264 528p) played 60 s through the daemon, no buttons (medidas-plano3.md); needs the owner's checklist (teste.md row 23). 2026-12-11 (plan 3, Task 20): 0.15.17 installed on .14 and .16; .14: Metropolis (archive.org) plays as a video through the installed daemon (7325 ms, 61 % CPU), S12d opens with its posters (window 769 ms; .16 462 ms); needs the owner's checklist (teste.md row 23). |
| F096 | Séries: temporadas e episódios por shard, DUB antes de LEG (!). [Arch Player: one archive item per series, its files as episodes in name order; the file in the system's language first] | - | doing | 2026-12-11 (plan 3 Task 12): S12e chapters in order with a check on those watched to the end (the daemon keeps them, 256), A plays from the chapter with the rest as the queue; tests and captures on the PC; needs the owner's checklist (teste.md row 23). 2026-12-11 (plan 3, Task 20): 0.15.17 installed on .14 and .16; .14: Metropolis (archive.org) plays as a video through the installed daemon (7325 ms, 61 % CPU), S12d opens with its posters (window 769 ms; .16 462 ms); needs the owner's checklist (teste.md row 23). |
| F097 | IPTV do Usuário: arquivos locais, `playlists.txt`, adicionar URL por teclado. | - | doing | 2026-12-11 (plan 3 Task 11): S12f lists playlists.txt addresses and /storage/roms/iptv files, A opens their channels; S12g adds an address (START or Salvar); tests and captures on the PC; needs console evidence. 2026-12-11 (plan 3, Task 20): 0.15.17 installed on .14 and .16; needs the owner's checklist (teste.md row 35). 2026-12-27 (0.21.0): a provider's Xtream link (`get.php`/`player_api.php` with username and password) is read through the panel's API instead of its whole M3U (one panel's M3U is 85 MB): live channels by category, movie and series categories in Filmes/Séries read when opened, episodes from `get_series_info`; X on an address edits, renames or deletes it in `playlists.txt`; a list file over 16 MB gives its first part, an address that does not open says so in S12f; tests on the PC (tests/xtream.rs); needs the owner's checklist (teste.md row 62). |
| F098 | Favoritos de IPTV fixados no topo (`iptv_favorites.cfg`, 128). | - | doing | 2026-12-11 (plan 3 Task 11): X in S12b favourites, pinned at the top and in the Favoritos group; tests and captures on the PC; needs console evidence. 2026-12-11 (plan 3, Task 20): 0.15.17 installed on .14 and .16; .14: TV Cultura and France 24 play as owned streams through the installed daemon (5735 / 3528 ms), S12a and S12c open and fetch lists and guide (windows 715 / 729 ms; .16 430 / 466 ms); needs the owner's checklist (teste.md row 22, 23, 34, 35). |
| F099 | Busca por teclado em categorias, itens e episódios. | - | doing | 2026-12-11 (plan 3 Task 11): S12k searches channels by folded name or group, 63 characters (items and episodes come with Task 12); tests and captures on the PC; needs console evidence. 2026-12-11 (plan 3, Task 20): 0.15.17 installed on .14 and .16; needs the owner's checklist (teste.md row 35). |
| F100 | Cache de 10 min a 1 h em `iptv/.cache/`, com "stale on error" e atualização forçada (Y). | - | doing | 2026-12-11 (plan 3 Task 11): S12 shows the kept lists at once and Y asks the network for lists and guide ("Usando cache" when only a kept copy answers); tests and captures on the PC; needs console evidence. 2026-12-11 (plan 3, Task 20): 0.15.17 installed on .14 and .16; .14: TV Cultura and France 24 play as owned streams through the installed daemon (5735 / 3528 ms), S12a and S12c open and fetch lists and guide (windows 715 / 729 ms; .16 430 / 466 ms); needs the owner's checklist (teste.md row 22, 23, 34, 35). |
| F101 | Cabeçalhos extras do libVLC (referer, user-agent, cache de rede) para hosts do módulo +18. | - | doing | 2026-12-11 (plan 3 Task 14): a video plays as an owned stream with only Referer (the provider's home) and KPlayer's browser User-Agent (iptv::adult::headers); tests on the PC; needs the owner's checklist. 2026-12-11 (plan 3, Task 20): 0.15.17 installed on .14 and .16; only on the owner's console (no adult content on the test consoles): needs the owner's checklist (teste.md row 24). |
| F102 | Aba +18 oculta por padrão; desbloqueio por aviso e aceite (!). | - | doing | 2026-12-11 (plan 3, Task 20): 0.15.17 installed on .14 and .16; needs the owner's checklist (teste.md row 36) (and row 24 on the owner's console). |
| F103 | PIN de 4 direções com hash salgado, ativar/desativar/redefinir (!). | - | doing | 2026-12-11 (plan 3, Task 20): 0.15.17 installed on .14 and .16; needs the owner's checklist (teste.md row 36) (and row 24 on the owner's console). |
| F104 | PornHub: categorias, busca, ordenação, resolução de stream por scraping (!). | - | doing | 2026-12-11 (plan 3 Task 14): webmasters API (categories; mostviewed/newest/rating; category; search cut at 80 characters; page 1), the stream from the embed page, then the watch page when the console takes more, the tallest within 480 lines (RK3326) or 720 (RK3562); live check from the PC 2026-12-11: categories 243, lists 30, embed HLS 480 and watch HLS 240-1080 answered; needs the owner's checklist. 2026-12-11 (plan 3, Task 20): 0.15.17 installed on .14 and .16; only on the owner's console (no adult content on the test consoles): needs the owner's checklist (teste.md row 24). |
| F105 | XVideos: tags, melhores, novos, busca, resolução HLS/MP4 por scraping (!). | - | doing | 2026-12-11 (plan 3 Task 14): /, /best/, /new/1, /tags (the 160 biggest), /tags/<slug>, /?k= search; cards read from today's markup (`div id="video_..."`; KPlayer's `video-thumb-` is gone); the stream is the HLS master's variant within the console's height, else its MP4; live check from the PC 2026-12-11: 48 and 27 cards, 2000 tags, HLS 360/480/1080; needs the owner's checklist. 2026-12-11 (plan 3, Task 20): 0.15.17 installed on .14 and .16; only on the owner's console (no adult content on the test consoles): needs the owner's checklist (teste.md row 24). |
| F106 | Lista de hosts permitidos, HTTPS obrigatório, bloqueio de IPs privados (!). | - | doing | 2026-12-11 (plan 3 Task 14): ALLOWED_HOSTS (pornhub.com, phncdn.com, xvideos.com, xvideos-cdn.com, xnxx-cdn.com), https only, no IP literal, port or user (iptv::adult::allowed), checked before every request on top of the remote client's public-address check; tests on the PC. 2026-12-11 (plan 3, Task 20): 0.15.17 installed on .14 and .16; only on the owner's console (no adult content on the test consoles): needs the owner's checklist (teste.md row 24). |
| F107 | Notícias NewsData.io com chave do usuário (`news.cfg` ou `NEWSDATA_API_KEY`). | - | doing | 2026-12-16 (plan 5, 0.17.19): NewsData.io with the user's own key (Options › Contas e chaves, S10l/S10m; key in keys.json 0600, header only), a source of S13a; PC tests with a fake server; needs the owner's key on a console (Task 18, teste.md row 'Notícias'). |
| F108 | Fallback RSS (G1 e GE, 5 feeds) sem chave. | - | doing | owner's decision 2026-12-16: KPlayer's source (G1 and GE RSS) is kept; Agência Brasil (pt_BR) and DW (other languages) feeds are added, credited on every item; NewsData.io stays with the user's own key (Options › Contas e chaves). 2026-12-16 (plan 5, 0.17.19): g1/ge RSS (KPlayer's mapping) plus Agência Brasil (pt_BR) and DW (other languages), merged and credited; PC tests; needs console evidence (Task 18). |
| F109 | Miniaturas de notícias (30 por rodada, 80 em cache) e vídeo direto quando existe. | - | doing | 2026-12-16 (plan 5 Task 4): thumbnails through RemoteArt (JPEG, PNG and, since 0.17.19, WebP), 60 articles per list, the last answer per language and filter kept 10 min in memory, START or X plays the video as an owned stream; PC only. |
| F110 | 6 filtros de notícia e leitor com rolagem e navegação por matéria. | - | doing | 2026-12-16 (plan 5 Task 4): six chips (X or Left/Right), reader scrolled by lines with L1/R1 between articles; PC only. |
| F111 | Placar ESPN em 10 ligas, filtros Todos/Ao vivo/Brasil/Europa. | - | doing | owner's decision 2026-12-16: KPlayer's source (ESPN) is kept as the default, no key needed; API-Football is added as an option the user turns on with their own free key (Options › Contas e chaves). 2026-12-16 (plan 5 Task 6, 0.17.5): S14a works with no key (ESPN); filters on X or Left/Right; a fall back from API-Football (quota, key, season) keeps the list and toasts once per refresh; Y asks even at the quota floor; PC only. |
| F112 | Detalhe de partida: estatísticas, eventos, escalações, local, público, árbitro. | - | doing | 2026-12-16 (plan 5 Task 6, 0.17.5): S14b shows the venue and the crowd (only when given), the referee when given, the stats with bars, the events by side; S14c the starters, substitutes and coach; PC only; needs console evidence (Task 18). |
| F113 | Clima Open-Meteo (atual, 6 horas, 5 dias) com geocodificação e mapa WMO em PT. | - | doing | 2026-12-10 (plan 3, Task 5, PC only): `weather::now` (Open-Meteo, current + 4 hours + today's max/min, TTL 30 min, stale copy offline) and the WMO groups in the six languages; 6 hours, 5 days and geocoding come with S15 (phase 6). 2026-12-11 (plan 3, Task 20): 0.15.17 installed on .14 and .16; needs the owner's checklist (teste.md row 28) (subset: 6 hours, 5 days and a typed city are phase 6). 2026-12-16 (plan 5 Task 7, 0.17.6): `weather::full` (Open-Meteo, current + feels, humidity, wind, pressure, UV band, sunrise and sunset, 6 hours, 5 days, TTL 10 min, kept copy offline with a toast) and `weather::search` (Open-Meteo geocoding, 8 results, the system's language); the home's request is unchanged; PC only. |
| F114 | Localização por IP (ipwho.is e ip-api.com) ou cidade manual, persistida em `weather.cfg`. | - | doing | 2026-12-10 (plan 3, Task 5, PC only): S10f "Usar localização do meu IP" (ipwho.is, then ip-api.com, on a worker) saved in `weather.json`; "Limpar localização salva" works; the manual city waits for S15b (phase 6, row toasts "Em breve"). 2026-12-11 (plan 3, Task 20): 0.15.17 installed on .14 and .16; needs the owner's checklist (teste.md row 28) (subset: 6 hours, 5 days and a typed city are phase 6). 2026-12-16 (plan 5 Task 7, 0.17.6): the manual city exists: S15b saves the picked place (`manual`, with its time zone) and opens S15c; S10f's rows no longer toast "Em breve"; PC only. |
| F115 | Saudação do Início reativa ao tempo com 9 grupos de sugestões. | - | doing | 2026-12-11 (plan 3, Task 6, PC only): KPlayer's groups (storm, rain, snow, fog, cold, hot, clear, cloudy; plain copy with no weather) per morning/afternoon/night, one line each in the six languages. 2026-12-11 (plan 3, Task 20): 0.15.17 installed on .14 and .16; .14/.16: S06a on screen at start (grabbed), window 755 / 461 ms with --screen S06a; needs the owner's checklist (teste.md row 27). |
| F116 | Cabeçalho com cidade e fuso por IP-API, opcional. | - | doing | 2026-12-10 (plan 3, Task 5, PC only): S10f "Cidade na barra de status" (off by default) shows the saved city before the clock; no separate IP-API request (the clock is the system's, already local). 2026-12-11 (plan 3, Task 20): 0.15.17 installed on .14 and .16; needs the owner's checklist (teste.md row 28) (subset: 6 hours, 5 days and a typed city are phase 6). |
| F117 | Casa Smart: login por QR Smart Life, região US, código do usuário digitado. | - | doing | owner's decision 2026-12-16: KPlayer's source is kept (login by the Smart Life code and QR, as KPlayer does it); s18c and s18d stay as drawn. 2026-12-16 (plan 5, 0.17.19): login by the Smart Life user code (S18c) and the QR of Tuya's device-sharing login (S18d), KPlayer's client id, multi-region endpoint from the login answer (owner 09:57); hand-made fixtures; stays `doing` until users' feedback (no Smart Life account). |
| F118 | Listar dispositivos (Smart Life/HA) com 5 filtros por categoria. | - | doing | 2026-12-16 (plan 5, 0.17.19): device list in S18a with the five category filters, rows from the daemon's `tuya_list`; hand-made fixtures; stays `doing` until users' feedback. |
| F119 | Controlar: ligar/desligar, brilho, temperatura de cor, temperatura do ar-condicionado, timer. | - | doing | 2026-12-16 (plan 5, 0.17.19): on/off, brightness, colour temperature, A/C temperature and timer through the daemon (`tuya_set`); hand-made fixtures; stays `doing` until users' feedback. |
| F120 | Criptografia e assinatura do protocolo de compartilhamento (AES-128-GCM, HMAC-SHA256, renovação de token). | - | doing | 2026-12-16 (plan 5, 0.17.19): AES-128-GCM payloads, HMAC-SHA256 signing and token renewal in the daemon, vectors from KPlayer's own algorithm; stays `doing` until a real account answers (users' feedback). |
| F121 | Sessão e código em `tuya_*` com permissão 0600. | - | doing | 2026-12-16 (plan 5, 0.17.19): session in `/storage/.config/arch-player/tuya.json`, mode 0600 (test), no secret in argv/logs; the console `stat` check is Task 18 step 4; real session waits for users' feedback. |
| F122 | Ocultar dispositivos no Mini-Player. | - | doing | 2026-12-16 (plan 5, 0.17.19): hide/show a device in S18b (`tuya-panel.json`); the osd Casa panel leaves hidden ones out; PC tests; stays `doing` until users' feedback. |
| F123 | Navegação a partir da raiz `/`, ocultos opcionais, seleção múltipla. | - | doing | 2026-12-16 (plan 5, 0.17.19): S16a starts at `/`, optional hidden files, multi-selection; PC tests and captures; needs console evidence (Task 18). Substituído pelo Arquivos quando instalado (0.20.0, S40a–S40q); S16 fica só como alternativa. |
| F124 | Copiar, mover, colar, apagar com confirmação e proteção de pastas críticas. | - | doing | 2026-12-16 (plan 5, 0.17.19): copy, move, paste and delete with confirmation, protected folders refused, on a job thread (Tasks 9-10); PC tests; needs console evidence (Task 18). Substituído pelo Arquivos quando instalado (0.20.0, S40a–S40q); S16 fica só como alternativa. |
| F125 | Criar pasta e renomear por teclado virtual. | - | doing | 2026-12-16 (plan 5, 0.17.19): new folder and rename through the file-name keyboard (Task 10); PC tests; needs console evidence (Task 18). Substituído pelo Arquivos quando instalado (0.20.0, S40a–S40q); S16 fica só como alternativa. |
| F126 | Compactar em ZIP (deflate 6). | - | doing | 2026-12-16 (plan 5, 0.17.19): Compactar em .zip (deflate 6, `.part` then rename) and extraction with the system 7z (Tasks 9, 11); PC tests with a fake 7z, real 7z 16.02 checked on .14 by the controller; needs the full run on a console (Task 18). |
| F127 | Listar e extrair `.zip .7z .rar .tar.* .cbz .cbr .iso` (com `7zzs`), com senha por teclado; extrair aqui ou em subpasta. | - | doing | 2026-12-16 (plan 5 Task 11, 0.17.10): S16b lists the tree of the file (7-Zip on a worker, the engine's guards), folders open inside, X extracts here or to a subfolder with S16i's progress, the secret keyboard asks the password when the engine says it needs one and again after a wrong one; needs console evidence (Task 18). |
| F128 | Progresso: barra, %, velocidade, ETA, itens, arquivo atual, cancelar. | - | doing | 2026-12-16 (plan 5, 0.17.19): S16i progress dialog: bar, percent, speed, ETA, items, current file, cancel (B); PC tests and captures; needs console evidence (Task 18). Substituído pelo Arquivos quando instalado (0.20.0, S40a–S40q); S16 fica só como alternativa. |
| F129 | Atalhos de pastas (9 raízes). | - | doing | 2026-12-16 (plan 5 Task 10, 0.17.9): S16j lists the mock-up's eight shortcuts (`files::SHORTCUTS`), those that do not exist on the console hidden, the folder being looked at focused; needs console evidence (Task 18). Substituído pelo Arquivos quando instalado (0.20.0, S40a–S40q); S16 fica só como alternativa. |
| F130 | Leitor de PDF: imagem e texto, 3 zooms, pan, páginas, senha, escolha PdfCraft (!). | - | replaced | removed by owner 2026-12-16 (PDF reader and text editor out of the player) |
| F131 | Editor de texto por linhas (2000 linhas, 512 KB), com menu e confirmação de saída. | - | replaced | removed by owner 2026-12-16 (PDF reader and text editor out of the player). O editor do Arquivos (S40h) cobre texto quando instalado (0.20.0). |
| F132 | Lista de mídia para `.m3u/.m3u8/.pls/.tsv/.xspf` (tocar item). | - | doing | 2026-12-16 (plan 5 Task 11, 0.17.10): S16d lists the items of `.m3u .m3u8 .pls .tsv .xspf` (http(s), songs and videos; other schemes dropped) and A plays one (radio, stream, music or video); needs console evidence (Task 18). |
| F133 | Executar `.sh`/ELF com ou sem Mini-Player (!). [abrir no editor removido pelo dono em 2026-12-16] | - | doing | 2026-12-16 (plan 5 Task 12, 0.17.11): A on a script or program opens S16k (com Mini-Player, sem Mini-Player, Cancelar); the app writes a 0600 request, exits 43 and `start_archplayer.sh` runs it (tested with a fake root, `tools/arch-player/test_start_script.sh`); the osd's L3+R3 is off while a "sem Mini-Player" run lasts; needs console evidence (Task 18). "Abrir no editor" removed by the owner. Substituído pelo Arquivos quando instalado (0.20.0, S40a–S40q); S16 fica só como alternativa. |
| F134 | Tocar mídia pelo gerenciador e voltar a ele ao parar. | - | doing | 2026-12-16 (plan 5 Task 11, 0.17.10): A on a song or video plays the folder's items of that kind and opens the player over the manager, which stays under it: B from the player is the same folder on the same line; needs console evidence (Task 18). |
| F135 | Mini-Player de portas via handoff (`.bg-launch.json`, saída 43, `bg_audio.py`) (!). | - | todo |  |
| F136 | Overlay nos jogos (L3+R3): painel Player (9 linhas) (!). | - | doing | 2026-12-09 (Task 18): needs the owner's checklist (teste.md) on a console. |
| F137 | Overlay: painel Rádio (filtros TODAS/FAVORITAS/USUÁRIO/BRASIL) (!). | S24 | doing | 2026-12-11 (Task 19): osd Radio panel (s24b) and the app's radio-panel.json, PC captures match; needs the owner's checklist (teste.md) over a game on a console. 2026-12-11 (plan 3, Task 20): 0.15.17 installed on .14 and .16; the player's archr-osd 0.15.17 installed on .14 (copy in /storage/ap on .16); needs the owner's checklist (teste.md row 33). |
| F138 | Overlay: painel Tuya (!). | S24 | doing | 2026-12-16 (plan 5 Task 17, 0.17.18): osd Casa panel (s24c) from the daemon's `Snapshot.tuya` (Ready with a visible device; hidden devices left out), A toggles, Y refreshes, B back; PC captures match at 640x480, 720x720 and 1024x768; needs the owner's checklist (teste.md) over a game on a console. |
| F139 | Leitura de L3/R3/A/B/START/L2/R2 por `evdev` com mapeamento SDL e debounce (!). | - | doing | 2026-12-09 (Task 18): needs the owner's checklist (teste.md) on a console. |
| F140 | Injeção no sistema inteiro e remoção reversível, com reinício (!). | - | replaced | spec: packaging; mini-player in archr-osd |
| F141 | Silenciar a música de fundo do EmulationStation (não existe no Arch R) (!). | - | todo |  |
| F142 | Atualizador GitHub: manifesto, release, SHA-256, preservação de dados, reinício, reinstalar com confirmação (!). | - | replaced | owner's decision 6 (2026-12-10): no update page in the player, it comes with the system's updates; spec: updates come with the system (repo-stable) |
| F143 | Wi-Fi Transfer (servidor, QR, PIN, 6 categorias, 26 extensões, 512 MiB). | - | doing | 2026-12-16 (plan 5 Task 13, 0.17.12): `transfer.rs` serves upload only on the LAN address while S19 is open (PIN in `X-Pin`, six folders, 26 extensions, 512 MiB and free-space checks before the body, `.part` then a no-overwrite rename, 30 min idle stop); tested on 127.0.0.1; needs console evidence (Task 18). |
| F144 | Diagnóstico (áudio, IP, SSID, bateria, CPU, discos, mini-player) e teste de som. | - | doing | 2026-12-16 (plan 5 Task 14, 0.17.13): `diag.rs` reads `/sys`, `/proc` through `archr_ui::sysinfo`, the sound server's name through libpulse and the address/SSID; the sound test is a 1 s stereo 440 Hz tone (left then right, -12 dBFS) played by the key sounds' mixer at the system's volume, stopped by pressing it again or leaving; needs console evidence (Task 18). |
| F145 | Backup e restauração de 12 arquivos e 3 pastas em `.zip`. | - | doing | 2026-12-16 (plan 5 Task 14, 0.17.13): `backup.rs`: 9 files and 3 folders (list files only) into `/storage/roms/backups/archer-player/archer-player-AAAAMMDD-HHMMSS.zip`; never keys, Tuya, Spotify, caches or the 18+ PIN; the restore writes only those names, atomically, refuses a foreign archive whole, caps 512 entries and 20 MiB, keeps the console's own 18+ block; needs console evidence (Task 18). |
| F146 | Brilho da tela (10-100%) pelas Opções e pela dock. | - | doing | 2026-12-09 (Task 18): needs the owner's checklist (teste.md) on a console. |
| F147 | Bateria e relógio na barra, espaço livre. | - | todo |  |
| F148 | Saída de áudio configurável (alsa, pulse, amem) com cadeia de fallback; PipeWire no Arch R (!). | - | done | 2026-12-09 .10 (Task 18): audio through ao=pipewire: the daemon's stream seen in pipewire-pulse for every case (bench-player.sh), volume and mute by wpctl. |
| F149 | Detecção do Arch R, tema padrão Oceano Profundo, caminhos `/storage/roms` (!). [Arch Player: default theme is the system's] | - | todo |  |
| F150 | Modo janela de desenvolvimento (`KPLAYER_WINDOWED`) e prévias por linha de comando `--preview-*`. | - | todo |  |
| F151 | 14 temas públicos (nomes, paletas e estilo Original). | - | replaced | spec: system themes replace KPlayer themes (Douglas, 08/12) |
| F152 | 4 temas secretos (Console Blade, Hi-Fi Deck, Editorial Claro, Cinema Glass) liberados por Cima Cima Baixo Baixo L1 R1. | - | replaced | spec: system themes replace KPlayer themes (Douglas, 08/12) |
| F153 | Adaptação de tela: Auto (escala sem barras), Preencher, Clássico 4:3; base 640x480. | - | doing | 2026-12-11 (plan 3, Task 15, PC only): S10a "Adaptação de tela": Automática (o layout da resolução, como antes), Preencher tela (o layout 640x480 esticado na tela toda), Clássico 4:3 (o layout 640x480 na maior área 4:3 centrada, barras pretas); vale no quadro seguinte, sem reiniciar. 2026-12-11 (plan 3, Task 20): 0.15.17 installed on .14 and .16; needs the owner's checklist (teste.md row 38) (.16). |
| F154 | Layout invertível do Início. | - | doing | 2026-12-11 (plan 3, Task 6, PC only): `preferences.json` `home_inverted` draws S06b. 2026-12-11 (Task 15, PC only): its switch is S10a's "Layout da tela inicial". 2026-12-11 (plan 3, Task 20): 0.15.17 installed on .14 and .16; .14/.16: S06a on screen at start (grabbed), window 755 / 461 ms with --screen S06a; needs the owner's checklist (teste.md row 27). |
| F155 | Animações: transição entre telas, aura de foco, backdrop animado, toasts, equalizador animado. | - | todo |  |
| F156 | Sons das teclas (5 sons sintetizados), desligável. | - | doing | 2026-12-11 (plan 3, Task 15, PC only): S10a "Sons das teclas" (ligado): os sons de navegação do tema do sistema (owner's decision 5), nunca com mídia tocando, só com os "Sons" do sistema ligados, no volume do sistema; a saída fecha após 3 s quieta. Falta ouvir no console. 2026-12-11 (plan 3, Task 20): 0.15.17 installed on .14 and .16; needs the owner's checklist (teste.md row 39). |
| F157 | 6 idiomas completos (PT-BR, EN, ES, RU, FR, DE) com tabela de tradução (completar o que o original deixou em PT). | - | replaced | spec (Global Constraints, plan 3): the languages are the system's (the launcher's choice: en, es, pt_BR, ru, de, zh_CN; strings under player. in locales/*.toml, all six); the player has no language table of its own |
| F158 | Detecção do idioma pela região na 1ª execução (prometida, não implementada no original). | - | replaced | spec (Global Constraints, plan 3): the language comes from the system's choice at every start, so there is nothing to detect on the first run |
| F159 | Rádio regional por idioma. | - | doing | 2026-12-11 (plan 3 Task 8): S11a-c, S10e and the S21 radio row built, tests and captures on the PC; needs console evidence. 2026-12-11 (plan 3, Task 20): 0.15.17 installed on .14 and .16; .14/.16: S11a fetched and drew the directory tabs (screens-console.sh plan3); needs the owner's checklist (teste.md row 30). |
| F160 | `settings.cfg` com 23 chaves (padrões na seção 2.12) e escrita atômica. | - | todo |  |
| F161 | `preferences.cfg` (idioma e onboarding). | - | doing | 2026-12-11 (plan 3, Task 18, PC only): `preferences.json` onboarding_done, tutorial_done, seen_version (serde defaults: a truncated file asks again); language is the system's. 2026-12-11 (plan 3, Task 20): 0.15.17 installed on .14 and .16; .14/.16: preferences.json absent = S01, onboarding_done = home (start-console.sh); needs the owner's checklist (teste.md row 25-26). |
| F162 | Tutorial e Novidades exibidos uma vez. | - | doing | 2026-12-11 (plan 3, Task 18, PC only): tests/onboarding.rs. 2026-12-11 (plan 3, Task 20): 0.15.17 installed on .14 and .16; needs the owner's checklist (teste.md row 25). |
| F163 | Log em `log.txt`. | - | todo |  |
| F164 | Código de saída de erro com mensagens ("Falha na reprodução. Consulte log.txt"). | - | todo |  |
| F165 | Teclado virtual com 4 a 6 fileiras por tela, D-pad e B. | - | todo |  |
| F166 | Respeito ao protetor de tela: qualquer tecla reinicia o temporizador; START global. | - | doing | 2026-12-11 (plan 3, Task 17, PC only): every key and L2/R2 restart the count; START pauses inside S17, any other key leaves it. 2026-12-11 (plan 3, Task 20): 0.15.17 installed on .14 and .16; .14: S17 with music, window 892 ms, 287-290 frames in 10 s, p95 4.6 ms, 13 % CPU; needs the owner's checklist (teste.md row 41). |
| F167 | Parar com segurança: salvar configurações, retomada, handoff ao jogo, reinício do aparelho quando pedido. | - | todo |  |
| S00 | Boot splash (antes de tudo) | S00 | doing | mockup approved 2026-12-08 (artifact 5PcWSfpuziY5rbRBTvmRoE) 2026-12-11 (plan 3, Task 20): 0.15.17 installed on .14 and .16; .14/.16: the start reaches the home as fast as plan 2's entry (window 660 / 428 ms), the splash too short for a screen grab (warm-ups read kept files); needs the owner's checklist (teste.md row 25). |
| S01 | Boas-vindas (modo 5) — primeira execução | S01 | doing | mockup approved 2026-12-08 (artifact 5PcWSfpuziY5rbRBTvmRoE) 2026-12-11 (plan 3, Task 20): 0.15.17 installed on .14 and .16; .14/.16: with no preferences.json the app opens on S01 (grabbed at 875-918 / 595 ms); needs the owner's checklist (teste.md row 25). |
| S02 | Termos de uso (modo 6) | S02 | doing | mockup approved 2026-12-08 (artifact 5PcWSfpuziY5rbRBTvmRoE) 2026-12-11 (plan 3, Task 20): 0.15.17 installed on .14 and .16; needs the owner's checklist (teste.md row 25). |
| S03 | Aviso de transparência / confirmações (modo 10) — 5 variantes pelo alvo `stream_notice_target` | S03 | doing | mockup approved 2026-12-08 (artifact 5PcWSfpuziY5rbRBTvmRoE) 2026-12-11 (plan 3, Task 20): 0.15.17 installed on .14 and .16; needs the owner's checklist (teste.md row 29, 36, 37). |
| S04 | Tutorial de comandos (modo 12) | S04 | doing | mockup approved 2026-12-08 (artifact 5PcWSfpuziY5rbRBTvmRoE) 2026-12-11 (plan 3, Task 20): 0.15.17 installed on .14 and .16; needs the owner's checklist (teste.md row 25). |
| S05 | Novidades da versão (modo 14) | S05 | doing | mockup approved 2026-12-08 (artifact 5PcWSfpuziY5rbRBTvmRoE) 2026-12-11 (plan 3, Task 20): 0.15.17 installed on .14 and .16; needs the owner's checklist (teste.md row 25). |
| S06 | Início / Dashboard (modo 3) | S06 | doing | mockup approved 2026-12-08 (artifact 5PcWSfpuziY5rbRBTvmRoE) 2026-12-11 (plan 3, Task 20): 0.15.17 installed on .14 and .16; .14/.16: S06a on screen at start (grabbed), window 755 / 461 ms with --screen S06a; needs the owner's checklist (teste.md row 27). |
| S07 | Biblioteca "Músicas e Vídeos" (modo 0) e sub-vistas | S07 | doing | mockup approved 2026-12-08 (artifact 5PcWSfpuziY5rbRBTvmRoE) 2026-12-09 .10 (Task 18): S07a capture on the console beside the mock-up (only the mini chip differs, see medidas-plano2.md); the rest needs the owner's checklist (teste.md). |
| S08 | Reprodutor de música (modo 4) | S08 | doing | mockup approved 2026-12-08 (artifact 5PcWSfpuziY5rbRBTvmRoE) 2026-12-09 .10 (Task 18): S08a, S08e and S10c captures on the console beside the mock-ups; the rest needs the owner's checklist (teste.md). |
| S09 | Reprodutor de vídeo (modo 1), inclui IPTV, notícias em vídeo e vídeo de arquivos | S09 | doing | mockup approved 2026-12-08 (artifact 5PcWSfpuziY5rbRBTvmRoE) 2026-12-09 .10 (Task 18): S09a capture on the console: controls on the layer over the video; the rest needs the owner's checklist (teste.md). |
| S10 | Opções (modo 2) — 9 seções | S10 | doing | mockup approved 2026-12-08 (artifact 5PcWSfpuziY5rbRBTvmRoE); todo (plan 3): row Protetor de tela opens nothing until S10h exists; 2026-12-11 (Task 15, PC only): S10a built, Configurações gerais opens it 2026-12-11 (Task 16, PC only): S10i and S10j built; S10g dropped (decision 6). 2026-12-11 (plan 3, Task 17, PC only): S10h built. 2026-12-11 (plan 3, Task 20): 0.15.17 installed on .14 and .16; .14/.16: S10a opens (window 718 / 491 ms), S10c's frame time as 0.14.1 (p95 8.2-9.6 ms); needs the owner's checklist (teste.md row 40). |
| S11 | Rádio Online (modo 7) | S11 | doing | mockup approved 2026-12-08 (artifact 5PcWSfpuziY5rbRBTvmRoE) 2026-12-11 (plan 3, Task 20): 0.15.17 installed on .14 and .16; .14: radio stations reach playing through the installed daemon (Jovem Pan 2126 ms, Rádio Câmara 982 ms, 9 / 6 % CPU, 25 MB) and S11a opens (window 690 ms; .16 501 ms); needs the owner's checklist (teste.md row 30-32). |
| S12 | IPTV (modo 8) — 5 vistas e 5 fontes | S12 | doing | mockup approved 2026-12-08 (artifact 5PcWSfpuziY5rbRBTvmRoE) 2026-12-11 (plan 3, Task 20): 0.15.17 installed on .14 and .16; .14: TV Cultura and France 24 play as owned streams through the installed daemon (5735 / 3528 ms), S12a and S12c open and fetch lists and guide (windows 715 / 729 ms; .16 430 / 466 ms); needs the owner's checklist (teste.md row 22, 23, 34, 35). |
| S13 | Notícias (modo 15) e leitor de matéria | S13 | doing | 2026-12-16 (plan 5, 0.17.19): mockup approved 2026-12-08; built in plan 5 (0.17.3; WebP thumbnails 0.17.19), PC captures at three sizes; needs console evidence (Task 18). |
| S14 | Placar da Bola (modo 9) e detalhes da partida | S14 | doing | 2026-12-16 (plan 5, 0.17.19): mockup approved 2026-12-08; built in plan 5 (0.17.5); PC captures at three sizes; S14b Eventos tab has no mock-up; needs console evidence (Task 18). |
| S15 | Clima (modo 11) — 3 vistas | S15 | doing | 2026-12-16 (plan 5, 0.17.19): mockup approved 2026-12-08; built in plan 5 (0.17.6); PC captures at three sizes; needs console evidence (Task 18). |
| S16 | Gerenciador de Arquivos "Arquivos" (modo 16) — 5 vistas e 9 modais | S16 | doing | 2026-12-16 (plan 5, 0.17.19): mockup approved 2026-12-08; built in plan 5 (S16a, b, d, f-k; editor and PDF removed by the owner); PC captures at three sizes; needs console evidence (Task 18). |
| S17 | Protetor de tela (modo 13) | S17 | doing | mockup approved 2026-12-08 (artifact 5PcWSfpuziY5rbRBTvmRoE); 2026-12-11 (plan 3, Task 17, PC only): built (screens/screensaver.rs), captures match the mock-up at 640x480, 720x720, 1024x768. 2026-12-11 (plan 3, Task 20): 0.15.17 installed on .14 and .16; .14: S17 with music, window 892 ms, 287-290 frames in 10 s, p95 4.6 ms, 13 % CPU; needs the owner's checklist (teste.md row 41). |
| S18 | Casa Smart (modo 20) — 4 vistas | S18 | doing | 2026-12-16 (plan 5, 0.17.19): mockup approved 2026-12-08; built in plan 5 (0.17.17, S18a-S18d); PC captures; stays `doing` until users' feedback (the owner has no Smart Life account). |
| S19 | Wi-Fi Transfer (modo 17) | S19 | doing | 2026-12-16 (plan 5, 0.17.19): mockup approved 2026-12-08; built in plan 5 (0.17.12); PC captures at three sizes; needs console evidence (Task 18). |
| S20 | Diagnóstico e Backup (modo 18) | S20 | doing | 2026-12-16 (plan 5, 0.17.19): mockup approved 2026-12-08; built in plan 5 (0.17.13); PC captures at three sizes; needs console evidence (Task 18). |
| S21 | Playlists salvas (modo 19) | S21 | doing | mockup approved 2026-12-08 (artifact 5PcWSfpuziY5rbRBTvmRoE) 2026-12-09 (Task 18): needs the owner's checklist (teste.md) on a console. |
| S22 | Modal de PIN +18 (sobreposição, não é modo) | S22 | doing | mockup approved 2026-12-08 (artifact 5PcWSfpuziY5rbRBTvmRoE) 2026-12-11 (plan 3, Task 20): 0.15.17 installed on .14 and .16; needs the owner's checklist (teste.md row 36) (and row 24 on the owner's console). |
| S23 | Teclado virtual de busca (da Biblioteca) e demais teclados | S23 | todo | mockup approved 2026-12-08 (artifact 5PcWSfpuziY5rbRBTvmRoE) |
| S24 | Mini-Player global (overlay L3+R3), fora do app | S24 | doing | mockup approved 2026-12-08 (artifact 5PcWSfpuziY5rbRBTvmRoE) 2026-12-09 (Task 18): needs the owner's checklist (teste.md) on a console. |

## Inventory


Fonte analisada: clone de `github.com/kaiaum01/KPlayer`, versão 2.2.1 (`source/version.h:3`), licença GPL-2.0-or-later.
Raiz dos caminhos citados: `kplayer-src/`. As citações usam `arquivo:linha`. Salvo indicação, `source/` é o diretório do código C e `ports/kplayer/` o dos auxiliares Python.

Método: leitura do código C (`kplayer.c` e os 29 cabeçalhos `.h` incluídos por ele), dos 12 auxiliares Python, de `KPlayer.sh`, de `CHANGELOG.md`, `docs/*.md`, `TERMS.md` e das 3 issues do GitHub. Nada do código-fonte foi executado. Onde o texto da documentação do projeto diverge do código, vale o código e a divergência é marcada como **[DIVERGÊNCIA]**.

### 0. Visão geral da arquitetura (o que o time Rust precisa saber primeiro)

- **Um único processo C** (`kplayer`, 4045 linhas em `kplayer.c`, mais ~21 600 linhas em cabeçalhos incluídos) desenha toda a interface em 640x480 lógicos com SDL2 (`source/kplayer.c:42`, `#define W 640`, `H 480`). Fontes via `stb_truetype`, imagens via `stb_image` (só JPEG e PNG: `kplayer.c:30-31`).
- **SDL2 e libVLC são carregadas por `dlopen`/`dlsym`** (`source/dynamic.h:108` `load_sdl`, `:375` `load_vlc`). O áudio e o vídeo vêm de libVLC 3.0.x. O vídeo é decodificado por **callbacks de software** (`libvlc_video_set_callbacks`, chroma `RV32`, `kplayer.c:909` `format_video`, teto 1920x1080) e subido como textura SDL. Não usa overlay de hardware.
- **Todo o conteúdo de rede, exceto Radio-Browser e IP-API, passa por scripts Python** chamados com `posix_spawn("python3", "./x.py", ...)` e que devolvem TSV/JSON em arquivos relativos ao diretório do port. Esse contrato de arquivos está na seção 4.
- **Mapa de entrada**: o programa só lê `SDL_KEYDOWN` (`kplayer.c:3822`). O gamepad entra por `gptokeyb` com o perfil `ports/kplayer/kplayer.gptk` (seção 3). Para a versão Rust no Arch R (gamepad direto, sem teclado) o mapa de botões abaixo é o contrato.
- **Máquina de estados por inteiro `mode`** (`kplayer.c:86`, despacho em `:3873-3917` para desenhar e em `:2585-3095` para teclas). Os 21 modos (0 a 20) são as telas da seção 1.
- **Mini-Player global (L3+R3)** é outro executável lógico: `./kplayer --bg-audio <json> [pid]` (`kplayer.c:3516`) mais `libkp_overlay.so` carregada por `LD_PRELOAD`/`/etc/ld.so.preload`, que intercepta `eglSwapBuffers`/`SDL_RenderPresent` (`source/kp_overlay.c:10-15`). Isto **não funciona no Arch R** (Wayland/sway, sem fb0/KMS); a feature precisa ser reprojetada (ver F-itens de Mini-Player).
- **Há também**, no mesmo repositório, uma Prévia Web (React, `src/`, `server.ts`) e um app Android (`android/`, `docs/ANDROID.md`). Não fazem parte do alvo (console), mas a Prévia Web duplica as telas e serve de maquete (`public/kplayer-ui-previews.html`). Ver seção 6.

Contagem do que este inventário cobre: 21 modos de tela, 14 temas públicos + 4 secretos, 10 visualizadores (+ modo Auto), 6 idiomas, ver contagens finais na seção 7.

---

### 1. Telas e submenus

Convenção de botões: nomes do console (A, B, X, Y, L1, R1, L2, R2, START, SELECT, D-pad). Tradução para SDL no perfil `kplayer.gptk` (seção 3.1). "OPT" = Opções (modo 2). A tecla SELECT é **global** em quase todas as telas (`kplayer.c:2652-2658`, abre as Opções contextuais; dentro das Opções fecha) e START é **global** (`kplayer.c:2759-2763`, alterna pausa e nunca chega às telas abaixo).

#### S00. Boot splash (antes de tudo)
- Chegada: automática em `main` (`kplayer.c:3779` `run_boot_splash`, `source/splash.h:176`).
- Mostra: marca "K PLAYER", selo de versão, tagline "Central de Mídia Portátil", barra de progresso 0-100 com texto de etapa ("Iniciando K PLAYER", "Carregando biblioteca em segundo plano", "Preparando rádios, IPTV e Placar da Bola", "Tudo pronto!") e 4 chips (Biblioteca, Rádio Online, IPTV, Placar da Bola) que acendem (`splash.h:128-136`, `:189-217`).
- Ações: nenhuma (só bombeia eventos, `splash.h:151`).
- Dispara em segundo plano: varredura de mídia (`media_library_start_async`), clima (`weather_boot_refresh`, `kplayer.c:3781`), checagem de atualização (`updater_start_check(false)`, `:3782`).

#### S01. Boas-vindas (modo 5) — primeira execução
- Chegada: `mode = !onboarding_done ? 5 : ...` (`kplayer.c:3772`). `preferences.cfg` ausente = primeira execução. Desenho: `source/onboarding.h:5` `draw_welcome`.
- Mostra: grade 2x3 de idiomas (Português (BR), English, Español, Русский, Français, Deutsch: `source/i18n.h:6`), fileira de bolinhas de tema (14, ou 18 com os secretos), prévia ao vivo do tema.
- Ações (`kplayer.c:2688-2715`): Cima/Baixo alterna foco Idioma/Tema; Esquerda/Direita muda idioma ou aplica tema ao vivo; L2/R2 (PageUp/PageDown) aplica tema anterior/próximo; Y abre Termos (S02); B (ou X) conclui (`finish_onboarding`, `onboarding.h:304`, grava `preferences.cfg` e `settings.cfg`) e segue para o Tutorial (S11) ou Início.
- Idioma inicial: o changelog v2.2.0 promete detecção por `LC_ALL`/`LANG`, mas **o código C não lê essas variáveis** (grep por `LANG`/`LC_ALL`/`setlocale` em `source/` não acha nada; só a Prévia Web usa `navigator.languages`). O idioma padrão real é 0 = Português (`i18n.h:4`). Ver seção 6, item B03.

#### S02. Termos de uso (modo 6)
- Chegada: Boas-vindas (Y), Opções › "Termos de uso" (id 6, `kplayer.c:2217`), Aviso de transparência (Y). `open_terms(from)` em `onboarding.h:294`.
- Mostra: 5 páginas (`onboarding.h:117-150`): "Sobre o aplicativo", "Transparência: IPTV e Rádio", "Seus arquivos e preferências", "Licenças e avisos", "Seção +18 (Opcional — API Externa)".
- Ações (`kplayer.c:2717-2724`): Esquerda/Cima página anterior, Direita/Baixo próxima (cíclico), A ou Y volta.
- O aviso de transparência e a página 5 citam bibliotecas de terceiros (`Derfirm/pornhub-api`, `xvideos_api`) que **o código não usa** (o Python faz scraping direto, seção 5.2).

#### S03. Aviso de transparência / confirmações (modo 10) — 5 variantes pelo alvo `stream_notice_target`
Código: `kplayer.c:2726-2774` (teclas), `onboarding.h:164-293` (desenho).
| Alvo | Chegada | Texto | B | Y | A |
|---|---|---|---|---|---|
| 7 | Início › Rádio, na 1ª vez (`stream_notice_accepted` falso) | "Aviso de Transparência" | aceita e abre o Rádio | Termos pág. 2 | volta |
| 8 | Início › IPTV, 1ª vez | idem | aceita e abre o IPTV | Termos pág. 2 | volta |
| 18 | OPT-IPTV › "Seção +18" bloqueada | "Desbloquear Seção +18" (declara 18+) | desbloqueia; se PIN ativo abre o modal de PIN | Termos pág. 5 | volta |
| 27 | OPT-raiz › "Mini-Player no Sistema Inteiro" desativado | aviso "recurso em teste, por sua conta e risco; reinicia o aparelho" | instala (`system_inject.py install`) e **reinicia** o aparelho | — | volta |
| 28 | mesmo item, já instalado | "Remover Mini-Player do Sistema" | desinstala e **reinicia** | — | volta |
- `stream_notice_accepted` **não é persistido**: o aviso reaparece a cada execução (`kplayer.c`, só variável estática; ver `save_settings` em `:3154`).

#### S04. Tutorial de comandos (modo 12)
- Chegada: primeira execução depois das Boas-vindas (`tutorial_done` falso) ou OPT-raiz › "Rever comandos" (id 20). Desenho `kplayer.c:1464`, teclas `:1492`.
- Mostra: tabela de 8 linhas (`kplayer.c:1448-1458`): DIR, B, A, X, Y, L1/R1, START, SELECT com a descrição de cada um.
- Ação: B, A, X ou Y continua. Se veio das OPT volta às OPT (raiz); senão marca `tutorial_done` e vai para Novidades (S05) ou Início.

#### S05. Novidades da versão (modo 14)
- Chegada: uma vez por versão, quando `seen_version != KPLAYER_VERSION` (`kplayer.c:3772-3774`). Desenho `kplayer.c:1546`, teclas `:1591`.
- Fonte do texto: `changelog.txt` (até 6 linhas de 159 caracteres, ignora `-` inicial; `kplayer.c:1512`) ou 5 linhas embutidas no código sobre o suporte ao Arch R.
- Ações: Cima/Baixo rola; B/A/X/Y fecha, grava `seen_ver` e vai ao Início.

#### S06. Início / Dashboard (modo 3)
Desenho `source/skin.h:405` (estilo Original, 6 cards) e `skin.h:253` (estilos redesenhados, 8 cards). Teclas `kplayer.c:2815-2921`.
- Estilo **Original** (14 temas públicos): 6 cards em grade 3x2: Músicas e Vídeos, Arquivos, Rádio Online, IPTV, Notícias & Placar, Casa Smart. Cabeçalho "DASHBOARD" com saudação "Seu som. Sua tela." ou, se o clima está ativo, uma saudação reativa ao tempo com sugestão aleatória (`weather.h:792-830`). Mini-player no topo à direita (`skin.h:214`) e card grande de clima embaixo (`weather.h`), invertíveis (OPT "Layout da tela inicial").
- Estilo **redesenhado** (4 temas secretos): 8 cards numerados: Músicas, Vídeos, Rádio Online, IPTV, Notícias, Casa Smart, Arquivos, "Clima & Opções" (`skin.h:259-261`); navegação linear (HIFI) ou em grade 4x2 (demais).
- Ações (original): D-pad navega (cíclico em 6); B abre o card; X abre o Clima (S20); Y ou SELECT abre as OPT-raiz; L1/R1 volta ao player ativo (vai ao Vídeo ou Música) se houver mídia.
- Ações (redesenhado): B abre card (índice 7 = Clima); X abre Clima; Y abre OPT; L1/R1 volta ao player.
- Abrir Rádio/IPTV passa antes pelo aviso S03 se ainda não aceito na sessão.
- Card "Músicas e Vídeos" (original) entra na **Biblioteca** (S07) em `category = 0` (misto); no estilo redesenhado Músicas = categoria 1 e Vídeos = categoria 2.

#### S07. Biblioteca "Músicas e Vídeos" (modo 0) e sub-vistas
Desenho `skin.h:499` `draw_menu`; teclas `kplayer.c:2929-3000`.
Vistas internas:
1. **Automática (padrão)**: lista a biblioteca em cache, varrida em segundo plano (`kplayer.c:730` `media_scan_worker`, `:682` `boot_scan_tree_into`). Raízes (`source/storage.h:15-24`): `/storage/roms/bgmusic` (áudio), `/storage/roms/music` (áudio), `/storage/roms/videos` (vídeo), `/roms/bgmusic`, `/roms2/bgmusic`, `/roms/videos`, `/roms2/videos`. Recursão até profundidade 8, ignora symlinks, só arquivos >= 50 KB, limite 4096 itens.
2. **Locais** (`storage.h:56` `show_locations`): 5 atalhos: "Músicas (SD1)", "Músicas (SD2)", "Vídeos (SD1)", "Vídeos (SD2)", "Explorar dispositivo" (`/`). No Arch R os dois primeiros caminhos são trocados para `/storage/roms/bgmusic` ou `/storage/roms/music` e `/storage/roms/videos` (`storage.h:29-52`).
3. **Pasta** (`kplayer.c:618` `scan`): navegação por diretório com filtro por categoria, ordenação (pastas primeiro, ver `sort_items`), `.m3u/.m3u8` aparecem na categoria 0.
4. **Favoritas** (`favorites_view`, OPT-música "Minhas favoritas").
5. **Busca** por teclado virtual (`kplayer.c:1311` `draw_menu_search_keyboard`, `:1346` `menu_search_kb_key`): 4 fileiras + ações; filtra o nome por substring sem distinção de caixa.
- Ações (vista de lista): Cima/Baixo navega; B abre pasta, toca o arquivo (monta a fila com todos os arquivos do mesmo tipo da pasta, `media_ui.h:346` `build_queue`) ou carrega playlist `.m3u/.m3u8` (`kplayer.c:1119` `load_local_playlist`); A sobe um nível (na vista automática volta ao Início); Esquerda/Direita troca filtro Todos/Músicas/Vídeos (cíclico em 3); Y atualiza (reescaneia); X volta ao player ativo; L1 abre o teclado de busca; R1 limpa a busca.
- Vista Locais: Cima/Baixo, B entra, A volta ao Início, Esquerda/Direita categoria, Y atualiza, X volta ao player.
- Extensões aceitas (`kplayer.c:509` `supported`): vídeo `.mp4 .mkv .avi .mov .webm .m4v .mpg .mpeg .ts .flv .wmv`; áudio `.mp3 .flac .ogg .wav .m4a .aac .opus` (`kplayer.c:522` `audio_file`).

#### S08. Reprodutor de música (modo 4)
Desenho `skin.h:801` `draw_music` / `:693` `draw_music_redesigned` / `source/transport.h`. Teclas `kplayer.c:3003-3066`.
- Mostra: capa (arquivo ou embutida), título/artista/álbum, formato, taxa, canais, bitrate, barra de progresso, botões de transporte, equalizador animado, e 3 abas: **Letras** (`.lrc` sincronizado ou embutido "plain"), **Fila**, **Pasta**.
- Ações:
  - B: aba Fila = toca o item; aba Pasta = toca/entra na pasta; aba Letras = pausa/retoma.
  - A: na aba Pasta sobe um nível; senão volta ao Início (ou ao Gerenciador de Arquivos se veio de lá).
  - X: alterna Fila/Pasta (`switch_audio_panel`, `music_browser.h:102`).
  - Y: na Fila com >1 item remove o item selecionado; nas outras abas volta à aba Letras.
  - Cima/Baixo: move o cursor na lista (ou rola letras "plain").
  - Esquerda/Direita: busca -10 s / +10 s.
  - L1/R1: faixa anterior/próxima (`next_media`, `media_ui.h:392`).
  - L2/R2: na Fila move o item para cima/baixo (reordena); nas outras abas não faz nada. **[DIVERGÊNCIA]** a documentação lista L2/R2 como "seek ±5 s" no vídeo e só no vídeo, no código L2/R2 faz ±30 s (`kplayer.c:3086-3089`).
  - START: pausa. SELECT: OPT-música.
  - O protetor de tela (S18) entra sozinho após o tempo ocioso (default 30 s) se estiver tocando áudio ou rádio e não pausado (`screensaver.h:59`).
- Fim de faixa: avança pela fila com `queue_advance` (aleatório/repetir), `kplayer.c:3860-3868`.

#### S09. Reprodutor de vídeo (modo 1), inclui IPTV, notícias em vídeo e vídeo de arquivos
Desenho `skin.h:885`. Teclas `kplayer.c:3067-3128` e `:2625-2638` (bloqueio).
- Mostra: quadro de vídeo, barra superior (selo de origem VÍDEO/IPTV/NOTÍCIAS, nome, metadados, relógio, bateria), toast de ações, barra de progresso (tempo atual, restante ou "AO VIVO") e **dock de 8 ações** (`skin.h:247-285`).
- Dock (Cima/Baixo troca entre linha de progresso e dock; Esquerda/Direita move; B executa `video_exec_dock_action`, `kplayer.c:2502`): 0 Tocar/Pausa; 1 Velocidade (0.5x a 2.0x em passos de 0.25, cíclico); 2 Tela (Original / Preencher com corte / Esticar); 3 Faixa de áudio (cicla); 4 Legenda (cicla); 5 Brilho (passos de +20%, cíclico 20-100); 6 Loop A-B (1º toque marca A, 2º marca B, 3º cancela); 7 Travar controles.
- Ações com a dock fora de foco: B pausa; A para e volta (ao Gerenciador, às Notícias, ao IPTV ou ao Início conforme a origem); X mostra/oculta OSD; Y abre OPT-vídeo; L1/R1 mídia anterior/próxima (em IPTV troca de canal ou episódio); Esquerda/Direita ±10 s; L2/R2 ±30 s; START pausa; SELECT OPT.
- Controles travados: só X ou SELECT destravam (`kplayer.c:2625-2638`).
- Retomada de posição: sim, ver F-itens (histórico de 32 vídeos, `r36s_hw.h:155-270`).

#### S10. Opções (modo 2) — 9 seções
Desenho `kplayer.c:1963` `draw_options`; teclas `kplayer.c:2663-2711`; ids, rótulos e valores em `:1665` `opt_label_for`, `:1737` `opt_value_for`, `:2170` `change_option`. O menu é contextual: a tela de origem escolhe a seção (`open_options`, `kplayer.c:2486`).
Navegação: Cima/Baixo, B alterna/entra, Esquerda/Direita ajusta valores (só para os ids na lista `kplayer.c:2675-2693`), A ou SELECT fecha (volta uma seção, depois à tela de origem).
Tabela completa de itens na seção 2.12. Seções:
1. **Raiz** (`kplayer.c:1411`): ids `80,18,82,81,22,83,5,24,27,25,20,26,9,6,15,84,19,8` em ordem alfabética, "Verificar atualizações" penúltimo, "Sair" último.
2. **Vídeo** (`:1433`): `0,1,2,3,81,88,4,14,15,-98`.
3. **Música** (`:1437`): `12,16,7,13,85,86,87,81,4,14,0,25,15,-98`.
4. **IPTV** (`:1441`): `50,51,52,53,54,28,29,6,-98`.
5. **Rádio** (`:1445`): `60,61,62,87,81,25,15,6,-98`.
6. **Clima** (`:1424`): `30,31,32,11,33,-99`.
7. **Atualização** (`:1427`): `40,41,-99`.
8. **Protetor de tela** (`:1430`): `70,71,72,73,74,-99`.
9. **Tema**: lista de 14 (ou 18) temas, B aplica e salva.

#### S11. Rádio Online (modo 7)
Desenho `source/radio.h:855`; teclas `radio.h:1012` `radio_key`. Detalhes de rede na seção 2.3.
- Mostra: 7 abas de categoria (primeira = região do idioma ativo, "Mais ouvidas", "Pop", "Rock", "Notícias", "Rádio do Usuário", "Favoritas"), lista de até 40 estações (nome, tags/país, codec, bitrate), estação tocando com indicador, logo da estação (baixada via `curl`), título "Tocando agora" lido de `libvlc_meta_NowPlaying` a cada 5 s (`radio.h:720-733`).
- Ações: Cima/Baixo; Esquerda/Direita muda categoria; B toca/pausa; X favorita (`radio-favorites.tsv`); Y recarrega; L1 abre a busca por teclado (nome/gênero/país, filtro local sobre as 40 já carregadas); R1/L2/R2 estação anterior/próxima (R1 limpa a busca se houver); A volta (limpa a busca antes); SELECT OPT-rádio.
- Estado de conexão: com busy (`radio_play_is_busy`) todas as teclas exceto SELECT/START são bloqueadas e mostra "Aguarde a conexão da rádio" (`kplayer.c:2646-2654`).
- Reconexão automática: até 3 tentativas com espera de 3 s, 6 s, 12 s (`radio.h:690-710`); o contador zera após 30 s estável.

#### S12. IPTV (modo 8) — 5 vistas e 5 fontes
Desenho `source/iptv.h:1241`; teclas `iptv.h:898` `iptv_key`. Fontes (`iptv_source`): 0 Canais, 1 Filmes, 2 Séries, 3 Usuário, 4 "+18" (só se desbloqueado).
Vistas: Categorias (`IPTV_VIEW_CATS`), Itens, Episódios, Teclado de URL, Teclado de busca. Mais o seletor de provedor +18 (PornHub ou XVideos).
- Categorias: Cima/Baixo; B entra na categoria (na aba Usuário a linha 0 é "Adicionar URL"); Esquerda/Direita ou X troca de fonte; L1 busca; R1 limpa filtro; Y atualiza (força rede); A volta ao Início.
- Itens: B toca o canal/filme, abre a série (vai a Episódios) ou resolve o vídeo +18; X favorita o item (fixa no topo; `iptv_favorites.cfg`, até 128); Esquerda/Direita troca de fonte; Y atualiza; A volta (limpa a busca primeiro).
- Episódios: B toca; L1 busca; Y atualiza; A volta aos itens.
- EPG ao vivo (só Canais): ao focar um canal busca "agora" e "próximo" em segundo plano (`iptv.h:216` `iptv_epg_worker`, `iptv_fetch.py epg`), com tempo mínimo de 350 ms entre pedidos.
- Teclado de URL: 6 linhas com atalhos `https://`, `http://`, `.m3u8`, `.m3u`, `.txt`, `/`, `:`, `.`, `-`, `_` (`iptv.h:768`), ações SALVAR/APAGAR/LIMPAR/VOLTAR.
- Teclado de busca: 5 linhas, ações BUSCAR/APAGAR/LIMPAR/VOLTAR, máximo 63 caracteres.
- Reprodução usa o mesmo fluxo assíncrono do rádio (`radio_start_async`), com `is_iptv` (`iptv.h:716`).
- Durante a reprodução, OPT-IPTV tem: Pesquisar, Limpar pesquisa, Alternar aba, Atualizar listas e EPG, Adicionar URL M3U, Seção +18, PIN +18, Termos.

#### S13. Notícias (modo 15) e leitor de matéria
Desenho `source/news.h:454` (cabeçalho "NOTÍCIAS & PLACAR"); teclas `news.h:293` `news_key`.
- Lista: 6 filtros: Todas, Urgente, Mundo, Polícia, Entret., Esportes (`news.h:41-45`). Até 60 matérias, miniatura (cache de 12 texturas), selo de vídeo.
- Ações lista: Cima/Baixo; Esquerda/Direita ou X troca filtro; B abre o leitor; START (Tab) toca o vídeo da matéria se existir; Y atualiza; L1/R1 vai ao Placar (S14); A volta.
- Leitor: Cima/Baixo rola (0 a 14 linhas); L1/R1 e Esquerda/Direita matéria anterior/próxima; X toca o vídeo; Y atualiza; A volta à lista.

#### S14. Placar da Bola (modo 9) e detalhes da partida
Desenho `source/football.h:334`; teclas `football.h:214` `football_key`.
- Lista: 4 filtros (Todos, Ao vivo, Brasil, Europa); até 150 partidas. Ações: Cima/Baixo; Esquerda/Direita ou X troca filtro; B abre detalhes; Y atualiza; L1/R1 vai às Notícias; A volta.
- Detalhes: 3 abas (Estatísticas, Eventos, Escalações). Esquerda/Direita ou X troca de aba; Cima/Baixo rola; Y atualiza; A volta. Mostra local, público, árbitro, forma recente e formação.

#### S15. Clima (modo 11) — 3 vistas
Desenho `source/weather.h:498`; teclas `weather.h:694` `weather_key`. Detalhes na seção 2.8.
- **Configuração**: duas opções, "Usar localização do meu IP" e "Pesquisar cidade manualmente".
- **Pesquisa**: teclado virtual (4 fileiras: números, letras, `- DEL OK`, e `LIMPAR BUSCAR VOLTAR`), lista de até 8 resultados.
- **Previsão**: temperatura, sensação, umidade, vento, pressão, UV, nascer/pôr do sol, mín/máx do dia, 6 horas, 5 dias.
- Ações previsão: X ou B atualiza; Y volta ao seletor IP/manual; A volta à tela de origem.

#### S16. Gerenciador de Arquivos "Arquivos" (modo 16) — 5 vistas e 9 modais
Código `source/file_manager.h` (2951 linhas). Teclas `file_manager.h:2100` `fm_key`; desenho `:2513`.
Vistas: **Navegar** (raiz `/` inteira), **Arquivo compactado** (7-Zip), **Editor de texto**, **Lista de mídia** (playlist/rádio), **Leitor de PDF**.
Modais: Ações, Confirmar apagar, Teclado, Progresso, Atalhos de pastas, Executar (.sh/ELF), Menu do editor, Sair do editor (salvar?), Escolha de PDF.
- Navegar: Cima/Baixo (L2/R2 pulam 8); B abre (pasta, PDF, compactado, .sh/ELF → modal Executar, playlist/rádio, mídia suportada, texto → editor, outro → modal Ações); X abre modal Ações; Y marca/desmarca o item e desce (seleção múltipla); L1 atalhos de pastas; R1 cola (ou volta ao player se não houver área de transferência); A sobe (na raiz `/` volta ao Início).
- Ações do modal (`file_manager.h:1841-1906`): Abrir PDF, Abrir no PdfCraft, Executar script/ES, Editar texto, Reproduzir mídia, Abrir playlist/rádio, Abrir compactado, Descompactar aqui, Descompactar em subpasta, Copiar, Mover/Recortar, Colar, Compactar em .ZIP, Criar pasta, Renomear, Apagar, Atalhos de pastas, Mostrar/ocultar ocultos.
- Atalhos de pastas (`file_manager.h:215-226`): `/`, `/storage/roms`, `/storage/roms/ports`, `/roms`, `/roms2`, `/roms/ports`, `/roms2/ports`, `/home`, pasta do KPlayer.
- Proteção: caminhos críticos não podem ser apagados nem renomeados (`file_manager.h:338-353`: `/ /bin /boot /dev /etc /lib /lib64 /proc /root /run /sbin /sys /usr /var /roms /roms2`).
- Modal Executar (`.sh` e binários): 1) "Executar com Mini-Player KPlayer (L3 + R3)" (padrão), 2) "Executar sem Mini-Player" (`KPLAYER_DISABLE_OVERLAY=1`), 3) "Abrir no Editor de Texto" (só `.sh`), 4) Cancelar. O KPlayer sai e o `KPlayer.sh` roda o alvo (`kplayer.c:3946-3977`).
- Teclado do gerenciador: 4 fileiras (minúsculas, maiúsculas, símbolos) com máscara para senha, usado para nova pasta, renomear, senha de arquivo, linha do editor e senha de PDF.
- Editor de texto (`file_manager.h:1077-1250`): até 2000 linhas e 512 KB; Cima/Baixo, L1/R1 (e L2/R2) pulam 10 linhas, B edita a linha (teclado), Y insere linha abaixo, X abre menu (editar, nova linha, apagar linha, salvar, salvar e sair, executar se `.sh`, cancelar), A sai (pergunta se houver alterações). **[DIVERGÊNCIA]** a documentação diz "START salva no Editor"; no código START é global (`kplayer.c:2759`) e nunca chega ao editor.
- Leitor de PDF (`file_manager.h:2257-2312`): L1/R1 (ou L2/R2, ou Esquerda/Direita sem zoom) trocam de página; X cicla zoom (3 níveis); Y alterna imagem/texto; D-pad faz pan/rolagem (passos de 60 px); B abre a escolha "leitor integrado/PdfCraft" se `PdfCraft.sh` existir; A volta.
- Lista de mídia (`file_manager.h:1262-1440`): lê `.m3u/.m3u8/.pls/.tsv/.xspf` e mostra itens tocáveis (local ou URL).
- Progresso (copiar, mover, apagar, zip, extrair): barra, porcentagem, velocidade, ETA, itens, arquivo atual; A cancela (`fm_cancel_job`).

#### S17. Protetor de tela (modo 13)
Desenho `source/screensaver.h:722`; teclas `:787`. 10 visualizadores mais Auto (seção 2.1). Ver F-itens.
- Entrada: automática após o tempo ocioso (Desativado, 30 s [padrão], 60 s, 2 min, 5 min) enquanto toca áudio/rádio e não está pausado; ou OPT › "Iniciar protetor agora".
- Ações: L1/R1 troca visualizador (cíclico em 11, grava); X liga/desliga letras; Y liga/desliga relógio/data/clima; START pausa; qualquer outra tecla sai.
- Faixa inferior: título, artista ou "Rádio Online • Ao vivo", barra de mini-equalizador, selo "n/10 • nome".

#### S18. Casa Smart (modo 20) — 4 vistas
Desenho `source/tuya.h:640`; teclas `tuya.h:467` `tuya_key`.
- **Lista de dispositivos**: 5 filtros (Todos, Luzes, Tomadas, Clima, Sensores); B liga/desliga; X abre a configuração do dispositivo (ou o teclado se não há dispositivos); Y atualiza; L1/R1 filtro anterior/próximo; L2 abre o teclado de código; R2 sai (logout, só se vinculado); A volta.
- **Configuração do dispositivo** (5 linhas): Liga/desliga, Brilho (cond. a "Temp." no ar-condicionado: 16 a 30), Cor/Temperatura de cor, Timer de desligar (0, 15, 30, 60, 120 min), "Mini-Player" (mostrar/ocultar o dispositivo no Mini-Player). Esquerda/Direita ajusta.
- **Teclado do código do usuário**: alfanumérico (maiúsculas/minúsculas, apagar, limpar, gerar QR).
- **QR**: mostra o QR do Smart Life e consulta a cada ~2,8 s até confirmar.
- Máx. 48 dispositivos.

#### S19. Wi-Fi Transfer (modo 17)
Desenho `wifi_diag.h:206`; teclas `:281`. Mostra IP, porta, QR da URL com PIN embutido, PIN de 6 dígitos e últimos arquivos recebidos. B reinicia o servidor com novo PIN; A para o servidor e volta. Servidor: `wifi_transfer.py` (seção 2.13).

#### S20. Diagnóstico e Backup (modo 18)
Desenho `wifi_diag.h:470`; teclas `:569`. Painel "STATUS DO CONSOLE" (Mini-Player injetado/daemon, backend de áudio, Wi-Fi/IP/SSID, bateria/CPU/brilho, espaço livre) e 4 botões: "Teste de som rápido", "Atualizar status", "Criar backup (.zip)", "Restaurar backup". Cima/Baixo, B executa, A volta às OPT. Backend: `system_tools.py`.

#### S21. Playlists salvas (modo 19)
Desenho `wifi_diag.h:613`; teclas `:641`. Lista `playlists/*.m3u`; B carrega e toca; Y apaga a playlist; A volta. Criadas por OPT-música "Salvar fila como playlist (.m3u)".

#### S22. Modal de PIN +18 (sobreposição, não é modo)
`wifi_diag.h:689` e `:725`. 4 direções do D-pad (cima, baixo, esquerda, direita), confirma sozinho no 4º toque; X apaga um dígito; A cancela. PIN padrão antes de definir: Cima Cima Baixo Baixo. Hash FNV-1a 64 bits com sal fixo (`r36s_hw.h:273-290`).

#### S23. Teclado virtual de busca (da Biblioteca) e demais teclados
Teclados diferentes por tela: Biblioteca (`kplayer.c:1311`), Rádio (`radio.h:821`), IPTV busca e URL, Clima, Casa Smart, Gerenciador. Todos: D-pad move, B digita, X apaga, A volta.

#### S24. Mini-Player global (overlay L3+R3), fora do app
Estado em `source/bg_miniplayer.h`, desenho em `source/kp_overlay_shared.h` (cartão de 604x348 px, 3 painéis).
- Abre/fecha com **L3 + R3** (ou `F8` no teclado); só lê o hardware por `evdev` (`EVIOCGKEY`), ignorando o `gptokeyb`.
- Painel **Player** (9 linhas, `kp_overlay_shared.h:727-748`): Tocar/Pausar, Próxima música/rádio, Voltar música/rádio, Volume do player (0-100% em 10%), Modo aleatório, Repetir, Menu de rádio, Tuya Smart, Ocultar menu. Cima/Baixo escolhe; Esquerda/Direita ajusta volume (10%-100%) ou troca faixa; B/START confirma; R2/L2 próxima/anterior direto; A ou L3+R3 oculta.
- Painel **Rádio** (7 linhas visíveis): filtros TODAS, FAVORITAS, USUÁRIO, BRASIL (`bg_miniplayer.h:99-108`); lista até 64 estações.
- Painel **Tuya** (6 visíveis): liga/desliga dispositivos, atualiza, oculta o painel.
- Toast, relógio e bateria na cabeça; cor de destaque herdada do tema.
- Renderização: memória compartilhada `/dev/shm/kplayer-overlay.shm` (versão 7) lida pelo `libkp_overlay.so`, com fallback a `/dev/fb0` se nenhum quadro GLES/SDL for apresentado em 260 ms.

---

### 2. Funcionalidades por área

#### 2.1 Música

**Biblioteca e varredura**
- Raízes automáticas, recursão máx. 8, arquivos >= 50 KB, ignora symlinks e ocultos, máx. 4096 itens, varredura numa thread separada com troca atômica do cache (`kplayer.c:682-790`, `storage.h:15-24`). Reescanear: Y na Biblioteca (`kplayer.c:2987-2992`).
- Ordenação `sort_items` (`kplayer.c:559`): pastas antes, nome sem distinção de caixa.
- Modo "Pasta" (`scan`, `kplayer.c:618`): filtra por categoria (0 tudo, 1 só áudio, 2 só vídeo); `.m3u/.m3u8` só na categoria 0.
- Busca por substring no nome, sem acento (`str_contains_ci`, `kplayer.c:545`).
- Lista de locais (SD1/SD2/raiz) e caminhos do Arch R (`storage.h`).
- Detecção do Arch R (`kp_detect_archr`, `kplayer.c:589-616`): variável `KPLAYER_CFW`, `CFW_NAME`, `/etc/os-release` (`ID=`/`NAME=`/`PRETTY_NAME=`), `/usr/bin/archr-launcher`, `/storage/roms/ports/PortMaster/mod_ArchR.txt`. No Arch R sem `settings.cfg` o tema inicial é "Oceano Profundo" (`kplayer.c:3178-3183`).

**Tags, capas, letras**
- Tags: leitor próprio de **ID3v2.2/2.3/2.4 e ID3v1** (título, artista, álbum, capa APIC/PIC JPEG ou PNG, letra USLT/ULT em UTF-8, Latin-1, UTF-16; limite de tag 16 MiB, texto 64 KiB: `source/tags.h:1-3`, `:210`). Para os demais formatos (FLAC, OGG, M4A, OPUS), título/artista/álbum vêm de `libvlc_media_get_meta` (`media_ui.h:297-336`); capa e letra só por arquivo vizinho. Isso é uma limitação real: **FLAC/OGG/M4A não têm capa embutida lida**.
- Taxa, canais e bitrate: de `libvlc_media_tracks_get`; se o bitrate falta, estimado por tamanho/duração (`media_ui.h:321-334`).
- Capas (`media_ui.h:225` `load_cover`, `:204` `image_at`): prioridade `<nome>.jpg`, `<nome>.png`, depois na pasta `cover.jpg`, `cover.png`, `folder.jpg`, `folder.png`, `front.jpg`, `front.png`; depois a embutida; aceita até 2048x2048; só JPEG/PNG (stb com `STBI_ONLY_JPEG/PNG`).
- Letras `.lrc` (`media_ui.h:119-173`): `<nome>.lrc` ou `.LRC`; várias marcas `[mm:ss.xx]` por linha; `[offset:ms]`; BOM UTF-8; até 2048 linhas de 511 bytes; ordena por tempo; letra corrente por `current_lyric()` (`:194`). Letras embutidas (USLT): se sincronizadas viram `.lrc`, senão "plain" rolável (até 512 linhas) com cabeçalho "LETRAS EMBUTIDAS".
- Favoritos (`media_ui.h:58-113`): hash FNV-1a 64 bits do caminho (bruto, absoluto ou relativo ao cwd), até 2048, gravados em `favorites.cfg` (um hex de 16 dígitos por linha). Sem o caminho legível: a lista só tem hashes.

**Fila, repetição, aleatório**
- Fila = todos os arquivos do mesmo tipo da pasta (`build_queue`, `media_ui.h:346`) ou da pasta da aba Pasta (`music_browser.h:110`), até 4096.
- Repetição (OPT id 4, 3 estados: Desativada, Repetir faixa, Repetir fila: `kplayer.c:1763-1767`), salva em `settings.cfg` (`repeat`).
- Aleatório (id 12): sorteio sem repetição por ciclo; ao esgotar, só reinicia se repetição = fila (`media_ui.h:362-391`). Avança só para frente; "voltar" não usa histórico.
- Reordenar e remover item da fila: L2/R2 e Y na aba Fila (`kplayer.c:3040-3055`, `playlists.h:120-148`).
- Salvar fila como `.m3u` (id 85): arquivo `playlists/Playlist_MMDD_HHMM.m3u` com `#EXTM3U`/`#EXTINF:-1,<arquivo>` (`playlists.h:34-87`); carregar playlist salva (id 86, S21); carregar `.m3u/.m3u8` local pela Biblioteca ou Arquivos (`kplayer.c:1119` `load_local_playlist`: só caminhos locais, sem `://`, só áudio, máx. 1 MiB e 4096 itens, caminhos relativos resolvidos).

**Timer de sono**: OPT id 15, passos 0, 15, 30, 45, 60, 90, 120 min (`kplayer.c:1783-1786`, `:2200-2204`). Ao vencer: salva retomada, para a mídia, volta ao Início; com "Ação do timer de sono" (id 80) = "Desligar console" executa `poweroff` (fallback `systemctl poweroff`); senão apenas pausa (`kplayer.c:3803-3820`). **Não persiste** entre execuções; a ação (`sleep_act`) persiste.

**Equalizador**: OPT id 16 percorre os presets do próprio libVLC: `libvlc_audio_equalizer_get_preset_count/_name/_new_from_preset/_release` e `libvlc_media_player_set_equalizer` via `dlsym(RTLD_DEFAULT, ...)` (`kplayer.c:240-290`). Os nomes e as bandas vêm do libVLC 3.0 (na prática 18 presets de 10 bandas; o repositório não os lista, o app só pergunta ao libVLC em tempo de execução). Opção 0 = desligado. **Não é persistido** e não há ajuste manual de bandas. Para paridade, o Rust precisa reproduzir os 18 presets do VLC 3.0 (Flat, Classical, Club, Dance, Full bass, Full bass and treble, Full treble, Headphones, Large Hall, Live, Party, Pop, Reggae, Rock, Ska, Soft, Soft rock, Techno) ou usar a equivalente no motor escolhido. Esta lista é conhecimento do VLC 3 e deve ser validada contra a build usada.

**Velocidade**: 0.5x a 2.0x em passos de 0.25 (OPT id 0 e dock do vídeo), persistida em `settings.cfg` (`rate`); em áudio força 1.0 no `play_path` (`kplayer.c:1051`).

**Visualizadores** — 10 mais Auto, em `source/screensaver.h`:
- **Importante**: os visualizadores **não analisam o áudio**. O "espectro" é sintético (`ss_update_spectrum`, `screensaver.h:97-135`): 32 bandas geradas por senos/cossenos, com BPM derivado do hash do título (aprox. 105-150 BPM), pulsos de bumbo e caixa, suavização `0.48/0.52` e picos que caem 0.015 por quadro; pausado cai para 14% da energia. Para fidelidade visual basta reproduzir esse gerador; análise real de FFT seria extra, não paridade.
- Modo Auto: troca a cada 18 s entre 1..10 (`screensaver.h:731`).
- Lista (índice, nome, algoritmo por comentário do código):
  1. **Barras e Ondas** (`:152`): barras neon espelhadas com picos e osciloscópio duplo, faíscas de batida.
  2. **Alquimia** (`:213`): caleidoscópio neon com rotação contrária e estrela-mandala interna.
  3. **Bateria / Pulso** (`:267`): raios radiais (sunburst), ondas de choque concêntricas por batida, cometas orbitais.
  4. **Plenitude** (`:313`): cortinas de aurora em camadas e poeira de estrelas.
  5. **Ambience / Cosmos** (`:349`): campo de estrelas em warp, anéis cósmicos em órbita, onda no horizonte.
  6. **Túnel Neon** (`:393`): túnel de hiperespaço 3D em perspectiva com raios laser.
  7. **Chuva Matrix** (`:437`): colunas de chuva digital luminosa.
  8. **Chama / Fogo** (`:476`): cortinas de plasma em camadas e brasas subindo.
  9. **Prisma 3D** (`:515`): cubo 3D wireframe rotativo com anéis holográficos.
  10. **Galáxia Espiral** (`:585`): nebulosa em espiral logarítmica de 4 braços com aglomerados.
- Sobreposições: relógio, data (por extenso em PT, `:617`) e clima (`:636`); letras sincronizadas (`:685`); faixa inferior com título, subtítulo e selo "n/10 • nome".
- Opções do protetor (OPT-protetor, ids 70-74): tempo (Desativado, 30 s [padrão], 60 s, 2 min, 5 min), visualizador (11 valores, padrão Auto), relógio/data/clima (padrão ligado), letras (padrão ligado), "Iniciar protetor agora".
- O protetor só dispara com áudio/rádio tocando e não pausado, fora dos modos 1, 5, 6, 10, 12, 14 e durante atualização (`screensaver.h:59-73`).

#### 2.2 Vídeo

- Reprodução por libVLC com callbacks de software (`kplayer.c:909-961`), teto 1920x1080 ou o tamanho do dispositivo (o maior), conversão para `RV32`. Textura SDL `video_texture`, redesenhada por quadro.
- **Aspecto** (id 1, `fit`): 0 Proporção original, 1 Preencher (corte), 2 Esticar; persistido (`fit`).
- **Velocidade**: ver F021; em vídeo é aplicada via `libvlc_media_player_set_rate`.
- **Legendas** (id 3) e **faixa de áudio** (id 2): ciclam as listas do libVLC (`kplayer.c:2148-2169`). Legendas embutidas/ao lado são tratadas pelo libVLC. **Sem** seleção de arquivo de legenda externo, sem ajuste de atraso, sem busca de legendas online.
- **Retomada**: dois mecanismos.
  - `resume.cfg`: duas linhas `posição_ms\ncaminho` da última mídia, gravada a cada 10 s e ao parar (`kplayer.c:1078-1118`, `:3841-3843`). OPT "Retomar mídia" (id 14) reabre a última.
  - `watch_history.cfg` (vídeos só): até 32 entradas TSV `pos\tdur\tts\tcaminho`, MRU; se passou de 95% da duração (e duração > 30 s) a posição zera; ao abrir um vídeo com posição >= 5 s retoma automaticamente com toast "Continuando de mm:ss" (`r36s_hw.h:155-270`, `kplayer.c:1054-1069`). Aplica-se a vídeos locais, não a IPTV/notícias.
- **OSD**: barra superior (origem, nome, resolução/metadados, relógio, bateria), barra de progresso, dock de 8 ações, toasts de 1,8 s; some após ~3 s de inatividade (`osd_until`), fixo se pausado.
- **Loop A-B**, **bloqueio de controles**, **brilho** (+20% por toque) e **modo "Apagar tela"** (id 87, modo bolso: desliga a luz de fundo mantendo o áudio, qualquer tecla religa: `kplayer.c:2585-2593`, `r36s_hw.h:127-155`).
- Passo de busca: ±10 s (D-pad), ±30 s (L2/R2).
- Fim do vídeo: volta para a origem (`kplayer.c:3877-3892`). Repetir faixa (`repeat_mode == 1`) reinicia.
- Atributos que **faltam** (confirmando "o que não existe" para evitar falsa expectativa): sem miniatura de busca (seek preview), sem capítulos, sem rotação, sem equalizador de vídeo, sem seleção de dispositivo de áudio.

#### 2.3 Rádio Online
- Cliente HTTP próprio em C, **HTTP puro na porta 80**, sem TLS (`radio.h:338-420`). Hosts em ordem: `all.api.radio-browser.info`, `de1.api.radio-browser.info`, `de2.api.radio-browser.info`, `at1.api.radio-browser.info`; timeout 7 s; resposta <= 512 KB; `User-Agent: KPlayer/<ver> (PortMaster; R36S)`; sem redirecionamentos.
- Endpoints (`radio.h:484-493`, `:593`):
  - `GET /json/stations/bycountrycodeexact/<CC>?hidebroken=true&order=clickcount&reverse=true&limit=40` — aba 1 (CC = BR, US, ES, RU, FR ou DE conforme o idioma, `i18n.h:10-13`) e aba "Brasil" fixa.
  - `GET /json/stations/topclick/40?hidebroken=true` — "Mais ouvidas".
  - `GET /json/stations/bytagexact/{pop,rock,news}?hidebroken=true&order=clickcount&reverse=true&limit=40`.
  - `GET /json/url/<stationuuid>` — registra o clique e resolve (executado em thread solta ao tocar, `radio.h:595-610`).
- Campos lidos: `stationuuid, name, url_resolved (senão url), tags, country, codec, favicon, bitrate`. O parser de JSON é manual (`radio_json_string`), preserva UTF-8 literal e troca escapes `\uXXXX` por `?`.
- Abas (`radio_filter_names`, `radio.h:27-28`): [0] regional (rótulo `language_region_radio_label`: Brasil, USA, España, Россия, France, Deutschland), Mais ouvidas, Pop, Rock, Notícias, Rádio do Usuário, Favoritas.
- Rádio do usuário: pasta `radios_usuario/` (criada se faltar), arquivos `.pls .asx .m3u .m3u8` de até 64 KB, uma estação por URL http/https (`radio.h:262-310`); tags "Rádio do Usuário", codec "STREAM".
- Favoritas: `radio-favorites.tsv` (`nome\turl`, até 40, `radio.h:84-134`). Cache: `radio-cache.tsv` (`nome\turl\tpaís`), escrito mas **nunca lido** de volta (sem uso fora do disco; ver B11).
- Busca (L1): filtro local por substring em nome, tags e país dentro das 40 estações já carregadas (`radio.h:39-48`).
- Logo da estação: `curl --max-time 10 --max-filesize 2097152 --proto =http,https` para `/tmp/kplayer-radio-art-XXXXXX` (`radio.h:140-200`), 1 por vez, JPEG/PNG até 2048x2048.
- "Tocando agora": metadado `NowPlaying` do stream a cada 5 s.
- Estações de vídeo (HLS) mudam para a tela de vídeo (`radio.h:780`).
- Reconexão e retentativas: seção S11.
- Referer/UA para URLs de PornHub/XVideos: `radio.h:677-695` adiciona `:http-referrer`, `:http-user-agent` (Chrome 126) e `:network-caching=2500` ao mídia (usado pelo módulo +18).

#### 2.4 IPTV
Tudo passa por `iptv_fetch.py` (1963 linhas, apenas biblioteca padrão). Contrato C (`iptv.h:536-573`): `categories <fonte> <out.tsv> --lang <pt|en|es|ru|fr|de> [--refresh]`, `list <fonte> <cat_id> <out.m3u8> [--refresh]`, `episodes <letra> <shard> <título> <out.m3u8> [--refresh]`, `user-add-url <url> [nome]`, `resolve-adult <spec> <out.txt>`, `epg <nome> <tvg-id> <out.tsv> [--refresh]`.
- **Fontes de canais**: (1) Catálogo "Saimo" `https://canais-saimo.pages.dev/catalogo.txt` e `canais.txt` (`iptv_fetch.py:37,938-953`), formato próprio `chave: valor` (`canal:`, `fonte:`, `referer:`, `agente:`, `chave:`, `qualidade:`); (2) lista `Ramys/Iptv-Brasil-2026` no GitHub (`:38`); (3) projeto iptv-org: `index.m3u`, `index.language.m3u`, `countries/br.m3u` (`:39-41`). Fusão com dedupe por nome normalizado e escolha da melhor fonte por pontuação (`:859-878`).
- **Categorias de canais** (`iptv_fetch.py:1374-1422`, na ordem): idioma do usuário (se não PT), "Português • Brasil (Saimo + IPTV-Org)", demais idiomas (ordenados por tamanho), "Undefined", "Brasil • Lista Saimo Completa", um grupo por grupo Saimo, "IPTV-Org • Mundial", "Todos os canais". Rótulos PT de idiomas: tabela `IPTV_LANG_PT_NAMES` (`:1001-1064`).
- **Parser M3U** (`:755-784`): lê só `tvg-logo`, `group-title`, `tvg-id` e o nome após a vírgula; aceita só URLs `http(s)`; ignora `#EXTGRP`, `#EXTVLCOPT`, `tvg-name`, `tvg-chno`, `catchup*`, user-agent por canal; sem Xtream Codes. O `tvg-id` é **sobrecarregado** como campo de exibição nas fontes Saimo/filmes/séries/+18 (ex.: `series:A:12:Série • 2020 • 30 eps`).
- **EPG**: XMLTV `.xml.gz` de `https://epgshare01.online/epgshare01/epg_ripper_BR1.xml.gz` e `https://www.open-epg.com/files/brazil1.xml.gz` (`:43-44`), cache `iptv/.cache/epg_br.xml` TTL 3 h, limite de download 32 MiB, parse com `iterparse`; casamento por `tvg-id` normalizado, nome de exibição ou substring (`:1850-1874`); saída `NOW\t<HH:MM-HH:MM>\t<título>` e `NEXT\t...`; horário convertido pelo fuso do aparelho. **Sem catch-up, sem timeshift, sem grade completa, sem EPG por lista (`url-tvg`)**.
- **Filmes e Séries (VOD)**: catálogo estático "Saimo" em `https://filmes-saimo.pages.dev/` (`indice.txt`, `destaques.txt`, `categorias.txt`, `generos.txt`, `filmes-<L>.txt`, `series-<L>.txt`, `series-<L>-<shard>.txt`); URL do vídeo = token `dub=`/`leg=` resolvido contra bases (`base:<id> <url>`) listadas em `indice.txt` (`:697-752`); DUB tem prioridade sobre LEG. Docstring: ~31 mil filmes e ~12 mil séries. Menu: estantes "Destaque • …", categorias especiais (Animes, Doramas, Kids, Novelas), gêneros, A-Z. Séries: URL sintética `kplayer-series://<letra>/<shard>` → `episodes` → "Temporada N", nome "<título> — T01E02".
- **TMDB**: **não há chamada à API, nem chave**. Só o prefixo de pôster `https://image.tmdb.org/t/p/w342` (`:1273`), que `destaques.txt` pode substituir pela linha `capa:`. O C **não baixa nem mostra** esses pôsteres: em `iptv.h` o campo `logo` só é lido do M3U e copiado (`:419-480`), nunca desenhado (ver B12).
- **IPTV do Usuário**: arquivos `.m3u/.m3u8/.txt` em `iptv_usuario/` (e `iptv/`), mais URLs em `iptv_usuario/playlists.txt` (`rótulo\turl`, cache 15 min, `is_safe_url`); inserir URL pelo teclado virtual → `user-add-url`.
- Favoritos de IPTV: `iptv_favorites.cfg`, até 128 URLs, fixados no topo (`iptv.h:67-150`).
- Busca: filtro local por substring em categorias, canais, episódios (`iptv_filtered_count`).
- Cache: `iptv/.cache/` com TTLs de 600 s a 3600 s, "stale on error" (usa o cache vencido se a rede cai); notificação "Lista indisponível; usando cache".

#### 2.5 Módulo +18
- **Onde**: aba "+18" (`iptv_source == 4`), só aparece se desbloqueada (`adult_section_unlocked`, `settings.cfg: adult_18`). Fica **dentro do IPTV** (não nas Opções gerais).
- **Como habilita**: OPT-IPTV › "Seção +18" → aviso (S03 alvo 18) → B ("Tenho +18 e aceito"). Se o PIN estiver ativo, abre antes o modal de PIN (S22). Padrão: bloqueada. Bloquear de novo: o mesmo item (`kplayer.c:2252-2263`).
- **PIN**: OPT-IPTV id 29 "PIN da Seção +18 (4 direções)": Direita/B ativa e define; Esquerda desativa (`kplayer.c:2266-2274`). Armazena só o hash em `settings.cfg` (`adult_pin_on`, `adult_pin_h`). Sem PIN definido o desbloqueio aceita o PIN padrão Cima Cima Baixo Baixo (`wifi_diag.h:748-751`). O sal é fixo e o espaço é 4^4 = 256 combinações.
- **Fontes** (`iptv_fetch.py`, todas exigem HTTPS e host na lista `pornhub.com, phncdn.com, xvideos.com, xvideos-cdn.com, xnxx-cdn.com`, `:51-57`):
  - **PornHub**: API pública "webmasters" `https://www.pornhub.com/webmasters/{categories,search}` (`:47,140`), categorias fixas (mais vistos semana/mês/todos, mais novos, melhor avaliados) e as da API; resolução do stream por **scraping** de `embed/<id>` e `view_video.php?viewkey=<id>` extraindo `mediaDefinitions`, com cookies `age_verified=1; accessAgeDisclaimerPH=1; platform=pc` e User-Agent de Chrome 124 (`:126,535-601`); pontuação de qualidade calibrada para RK3326.
  - **XVideos**: scraping de HTML por regex de `/tags`, `/best/`, `/new/1`, `/tags/<slug>`, `/?k=<busca>` e `video.<id>/v`, lendo `html5player.setVideoHLS/setVideoUrlHigh/setVideoUrlLow` (`:305-443`).
  - Busca até 80 caracteres; sem paginação (só página 1).
- **Classificação**: não é API licenciada de streaming; scraping com contorno de verificação de idade e disfarce de navegador. **QUESTIONÁVEL** (seção 4.3). A edição de distribuição do Arch R não deve incluir isso (issue #2, item 7).

#### 2.6 Notícias
- Provedor primário: **NewsData.io** `https://newsdata.io/api/1/latest?apikey=<chave>&country=br&language=pt&category=<cats>` (`news_fetch.py:349-361`); para "Todas" pede `world,breaking,crime,entertainment,sports`. Chave: variável `NEWSDATA_API_KEY` ou arquivo `news.cfg` (`apikey=`), lido em `news_fetch.py:119-140`. **Nenhuma chave vem no código**; o exemplo é `ports/kplayer/news.cfg.example` (vazio).
- Fallback sem chave (ou em erro): 5 RSS do Globo (`:36-42`): `g1.globo.com/rss/g1/`, `.../mundo/`, `.../brasil/`, `.../pop-arte/` e `ge.globo.com/rss/ge/`.
- Saída: `.news-cache.tsv`, até 60 linhas, 9 colunas; miniaturas em `.news-thumbs/` (até 30 por rodada, 4,5 s cada, <= 1,5 MB, JPEG/PNG/GIF/BMP; poda para 80 arquivos); URL de vídeo direto quando existe (mp4, m3u8, webm, mov, ts).
- Filtros de categoria (6): Todas, Urgente, Mundo, Polícia, Entret., Esportes.
- Leitor de matéria: texto limitado a 1300 caracteres (corpo = `content` do NewsData ou resumo); **sem extração do artigo completo da página**.
- Anti-SSRF só por IP literal (`is_safe_http_url`); a chave vai na query string.

#### 2.7 Placar da Bola
- Provedor: **API pública não documentada da ESPN** `https://site.api.espn.com/apis/site/v2/sports/soccer/<liga>/scoreboard` e `.../summary?event=<id>` (`football_fetch.py:111,168`). **Não usa SofaScore**, apesar do docstring e dos Termos citarem. Opcional: binário externo `./golazo live --timeout 15s` como fallback (não vem no repositório).
- 10 ligas: Brasileirão A e B, Copa do Brasil, Libertadores, Sul-Americana, Premier League, La Liga, Serie A, Bundesliga, Champions League (`:17-28`), até 18 jogos por liga e 150 no total, ordenados ao vivo, encerrados, agendados. Timeout 7 s por liga, 5 threads.
- Detalhe: 11 titulares por lado, estatísticas (posse, finalizações, no gol, escanteios, faltas, amarelos, vermelhos, defesas, impedimentos, passes certos), até 40 eventos (gol, cartões, substituições), local, público, árbitro, forma, formação.
- Sem atualização automática periódica na tela (apenas Y); cache `.football-cache.tsv`, `.football-detail.tsv` sem TTL no Python.

#### 2.8 Clima
- Provedor: **Open-Meteo**, sem chave: previsão `https://api.open-meteo.com/v1/forecast` (`current` 8 variáveis, `hourly` 4, `daily` 7, `timezone=auto`, `forecast_days=7`), geocodificação `https://geocoding-api.open-meteo.com/v1/search` (`count=8&language=pt`) (`weather_fetch.py:149-160,271-274`). Unidades padrão da API (°C, km/h, hPa, mm).
- Localização por IP: `https://ipwho.is/` e, se falhar, `http://ip-api.com/json/?fields=status,city,region,country,lat,lon` (HTTP puro) (`weather_fetch.py:107,118`). O cabeçalho da UI também consulta `http://ip-api.com/json/?fields=status,message,city,region,countryCode,offset` por socket cru (`network_location.h:84-106`), só se OPT "Localização na barra" (id 11) estiver ligada (padrão desligada).
- Mapa WMO -> descrição em PT (`weather_fetch.py:26-55`); a descrição em outros idiomas **não é traduzida** (vem em PT do Python).
- Persistência: `weather.cfg` (`KPLAYER_WEATHER 1`, `mode`, `name`, `region`, `country`, `lat`, `lon`; `weather.h:100-135`). Cache de previsão `iptv/.cache/weather_<lat>_<lon>.tsv` TTL 10 min, chave de 2 casas decimais.
- Saudação do Início reativa ao tempo com 9 grupos e sugestões aleatórias (`weather.h:792-860`).
- Seções do app: setup (IP/manual), busca por teclado, previsão com 6 horas e 5 dias.

#### 2.9 Casa Smart / Tuya
- Autenticação **somente por QR Smart Life, região US fixa** (`tuya_ctl.py:34-40,289`). O usuário digita o "Código do Usuário" do app Smart Life; o app gera `tuyaSmart--qrLogin?token=<token>`; o QR é gerado pelo encoder próprio de `wifi_transfer.py` (versões 1 a 5, nível L, máscara 0).
- Endpoints: `POST https://apigw.iotbing.com/v1.0/m/life/home-assistant/qrcode/tokens?clientid=<id>&usercode=<code>&schema=haauthorize`; `GET .../qrcode/tokens/<token>`; depois autenticado em `https://apigw.tuyaus.com`: `GET /v1.0/m/life/users/homes`, `GET /v1.0/m/life/ha/home/devices`, fallback `GET /v1.0/m/life/ha/access/devices`, `POST /v1.1/m/thing/<id>/commands`, `GET /v1.0/m/token/<refresh>`, `POST /v1.0/m/token/terminal/expire`.
- **O `clientid` é o identificador público da integração do Home Assistant** (`HA_...`), não um segredo do projeto; o código faz-se passar por ela. Não é a Tuya OpenAPI paga.
- Criptografia e assinatura: AES-128-GCM implementado em Python puro, chave derivada `HMAC-SHA256(rid, MD5(rid+refreshToken))[:16]`, `X-sign = HMAC-SHA256(hash_key, "||"-junção dos cabeçalhos + query + corpo cifrados)` (`tuya_ctl.py:201-233,352-431`); renovação de token a 60 s do fim ou nos erros 1010, 28841001, 1004.
- Categorias (`classify_category`, `:548-558`): luz `dj dd fwd xdd dc tgq tgkg`; tomada `cz pc kg tdq dlq`; clima `kt wk fs cs qn kj`; sensor `wsdcg pir mcs rqbj ywbj sj ldcg`.
- DP codes usados pelo app: ligar `switch_led/switch_1/switch/Power/power` (detectado); brilho `bright_value_v2` (100 a 1000, passo 100); temperatura de cor `temp_value_v2` (0 a 1000); ar-condicionado `temp_set` (16 a 30); timer `countdown_1` (0, 900, 1800, 3600, 7200 s) (`tuya.h:500-540`). **Não há controle de cor RGB na UI** (o changelog v2.1.8 promete RGB; o código de `tuya.h` só ajusta brilho e temperatura de cor).
- Arquivos: `tuya_user.txt` (0600), `tuya_session.json` (0600; tokens em claro), `tuya_qr.txt`, `tuya_cache.tsv`, `tuya_status.txt`, `tuya_miniplayer.cfg`/`miniplayer_tuya_panel.cfg` (dispositivos ocultos no Mini-Player).
- O Mini-Player global também controla os dispositivos (painel Tuya, `bg_miniplayer.h:2402-2570`).
- Configuração morta: `tuya.cfg.example` (OpenAPI com `client_secret`) não é lido por nenhum código.

#### 2.10 Gerenciador de arquivos, PDF, editor
Ver S16. Complementos de implementação:
- Listagem: até 4096 entradas, ordenação pastas primeiro, selo por tipo (`fm_file_badge`, `file_manager.h:321`), mostra/oculta arquivos ocultos.
- Tipos reconhecidos (`file_manager.h:240-320`): arquivos compactados (`.zip .7z .rar .tar.* .cbz .cbr .iso`), scripts `.sh`, PDF, playlist `.m3u .m3u8`, rádio `.pls .tsv .xspf`, texto `.txt .xml .html .sh .cfg .json .m3u8 .pls` e semelhantes, executável (bit de execução/ELF).
- Operações pesadas rodam em `file_ops.py` (copy, move, delete, compress, extract, list-archive; ver seção 4.6): progresso em `/tmp/kplayer_fm_progress_<pid>.tsv`.
- **PDF**: motor `pdfcraft-core.aarch64` (de `kaiaum01/PdfReader-R36s`) pelo protocolo `serve` com arquivos `request.json`/`response.json` numa pasta temporária; fallbacks `pdftoppm -png -singlefile`, `mutool draw`, texto por `pdftotext` e por inspetor em Python puro; PDFs com senha só pelo PdfCraft; zoom 1.0, 1.35, 1.75; viewport 588x322; teclado de senha mascarado. O PdfCraft **não vem no pacote**.
- **Editor de texto**: por linhas (não há cursor de coluna); cada edição reabre o teclado virtual com a linha inteira; limite 2000 linhas, 512 KB.
- **7-Zip**: binário `7zzs` do site oficial, **não vem no repositório** (baixado por `tools/fetch_7zip_arm64.sh`); extração com senha via 7-Zip ou, sem ele, ZIP/CBZ/TAR.
- **Executar .sh/ELF**: `execv /bin/bash <script>` após fechar a UI (`kplayer.c:3963-3977`), `chdir` para o diretório do alvo; com Mini-Player, passa pelo handoff (`.bg-launch.json`, código de saída 43).

#### 2.11 Mini-Player global, injeção no sistema, reinício e atalhos de áudio
- **Dentro de portas lançadas pelo Gerenciador**: handoff via `.bg-launch.json` (campos em `bg_audio.py:55-161`; `kp_export_audio_payload`, `kplayer.c:3282-3490`) e `bg_audio.py run`: o jogo roda com `LD_PRELOAD=libkp_overlay.so`, o áudio num `./kplayer --bg-audio` filho; retorno automático ao KPlayer quando o jogo fecha.
- **Sistema inteiro** (`system_inject.py`, 1451 linhas): instala `libkp_overlay.so` em `/usr/local/lib`, registra em `/etc/ld.so.preload`, grava `/etc/profile.d/kplayer-miniplayer.sh`, `kplayer-miniplayer.service` (e fallback `/etc/rc.local`), `/etc/asound.conf` (dmix `kp_dmix`, `ipc_key 56789`) e `~/.asoundrc`, `/etc/pulse/daemon.conf.d/99-kplayer-mix.conf` (`flat-volumes = no`), silencia a música de fundo do EmulationStation (edita `es_settings.cfg`, desliga serviços `bgm.service`, `es-bgm.service`, `background-music.service`, `emulationstation-bgm.service`, `pkill` de `ogg123 mpg123 mpg321 bgm.py bgm_player.py`, muta sink-inputs) e **reinicia o aparelho**. A desinstalação restaura tudo a partir de `.system-inject-state.json`. Detalhes completos na seção 4.5.
- **No Arch R isto deve ficar desativado** (pedido explícito na issue #2, item 4): `/etc` e `/usr` são do sistema, não há EmulationStation, e `ld.so.preload` injetaria a biblioteca em todo processo, inclusive no `archr-launcher`.
- Daemon `--bg-audio` (`bg_miniplayer.h`): sem SDL, libVLC próprio, lê o `SDL_GAMECONTROLLERCONFIG(_FILE)` e `gamecontrollerdb.txt` para achar L3/R3/A/B/START/L2/R2, polling `evdev` com debounce de 180 ms, reconexão de dispositivos; até 128 faixas, 64 rádios, 32 dispositivos Tuya; volume 0-100; apresenta o painel por shm (`KpOverlayShared`, versão 7) ou `/dev/fb0` (`bg_fb_open`, `bg_miniplayer.h:1629`).
- Detecção de instalação no C: `.system-inject-state.json` e `/usr/local/lib/libkp_overlay.so` (`kplayer.c:3282-3293`).

#### 2.12 Opções: tabela completa (cada opção, padrão, onde fica guardada)
Todas as opções aparecem em `opt_label_for`/`opt_value_for`/`change_option` (`kplayer.c:1665-2470`). "Persistência" = `settings.cfg` salvo por `save_settings` (`kplayer.c:3154`) salvo indicação.

| ID | Rótulo | Valores / efeito | Padrão | Persistência |
|---|---|---|---|---|
| 0 | Velocidade | 0.50x a 2.00x, passo 0.25, cíclico | 1.00x | `rate` |
| 1 | Formato da imagem | Proporção original / Preencher (corte) / Esticar | Original | `fit` |
| 2 | Faixa de áudio | cicla faixas do libVLC (só com vídeo aberto) | — | não |
| 3 | Legendas | cicla faixas de legenda (só com vídeo aberto) | — | não |
| 4 | Modo de repetição | Desativada / Repetir faixa / Repetir fila | Desativada | `repeat`, `loop` |
| 5 | Idioma | 6 idiomas | Português (BR) | `preferences.cfg` (`language`) |
| 6 | Termos de uso | abre S02 | — | — |
| 7 | Favoritar faixa | alterna favorito da música tocando | — | `favorites.cfg` |
| 8 | Sair | encerra o app | — | — |
| 9 | Tema | abre a lista de temas (B) ou cicla (D-pad) | 0 (Arch R: Oceano Profundo) | `theme` |
| 11 | Localização na barra | liga IP-API no cabeçalho | Desativada | `location` |
| 12 | Aleatório | liga/desliga | Desativado | `shuffle` |
| 13 | Minhas favoritas | abre a Biblioteca em "favoritas" | — | — |
| 14 | Retomar mídia | reabre `resume.cfg` | — | — |
| 15 | Timer de sono | 0/15/30/45/60/90/120 min | Desativado | não |
| 16 | Equalizador | presets do libVLC | Desativado | não |
| 18 | Adaptação de tela | Auto (adaptativo sem barras) / Preencher tela / Clássico 4:3 | Auto | `display` |
| 19 | [A] Verificar atualizações | abre OPT-atualização | — | — |
| 20 | Rever comandos | abre S04 | — | — |
| 22 | Clima e Localização | abre OPT-clima | — | `weather.cfg` |
| 24 | Layout da tela inicial | Clima grande embaixo / Invertido | normal | `home_inv` |
| 25 | Protetor de tela | abre OPT-protetor | — | — |
| 26 | Sons das teclas | liga/desliga cliques sintetizados | Ativado | `ui_sfx` |
| 27 | Mini-Player no Sistema Inteiro | abre aviso 27 ou 28 | Desativado | `bg_audio` (+ estado no disco) |
| 28 | Seção +18 | bloqueia/desbloqueia | Bloqueado | `adult_18` |
| 29 | PIN da Seção +18 (4 direções) | ativar/desativar | Desativado | `adult_pin_on`, `adult_pin_h` |
| 30 | Abrir aplicativo de Clima | abre S15 | — | — |
| 31 | Usar localização do meu IP | modo IP | — | `weather.cfg` |
| 32 | Pesquisar cidade manualmente | modo manual | — | `weather.cfg` |
| 33 | Limpar localização salva | zera clima | — | `weather.cfg` |
| 40 | Verificar nova versão agora | consulta GitHub | — | — |
| 41 | Baixar e atualizar / Reinstalar mesma versão | exige 2 toques para reinstalar | — | — |
| 50 | Pesquisar canais / séries / filmes | teclado | — | — |
| 51 | Limpar pesquisa IPTV | limpa | — | — |
| 52 | Alternar aba IPTV | Canais, Filmes, Séries, Usuário | Canais | — |
| 53 | Atualizar listas e EPG | força rede | — | — |
| 54 | Adicionar URL M3U (Usuário) | teclado URL | — | `iptv_usuario/playlists.txt` |
| 60 | Favoritar estação atual | alterna | — | `radio-favorites.tsv` |
| 61 | Categoria de rádio | 7 abas | regional | — |
| 62 | Atualizar estações | recarrega | — | — |
| 70 | Tempo para ativar (protetor) | Desativado, 30 s, 60 s, 2 min, 5 min | 30 s | `ss_sec` |
| 71 | Visualizador (WMP) | 11 valores | Auto | `ss_viz` |
| 72 | Relógio, data e clima | liga/desliga | Ligado | `ss_clock` |
| 73 | Letras sobre visualizador | liga/desliga | Ligado | `ss_lyrics` |
| 74 | Iniciar protetor agora | abre S17 | — | — |
| 80 | Ação do timer de sono | Pausar reprodução / Desligar console | Pausar | `sleep_act` |
| 81 | Brilho da tela | 10% a 100%, passo 10, escreve em `/sys/class/backlight/*/brightness` | 100% (ou o valor atual lido) | `brightness` |
| 82 | Backup e restauração (.zip) | abre S20 no botão "Criar backup" | — | — |
| 83 | Diagnóstico do sistema | abre S20 | — | — |
| 84 | Transferir via Wi-Fi | abre S19 | — | — |
| 85 | Salvar fila como playlist (.m3u) | grava `playlists/*.m3u` | — | arquivo |
| 86 | Carregar playlist salva (.m3u) | abre S21 | — | — |
| 87 | Apagar tela (modo bolso) | desliga a luz de fundo (`bl_power` ou brilho 0) | — | — |
| 88 | Travar controles do vídeo | trava | Destravado | não |
| -98 | Configurações gerais › | volta à seção raiz | — | — |
| -99 | ← Voltar às Opções | volta | — | — |
| 1000+ | (cada tema) | aplica e salva | — | `theme` |

Outros campos de `settings.cfg` sem opção de UI: `tutorial` (tutorial já visto), `seen_ver` (versão das Novidades já vistas), `secret_themes` (temas secretos liberados).

#### 2.13 Wi-Fi Transfer
`wifi_transfer.py` (606 linhas): servidor `ThreadingHTTPServer` em `0.0.0.0:8088` (padrão), PIN de 6 dígitos por execução, QR com `http://<ip>:8088/?p=<pin>`. **Só recebe** arquivos (`POST /upload?category=<cat>&filename=<nome>`, cabeçalho `X-KPlayer-Pin`, corpo bruto); `GET /` é uma página HTML e `GET /status` devolve `{"ok":true,"count":N}`. Categorias e pastas: `music` (`/roms2/music` ou `/roms/music`, senão `midias/musicas`), `videos` (`/roms2/movies`, `/roms/movies`), `pdfs` (`/roms2/documents`, `/roms/documents`), `playlists`, `iptv` (`iptv_usuario`), `radios` (`radios_usuario`). 26 extensões permitidas, limite 512 MiB por arquivo, gravação via `.part` + `os.replace`, sobrescreve homônimos. Status em `/tmp/kplayer-wifi-transfer.json` (inclui o PIN).

#### 2.14 Atualizador
`updater.py` (716 linhas), chamado como `check-tsv` e `apply [--force]`. Manifesto `https://raw.githubusercontent.com/<repo>/<branch>/updates/latest.json` com fallback `https://api.github.com/repos/<repo>/releases/latest`; hosts permitidos: `raw.githubusercontent.com, api.github.com, github.com, objects.githubusercontent.com, release-assets.githubusercontent.com`; repositório de `KPLAYER_UPDATE_REPO` ou `update-repo.txt` (o repositório empacota `kaiaum01/KPlayer`, ramo `main`). SHA-256 do `.zip` (inline, `sha256Url` ou `<zip>.sha256`) **mas se nenhum hash existir o pacote é aceito sem verificação** (`updater.py:568`). Limites: pacote 80 MiB, extraído 160 MiB. Preserva as listas de usuário (24 caminhos, ver seção 4.2). Código de saída 42 = reiniciar. **Sem rollback**. Reinstalar a mesma versão exige confirmação em dois toques. Verificação no boot (`updater_start_check(false)`) e sob demanda (OPT 40).
Para o Arch R: pedido na issue #2 (item 5) de poder desligar o atualizador (`KPLAYER_DISABLE_UPDATER=1` ou arquivo `packaged`); **não implementado**.

#### 2.15 Diagnóstico, Backup, Playlists
Ver S20 e S21. `system_tools.py`: `diagnostics` (bateria, temperatura de CPU, IP, SSID por `iwgetid`, discos, estado do mini-player, backend de áudio), `backup` (12 arquivos + 3 pastas em `backups/kplayer-backup-AAAAMMDD-HHMMSS.zip` e cópia `latest`), `restore` (último zip, valida membros, máx. 512 entradas e 20 MiB cada).

#### 2.16 Temas (14 públicos + 4 secretos)
Definição: `kplayer.c:1207-1260`. Cada tema define 7 cores (fundo, painel, elevado, texto, secundário, destaque, esmaecido), o estilo de UI e a cor de texto sobre o destaque. Mudar tema troca as cores do app inteiro, a paleta dos sprites (`kp_sprite_palette`, `sprites.h`), a cor de destaque do Mini-Player e, nos secretos, **o layout e o desenho da Home e do player**.
Públicos (estilo "Original", índice, nome, destaque):
0 Preto e verde (verde #1DB954) · 1 Preto e branco · 2 Branco e preto (claro) · 3 Verde e preto (claro, verde) · 4 Preto e azul · 5 Preto e roxo · 6 Preto e vermelho · 7 Preto e dourado · 8 Preto e ciano · 9 Preto e laranja · 10 Preto e rosa · 11 Meia-noite Neon · 12 Retrô Game Boy (4 tons de verde) · 13 Oceano Profundo.
Secretos (liberados por Cima, Cima, Baixo, Baixo, L1, R1 em 5 s, `kplayer.c:2603-2634`; `secret_themes` persiste): 14 **Console Blade** (estilo 1), 15 **Hi-Fi Deck** (estilo 2, âmbar, cantos 6 px, navegação linear), 16 **Editorial Claro** (estilo 3, claro, azul), 17 **Cinema Glass** (estilo 4, rosa, painéis translúcidos). Aparecem nas Opções com o rótulo "NOVA UI". Os estilos diferentes desenham a Home em 8 cards (`skin.h:253`) e o player redesenhado (`skin.h:693`).
Nota: o tema do índice 16 (Editorial Claro) usa a paleta de sprites 2 (`kp_sprite_palette = (index == 16) ? 2 : index`, `kplayer.c:1249`).
Para o Arch R, o tema inicial padrão é Oceano Profundo (índice 13).

#### 2.17 Sons
Cliques de interface sintetizados em memória (`sfx.h:76`, 5 sons: MOVE, CONFIRM, BACK, TAB, ERROR; PCM 16 bits mono, 22050 Hz, até 1400 amostras). Mapa tecla -> som em `sfx.h:173`. Regras: nunca toca durante reprodução de mídia; fecha o dispositivo SDL 220 ms depois (para não travar o ALSA do libVLC). Opção "Sons das teclas" (padrão ligado).

#### 2.18 Internacionalização
- 6 idiomas: Português (BR) [índice 0, texto-fonte], English, Español, Русский, Français, Deutsch (`i18n.h:6`).
- Mecanismo: o texto-fonte no código é o **português**; `tr("texto em pt")` busca em uma tabela `Translation{pt,en,es,ru,fr,de}` com **351 linhas** (`i18n.h:25-475`); se a chave não existir, devolve o próprio português. Códigos de idioma: `language_api_code()` (`pt,en,es,ru,fr,de`) para o IPTV; `language_region_country_code()` (`BR,US,ES,RU,FR,DE`) para o rádio.
- **Completude**: o app é parcialmente traduzido. Há cerca de 295 linhas com `tr(` em 13 arquivos, mas há também dezenas de textos crus em português em `weather.h` (38 literais, 0 `tr(`), `tuya.h`, `wifi_diag.h`, `updater.h` (0 `tr(`), `file_manager.h` (4 `tr(` contra 19 literais), `onboarding.h` (Aviso +18 e do Mini-Player), nomes de temas, rótulos de opções 19-88 e rótulos de dock. Isto é a issue #3 do GitHub. Para o Rust: tratar **todo** texto como traduzível e completar a tabela.
- As fontes `fonts/Interface.ttf` e `Bold.ttf` precisam cobrir latim e cirílico.

---

### 3. Controles

#### 3.1 Perfil de botões (fonte: `ports/kplayer/kplayer.gptk`)
| Botão do console | Tecla SDL | Observação |
|---|---|---|
| A | Backspace | voltar/cancelar |
| B | Enter | confirmar |
| X | Space | ação secundária (variável por tela) |
| Y | `m` | ação terciária/atualizar |
| START | Tab | pausa global |
| SELECT (`back`) | F1 | abre/fecha as Opções |
| D-pad | setas | |
| L1 / R1 | `q` / `e` | |
| L2 / R2 | PageUp / PageDown | |
| L3 + R3 | (só no Mini-Player, por `evdev`) | `F8` no teclado |
| Esc | sai do app (emergência, `kplayer.c:2655-2658`) | |
- O gptk **não mapeia** os analógicos (nenhum eixo vira tecla). O app não usa o analógico.
- Sem toque, sem mouse (cursor oculto).

#### 3.2 Globais (valem em quase toda tela)
- START: alterna pausa da mídia ativa (`kplayer.c:2759-2763`), em qualquer tela exceto durante o modal de PIN, o bloqueio de vídeo e as telas Boas-vindas, Termos e Aviso (modos 5, 6, 10), que tratam as teclas antes (`kplayer.c:2688-2774`); no protetor de tela START também pausa (`screensaver.h:813`).
- SELECT: abre Opções contextuais; em Opções, fecha (`kplayer.c:2652-2658`).
- Tela apagada (modo bolso): qualquer tecla religa e é descartada (`kplayer.c:2585-2593`).
- Código secreto: Cima, Cima, Baixo, Baixo, L1, R1 dentro de 5 s libera os 4 temas (`kplayer.c:2603-2634`).
- Rádio conectando: só o fluxo do rádio/IPTV responde (`kplayer.c:2646-2654`).
- Toda tecla reinicia o contador do protetor de tela (`ss_touch_activity`, `kplayer.c:2760`).
- Repetição de tecla (segurar): só D-pad repete (`if (!repeat || k == UP/DOWN/LEFT/RIGHT)`, `kplayer.c:2600`); as demais ações ignoram repetição (`!repeat`) exceto navegação de listas.
- Toque longo: **não existe detecção de pressão longa** no app principal (só repetição do SDL nas setas). No Mini-Player, L3 + R3 simultâneos é a "combinação".

#### 3.3 Tabela por tela
(Os nomes estão na ordem: B | A | X | Y | L1 | R1 | L2 | R2 | START | SELECT | D-pad.)

| Tela | B | A | X | Y | L1 / R1 | L2 / R2 | D-pad |
|---|---|---|---|---|---|---|---|
| Boas-vindas | concluir | — | concluir | Termos | — | tema ant./próx. | Cima/Baixo foco; Esq/Dir muda |
| Termos | — | voltar | — | voltar | — | — | páginas |
| Aviso (modo 10) | confirmar | voltar | — | Termos | — | — | — |
| Tutorial | continuar | continuar | continuar | continuar | — | — | — |
| Novidades | fechar | fechar | fechar | fechar | — | — | rolar Cima/Baixo |
| Início (original) | abrir card | — | Clima | Opções | voltar ao player | — | navegar |
| Biblioteca | tocar/abrir | subir/voltar | voltar ao player | atualizar | busca / limpar busca | — | Cima/Baixo; Esq/Dir categoria |
| Música | ver S08 | ver S08 | aba Fila/Pasta | aba Letras ou remover da fila | faixa ant./próx. | mover na fila | Esq/Dir ±10 s; Cima/Baixo lista |
| Vídeo | pausa / dock | parar e voltar | OSD | Opções | mídia ant./próx. | ±30 s | Esq/Dir ±10 s; Cima/Baixo muda linha |
| Opções | alterna/entra | volta | — | volta (`m` equivale a A) | — | — | Cima/Baixo; Esq/Dir ajusta |
| Rádio | toca/pausa | volta | favorita | atualiza | busca / (limpa busca ou próxima) | estação ant./próx. | Cima/Baixo; Esq/Dir categoria |
| IPTV | abrir/tocar | voltar um nível | favorita (itens) ou próxima fonte | atualizar | busca / limpa filtro | — | Esq/Dir troca fonte |
| Notícias | abrir leitor | voltar | filtro seguinte (ou vídeo no leitor) | atualizar | ir ao Placar | — | Esq/Dir filtro; Cima/Baixo |
| Placar | detalhes | voltar | filtro/aba seguinte | atualizar | ir às Notícias | — | Esq/Dir filtro/aba |
| Clima | confirmar | voltar | atualizar | trocar localização | — | — | Cima/Baixo |
| Arquivos | abrir | subir/cancelar | ações | marcar | atalhos / colar | pular 8 | Cima/Baixo |
| Protetor | qualquer outro: sai | sai | letras | relógio/clima | visualizador ant./próx. | — | sai |
| Casa Smart | liga/desliga | voltar | config/QR | atualizar | filtro ant./próx. | L2: código / R2: sair | Cima/Baixo |
| Wi-Fi Transfer | novo PIN | parar e voltar | — | — | — | — | — |
| Diagnóstico | executa | voltar | — | — | — | — | Cima/Baixo escolhe botão |
| Playlists | carrega | voltar | — | apagar | — | — | Cima/Baixo |
| PIN +18 | — (D-pad confirma) | cancela | apaga dígito | — | — | — | digita |

#### 3.4 Mini-Player (L3+R3): ver S24.

---

### 4. Dados, arquivos, rede, segredos

#### 4.1 Diretório de trabalho
Tudo é **relativo ao diretório do port** (`ports/kplayer/`, cwd do processo, `KPlayer.sh:5`). O log vai para `log.txt` (stdout e stderr do `KPlayer.sh`, `:7`). No Rust: definir explicitamente o diretório de dados (no Arch R: `/storage/...`) e migrar.

#### 4.2 Arquivos que o app lê ou escreve
| Arquivo / pasta | Formato | Quem | Preservado no update |
|---|---|---|---|
| `settings.cfg` | `KPLAYER_SETTINGS 2` + linhas `chave valor` (23 chaves, ordem fixa lida com `fscanf`) | `save_settings`/`load_settings` (`kplayer.c:3154,3177`) | sim |
| `preferences.cfg` | `KPLAYER_PREFS 1\nlanguage N\nonboarding 0/1` | `i18n.h:496-528` | sim |
| `favorites.cfg` | uma linha hex de 16 dígitos (hash) por favorito | `media_ui.h:85-113` | **não está na lista de preservados do updater** (`favorites.txt` está, nome diferente; ver B07) |
| `resume.cfg` | 2 linhas | `kplayer.c:1078` | sim |
| `watch_history.cfg` | TSV `pos\tdur\tts\tcaminho`, 32 entradas | `r36s_hw.h:155-270` | **não preservado** pelo updater |
| `weather.cfg` | texto `KPLAYER_WEATHER 1` + chave valor | `weather.h:100-135` | sim |
| `radio-favorites.tsv`, `radio-cache.tsv` | TSV | `radio.h` | sim |
| `iptv_favorites.cfg` | uma URL por linha | `iptv.h` | **não preservado** |
| `iptv_usuario/` (`.m3u .m3u8 .txt`, `playlists.txt`) | M3U / TSV | `iptv_fetch.py` | sim |
| `radios_usuario/` (`.pls .m3u .m3u8 .asx`) | | `radio.h` | sim |
| `playlists/*.m3u` | M3U com `#EXTINF` | `playlists.h` | não listado |
| `midias/` | | | sim |
| `news.cfg` | `apikey=...` | `news_fetch.py` | sim |
| `.news-cache.tsv`, `.news-thumbs/` | TSV 9 colunas, miniaturas | `news_fetch.py` | — |
| `.football-cache.tsv`, `.football-detail.tsv` | TSV | `football_fetch.py` | — |
| `iptv/.cache/*` (`epg_br.xml`, `saimo_*.txt`, `iptv_org_*.m3u`, `weather_*.tsv`, `weather-forecast.tsv`, `weather-search.tsv`, `epg-current.tsv`, `update-progress.tsv`, `user_<sha>.m3u`, `adult18_*`, `xvideos_*`) | | helpers | — |
| `tuya_user.txt`, `tuya_session.json`, `tuya_qr.txt`, `tuya_cache.tsv`, `tuya_status.txt`, `tuya_miniplayer.cfg`, `miniplayer_tuya_panel.cfg` | | `tuya_ctl.py`, `bg_miniplayer.h` | sim (exceto `tuya_qr.txt`) |
| `backups/*.zip` | zip | `system_tools.py` | — |
| `changelog.txt` | uma linha por item | `kplayer.c:1512` | vem no pacote |
| `installed-version.txt`, `app-version.txt`, `update-repo.txt` | texto | `updater.py` | |
| `.system-inject-state.json`, `system-audio.json`, `.bg-launch.json` | JSON | `system_inject.py`, `bg_audio.py`, C | primeiros dois sim |
| `.update.lock` | PID | `updater.py` | |
| Temporários: `/tmp/kplayer_fm_progress_<pid>.tsv`, `/tmp/kplayer_fm_arc_<pid>.tsv`, `/tmp/kplayer_pdf_page_<pid>.png`, `/tmp/kplayer-radio-art-XXXXXX`, `/tmp/kplayer-wifi-transfer.json`, `/dev/shm/kplayer-main.lock`, `/dev/shm/kplayer-overlay.shm` | | | |
- Escritas "atômicas": `*.tmp` + `rename` em quase todos os arquivos de estado (padrão a manter).
- `settings.cfg`: o leitor lê os campos **em ordem fixa** (`fscanf` encadeado); se faltar um campo as seguintes caem no padrão. O Rust deve ler tolerante e manter compatibilidade só se quiser importar dados de usuários do KPlayer.

#### 4.3 Endpoints de rede, por funcionalidade

Legenda: LEGIT = API pública/aberta/oficial; CINZA = zona cinzenta (API interna sem contrato, fonte comunitária); PIRATA = distribui conteúdo sem licença ou faz scraping contra o serviço.

| Funcionalidade | Host / URL | Método | Classe |
|---|---|---|---|
| Rádio | `all|de1|de2|at1.api.radio-browser.info` `/json/stations/...`, `/json/url/<uuid>` (HTTP porta 80) | GET | LEGIT |
| Logo de rádio | URL arbitrária do campo `favicon` (via `curl`) | GET | LEGIT (origem do usuário) |
| Cabeçalho (cidade) | `http://ip-api.com/json/?fields=...` | GET | LEGIT (uso não comercial, sem TLS) |
| Clima | `api.open-meteo.com/v1/forecast`, `geocoding-api.open-meteo.com/v1/search` | GET | LEGIT |
| Clima (IP) | `ipwho.is`, `ip-api.com` | GET | LEGIT/CINZA |
| Notícias | `newsdata.io/api/1/latest` | GET | LEGIT (exige chave do usuário) |
| Notícias RSS | `g1.globo.com/rss/g1/...`, `ge.globo.com/rss/ge/` | GET | LEGIT |
| Notícias (miniaturas, vídeo) | URLs arbitrárias das matérias | GET | LEGIT (conteúdo editorial) |
| Placar | `site.api.espn.com/apis/site/v2/sports/soccer/<liga>/scoreboard` e `/summary` | GET | CINZA (API interna da ESPN) |
| Casa Smart | `apigw.iotbing.com`, `apigw.tuyaus.com` (rotas na seção 2.9) | GET/POST | CINZA (API de compartilhamento do Home Assistant, `client_id` do HA) |
| Atualizador | `raw.githubusercontent.com`, `api.github.com`, `github.com`, `objects.githubusercontent.com`, `release-assets.githubusercontent.com` | GET | LEGIT |
| IPTV (canais) | `canais-saimo.pages.dev/catalogo.txt`, `/canais.txt` | GET | **PIRATA/CINZA** (agregador sem licença declarada, fontes de TV paga, chaves de DRM) |
| IPTV (canais) | `raw.githubusercontent.com/Ramys/Iptv-Brasil-2026/master/Canais.m3u8` | GET | **PIRATA/CINZA** |
| IPTV (canais) | `iptv-org.github.io/iptv/index.m3u`, `index.language.m3u`, `countries/br.m3u` | GET | LEGIT |
| EPG | `epgshare01.online/epgshare01/epg_ripper_BR1.xml.gz` | GET | CINZA |
| EPG | `www.open-epg.com/files/brazil1.xml.gz` | GET | CINZA |
| Filmes e Séries | `filmes-saimo.pages.dev/...` (catálogo) e os hosts de vídeo das bases do `indice.txt` | GET | **PIRATA** (~31 mil filmes e ~12 mil séries sem licença) |
| Pôsteres de filmes | `image.tmdb.org/t/p/w342/...` | GET (se exibido) | LEGIT (CDN de imagens do TMDB, sem chave) |
| +18 PornHub | `www.pornhub.com/webmasters/{categories,search}`; `embed/<id>`; `view_video.php`; `video/get_media` | GET | **QUESTIONÁVEL** (scraping + cookies de verificação de idade) |
| +18 XVideos | `www.xvideos.com/...`, hosts `xvideos-cdn.com`, `xnxx-cdn.com`, `phncdn.com` | GET | **QUESTIONÁVEL** |
| IPTV do Usuário | URL digitada pelo usuário | GET | LEGIT (responsabilidade do usuário) |
| Build: VLC | `get.videolan.org`, `download.videolan.org` | GET | LEGIT |
| Build: 7-Zip | `github.com/ip7z/7zip/releases/...` | GET | LEGIT (sem hash) |
| Wi-Fi Transfer | servidor local `0.0.0.0:8088` | — | local |

#### 4.4 Chaves e segredos embutidos
- **Nenhuma chave secreta embutida** no código C nem nos scripts.
- NewsData.io: chave do **usuário** em `news.cfg` ou `NEWSDATA_API_KEY` (`news_fetch.py:119-140`).
- Tuya: `client_id` público do Home Assistant (`tuya_ctl.py:34-35`); tokens do usuário em `tuya_session.json`.
- Sal fixo do PIN +18 (`KP_R36S_ADULT_PIN_V217`, `r36s_hw.h:277`) e chave IPC `56789` do ALSA dmix (`system_inject.py:769`): não são segredos.
- A Prévia Web (`server.ts:4243`, `:5867`) usa as mesmas variáveis (`NEWSDATA_API_KEY`, `TUYA_SHARING_CLIENT_ID` com o `HA_...` público como padrão); não faz parte do alvo.

#### 4.5 `system_inject.py`: o que faz exatamente (resumo para decisão)
Ver 2.11. Em uma frase: instala uma biblioteca em `LD_PRELOAD` global e um serviço systemd para manter o player de música sobre qualquer jogo/EmulationStation, reconfigurando áudio ALSA/Pulse e desligando a música do EmulationStation, e reinicia o console. Subcomandos: `status`, `install`, `uninstall`, `sync-audio`, `enforce-es-bgm-off`, `reboot`. **Não toca `gamelist.xml`.** Reversível via `.system-inject-state.json`. Escreve em `/etc/ld.so.preload`, `/etc/profile.d/`, `/etc/systemd/system/`, `/etc/asound.conf`, `/etc/pulse/daemon.conf.d/`, `/etc/rc.local`, `/usr/local/lib/`, `/usr/local/bin/`, `/var/lib/kplayer/`, `~/.asoundrc`, `~/.config/pulse/daemon.conf`, `es_settings.cfg`.

#### 4.6 `file_ops.py`
Subcomandos `copy`, `move`, `delete`, `extract`, `compress`, `list-archive`, `list-archive-tsv`; saídas 0/1/2, 3 (senha), 4 (cancelado). Cópia em blocos de 256 KiB com `(1)`, `(2)` em colisão (nunca sobrescreve); mover usa `os.replace` e cai para copiar+apagar; compactar só ZIP deflate 6; extrair via `7zzs` com staging `.kp7z_*` ou Python (ZIP, CBZ, TAR). Progresso em uma linha TSV de 11 campos atualizada a cada 0,09 s (status, pct, bytes, velocidade média móvel, ETA, itens, operação, arquivo, mensagem). Raízes protegidas por igualdade exata.

---

### 5. Dependências externas por funcionalidade

| Funcionalidade | Bibliotecas C (por `dlopen`/`dlsym`) | Python (apenas stdlib) | Ferramentas de linha de comando |
|---|---|---|---|
| Janela, desenho, entrada, som de UI | `libSDL2-2.0.so.0` (símbolos listados em `dynamic.h`; override `KPLAYER_SDL_LIBRARY`) | — | — |
| Áudio/vídeo/rádio/IPTV | `libvlc.so.5`, `libvlccore.so.9` (embutidas em `lib/`, VLC 3.0.23 patchado, `patches/kplayer-vlc.patch`), plugins VLC; saídas `--aout=alsa|pulse|amem` | — | — |
| Equalizador | `libvlc_audio_equalizer_*` | — | — |
| Tags, capas | `stb_image`, `stb_truetype` (embutidas, `source/vendor/`) | — | — |
| Logo de rádio | — | — | `curl` |
| IPTV, EPG, +18 | — | `urllib`, `xml.etree`, `gzip`, `concurrent.futures`, `http.cookiejar`, `ipaddress`, `hashlib` | — |
| Notícias, Placar, Clima | — | `urllib`, `xml.etree`, `json`, `concurrent.futures` | `golazo` (opcional) |
| Tuya | — | `urllib`, `hmac`, `hashlib`, `uuid`, `secrets`, AES-GCM próprio | — |
| Arquivos | — | `os`, `shutil`, `zipfile`, `tarfile`, `subprocess` | `7zzs` (opcional) |
| PDF | — | `zlib`, `subprocess` | `pdfcraft-core.aarch64` (opcional), `pdftoppm`, `mutool`, `pdftotext` |
| Wi-Fi Transfer | — | `http.server`, `socket`, `secrets` | — |
| Atualizador | — | `urllib`, `zipfile`, `hashlib` | `systemctl` (opcional) |
| Mini-Player | `libkp_overlay.so` (própria; ganchos em EGL/GLES/SDL), `/dev/input/event*` (evdev), `/dev/fb0` | `json`, `subprocess`, `tempfile` | `systemctl`, `pkill`, `pgrep`, `pactl`, `setpriv`, `sudo`, `cvlc`/`mpv`/`ffplay` (fallback) |
| Diagnóstico | — | `shutil` | `iwgetid` |
| Brilho, apagar tela | `/sys/class/backlight/*` | — | — |
| Bateria | `/sys/class/power_supply/*/capacity` | — | — |
| Reboot/desligar | — | — | `poweroff`, `systemctl poweroff|reboot`, `reboot` |

`KPLAYER_AOUT` escolhe a saída de áudio do libVLC: `alsa` (padrão), `pulse`, ou `amem` (ponte para SDL2, `kplayer.c:134-210`), com cadeia de fallback pulse/alsa -> amem (`kplayer.c:3719-3750`).

---

### 6. Bugs, pendências e divergências visíveis

#### 6.1 Issues do GitHub (`gh issue list -R kaiaum01/KPlayer --state all`): 3 abertas
- **#1** "Crash in Arch-R" (bug, 2026-12-03): relato sem passos (modelo de formulário em branco), diz apenas "I have tried in Arch-R but it crashes". Sem comentários.
- **#2** "Suporte ao Arch R (CFW para R36S e família RK3326/RK3562)" (2026-12-04, aberta pelo mantenedor do Arch R). Pede: VLC e plugins dentro do port; SDL2 em Wayland sem forçar `kmsdrm`; escala a partir de 640x480; **não tocar `/etc` e `/usr`** no Arch R (`system_inject.py`); permitir desligar o atualizador; ler `/roms/music` e `/roms/mplayer`; **edição de distribuição sem os catálogos de IPTV** (só IPTV do usuário e Radio-Browser). O v2.2.1 atendeu parte (detecção do Arch R, PortMaster, plugins, `/storage/roms`, Wayland, PipeWire) mas **não** implementou o desligamento do atualizador, a edição de distribuição, a leitura de `/roms/mplayer`, nem bloqueou o `system_inject.py` no Arch R (o changelog v2.2.1 só o "reconhece").
- **#3** "English language still uses Spanish UI" (bug, 2026-12-06): no idioma Inglês, boa parte do texto aparece em outro idioma. A causa visível no código é o texto cru em **português** (não espanhol) onde faltam chamadas `tr()` e linhas na tabela (seção 2.18).

#### 6.2 Bugs e pontos fracos do código (B01...)
- **B01** Visualizadores sintéticos, não reagem ao áudio real (`screensaver.h:97`), embora a documentação diga "audio-reactive".
- **B02** `stream_notice_accepted` (aviso de transparência de Rádio/IPTV) não é persistido: aparece a cada execução.
- **B03** A detecção do idioma pela região (`LC_ALL`/`LANG`) prometida no changelog v2.2.0 **não existe no código C**.
- **B04** Documentação diverge do código: START "salva no Editor de Texto" (na realidade é pausa global, `kplayer.c:2759`); L2/R2 "±5 s" no vídeo (na realidade ±30 s); `docs/CONTROLS.md` diz "14 Theme color dots" e esconde os 4 secretos.
- **B05** Atualizador aceita pacote sem hash quando não há `.sha256` (`updater.py:568`) e **não tem rollback**.
- **B06** `scraper_sync.py` e `KPlayer-metadata.xml` estão órfãos (ninguém os chama nem empacota) e contradizem a promessa de nunca editar `gamelist.xml` e o `KPlayer.sh` que apaga atalhos versionados.
- **B07** Listas de preservação divergentes: `updater.py` (`PRESERVE_PREFIXES`) não protege `favorites.cfg`, `watch_history.cfg`, `iptv_favorites.cfg`, `playlists/`; protege `history.txt` e `favorites.txt`, que o app não usa.
- **B08** `tuya.cfg.example` e `is_allowed_tuya_endpoint` são código/configuração morta. Documentação v2.1.8 cita OpenAPI, descoberta UDP e cor RGB, **removidos**/não implementados.
- **B09** Wi-Fi Transfer: PIN de 6 dígitos sem limite de tentativas, sem TLS, `/status` aberto, PIN gravado em `/tmp`, sem timeout de socket; só envia (sem baixar). A documentação do pedido cita "upload/download": só há upload.
- **B10** Rádio por HTTP puro (porta 80), sem TLS; IP-API e fallback de IP também HTTP.
- **B11** `radio-cache.tsv` é gravado mas nunca lido de volta (sem modo offline de rádio).
- **B12** IPTV: `logo` (tvg-logo) e os pôsteres TMDB são lidos mas nunca desenhados em `iptv.h` (só o rádio mostra logo); `referer` e `agente` das fontes Saimo são lidos e descartados, então alguns streams protegidos não tocam; `chave` (DRM) só rebaixa a fonte.
- **B13** Clima: bug de `is_day` (sempre 1; `weather_fetch.py:173`), descrições só em PT, cache com chave de 2 casas decimais.
- **B14** Futebol: gol contra cai em "SUB" (`football_fetch.py:227`); sem `try/except` em `main`; fallback `golazo` externo inexistente.
- **B15** `file_ops.py`: apagar com links simbólicos de pasta pode abortar; sem limite contra zip bomb no fallback Python; senha do 7-Zip aparece na linha de comando; cancelar deixa parciais.
- **B16** `system_inject.py`: validação ELF só de 4 bytes; SHM 0666; `pkill -f` por padrões frouxos; edita `/etc/ld.so.preload` (risco de brick), reinicia o aparelho.
- **B17** PIN +18: espaço de 256 combinações, sal fixo, PIN padrão publicado (Cima Cima Baixo Baixo).
- **B18** Qualidade de código: `kplayer.c` com uma única unidade de tradução gigante (cabeçalhos `static` incluídos), estado global e `mode` inteiro mágico. Para o Rust, mapear cada `mode` a uma tela/estado tipado.
- **B19** O protetor de tela e os efeitos assumem 640x480 fixos (`ny = 408`, `W/H`); `display_mode` tenta escalar (Auto/Preencher/4:3).
- **B20** A tela apagada ("modo bolso") escreve diretamente em `/sys/class/backlight`; no Arch R a luz de fundo é do sistema/launcher.
- **B21** Textos de `TERMS.md` (v2.0.3) desatualizados: citam SofaScore (não usado), `ip-api.com` (o clima usa também `ipwho.is`), e descrevem as fontes como "agregadores públicos e fontes abertas", o que não descreve o catálogo Saimo nem o módulo +18.
- **B22** Textos do Aviso +18 citam `Derfirm/pornhub-api` e `xvideos_api`, mas o código usa `urllib` e regex, sem esses pacotes.
- **B23** `docs/BUILD.md`, `INSTALL.md`, `MEDIA.md` ainda dizem v2.1.6/2.1.7; `README` descreve v2.1.7.
- **B24** Equalizador, timer de sono e filtro de busca não persistem.
- **B25** O comentário do código sugere "`favorites` guardam hash"; se os arquivos são movidos o favorito se perde (o hash também tenta o caminho relativo ao cwd).
- **B26** Todos os helpers Python engolem erros de rede em silêncio; a UI mostra mensagens genéricas ("Lista indisponível; usando cache", "Sem conexão").
- **B27** Áudio: a UI de cliques abre o dispositivo SDL e pode disputar o ALSA com o libVLC; mitigado fechando antes de tocar. Em PipeWire (Arch R) o ponte `amem` é uma contingência.
- **B28** `Opções` e sub-listas usam ids numéricos e condições `if (option == ...)` repetidas em `kplayer.c:2675-2693`; fácil de divergir ao portar.
- **B29** O app **não fecha libs/threads** de forma ordenada em todos os fluxos (sai por `running = 0` e `_exit(127)` em falha de exec).

#### 6.3 TODOs/FIXME no código
Busca por `TODO|FIXME|XXX|HACK` nos `.c/.h/.py` não encontrou marcadores formais relevantes; as pendências estão nos comentários de versão ("(v2.1.x)") e nos textos do changelog.

---

### 7. Checklist de paridade (uma linha por funcionalidade)

Marcar cada item quando a versão Rust o cumprir. Prefixos: `[T]` tela, `[M]` mídia, `[R]` rede, `[S]` sistema, `[U]` interface, `[D]` dados. Itens marcados com `(!)` têm ressalva para o Arch R (Wayland, sem teclado, `/etc` e `/usr` do sistema, edição de distribuição sem catálogos de terceiros), mas continuam listados porque a regra do projeto é não perder funcionalidade; a decisão de como entregar cada um fica registrada nas notas.

#### Telas (S00-S24)
- F001 [T] Boot splash com barra de progresso, 4 chips e versão (S00).
- F002 [T] Boas-vindas: idioma 2x3 (6 idiomas) e seletor de tema ao vivo (S01).
- F003 [T] Termos de uso em 5 páginas (S02).
- F004 [T] Aviso de transparência antes de Rádio e IPTV (S03, alvos 7 e 8).
- F005 [T] Aviso e desbloqueio da Seção +18 (S03, alvo 18).
- F006 [T] Aviso e confirmação para instalar/remover o Mini-Player de sistema, com reinício (S03, alvos 27 e 28) (!).
- F007 [T] Tutorial de comandos (8 linhas), na 1ª execução e em "Rever comandos" (S04).
- F008 [T] Novidades da versão, uma vez por versão, com rolagem (S05).
- F009 [T] Início com 6 cards (estilo Original), saudação reativa ao clima, mini-player e card de clima grande, invertíveis (S06).
- F010 [T] Início redesenhado com 8 cards para os 4 temas secretos (S06).
- F011 [T] Biblioteca de Músicas e Vídeos: vista automática em cache, vista Locais, vista Pasta, favoritas, filtro Todos/Músicas/Vídeos (S07).
- F012 [T] Busca por teclado virtual na Biblioteca (S07, S23).
- F013 [T] Player de música com abas Letras / Fila / Pasta (S08).
- F014 [T] Player de vídeo com OSD, dock de 8 ações e toasts (S09).
- F015 [T] Opções em 9 seções contextuais (S10).
- F016 [T] Rádio Online com 7 abas, busca, logos, "tocando agora" (S11).
- F017 [T] IPTV com Categorias, Itens, Episódios, teclado de URL e de busca (S12).
- F018 [T] Seletor de provedor da aba +18 (PornHub / XVideos) (S12) (!).
- F019 [T] Notícias: lista com miniaturas, 6 filtros e leitor de matéria (S13).
- F020 [T] Placar da Bola: lista com 4 filtros e detalhe com 3 abas (S14).
- F021 [T] Clima: setup (IP/manual), busca por teclado, previsão (S15).
- F022 [T] Gerenciador de Arquivos: navegar, arquivo compactado, editor, lista de mídia, PDF (S16).
- F023 [T] Modais do gerenciador: ações, apagar, teclado, progresso, atalhos de pastas, executar, menu do editor, sair do editor, escolha de PDF (S16).
- F024 [T] Protetor de tela com 10 visualizadores + Auto e HUD (S17).
- F025 [T] Casa Smart: lista, configuração do dispositivo, teclado de código, QR (S18).
- F026 [T] Wi-Fi Transfer com QR, PIN e lista de recebidos (S19).
- F027 [T] Diagnóstico do Sistema e Backup/Restauração (S20).
- F028 [T] Playlists salvas (S21).
- F029 [T] Modal de PIN de 4 direções (S22).
- F030 [T] Teclados virtuais por tela (S23).
- F031 [T] Mini-Player global com 3 painéis: Player, Rádio, Tuya (S24) (!).

#### Música
- F032 [M] Varredura de mídia em segundo plano (7 raízes, profundidade 8, >= 50 KB, 4096 itens).
- F033 [M] Extensões de áudio: mp3, flac, ogg, wav, m4a, aac, opus; de vídeo: mp4, mkv, avi, mov, webm, m4v, mpg, mpeg, ts, flv, wmv.
- F034 [M] Tags ID3v2.2/2.3/2.4 e ID3v1; capa embutida APIC/PIC; letra USLT/ULT em UTF-8/Latin-1/UTF-16.
- F035 [M] Título/artista/álbum por metadados do player para formatos sem ID3.
- F036 [M] Capa externa por nome do arquivo e por `cover/folder/front` (.jpg/.png), com prioridade sobre a embutida.
- F037 [M] Letras `.lrc` com multi-marcas e `[offset:]`, destaque da linha atual, letras "plain" roláveis.
- F038 [M] Taxa de amostragem, canais, bitrate (com estimativa por tamanho) e formato em maiúsculas.
- F039 [M] Fila automática da pasta, reordenar (L2/R2) e remover item (Y).
- F040 [M] Repetição em 3 estados (off, faixa, fila).
- F041 [M] Aleatório sem repetição por ciclo.
- F042 [M] Favoritos por hash do caminho (até 2048) e visão "Minhas favoritas".
- F043 [M] Salvar fila como `.m3u` em `playlists/` e carregar playlists salvas, apagar playlist.
- F044 [M] Abrir `.m3u/.m3u8` local pela Biblioteca e pelo gerenciador (só caminhos locais de áudio).
- F045 [M] Timer de sono (7 valores) com ação Pausar ou Desligar console.
- F046 [M] Equalizador por presets (18 do VLC 3, 10 bandas) aplicado ao player.
- F047 [M] Velocidade 0.5x a 2.0x persistente.
- F048 [M] Retomar última mídia (`resume.cfg`, gravada a cada 10 s e ao parar).
- F049 [M] Aba Pasta do player: navegação de pastas do áudio, tocar e subir nível.
- F050 [M] Avanço automático ao fim da faixa respeitando aleatório e repetição.

#### Visualizadores e protetor de tela
- F051 [M] Gerador de espectro sintético com batida (seed pelo título) e pico com decaimento.
- F052 [M] Visualizador 1: Barras e Ondas.
- F053 [M] Visualizador 2: Alquimia.
- F054 [M] Visualizador 3: Bateria / Pulso.
- F055 [M] Visualizador 4: Plenitude.
- F056 [M] Visualizador 5: Ambience / Cosmos.
- F057 [M] Visualizador 6: Túnel Neon.
- F058 [M] Visualizador 7: Chuva Matrix.
- F059 [M] Visualizador 8: Chama / Fogo.
- F060 [M] Visualizador 9: Prisma 3D.
- F061 [M] Visualizador 10: Galáxia Espiral.
- F062 [M] Modo Auto (troca a cada 18 s) e troca ao vivo com L1/R1.
- F063 [M] Relógio, data por extenso e selo de clima sobre o protetor.
- F064 [M] Letras sincronizadas sobre o protetor.
- F065 [M] Ativação por ociosidade (Desativado, 30 s, 60 s, 2 min, 5 min) só com áudio/rádio tocando.
- F066 [M] Início manual do protetor pelas Opções.

#### Vídeo
- F067 [M] Reprodução de vídeo com decodificação por callbacks, escalonada ao dispositivo (teto 1080p).
- F068 [M] Aspecto: original, preencher com corte, esticar.
- F069 [M] Faixa de áudio: ciclar faixas.
- F070 [M] Legenda: ciclar faixas.
- F071 [M] Velocidade na dock e nas Opções.
- F072 [M] Loop A-B.
- F073 [M] Bloquear/desbloquear controles do vídeo.
- F074 [M] Brilho pela dock (passos de 20%).
- F075 [M] Busca ±10 s (D-pad) e ±30 s (L2/R2), com toast.
- F076 [M] OSD com ocultar/mostrar, auto-ocultar em ~3 s, fixo se pausado, relógio e bateria.
- F077 [M] Histórico "Continuar assistindo" (32 vídeos, zera aos 95%, retoma a partir de 5 s).
- F078 [M] Troca de mídia anterior/próxima na fila de vídeo (L1/R1) e, no IPTV, de canal/episódio.
- F079 [M] Modo "Apagar tela" (áudio continua, qualquer tecla religa).
- F080 [M] Falha de reprodução: aviso e retorno à tela de origem (Rádio, Notícias, IPTV, Início).

#### Rádio
- F081 [R] Radio-Browser: país regional por idioma (BR, US, ES, RU, FR, DE).
- F082 [R] Radio-Browser: Brasil fixo, Mais ouvidas, Pop, Rock, Notícias.
- F083 [R] Registro do clique `/json/url/<uuid>`.
- F084 [R] Failover entre 4 hosts do Radio-Browser, timeout 7 s, limite 512 KB.
- F085 [D] Rádios do usuário em `radios_usuario/` (`.pls .asx .m3u .m3u8`, 64 KB).
- F086 [D] Favoritas em `radio-favorites.tsv` (até 40).
- F087 [U] Busca local por nome, tags e país.
- F088 [R] Logo da estação (<= 2 MB, JPEG/PNG) e "tocando agora" por metadados.
- F089 [M] Reconexão automática (3 tentativas, 3/6/12 s, zera após 30 s estável).
- F090 [M] Cache `radio-cache.tsv` (gravado; leitura não implementada no original).

#### IPTV e VOD
- F091 [R] Canais: catálogo Saimo + lista Ramys + iptv-org, fusão e dedupe (!).
- F092 [R] Categorias de canais por idioma, Brasil, grupos, Mundial e Todos (!).
- F093 [R] Parser M3U (tvg-id, tvg-logo, group-title, nome), apenas URLs http(s).
- F094 [R] EPG XMLTV (2 fontes, cache 3 h) com Agora/Próximo por canal (!).
- F095 [R] Filmes: estantes, categorias especiais (Animes, Doramas, Kids, Novelas), gêneros, A-Z (!).
- F096 [R] Séries: temporadas e episódios por shard, DUB antes de LEG (!).
- F097 [R] IPTV do Usuário: arquivos locais, `playlists.txt`, adicionar URL por teclado.
- F098 [D] Favoritos de IPTV fixados no topo (`iptv_favorites.cfg`, 128).
- F099 [U] Busca por teclado em categorias, itens e episódios.
- F100 [R] Cache de 10 min a 1 h em `iptv/.cache/`, com "stale on error" e atualização forçada (Y).
- F101 [R] Cabeçalhos extras do libVLC (referer, user-agent, cache de rede) para hosts do módulo +18.

#### Módulo +18
- F102 [R] Aba +18 oculta por padrão; desbloqueio por aviso e aceite (!).
- F103 [S] PIN de 4 direções com hash salgado, ativar/desativar/redefinir (!).
- F104 [R] PornHub: categorias, busca, ordenação, resolução de stream por scraping (!).
- F105 [R] XVideos: tags, melhores, novos, busca, resolução HLS/MP4 por scraping (!).
- F106 [R] Lista de hosts permitidos, HTTPS obrigatório, bloqueio de IPs privados (!).

#### Notícias, Placar, Clima, Casa Smart
- F107 [R] Notícias NewsData.io com chave do usuário (`news.cfg` ou `NEWSDATA_API_KEY`).
- F108 [R] Fallback RSS (G1 e GE, 5 feeds) sem chave.
- F109 [R] Miniaturas de notícias (30 por rodada, 80 em cache) e vídeo direto quando existe.
- F110 [U] 6 filtros de notícia e leitor com rolagem e navegação por matéria.
- F111 [R] Placar ESPN em 10 ligas, filtros Todos/Ao vivo/Brasil/Europa.
- F112 [R] Detalhe de partida: estatísticas, eventos, escalações, local, público, árbitro.
- F113 [R] Clima Open-Meteo (atual, 6 horas, 5 dias) com geocodificação e mapa WMO em PT.
- F114 [R] Localização por IP (ipwho.is e ip-api.com) ou cidade manual, persistida em `weather.cfg`.
- F115 [U] Saudação do Início reativa ao tempo com 9 grupos de sugestões.
- F116 [R] Cabeçalho com cidade e fuso por IP-API, opcional.
- F117 [R] Casa Smart: login por QR Smart Life, região US, código do usuário digitado.
- F118 [R] Listar dispositivos (Smart Life/HA) com 5 filtros por categoria.
- F119 [R] Controlar: ligar/desligar, brilho, temperatura de cor, temperatura do ar-condicionado, timer.
- F120 [S] Criptografia e assinatura do protocolo de compartilhamento (AES-128-GCM, HMAC-SHA256, renovação de token).
- F121 [D] Sessão e código em `tuya_*` com permissão 0600.
- F122 [U] Ocultar dispositivos no Mini-Player.

#### Arquivos, PDF, editor, 7-Zip
- F123 [S] Navegação a partir da raiz `/`, ocultos opcionais, seleção múltipla.
- F124 [S] Copiar, mover, colar, apagar com confirmação e proteção de pastas críticas.
- F125 [S] Criar pasta e renomear por teclado virtual.
- F126 [S] Compactar em ZIP (deflate 6).
- F127 [S] Listar e extrair `.zip .7z .rar .tar.* .cbz .cbr .iso` (com `7zzs`), com senha por teclado; extrair aqui ou em subpasta.
- F128 [U] Progresso: barra, %, velocidade, ETA, itens, arquivo atual, cancelar.
- F129 [U] Atalhos de pastas (9 raízes).
- F130 [S] Leitor de PDF: imagem e texto, 3 zooms, pan, páginas, senha, escolha PdfCraft (!).
- F131 [S] Editor de texto por linhas (2000 linhas, 512 KB), com menu e confirmação de saída.
- F132 [S] Lista de mídia para `.m3u/.m3u8/.pls/.tsv/.xspf` (tocar item).
- F133 [S] Executar `.sh`/ELF com ou sem Mini-Player, ou abrir no editor (!).
- F134 [S] Tocar mídia pelo gerenciador e voltar a ele ao parar.

#### Sistema, Mini-Player, atualização, rede local
- F135 [S] Mini-Player de portas via handoff (`.bg-launch.json`, saída 43, `bg_audio.py`) (!).
- F136 [S] Overlay nos jogos (L3+R3): painel Player (9 linhas) (!).
- F137 [S] Overlay: painel Rádio (filtros TODAS/FAVORITAS/USUÁRIO/BRASIL) (!).
- F138 [S] Overlay: painel Tuya (!).
- F139 [S] Leitura de L3/R3/A/B/START/L2/R2 por `evdev` com mapeamento SDL e debounce (!).
- F140 [S] Injeção no sistema inteiro e remoção reversível, com reinício (!).
- F141 [S] Silenciar a música de fundo do EmulationStation (não existe no Arch R) (!).
- F142 [S] Atualizador GitHub: manifesto, release, SHA-256, preservação de dados, reinício, reinstalar com confirmação (!).
- F143 [S] Wi-Fi Transfer (servidor, QR, PIN, 6 categorias, 26 extensões, 512 MiB).
- F144 [S] Diagnóstico (áudio, IP, SSID, bateria, CPU, discos, mini-player) e teste de som.
- F145 [S] Backup e restauração de 12 arquivos e 3 pastas em `.zip`.
- F146 [S] Brilho da tela (10-100%) pelas Opções e pela dock.
- F147 [S] Bateria e relógio na barra, espaço livre.
- F148 [S] Saída de áudio configurável (alsa, pulse, amem) com cadeia de fallback; PipeWire no Arch R (!).
- F149 [S] Detecção do Arch R, tema padrão Oceano Profundo, caminhos `/storage/roms` (!).
- F150 [S] Modo janela de desenvolvimento (`KPLAYER_WINDOWED`) e prévias por linha de comando `--preview-*`.

#### Interface, dados, i18n
- F151 [U] 14 temas públicos (nomes, paletas e estilo Original).
- F152 [U] 4 temas secretos (Console Blade, Hi-Fi Deck, Editorial Claro, Cinema Glass) liberados por Cima Cima Baixo Baixo L1 R1.
- F153 [U] Adaptação de tela: Auto (escala sem barras), Preencher, Clássico 4:3; base 640x480.
- F154 [U] Layout invertível do Início.
- F155 [U] Animações: transição entre telas, aura de foco, backdrop animado, toasts, equalizador animado.
- F156 [U] Sons das teclas (5 sons sintetizados), desligável.
- F157 [U] 6 idiomas completos (PT-BR, EN, ES, RU, FR, DE) com tabela de tradução (completar o que o original deixou em PT).
- F158 [U] Detecção do idioma pela região na 1ª execução (prometida, não implementada no original).
- F159 [U] Rádio regional por idioma.
- F160 [D] `settings.cfg` com 23 chaves (padrões na seção 2.12) e escrita atômica.
- F161 [D] `preferences.cfg` (idioma e onboarding).
- F162 [U] Tutorial e Novidades exibidos uma vez.
- F163 [U] Log em `log.txt`.
- F164 [U] Código de saída de erro com mensagens ("Falha na reprodução. Consulte log.txt").
- F165 [U] Teclado virtual com 4 a 6 fileiras por tela, D-pad e B.
- F166 [U] Respeito ao protetor de tela: qualquer tecla reinicia o temporizador; START global.
- F167 [S] Parar com segurança: salvar configurações, retomada, handoff ao jogo, reinício do aparelho quando pedido.

---

### 8. Contagens e observações finais

| Item | Total |
|---|---|
| Modos de tela (0 a 20) | 21 |
| Telas e sub-telas inventariadas (S00-S24) | 25 |
| Funcionalidades no checklist (F001-F167) | 167 |
| Temas públicos / secretos / total | 14 / 4 / 18 |
| Visualizadores | 10 + Auto |
| Idiomas | 6 |
| Entradas da tabela de tradução | 351 |
| Opções distintas (ids) | 54 mais 18 temas |
| Auxiliares Python | 12 (9684 linhas) |
| Hosts de rede principais | 27 |
| Rotas/URLs distintas | cerca de 53 |
| Issues abertas | 3 (nenhuma fechada) |

Pontos que o time Rust precisa decidir antes de implementar (decisões fora do escopo deste inventário):
1. **Mini-Player global (F135-F141)**: a técnica do original (`LD_PRELOAD`, `/etc/ld.so.preload`, `/dev/fb0`) não serve no Arch R. A funcionalidade precisa de outra base (camada Wayland, serviço do sistema) coordenada com o launcher.
2. **Catálogos de terceiros (F091-F096, F104-F106)**: Saimo, Ramys, VOD e +18 são fontes sem licença ou scraping; a issue #2 do Arch R pede uma edição sem eles. A paridade estrita exige o código; a regra de não distribuir exige que fiquem fora da imagem do sistema.
3. **Placar (F111-F112)** e **Casa Smart (F117-F121)** dependem de APIs não oficiais (ESPN interna; protocolo de compartilhamento do Home Assistant com o `client_id` dele).
4. **Atualizador (F142)**: no Arch R o sistema atualiza o pacote; o original não tem desligamento (issue #2, item 5).
5. **Equalizador (F046)**: precisa dos presets do VLC 3.0 se o motor de áudio mudar.
6. **Arquivos auxiliares sem dono**: `scraper_sync.py`, `KPlayer-metadata.xml`, `tuya.cfg.example`, `radio-cache.tsv` de leitura.
