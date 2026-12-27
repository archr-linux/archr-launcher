> Historical test builds only. Since 0.18.3, open **Archer Player** from Apps or its carousel entry. The music and mplayer systems open selected files in the same player. The native package replaces GMU, retains mpv and needs no Ports script.

# Arch Player: test edition (plans 2 and 3)

For the owner and testers. Nothing here reaches users: the package is
installed by hand, the entry appears only for whoever copies it, and
`repo-stable` gets nothing until Douglas asks for a test update (then the
changelog rule in `CLAUDE.md` applies).

## Install (RK3326 and RK3562)

Packages (built from `feat/arch-player`, see `medidas-plano3.md`):
`arch-player-*.pkg.tar.zst` (the app, the daemon, `start_archplayer.sh`,
`archr-playerd.service` linked in `sway.service.wants`: it starts with
sway and never brings sway up, since 0.14.1; since plan 3 also the data
the app reads in `/usr/share/arch-player/`: `iptv/oficiais.m3u`, the
built-in channels; `vod/dominio-publico.toml`, the public-domain movies
and series; `CREDITS`, the full credits), `mpv-*` rev 4 (with libmpv,
which the daemon needs) and, for the mini-player card and its Radio panel
over games, `archr-osd` from the launcher at the same revision.

Today's build, 0.15.18 (2a502166), 2026-12-11 (plan 3, Task 20; 0.15.17
plus the daemon fix that resets the speed on every new item):
`/home/douglas/archr-build/tmp/pkg-ap01518-rk3326/out/` and
`/home/douglas/archr-build/tmp/pkg-ap01518-rk3562/out/`
(`arch-player-0.git20261211T105624.2a50216-1-aarch64.pkg.tar.zst`), built
by `build-ap0518.sh` (the distribution's toolchain and sysroot per SoC;
the same files as `package.mk` in `feat/arch-player-pkg`); the matching
`archr-osd` is `/storage/ap/archr-osd-01518` on .14 and .16 (one binary
for both SoCs). The measures in `medidas-plano3.md` were taken with
0.15.17 (c5bf775e, `pkg-ap01517-*`, still in `/storage/ap/`).

### State of the test consoles (2026-12-11)

| Console | arch-player | mpv | archr-osd | Back to before |
|---|---|---|---|---|
| .14 R36S Soysauce (libmali) | 0.15.18 by `pacman -U` (was 0.15.9 de3989a, then 0.15.17 c5bf775) | rev 4 | the player's 0.15.18 (`/storage/ap/archr-osd-01518`) | `pacman -U /storage/ap/arch-player-0.git20261210T123749.de3989a-1-aarch64.pkg.tar.zst`; `install -m755 /storage/ap/backup-01517/archr-osd.before /usr/bin/archr-osd` (launcher 0.13.2's) |
| .16 RG43V PRO (RK3562) | 0.15.18 by `pacman -U` (was 0.15.9 de3989a, then 0.15.17 c5bf775) | rev 4 | launcher 0.13.2's (not replaced: the owner's console; the player's is in `/storage/ap/archr-osd-01518`) | `pacman -U /storage/ap/arch-player-0.git20261210T123749.de3989a-1-aarch64.pkg.tar.zst` |

Before 0.15.17 `oficiais.m3u` was copied by hand into
`/usr/share/arch-player/iptv/` (owned by no package); that copy is kept in
`/storage/ap/backup-01517/oficiais.m3u` and the package now owns the file.
Going back to de3989a takes the data files away with the package:
`install -Dm644 /storage/ap/backup-01517/oficiais.m3u /usr/share/arch-player/iptv/oficiais.m3u`
puts the channel list back for that build (it had no movie catalogue).

Rows 20 and 33 (the card and the Radio panel over a game) need the
player's `archr-osd`:
`cp /usr/bin/archr-osd /storage/ap-backup/archr-osd` then
`install -m755 /storage/ap/archr-osd-01518 /usr/bin/archr-osd` and restart
it as below; back: `install -m755 /storage/ap-backup/archr-osd /usr/bin/archr-osd`
(or `pacman -S archr-launcher`).

