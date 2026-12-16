# Arch Player, plan 5: measurements

Task 18, steps 3 and 4. Filled by the controller on the consoles; "—" is a
value not measured yet. Method as `medidas-plano2.md` and
`medidas-plano3.md`: no buttons, speaker muted, SoC cooled to 63 °C before a
case, `tools/arch-player/bench-player.sh HOST` (cases `home=app:home`,
`s16a-4096=app:S16a:4096`, `s13a=app:S13a`, `s14a=app:S14a`,
`s15c=app:S15c`) and the radio/RSS scripts of `tools/arch-player/`.
Old package and new package interleaved, two rounds (old, new, old, new);
a row worse than its reference is a stop (ledger, tell Douglas). Backup of
the installed package in `/storage/ap/`, rollback in `teste.md`.

Consoles: .14 (R36S Soysauce, RK3326, 640x480), .16 (RG43V Pro, RK3562,
1024x768). Packages: old = 0.16.20 (`1b695795`, before plan 5), new = 0.17.19 (`8d34357a`) for the start rows; 0.17.20 (`afe42356`) installed on both after.

## Start and frame time (step 3)

`window_ms`: the process start to its window; `p50/p95`: ms per frame over
10 s after 10 s of settling (`ARCH_PLAYER_FRAMES=1`).

| Case | Console | Package | Round | window_ms | p50 ms | p95 ms | CPU % | RSS MB | Reference | Verdict |
|---|---|---|---|---|---|---|---|---|---|---|
| App start to the home | .14 | old | 1 | 1230 / 660 / 763 (median 763) | — | — | — | 55-56 | — | — |
| App start to the home | .14 | new | 1 | 691 / 681 / 688 (median 688) | — | — | — | 57 | old | not slower (warm, start-console.sh, 3 runs) |
| App start to the home | .14 | old | 2 | 698 / 710 / 686 (median 698) | — | — | — | 55-56 | — | — |
| App start to the home | .14 | new | 2 | 697 / 685 / 695 (median 695) | — | — | — | 57 | old | not slower (warm, start-console.sh, 3 runs) |
| App start to the home | .16 | old | 1 | — | — | — | — | — | — | — |
| App start to the home | .16 | new | 1 | — | — | — | — | — | old | — |
| App start to the home | .16 | old | 2 | — | — | — | — | — | — | — |
| App start to the home | .16 | new | 2 | — | — | — | — | — | old | — |

Plan 2 to 4 rows (S07a, S08a, S08e, S09a, S10c, S11a, S12a, S12c, S12d,
S17: `screens-console.sh` and `plan3`), old against new:

| Screen | Console | old window_ms / p50 / p95 / RSS | new window_ms / p50 / p95 / RSS | Verdict |
|---|---|---|---|---|
| S07a | .14 | — | — | — |
| S07a | .16 | — | — | — |
| S08a | .14 | — | — | — |
| S08a | .16 | — | — | — |
| S08e | .14 | — | — | — |
| S08e | .16 | — | — | — |
| S09a | .14 | — | — | — |
| S09a | .16 | — | — | — |
| S10c | .14 | — | — | — |
| S10c | .16 | — | — | — |
| S11a | .14 | — | — | — |
| S11a | .16 | — | — | — |
| S12a | .14 | — | — | — |
| S12a | .16 | — | — | — |
| S12c | .14 | — | — | — |
| S12c | .16 | — | — | — |
| S12d | .14 | — | — | — |
| S12d | .16 | — | — | — |
| S17 | .14 | — | — | — |
| S17 | .16 | — | — | — |

## Plan 5 screens (new package only)

| Case | Console | window_ms | p50 ms | p95 ms | CPU % | RSS MB | Note |
|---|---|---|---|---|---|---|---|
| S16a on a folder of 4096 entries | .14 | — | — | — | — | — | the engine lists at most 4096; frames on the render thread only draw rows in view |
| S16a on a folder of 4096 entries | .16 | — | — | — | — | — | |
| S13a (news, network) | .14 | — | — | — | — | — | lists from the network or the 10 min memory copy |
| S13a (news, network) | .16 | — | — | — | — | — | |
| S14a (scores, ESPN) | .14 | — | — | — | — | — | |
| S14a (scores, ESPN) | .16 | — | — | — | — | — | |
| S15c (weather forecast) | .14 | — | — | — | — | — | |
| S15c (weather forecast) | .16 | — | — | — | — | — | |

