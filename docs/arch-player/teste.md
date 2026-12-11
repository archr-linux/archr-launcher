# Arch Player: test edition (plan 2)

For the owner and testers. Nothing here reaches users: the package is
installed by hand, the entry appears only for whoever copies it, and
`repo-stable` gets nothing until Douglas asks for a test update (then the
changelog rule in `CLAUDE.md` applies).

## Install (RK3326 and RK3562)

Packages (built from `feat/arch-player`, see `medidas-plano2.md`):
`arch-player-*.pkg.tar.zst` (the app, the daemon, `start_archplayer.sh`,
`archr-playerd.service` linked in `sway.service.wants`: it starts with
sway and never brings sway up, since 0.14.1), `mpv-*` rev 4 (with
libmpv, which the daemon needs) and, for the mini-player card over games,
`archr-osd` from the launcher at the same revision.

Today's build, 0.14.2 (a3a94455), 2026-12-10:
`/home/douglas/archr-build/tmp/pkg-ap0142-rk3326/out/` and
`/home/douglas/archr-build/tmp/pkg-ap0142-rk3562/out/`
(`arch-player-0.git20261210T123749.a3a9445-1-aarch64.pkg.tar.zst`); the
matching `archr-osd` binary is `/storage/ap/archr-osd-0141` on .14 and .16.

### State of the test consoles (2026-12-10)

| Console | arch-player | mpv | archr-osd | Back to before |
|---|---|---|---|---|
| .14 R36S Soysauce (libmali) | 0.14.2 by `pacman -U` (was 862dd2d, then 0.14.1) | rev 4 | launcher 0.13.2's (no player card) | `pacman -R arch-player`, or the previous build: `pacman -U /storage/ap/arch-player-0.git20261210T040022.862dd2d-1-aarch64.pkg.tar.zst`; replaced files in `/storage/ap/backup-0141/` |
| .16 RG43V PRO (RK3562) | 0.14.2 by `pacman -U` (first install 0.14.1) | rev 4 | launcher 0.13.2's (no player card) | `pacman -R arch-player` |

Checklist row 20 (the card over a game) needs the player's `archr-osd`:
`cp /usr/bin/archr-osd /storage/ap-backup/archr-osd` then
`install -m755 /storage/ap/archr-osd-0141 /usr/bin/archr-osd` and restart
it as below; back: `install -m755 /storage/ap-backup/archr-osd /usr/bin/archr-osd`
(or `pacman -S archr-launcher`).

```sh
# on the console, as root, with the packages in /storage/ap
mkdir -p /storage/ap-backup
cp /usr/bin/archr-osd /storage/ap-backup/archr-osd
pacman -Q mpv > /storage/ap-backup/mpv.version
pacman -U --noconfirm /storage/ap/mpv-*.pkg.tar.zst /storage/ap/arch-player-*.pkg.tar.zst
install -m755 /storage/ap/archr-osd /usr/bin/archr-osd
s=$(ls /var/run/0-runtime-dir/sway-ipc.*.sock | head -n 1); pkill -x archr-osd; SWAYSOCK="$s" swaymsg exec archr-osd
systemctl start archr-playerd
```

Opt-in entry: `cp "/usr/share/arch-player/Arch Player (teste).sh" /storage/roms/ports/`
then refresh the game list. Delete that file to remove the entry.
`start_archplayer.sh FILE` opens straight on the music (S08a) or video
(S09a) player with FILE loaded.

Media: songs in `/storage/roms/music` (subfolders, `.lrc` beside a song,
`cover.jpg` in a folder), videos in `/storage/roms/videos`. Playlists are
saved in `/storage/roms/music/playlists/`; player data in
`/storage/.config/arch-player/`.

## Rollback

`pacman -R arch-player` takes the app, the daemon, its unit and the
`sway.service.wants` link away; the rest below only if it was done.

```sh
systemctl stop archr-playerd
pacman -R --noconfirm arch-player
install -m755 /storage/ap-backup/archr-osd /usr/bin/archr-osd
s=$(ls /var/run/0-runtime-dir/sway-ipc.*.sock | head -n 1); pkill -x archr-osd; SWAYSOCK="$s" swaymsg exec archr-osd
# mpv rev 4 only adds libmpv; to go back to rev 3 anyway:
#   pacman -U /var/cache/pacman/pkg/mpv-<version in mpv.version>*.pkg.tar.zst
#   (or `pacman -S mpv` from repo-stable)
rm -f "/storage/roms/ports/Arch Player (teste).sh"
rm -rf /storage/.config/arch-player   # optional: index, settings, resume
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
| 22 | F091 | Before each release: play every channel of `/usr/share/arch-player/iptv/oficiais.m3u` (TV Câmara, Rádio Câmara, TV Cultura, France 24 English and Français, DW English, NASA TV) and open the broadcaster's page its comment names | each plays and is still published there; a dead or moved one is fixed or taken out of the list (source: `crates/archr-player/data/iptv/oficiais.m3u`) |

| 23 | F095, F096, F077, S12d, S12e, s12l | IPTV › Filmes: walk the shelf (Left/Right, Up to the chips), Left/Right on the chips through Animes (empty, "Abrir Minhas listas"), Kids, Gêneros (A opens a genre, B back), A-Z; A on a film (it plays in S09a), leave it at 2:00, A again; X favourites it. Séries: A on a series, play a chapter to the end, B back | posters and the hero follow the focus; the film resumes ("Continuando de 2:00"); the favourite comes first with a star; the chapter gets its check; an empty category says what to add |
| 24 | F005, F018, F101, F104-F106, S12h-S12j | The owner, on his own console (no adult content on the test consoles): IPTV › +18, unlock with the PIN on; S12i: open each provider; walk every section (Up/Down in the column, Left from the first card back to it), Categorias/Tags (A opens one, B back to the list), Buscar (type, START); A on a video, then B; Y on a list; Options › IPTV › Seção +18 to lock | lists and pictures come; the video plays (at most 480 lines on the RK3326, 720 on the RK3562) with the provider's name as its title; nothing of it shows in Início, Retomar mídia, favourites, the search or the mini-player; after locking the tab is S12h again and a video still playing stops |

Measures that need nobody (bench, RSS, captures) are in
`medidas-plano2.md`; `tools/arch-player/bench-player.sh HOST` repeats them.