```sh
# on the console, as root, with the packages in /storage/ap
mkdir -p /storage/ap-backup
cp /usr/bin/archr-osd /storage/ap-backup/archr-osd
pacman -Q mpv > /storage/ap-backup/mpv.version
pkill -x archr-player   # only if the app is open
pacman -U --noconfirm /storage/ap/mpv-*.pkg.tar.zst \
  /storage/ap/arch-player-0.git20261211T105624.2a50216-1-aarch64.pkg.tar.zst
systemctl daemon-reload; systemctl restart archr-playerd
install -m755 /storage/ap/archr-osd-01518 /usr/bin/archr-osd
s=$(ls /var/run/0-runtime-dir/sway-ipc.*.sock | head -n 1); pkill -x archr-osd; SWAYSOCK="$s" swaymsg exec archr-osd
grep "EGL vendor" /var/log/sway.log   # still "ARM": sway untouched
```

If `pacman -U` stops on `/usr/share/arch-player/iptv/oficiais.m3u exists
in filesystem` (a hand copy from before 0.15.17), move that file to
`/storage/ap/` and run it again.

Opt-in entry: `cp "/usr/share/arch-player/Arch Player (teste).sh" /storage/roms/ports/`
then refresh the game list. Delete that file to remove the entry.
`start_archplayer.sh FILE` opens straight on the music (S08a) or video
(S09a) player with FILE loaded.

Media: songs in `/storage/roms/music` (subfolders, `.lrc` beside a song,
`cover.jpg` in a folder), videos in `/storage/roms/videos`. Playlists are
saved in `/storage/roms/music/playlists/`; player data in
`/storage/.config/arch-player/`.

## Rollback

`pacman -R arch-player` takes the app, the daemon, its unit, the
`sway.service.wants` link and the data in `/usr/share/arch-player/` away;
the rest below only if it was done. To go back one build instead, install
the previous package kept in `/storage/ap/` with `pacman -U` (the table
above names it per console).

```sh
systemctl stop archr-playerd
pacman -R --noconfirm arch-player
install -m755 /storage/ap-backup/archr-osd /usr/bin/archr-osd
s=$(ls /var/run/0-runtime-dir/sway-ipc.*.sock | head -n 1); pkill -x archr-osd; SWAYSOCK="$s" swaymsg exec archr-osd
# mpv rev 4 only adds libmpv; to go back to rev 3 anyway:
#   pacman -U /var/cache/pacman/pkg/mpv-<version in mpv.version>*.pkg.tar.zst
#   (or `pacman -S mpv` from repo-stable)
rm -f "/storage/roms/ports/Arch Player (teste).sh"
rm -rf /storage/.config/arch-player   # optional: index, settings, resume,
#   preferences.json (first run, notices, +18 gate and PIN), radio and IPTV
#   favourites, radio-panel.json, the network cache
# The user's own lists stay: /storage/roms/radios/, /storage/roms/iptv/
# Test media copied for Task 18 on .10 (remove when done):
#   /storage/roms/music/{Elis & Tom/, big-cover-24.flac}
#   /storage/roms/videos/tracks-480p.mkv, /storage/roms/mplayer/bench/
#   /storage/arch-player-test/, /storage/ap/, /storage/ap-backup/
# Follow-ups n-q on .14 (package 862dd2d installed; backups of the Task-18
# binaries in /storage/ap-backup/archr-player{,d}.030bae7):
#   /storage/ap-mem/ (test songs), /storage/ap/bench-media/ (was
#   /storage/roms/mplayer/bench/), /storage/arch-player-test/, /storage/ap/
# and on .16: /storage/ap/, /storage/ap-mem/, /storage/arch-player-test/
# 0.14.1 measures (2026-12-10): bench-player.sh copies the bench media to
#   /storage/roms/mplayer/bench/ (removed again on .14, where
#   /storage/ap/bench-media/ keeps them; still there on .16); scripts and
#   logs in /storage/ap/ (screens.sh, timeline.sh, timeline-0141*.out)
# 0.15.17 measures (2026-12-11, medidas-plano3.md): logs in /storage/ap/
#   (rss-01517-*.log, rss-passive.sh on .16); backups of 0.15.9's state in
#   /storage/ap/backup-01517/ (oficiais.m3u, archr-osd.before on .14)
```

