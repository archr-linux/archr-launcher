# Arch Player, plan 3: measurements

## Rádio Online, the daemon (Task 8, step 6)

2026-12-11, .14 (R36S Soysauce, RK3326), audio muted. A test copy of
`archr-playerd` 0.15.6 (release, `--features mpv`) on its own socket in
`/storage/ap-t8` (removed afterwards; the installed daemon untouched),
driven over the socket with `archr-playerd send`, no buttons. Stations:
the first three of the Brasil tab as Radio Browser listed them that night
(`bycountrycodeexact/BR`, clickcount order), each loaded as `Kind::Radio`.

"To playing" = from the `load` request to the first `get_state` whose
`pos` is above 0 (sound flowing), polled every 100 ms; a fresh daemon each
run (mpv not warmed up).

| Station | Stream | Run 1 | Run 2 | Run 3 |
|---|---|---|---|---|
| Rádio Jovem Pan 100.9 FM | AAC 128k (zeno.fm, HTTPS) | 2650 ms | 2430 ms | 2380 ms |
| Smooth Jazz Lounge | MP3 128k (HTTPS) | 2170 ms | 1740 ms | 1720 ms |
| Rádio Mix 106.3 FM | AAC+ 64k (streamtheworld redirect) | 3150 ms | 2660 ms | 1920 ms |

Five minutes of play each (after 10 s), RSS sampled every 10 s, CPU from
`/proc/PID/stat` over the 5 minutes:

| Station | RSS at end | RSS max | CPU (one core) |
|---|---|---|---|
| Rádio Jovem Pan 100.9 FM | 30.9 MB | 30.9 MB | 9.6 % |
| Smooth Jazz Lounge | 27.6 MB | 30.1 MB | 9.8 % |
| Rádio Mix 106.3 FM | 31.2 MB | 31.2 MB | 11.4 % |

No drop and no reconnect in any run. .16 not measured (in use).