Open time of S13a, S14a and S15c (the key to the first row drawn, from
the app's start with warm preferences, network answering):

| Screen | Console | Open to first content (ms) | Offline (cache) (ms) |
|---|---|---|---|
| S13a | .14 | — | — |
| S13a | .16 | — | — |
| S14a | .14 | — | — |
| S14a | .16 | — | — |
| S15c | .14 | — | — |
| S15c | .16 | — | — |

## File copy and Wi-Fi Transfer (step 3)

| Case | Console | Size | Archer Player MB/s | Reference | Reference MB/s | Verdict |
|---|---|---|---|---|---|---|
| Copy in Arquivos (internal card to the same card) | .14 | 600 MB | — | `cp` on the console | — | — |
| Copy in Arquivos | .16 | 600 MB | — | `cp` on the console | — | — |
| Wi-Fi Transfer upload from the PC | .14 | 200 MB | — | `scp` from the PC | — | — |
| Wi-Fi Transfer upload from the PC | .16 | 200 MB | — | `scp` from the PC | — | — |

## Memory over time (step 3)

RSS of the app, `archr-playerd` and `archr-osd` every minute: 20 min with
S13a, S14a and S16a opened in turn and a radio playing, then 20 min with
the app closed (radio still playing).

| Console | Phase | Minute | app RSS MB | archr-playerd RSS MB | archr-osd RSS MB |
|---|---|---|---|---|---|
| .14 | screens open, radio | 0 | — | — | — |
| .14 | screens open, radio | 5 | — | — | — |
| .14 | screens open, radio | 10 | — | — | — |
| .14 | screens open, radio | 15 | — | — | — |
| .14 | screens open, radio | 20 | — | — | — |
| .14 | app closed, radio | 0 | — | — | — |
| .14 | app closed, radio | 10 | — | — | — |
| .14 | app closed, radio | 20 | — | — | — |
| .16 | screens open, radio | 0 | — | — | — |
| .16 | screens open, radio | 5 | — | — | — |
| .16 | screens open, radio | 10 | — | — | — |
| .16 | screens open, radio | 15 | — | — | — |
| .16 | screens open, radio | 20 | — | — | — |
| .16 | app closed, radio | 0 | — | — | — |
| .16 | app closed, radio | 10 | — | — | — |
| .16 | app closed, radio | 20 | — | — | — |

(The full per-minute series stays in the raw output kept with the
captures; this table shows the first, every fifth and the last minute, and
the maximum is in the verdict.)

| Console | Max app RSS MB | Max daemon RSS MB | Max osd RSS MB | Growth over 20 min | Verdict |
|---|---|---|---|---|---|
| .14 | — | — | — | — | — |
| .16 | — | — | — | — | — |

## Security checks on the consoles (step 4)

| Check | Console | Result | Seen working when |
|---|---|---|---|
| `ss -ltnp` with S19 open | .14 | — | only the LAN address, one port of 8080-8089 |
| `ss -ltnp` with S19 closed | .14 | — | nothing of the player |
| `ss -ltnp` with S19 open / closed | .16 | — | same |
| `ps -eo args` during a scores refresh with an API-Football key | .14 | — | no key in any argv |
| `ps -eo args` during a Tuya command, a Tuya token renewal | .14 | — | no token, uid or code in any argv (the owner has no account: fake gateway or users' feedback) |
| `ps -eo args` during a password extraction | .14 | — | no password in argv (7z reads stdin) |
| `ss -tnp` during news, scores and Casa Smart use | .14 | — | only the plan's host list plus feed and crest hosts that passed `public_url` |
| `ss -tnp` during news, scores and Casa Smart use | .16 | — | same |
| `stat -c %a` of `keys.json` and `tuya.json` | .14 | — | 600 |
| `stat -c %a` of `keys.json` and `tuya.json` | .16 | — | 600 |
| `journalctl --user`, `journalctl -u archr-playerd` and the player log grepped for the keys | .14 | — | nothing |
| `archr-report` zip listing | .14 | — | no file of `/storage/.config/arch-player/`; the daemon's journal is there, sanitised |
| `pacman -Qi p7zip`, `7z` in the path | .14 | — | present |
| `pacman -Qi p7zip`, `7z` in the path | .16 | — | present |


## Controller's console checks, 2026-12-16

- Start (.14, warm, `start-console.sh warm no 3`, interleaved 0.16.20 / 0.17.19, two rounds): old median ~700 ms, new ~690 ms; RSS at 6 s 55-56 MB old, 57 MB new. Not slower. Raw: `/home/douglas/archr-build/tmp/medida-p5/start14.txt`.
- .16 start not measured: the owner's paused song was on the daemon most of the day; to do with the checklist.
- Wi-Fi Transfer on .14 (`archr-player --screen S19`, no buttons): listening only on `192.168.3.14:8080` (never 0.0.0.0, nothing on the loopback: curl to 127.0.0.1:8080 got no answer); `Host: evil.example:8080` → 421; correct Host → 200; after the app closed, no listening port. 
- `keys.json` / `tuya.json`: absent on .14 (no key saved, no Smart Life link); permission check waits for a saved key.
- p7zip: `/usr/bin/7z` owned by `p7zip 16.02-2` on .14 and .16; the console's 7z takes the password on stdin without `-p` (with and without `-mhe=on`), a wrong one prints "Wrong password?" on stderr with exit 2 (also with `-bso0 -bsp0`).
- Not done here (they need buttons or accounts): the 20-min RSS watches with S13a/S14a/S16a, the 600 MB copy and 200 MB Wi-Fi Transfer throughput, `ps`/`ss -tnp` during scores/Tuya use with keys, Casa Smart (no account: users' feedback).