## Checklist (a person with the console in hand)

Mute first if others are around; turn the sound up for the EQ row. Note
the console (.14 libmali, .14 panfrost, .16, ...) beside each row; a row
seen working becomes `done` in `paridade.md` with "2026-MM-DD <console>:
<what was seen>".

| # | Rows | What to do | Seen working when |
|---|---|---|---|
| 1 | F011, F032, S07 | Open the entry; walk the tabs with L1/R1 (Início, Álbuns, Artistas, Gêneros, Pastas, Músicas, Busca) | each tab lists the library; Pastas opens Locais, then folders |
| 2 | F012 | Busca: type with the on-screen keyboard (numbers, ç, Limpar) | results follow the typed text |
| 3 | F034-F036, F038 | Play a FLAC with tags and a cover, an MP3 with ID3 art, a folder with `cover.jpg` | title/artist/album, cover, "FLAC · 16 bit · 44,1 kHz" pills (24-bit file reads 24 bit) |
| 4 | F013, F037, S08 | Music player: Letras (a `.lrc` with timestamps), Fila, Pasta tabs | the current lyric line lights up; queue and folder tabs work |
| 5 | F039, F040, F041, F050 | Queue: move with L2/R2, remove with Y; shuffle; repeat off/track/queue; let a track end | order changes; next track follows shuffle/repeat |
| 6 | F042 | Favourite a song (star), open "Minhas favoritas" | it is listed; survives a restart |
| 7 | F046, S08f | Options › Música › Equalizador: try Rock, then Flat, with sound on | the sound changes audibly |
| 8 | F045, S08g | Sleep timer 5 min, action Pausar | playback pauses after 5 min |
| 9 | F048 | Play a song, close the app at 1:00, reboot, open it | "Continuar" resumes near 1:00 |
| 10 | F028, F043, F044, S21 | Save the queue as a playlist; save again with the same name (asks "Substituir?"); load it from Playlists; delete it (asks) | the `.m3u` is in `roms/music/playlists/`; questions appear as the mock-ups s21b/s21c |
| 11 | F049 | Pasta tab: enter and leave folders, play from one | plays; B goes up a level |
| 12 | F052-F062, S08e | Visualizer: walk the 11 styles with L1/R1, then Auto | each style moves with the music; Auto changes every 18 s |
| 13 | F014, F067, F075, F076, S09 | Play a video: controls show and hide after ~3 s, stay while paused; D-pad ±10 s, L2/R2 ±30 s | the overlay draws over the picture; seeks toast |
| 14 | F068, F069, F070, F071, F072 | Dock: Aspecto (3), Áudio, Legendas (a file with 2 tracks), Velocidade, A-B | each picker opens and acts |
| 15 | F073, F074, F146 | Lock (X) then only X/SELECT work; brightness from the dock and from Options | lock holds; brightness steps |
| 16 | F077, F078 | Leave a video at 2:00, open it again; L1/R1 in a folder of videos | resumes ("Continuando de 2:00"); previous/next video |
| 17 | F079 | Options › Música › Apagar tela: screen black, music on, any key wakes | backlight back to the level before |
| 18 | F079 (crash) | In pocket mode, close the app with the exit hotkey | backlight back (the app or the daemon sets it) |
| 19 | F080 | Play a broken file (rename a `.txt` to `.mp4`) | a toast, back to the library |
| 20 | F031, F136, F139, S24 | Music playing, open a game (RetroArch, a standalone, a port); press L3+R3 | the card shows (cover, title), A/B/D-pad/L2/R2 act, B closes, the game gets no presses meanwhile |
| 21 | F148 | Music with headphones and the speaker; volume keys | sound on PipeWire, volume pill shows |

### Plano 3 (radio, IPTV, guide, movies, notices, +18, options, screensaver, first run)

Plan 3's rows, for 0.15.17 and later. Rows 23 and 24 need the network;
row 24 only on the owner's console. Before row 25, keep a copy of
`/storage/.config/arch-player/preferences.json` if there is one (it holds
the choices of rows 25-41); put it back after to return to where you were.

| # | Rows | What to do | Seen working when |
|---|---|---|---|
| 22 | F091 | Before each release: play every channel of `/usr/share/arch-player/iptv/oficiais.m3u` (TV Câmara, Rádio Câmara, TV Cultura, France 24 English and Français, DW English, NASA TV) and open the broadcaster's page its comment names | each plays and is still published there; a dead or moved one is fixed or taken out of the list (source: `crates/archr-player/data/iptv/oficiais.m3u`) |
| 23 | F095, F096, F077, S12d, S12e, s12l | IPTV › Filmes: walk the shelf (Left/Right, Up to the chips), Left/Right on the chips through Animes (empty, "Abrir Minhas listas"), Kids, Gêneros (A opens a genre, B back), A-Z; A on a film (it plays in S09a), leave it at 2:00, A again; X favourites it. Séries: A on a series, play a chapter to the end, B back | posters and the hero follow the focus; the film resumes ("Continuando de 2:00"); the favourite comes first with a star; the chapter gets its check; an empty category says what to add |
| 24 | F005, F018, F101, F104-F106, S12h-S12j | The owner, on his own console (no adult content on the test consoles): IPTV › +18, unlock with the PIN on; S12i: open each provider; walk every section (Up/Down in the column, Left from the first card back to it), Categorias/Tags (A opens one, B back to the list), Buscar (type, START); A on a video, then B; Y on a list; Options › IPTV › Seção +18 to lock | lists and pictures come; the video plays (at most 480 lines on the RK3326, 720 on the RK3562) with the provider's name as its title; nothing of it shows in Início, Retomar mídia, favourites, the search or the mini-player; after locking the tab is S12h again and a video still playing stops |

| 25 | F001-F003, F007, F008, F161, F162, S00, S01, S02, S04, S05 | First run: `rm /storage/.config/arch-player/preferences.json`, open the entry. Watch the splash; on Boas-vindas press A on Idioma and on Tema; Y opens the terms (Left/Right through 5 pages, B back); A Começar; on Comandos walk the 16 pages with Left/Right, A continues; on Novidades Up/Down, A closes. Close the app and open it again | order splash (chips light, bar fills, at most 3 s) → Boas-vindas → Comandos → Novidades → Início; Idioma and Tema show the system's and say they are changed in the system; every Comandos page names the buttons of its screens (Right on a channel = Guia); the second start shows only the splash, then Início |
| 26 | F161 (interrupted) | First run again; on Boas-vindas close the app with the exit hotkey (or turn the console off); open it | Boas-vindas is asked again; no crash; the notices and the +18 section are still asked |
| 27 | F009, F115, F154, S06 | Início: D-pad over the six cards and A on each; X; Y and SELECT; with music playing, L1/R1; Options › Geral › Layout da tela inicial | Música e Vídeos, Rádio Online and IPTV open; Arquivos, Notícias e Placar and Casa Smart say "Em breve"; X opens Clima, Y/SELECT Opções; L1/R1 go back to the player; the inverted layout (S06b) stays after a restart; the greeting follows the weather once a place is set |
| 28 | F113, F114, F116, S10f | Options › Clima: "Usar localização do meu IP"; "Cidade na barra de status" on; then Wi-Fi off and open the app; last "Limpar localização salva" | the weather card and the greeting show the place and its conditions (now and the next hours); the city shows before the clock; offline the last copy stays; after clearing, the card asks to set it up again (a city typed by name comes with the weather app, phase 6) |
| 29 | F004, S03a, S03b | First visit to Rádio Online, then to IPTV: on the notice B goes back, Y opens the terms (page 2), A accepts; open each again | the notice shows before each the first time; after A it is not asked again (only when its text changes) |
| 30 | F016, F081-F088, F159, S11 | Rádio Online: L1/R1 (or Left/Right) through the tabs; A on a station; X on it; Busca: type part of a name; L2/R2; START; Y. Put a `.pls` or `.m3u` of a station in `/storage/roms/radios/` and open Minhas | "Conectando", then it plays with the station's logo and the title it sends; X adds it to Favoritas (kept after a restart); the search finds it; L2/R2 go to the next/previous station; START pauses; Y refreshes; the file's station is listed in Minhas |
| 31 | F089, F090 | A station playing: Wi-Fi off for 20 s, then on. Then with Wi-Fi off open Rádio Online | it reconnects alone and plays again; offline the lists from last time show with "Usando cache"; with nothing kept, an empty state with "Tentar de novo" |
| 32 | F016 (audio policy) | A station playing: close the app; open a game; leave the game | the radio plays through all of it; the volume keys act |
| 33 | F137, S24 (b) | After one visit to Rádio Online: a station playing, open a game, L3+R3, go down to Rádio; Left/Right through Todas, Favoritas, Minhas, Brasil; A on another station; L2/R2; B, then B or L3+R3 | the panel is as s24b (logo letter, name, second line, star for favourites); A plays it; L2/R2 change station; B closes; the game gets no presses meanwhile (needs the player's `archr-osd`, installed on .14) |
| 34 | F017, F091-F094, F098, F100, F078, S12a, S12b, S12c | IPTV: A on a group; on a channel Right (guide), then A in the guide; A on a channel; L1/R1 while it plays; X on a channel; Y; B; then close the app with a channel playing | channels show now/next; the guide (two hours) follows the console clock and A plays from it; the channel plays as S09f ("Ao vivo"); L1/R1 change channel; X pins it on top and in Favoritos; Y refreshes ("Usando cache" offline); B or closing the app stops it |
| 35 | F097, F099, S12f, S12g, S12k | IPTV › Minhas listas: add an address with the URL keyboard (START saves); put a `.m3u` in `/storage/roms/iptv/` and add its address to `playlists.txt`; Busca: type part of a channel name | the new list opens its channels; only `http`/`https` channels are listed; the search finds channels by name or group |
| 36 | F005, F029, F102, F103, S03c, S03d, S22 | On a test console, no content opened: IPTV › +18, A: consent (S03c) and declaration (S03d); Options › IPTV › PIN da seção +18 on: define it (S22b, twice); Seção +18: lock; open +18 and type a wrong PIN three times; then the right one; lock again from Options | the +18 tab stays S12h until both screens are accepted; with the PIN on it is asked each time; three wrong tries close it for 30 s ("PIN errado 3 vezes. Tente de novo em N s."), also after closing the app; after locking, the tab is S12h again and nothing of it appears in Início, favourites, the search or the mini-player |
| 37 | F006, S03e, S03f, S10a | Options › Geral › "Mini-Player nos jogos": off (S03f asks), open a game, L3+R3; on again (S03e), L3+R3 | off: L3+R3 does nothing over the game; on: the card shows; no reboot either way |
| 38 | F153 | On .16 (1024x768): Options › Geral › Adaptação de tela: Automática, Preencher tela, Clássico 4:3; walk Início and a player in each | Automática is the 1024x768 layout; Preencher stretches the 640x480 layout; Clássico 4:3 centres it; kept after a restart |
| 39 | F156 | System "Sons" on; Options › Geral › Sons das teclas on: walk Início; then play music and walk; then the row off | the theme's navigation sounds on each key; none while media plays; off = silence |
| 40 | F015, S10 | Options: each section (Geral, Vídeo, Música, IPTV, Rádio, Clima, Protetor de tela, Sobre, Créditos e licenças) and each row: Left/Right or A | each row does what its line says; there is no Atualização section (updates come with the system); Sobre shows the version and the licence; Créditos pages with Left/Right; Rever comandos opens Comandos |
| 41 | F024, F062-F066, F166, S17 | Options › Protetor de tela: 30 s and a style; play music, leave the console 30 s; L1/R1 through the styles, then Automático; X; Y; START; any other key; then "Iniciar agora" with nothing playing; then a video playing for 30 s | starts after 30 s only with music or radio playing; clock, date, weather and the lyric line show; X hides the lyrics, Y the clock; START pauses inside; any other key returns to the screen it covered; Automático changes every 18 s; never over a video |
| 42 | Qualidade (S09h, S09i, S10b) | IPTV › DW English (official list): wait for the picture, then Down to the dock, Right to Qualidade, A; pick 1080p, then Automática; a local video: walk the dock; Options › Vídeo › Qualidade padrão Left/Right, then a channel again; a public-domain film: Qualidade | on the R36S DW opens at 360p (Automática, "agora 360p"), 1080p by hand switches within seconds and stutters, Automática comes back; a local file greys Qualidade and the focus passes over it; the default (Até 480p on the R36S, Automática on the RG43V) is kept and applies to the next channel; a film lists its files (1080p, 720p, …) with the check on the one playing |
| 43 | F096, S12e (0.16.5) | IPTV › Séries: A on each of the four series (Superman, Sherlock Holmes, The Phantom Empire, The Three Stooges), waiting 5 s each before any other key; A on a chapter | each opens on its chapters and the chapter plays; if one does not, send `grep "Arch Player" /var/log/exec.log` before opening the player again (it is rewritten at each start) |
| 44 | S33a-S33d, S10k (0.16.13) | Spotify set up with a Premium account. On developer.spotify.com, in the app that made the Soloist key (or another), add the Redirect URI `https://arch-r.io/spotify/callback/` (needs arch-r.io's relay published). Spotify tab: read S33d's QR with the phone, PIN, paste the app's Client ID, Enviar, tap "Entrar no Spotify", sign in and accept; on the console: Músicas curtidas, a playlist of yours, a playlist you only follow, Y search "céu", A on a song, an album, an artist; then S10k › Biblioteca do Spotify › Desconectar | the console turns into S33a by itself (toast "Biblioteca do Spotify conectada"); the liked count and your playlists with their pictures; A in S33b plays that track here and the next ones follow (Soloist's `add_to_queue`; check S32b's X queue); Y plays shuffled; a followed playlist says it plays whole and A/Y play it; search shows songs, albums, artists; artists only toast; after Desconectar the tab is S33d. `ps`, `journalctl` and `/var/log/exec.log` never show a token or the code; `webapi.json` is `-rw-------` |
| 45 | S32b volume (0.16.14) | Spotify playing on the console (from the library or from the phone); console volume keys to the maximum; then a song from the player's own music at the same key level; then the phone's volume slider down and up | Spotify as loud as the player's music and the games at the same key level; S32b's volume bar full; `wpctl status` lists the "Spotify" stream at 1.00 (was 0.35-0.40); `ps` shows Soloist with `-i 100`; the phone's slider still lowers it (stream and S32b's bar follow), never above 1.00; after the Wi-Fi drops and comes back Soloist starts again at 100 |

Measures that need nobody (bench, RSS, captures) are in
`medidas-plano2.md` and `medidas-plano3.md`; `tools/arch-player/bench-player.sh HOST`
repeats them (`NAME=radio:URL`, `NAME=stream:URL` and `NAME=video:URL` cases for
radio, channels and films), `start-console.sh` times the start,
`screens-console.sh plan3` plan 3's screens, `rss-radio-console.sh` the
40-minute radio watch.

### Plano 5 (news, scores, weather, smart home, files, Wi-Fi transfer, diagnostics)

Plan 5's rows, for 0.17.19 and later (package with `p7zip`). Rows 46-50 and 53-58 need nobody else's account; 47 and 49 need the owner's own keys; 51 and 52 (Casa Smart) are marked *by users' feedback*: the owner has no Smart Life account, so they stay `doing` until users report after the release; 59 only on the owner's console (adult content never on the test consoles). Before the walk keep a copy of `/storage/.config/arch-player/` (`keys.json` is in it); rollback of the package is the backup kept in `/storage/ap/`.

| # | Rows | What to do | Seen working when |
|---|---|---|---|
| 46 | F019, F107-F110, S13a, S13b, S10n | Notícias, language Português (Brasil): each of the six filters (X or Left/Right); A on an article (reader: Up/Down by line, L1/R1 previous/next article); an article with a video (START or X); Options › Notícias (S10n): turn each source off and on. Then the system language in English: the same filters | pt_BR lists items from g1/ge and Agência Brasil, each credited with its source; thumbnails draw (g1/ge send WebP); the reader scrolls and L1/R1 change article; a video article plays as an owned stream and B returns; a source switched off disappears from the list within one refresh; in English the items are DW's, credited; offline the last list shows with "Usando cache"; the home news card opens S13a |
| 47 | F107, S10l, S10m | Options › Contas e chaves › Notícias (NewsData, opcional): with the owner's own key, by the phone (S10m: QR, PIN, paste the key) and by the keyboard; then Notícias with NewsData on; then remove the key (A › Trocar/Apagar) | the row says "Configurada"; NewsData items come credited "NewsData.io" beside the free feeds; with no key the feeds work as before; `stat -c %a /storage/.config/arch-player/keys.json` is 600 and the key never shows in `ps`, `journalctl` or the player log |
| 48 | F020, F111, F112, S14a-S14c | Placar with no key (ESPN): the four chips (Todos, Ao vivo, Brasil, Europa); a live match (A): its three tabs (Estatísticas, Eventos, Escalações) with Left/Right; Y refreshes; a finished and a scheduled match | league headers, status column and crests draw; the live match's score matches ESPN's page; the three tabs show what the match has (venue, crowd and referee only when given); finished matches keep their copy, the live one refreshes; offline the last list stays |
| 49 | F111, S10l, S10m | Placar with an API-Football key saved in Contas e chaves (S10m by the phone), then the same screens; then a wrong key | with a key the list and details come from API-Football; at quota or a wrong key a toast says why and the ESPN list stays (the scores never go blank); `ss -tnp` shows only `site.api.espn.com`, `a.espncdn.com`, and with a key `v3.football.api-sports.io` and `media.api-sports.io` |
| 50 | F021, F113-F116, S15a-S15c | Clima: by IP (Options › Clima › Usar localização do meu IP) and by a typed city (S15b: keyboard, START or Buscar, up to 8 cities); the S15c forecast; "Cidade na barra de status"; Wi-Fi off | the card and the forecast show the place, now, the next hours and the days; the typed city replaces the IP one; offline the last copy stays; the greeting follows the weather |
| 51 | F025, F117-F122, S18a-S18d (by users' feedback: the owner has no Smart Life account) | Casa Smart: S18c, type the Smart Life user code ("Conta e Segurança"), then scan the QR of S18d with the Smart Life app; a light on/off, brightness, colour temperature, a timer; hide a device; "Sair da conta", then link again. Region: an account outside the US | the list comes in the five categories; the commands act and the row follows; a hidden device is left out of the list of the mini-player; after "Sair da conta" the screen is S18c again and linking works a second time; an account of another region links (the QR answer's gateway is used) or fails with the "Região não suportada" card and the host in the log. Not testable by the owner: release notes ask users for feedback and the report path (Segure FN + L1 + R1 por 3 s…, Sistema › Diagnóstico) carries the step log |
| 52 | F138, S24c (by users' feedback) | With a Tuya account linked and a game running: L3+R3, go down to Casa; A toggles a device, Y refreshes, B closes | the panel shows the visible devices as s24c; the game gets no presses meanwhile (the owner's console cannot show this without an account; users' feedback) |
| 53 | F022, F023, F123-F129, S16a, S16f-S16j | Arquivos: walk from `/`; mark several (Y); Copiar, Colar into another folder; Mover; Renomear and Criar pasta (keyboard); Apagar (names asked first); Compactar em .zip; Atalhos de pastas; Mostrar ocultos. Try Apagar on `/storage` and `/etc` | each job shows the progress card after 150 ms (bar, speed, ETA, current file) and B cancels it leaving no half file; protected folders refuse with a toast; hidden files appear when asked; the shortcut list jumps to each root; there is no PDF or text-editor action anywhere |
| 54 | F126, F127, S16b | Extract: a `.zip`, a `.7z` and a `.rar` (Descompactar aqui, em subpasta); an archive with a password (right and wrong); an archive of 600 MB; `pacman -Qi p7zip` on the console | the engine extracts with the system 7z, asks the password on the keyboard (wrong one: a toast, no file left), the .part/temp names are gone after cancel; 7z is present on .14 and .16 |
| 55 | F132, F134, S16d | Arquivos: a media list (`.m3u`, `.pls`, `.xspf`) and a folder of songs and videos: A on a song and on a video; B from the player | the items play and B returns to the same folder on the same line; a local path that does not exist is skipped with a toast |
| 56 | F133, S16k | Arquivos: A on a `.sh` with and without the Mini-Player (S16k); then a script that opens a program; L3+R3 during "sem Mini-Player" | with the mini-player the card shows over what runs; without it L3+R3 does nothing and the app is back when the script ends; a link or non-executable file is refused with a toast |
| 57 | F026, F143, S19 | Options › Transferir via Wi-Fi: scan the QR with a phone; upload one file of each category (music, video, photos, ROMs, documents, other) and a 200 MB one; wrong PIN several times; a file over 512 MiB; close the screen; `ss -ltnp` open and closed | only the LAN address and one port of 8080-8089 listen while S19 is open and nothing after; the files land in the six folders without overwriting; wrong PINs get 429/Retry-After and then the PIN rotates; the over-size file is refused before the body; the 200 MB file's MB/s is in `medidas-plano5.md` |
| 58 | F027, F144, F145, S20 | Options › Diagnóstico do sistema: battery, CPU, Wi-Fi and the others against the system (`cat /sys/class/power_supply/*/capacity`, `/proc/loadavg`, `iw dev`); Teste de som; Atualizar; Backup e restauração: Criar backup, change a setting, Restaurar (asks with the date first) | each value matches the system ("—" where the system does not report it); the sound plays at the system volume and honours mute; the backup zip is in `/storage/roms/backups/archer-player/`, holds no key, Tuya, Spotify or +18 PIN file, and the restore brings the settings back |
| 59 | F105, F106 (the owner's providers) | The owner, on his own console: IPTV › +18, unlock; the two new providers xHamster and SxyPrn: each section, Categorias/Tags, Buscar, A on a video then B; `getvsrc` smoke check of SxyPrn before releasing | lists and pictures come; the video plays within the quality cap (480 lines on the RK3326, 720 on the RK3562) with the provider's name as its title; nothing shows in Início, Retomar mídia, favourites, the search or the mini-player; locking the section stops it. Not run on the test consoles |
| 60 | F015, S10, S04 | Options (every section, including Contas e chaves): L1/R1 walk the sections; Left/Right and A on rows; Rever comandos | L1/R1 move to the previous/next section as the footer says, wrapping; Notícias, Contas e chaves and Diagnóstico open their screens; Comandos pages name L1/R1 for Options |
| 61 | Security (task 18 step 4) | With S19 open and closed: `ss -ltnp`. During a scores refresh with an API-Football key, a Tuya command, a token renewal and a password extraction: `ps -eo args`. During news, scores and Casa Smart: `ss -tnp`. `stat -c %a` on `keys.json` and `tuya.json`; `journalctl --user`, `journalctl -u archr-playerd` and the player log grepped for the keys; the `archr-report` zip listing | only the LAN address and one port with S19 open, nothing closed; no secret, key or password in any argv; connections only to the hosts of the plan's list (plus feed and crest hosts that passed `public_url`); both files 600; no key in any log; the report holds the daemon's journal (sanitised) and no file from `/storage/.config/arch-player/` |
| 62 | F097, F017, S12f, S12g, S12d, S12e (0.21.0) | The owner, on his own console: IPTV › Minhas listas, add the provider's link (`http://…/get.php?username=…&password=…&type=m3u_plus`); Canais: open a group and a channel; Filmes and Séries: Gêneros (and Animes/Doramas/Novelas), open a category, a movie, a series' episode; back in Minhas listas: X on the address → Editar endereço (change it, START), Renomear (OK), Apagar (Cancelar first, then Apagar); a `.m3u` over 16 MB in `/storage/roms/iptv/` | the link lists the panel's live channels by category in Canais (adult categories only in +18); its movie and series categories appear in Gêneros and under their chip, each read only when opened, and play; the edit, rename and delete change `playlists.txt` in place (its comments stay) and the lists reload; the big file lists its first part ("lista grande, só o começo"); a link that does not open says so in its row. RSS of the launcher stays flat after opening several categories |

Plan 5's measures (start to the home, S16a on 4096 entries, S13a/S14a/S15c open time, 600 MB copy against `cp`, 200 MB Wi-Fi Transfer against `scp`, RSS every minute for 20 min with radio playing and 20 min closed) are in `medidas-plano5.md`; `tools/arch-player/bench-player.sh HOST` repeats the app cases (`app-home`, `app-s16a-4096`, `app-s13a`, `app-s14a`).
