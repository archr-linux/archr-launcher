# archr-playerd socket API

Types: `crates/archr-player-proto` (version 0.1.0). Client: `archr_player_proto::Client`.

## Socket and framing

- Path: `$XDG_RUNTIME_DIR/archr-playerd.sock`; `/run/archr-playerd.sock` when `XDG_RUNTIME_DIR` is unset. Unix stream socket, mode 0600.
- JSON lines, UTF-8, one object per `\n`-terminated line, both ways.
- Request: `{"id":<u64>,"cmd":"<name>",...fields}`. Every request gets exactly one reply with the same `id`.
- Replies are tagged `"reply"`; events (after `subscribe`) are tagged `"event"`. A client tells them apart by that key.
- From a shell: `archr-playerd send '<request json>'` prints the reply.

## Limits

- `MAX_LINE` = 1 MiB. A longer line closes that client's connection; other clients are not affected.
- `MAX_QUEUE` = 4096 items. A `load` or `queue_add` with more items is refused (`err`); the queue stops taking items at 4096.
- `MAX_CLIENTS` = 8 connections at once; the 9th is closed at accept.
- `set_speed`: 0.5 to 2.0. `set_volume`: above 100 is clamped to 100. `set_sleep`: minutes 0, 15, 30, 45, 60, 90, 120 (0 = off).

## Ownership

The connection that sent the `load` of a `video` or `stream` owns it. When that connection closes (the app quits or dies), the daemon stops the video or stream. `music` and `radio` have no owner and keep playing (after the app closes, over games).

## Radio and streams

- `radio` is an online station (audio only); `stream` is IPTV and other online video. Older daemons refuse `radio`.
- A load of either uses a 4 MiB read-ahead (mpv `demuxer-max-bytes`; files keep 8 MiB); mpv's `network-timeout` is 7 s.
- Reconnect (F089): a live `radio` or `stream` that fails or ends is tried again after 3 s, then 6 s, then 12 s; meanwhile the state carries `reconnect` (`{"attempt":1,"of":3}`) and `playing` stays true until it plays again. A fourth drop sends `error` (`"<url>: <reason>"`) and `ended`. 30 s of steady play forgets earlier drops. `pause` while waiting stops the tries; `play` opens the station again at its live edge. A `stream` with a length (a film) that reaches its end is over, not dropped. A live item never ends by itself: a `radio`, or a `stream` loaded with `"live":true` (IPTV channels; optional, older daemons ignore it), that ends, even cleanly and with a length (mpv gives a live stream its cache's), is dropped and tried again, never the queue moving on; past the quick tries the error is said once and it stays chosen (shown paused, no spinner), tried again after 10 s, 20 s, then every 30 s until it plays.
- `stream_title` (F088): what the station says is playing (mpv's ICY title, else its media title when that is not just the URL), without control characters, at most 256 characters; absent when the station says nothing.
- Item `headers` (optional, `[{"name":"Referer","value":"..."}]`): only `Referer` and `User-Agent` reach the stream (once each, value at most 1024 bytes, no control characters); any other header is dropped.
- Resume keeps the last station played (`kind: radio`, position 0) as its last item, as it keeps the last music.
- Quality (Qualidade, S09h/S09i): a video comes in sizes when it is an HLS master playlist (mpv lists each variant's video track with `demux-h` and `hls-bitrate`; one per height and bitrate is kept, the backup host's copies and sizes FFmpeg could not probe left out) or when its item carries `variants` (`[{"height":480,"bitrate":900000,"path":"https://…/a_480.mp4"}]`, two or more, each its own address: a public-domain film's files, a +18 video's streams; `path` is then the app's own pick, what an older daemon plays). `load`'s `max_height` (optional) is Automática's cap: the daemon plays the tallest size no taller than it (the higher bitrate between equals), the lowest when every size is taller; absent, an HLS master plays as mpv opens it (its highest bitrate) and an item's files from the tallest. An HLS variant is chosen in mpv's `on_preloaded` hook, before anything is decoded, with its muxed audio track (same `hls-bitrate`); an item's file is the address opened. `set_variant` with an index of the state's `variants` plays that size (HLS: mpv switches its tracks; a file: it is opened again where it was, a live one at its edge), `null` goes back to Automática; it holds for the item playing (the next one starts on Automática) and a stream that drops comes back at it. Refused when there is nothing to choose or the index is out of range; older daemons refuse the command.
- A video played to 95 % of its length leaves the saved positions and joins `watched` in the resume file (`$HOME/.config/arch-player/resume.json`, newest first, at most 256 paths): the app reads it for the check on a series' chapters (S12e).

## Spotify (plan 4)

- Spotify plays in Spotify Soloist (the official Spotify Connect receiver), a child of the daemon, never through mpv: a `load` of kind `spotify` is refused. Older daemons refuse the kind and the `spotify_*` commands; older apps do not decode a snapshot whose `kind` is `spotify`.
- While Spotify is the active source the snapshot's `kind` is `spotify`; `item` holds the track (`path` = its `spotify:track:` URI, `title`, `artist` with the artists joined by ", ", `album`), `pos`/`dur` in seconds (the position moves on from Soloist's last sync at its speed), `playing`, `volume`, `shuffle` and `repeat` (`all` = Spotify's repeat of the playlist or album, `one` = of the track). `stopped` is true, `item` absent and `queue_len` 0 while Soloist has no track (logged in and idle: nothing played yet on the account's current session).
- `spotify` (absent from older daemons and while Spotify was never set up): `{"state":"active","device":"Arch R (R36S)","cover":"https://i.scdn.co/image/...","album":"...","repeat_context":true}`.
  - `state`: `"off"`, `"not_installed"`, `"starting"`, `"waiting"` (no phone picked the console yet), `"active"` (this console plays), `"elsewhere"` (the account went on playing on another device; recorded 2026-12-11: also for about a second right after a phone picks the console, while the phone's app settles, then `active`), `{"renewing":{"pct":40}}`, `"offline"`, `{"failed":{"error":"no_premium"}}`; `error`: `no_premium`, `bad_key`, `access_denied`, `download`, `crashed`.
  - `device`: the console's name in the Spotify apps. `controller` (the device that took over), `cover` (Spotify's "large" cover, https), `album`, `year`, `valid_until` (Unix seconds when the Soloist build expires) only when known; `repeat_context` only when true. Soloist 2.0 does not name the device that took over.
  - `queue` (plan 4, Task 7; absent when empty): what Soloist plays next, at most 10 items (`path` the track's URI, `title`, `artist`, `album`), from Soloist's `queue_changed` (the daemon asks with `get_queue` at every new track); `queue_len` is then 1 + its length. `keep_in_games` (absent when off, the default): "Continuar tocando nos jogos".
- With `kind` `spotify`, `play`, `pause`, `toggle`, `next`, `prev`, `seek`, `set_volume`, `set_shuffle` and `set_repeat` go to Soloist (`seek` is clamped to the track; `set_repeat` `all` sets Soloist's context repeat, `one` its track repeat).
- Commands:
  - `spotify_enable` (`on`): start or stop Soloist's supervisor (once Spotify is set up).
  - `spotify_play` (`uri`): play a `spotify:playlist:`, `spotify:album:` or `spotify:track:` URI (an id of 1 to 64 letters and digits); anything else is refused at decode.
- `spotify_play`'s `then` (plan 4, Task 8; optional, absent from older apps): up to 50 `spotify:track:` URIs Soloist queues after `uri` (`add_to_queue`, in order): S33b plays from a track with the ones after it. More than 50, or anything but track URIs, is refused at decode. Example: `{"id":47,"cmd":"spotify_play","uri":"spotify:track:2JRo0gjbX4GrCqBYdRohoo","then":["spotify:track:4aawyAB9vmqN3uQ7FjRGTy"]}`.
  - `spotify_here`: "Tocar aqui", take the playback over to the console.
  - `spotify_rename` (`name`): the console's name in the Spotify apps, 1 to 64 characters, no control characters; Soloist restarts with it.
  - `spotify_renew`: "Renovar agora", download a new Soloist build.
  - `spotify_keep_in_games` (`on`): "Continuar tocando nos jogos" (S10k), kept in `<root>/keep_in_games`.
  - `game_started` (plan 4, Task 7): a game is starting; Spotify pauses when it plays on the console and `keep_in_games` is off; music and radio from mpv go on (the audio policy). Always `ok`, also without Spotify; older daemons refuse it as unknown. Meant for whatever starts games (see the ledger's Task 7 proposal: `runemu.sh` and the launcher's port start).
- Soloist (plan 4, Task 3) is the daemon's child, under `$HOME/.config/arch-player/spotify/` (`current/soloist` the build, `data/` its data dir with the key and `ws.port`, `cache/`, `name` the console's name once renamed, `off` while Spotify is switched off). It runs while Spotify is set up and on and (a client is subscribed, i.e. the app is open, or Spotify plays on the console), and stops 120 s after both end; started as `soloist -n <name> -D <data> -C <cache> -z 100 --ws 127.0.0.1:0 -i <volume>` in its own process group, with `PR_SET_PDEATHSIG` (it dies with the daemon). Restarts: after a crash with a backoff of 2, 5, 15, then 60 s (`failed: crashed` from the fourth crash in a row on; 60 s of running resets it); when it does not answer a `get_state` (sent every 10 s) within 5 s or opens no WebSocket within 10 s; once per network change (default route, its addresses, link state and carrier changes, read every 5 s), never while there is no route (`offline`); when it holds more than 200 MB for 60 s while not playing. Exit code 10 (build expired): renewal (shown as `renewing`), then a start. Its output goes to the daemon's log without lines holding the key, `Authorization` or "logged in as". The daemon never sends Soloist `deactivate` (Soloist answers it as if another device took over).
- The build (plan 4, Task 4, `archr_playerd::spotify::install`, also used by the app for the first setup): downloaded from Spotify's server only (`https://soloist-builds.spotifycdn.com/soloist_release_arm64.tar.gz`, https, at most 64 MB, about 3 times its size free on `/storage` first), read by the daemon itself (plain files and folders with relative paths only: no `..`, no links, at most 256 MB unpacked), unpacked to `builds/<stamp>.tmp`, run once (`soloist --version`, 10 s, exit 0), renamed to `builds/<stamp>` (with `build.json`: version, download date, Soloist's expiry when it logged one) and `current` pointed at it; the old build stays until the new one has answered once. A failure leaves the build in use untouched. `valid_until` is Soloist's own "client expires in N days" when it logged one, else the download date + 90 days. Renewal: on exit 10 and `spotify_renew` (shown as `renewing`, Soloist waits), and quietly from 10 days before `valid_until` while nothing plays (Soloist keeps running and restarts on the new build when idle); each tries 4 times (waits 30 s, 2 min, 10 min) and a failure is tried again an hour later on its own (`failed: download` only for the shown kind). The key reaches Soloist only on the stdin of `soloist setup-api-key --data-dir <data>` (8 to 128 of `[A-Za-z0-9_-]`; Soloist saves it in `data/credentials/api_key`, `data/soloist.api_key` before 2.0, both read; `data/` and `data/credentials/` 0700, the key file 0600). Spotify counts as set up (the tab shows the Spotify screen, not S30a) when `current/soloist` and one of those key files exist; it is never in argv, the logs or an error text, and the automatic error reports replace it (and the Web API tokens) by `<secret>`.
- The key page (plan 4, Task 5, `archr_player::spotify::pair`, the app's, not the daemon's): while S31b (the Soloist key) or S33d (the Web API Client ID) is open, the app serves one inline HTML page in the system language on the LAN address of the default route only, on the first free port of 8080-8089, for at most 10 minutes; the QR holds `http://<ip>:<port>/?p=<six digits>`. `GET /` is the form (the PIN field pre-filled from `p` when it is six digits); `POST /` takes `pin` and `value` as `application/x-www-form-urlencoded` (anything else 415, no `Content-Length` 411, over 2048 bytes 413, headers over 4 KB 431; a request must arrive whole in 5 s); one request at a time. A wrong PIN is answered after 1 s (403) and counts; the fifth draws a new six-digit PIN (getrandom) that the screen shows. A value of the wrong shape (the key: 8-128 of `[A-Za-z0-9_-]`; the Client ID: 32 hex digits) is refused (400) without being echoed. The first accepted value closes the page; closing the screen closes the port before it returns. Answers carry `Cache-Control: no-store`, a CSP with no external sources and `Referrer-Policy: no-referrer`; the value and the PIN are never logged nor echoed, and the request buffer is zeroed.
- The first setup (plan 4, Task 6, the app's S31a-S31e): a key from the page or the keyboard (S31c, the same shape check) makes the app send `spotify_enable` `{"on":false}` (Soloist stops while its build and key change), download and install the build itself (`install::install`, Spotify's server only, B cancels; skipped when a build is already in use), save the key (`install::set_key`, the key on Soloist's stdin; until then it is only in the app's memory, zeroed when dropped), then send `spotify_enable` `{"on":true}` (S31e). A cancel or a failure sends `on` again only when Spotify was set up before. The snapshot's `failed: no_premium` / `failed: bad_key` shows S34a / S34b over the key (once per change).
- The app once Spotify is set up (plan 4, Task 7): the library's Spotify tab opens the screen of the snapshot's `state` (`waiting`, `starting`, `off` and `failed` S32a, `active` S32b, `elsewhere` S34e, `renewing` S34c, `offline` S34d); S32b sends `toggle`, `prev`/`next` and `seek` ±10 s relative, S34e's "Tocar aqui" `spotify_here`, S34d's "Tentar de novo" `spotify_enable` `{"on":true}`, S32c `spotify_rename` (1 to 32 characters in the app), S10k `spotify_keep_in_games`, `spotify_renew`, and "Esquecer chave e desligar" `spotify_enable` `{"on":false}` before the app removes the whole Spotify root (`install::forget`).
- One source plays at a time: Spotify starting to play on the console (from the phone, `spotify_play`, `spotify_here`) pauses mpv and makes `kind` `spotify`; a `load`, or anything that leaves mpv playing, pauses Soloist and gives the snapshot back to mpv. `stop` with `kind` `spotify` pauses Soloist. The sleep timer pauses Spotify too. `elsewhere` is shown only after the console stayed inactive for 2 s (the pairing flicker is not shown). Without Spotify set up the `spotify_*` commands answer `err`.

- The account's library (plan 4, Task 8, app's `archr_player::spotify::{webapi, library}`, not the daemon's): the Spotify Web API with the user's own app on developer.spotify.com (its Client ID; no secret, PKCE S256; development mode: the app's owner Premium, at most 5 users). S33d's page (the key page's `Form::ClientId`, same rules) takes the Client ID and its answer links the phone to `https://accounts.spotify.com/authorize` (scopes `playlist-read-private playlist-read-collaborative user-library-read`, `redirect_uri` `https://arch-r.io/spotify/callback/`, which the user adds to the app). Spotify sends the phone to that page, which PUTs `code=<code>` (or `error=<why>`) to `https://arch-r.io/api/spotify-login/<state>` (52 of `[2-9A-HJ-NP-Z]`, 1 KB, once, kept 10 minutes; the Itch.io login's pattern); the app asks it every 3 s for 10 minutes and trades the code at `accounts.spotify.com/api/token` with the verifier that never left the console. Tokens in `<root>/webapi.json` (0600, `{"client_id","access","refresh","expires_at","first_login"}`; the error reports replace `access` and `refresh`): refreshed a minute before they expire and once after a 401, the new refresh token kept (or the old one when Spotify sends none); `invalid_grant`/`invalid_client` (or a 401 after a refresh) removes the file and the tab goes back to S33d with a toast. A 429 waits its `Retry-After` (else 5 s, at most an hour) and asks nothing before then. Every request goes through the system curl (URL, token and form in its config on stdin, never argv; https to `accounts.spotify.com`, `api.spotify.com` and `arch-r.io` only; no redirects; 4 MB, 20 s). Calls: `GET /me/playlists`, `/me/tracks` and `/playlists/{id}/items` 50 at a time (`offset` counted by the app, the answers' `next` never followed; at most 2000 entries), `GET /search?type=track,album,artist&limit=10` (interleaved: a song, an album, an artist). One worker thread makes them in order (no racing refreshes) and keeps the lists in memory for the app's session (8 playlists' tracks, one search).
- With the account linked the Spotify tab is the library (S33a); not linked, linking it (S33d; B "Agora não" leads to S32a, the phone's way); S34c and S34d first while a build downloads or the network is gone; unlinked and playing from a phone, S32b/S34e. S33b's A sends `spotify_play` of the track with the next 50 in `then`; Y the list shuffled the same way; a playlist Spotify lists no tracks of (one the user only follows) plays whole (`spotify_play` of the playlist, Y then `set_shuffle` on). S33c's A plays a song or an album; artists have no screen yet (a toast). S10k's "Biblioteca do Spotify" reads Conectada (A asks, then removes `webapi.json`) or Não conectada (A opens S33d).
- The account player (plan 4, Task 8b, 0.16.15; mock-ups s33e-s33n approved 2026-12-15): the scopes add `user-follow-read user-read-recently-played` (a login made before them gets 403 on those two calls: the section asks to link again, A opens S33d; the old login keeps working for the rest). Calls: `GET /me/albums` (50 at a time, as the other lists), `GET /me/following?type=artist&limit=50` (the `after` cursor is the last artist's id; the answer's `next` is never followed), `GET /me/player/recently-played?limit=50` (one page: the most the endpoint gives), `GET /albums/{id}` then `/albums/{id}/tracks` 50 at a time, `GET /artists/{id}`, `/artists/{id}/albums?include_groups=album,single` (also with `limit=1` for a row's release count), and `GET /search?q=artist:"<name>"&type=track&limit=10` for an artist's songs (only tracks naming the artist's id; the Web API has had no top tracks and no followers since February 2026). The worker keeps 8 albums and 8 artists opened, 512 release counts; recently played is asked again each time the section is shown. The Spotify tab's sections (Playlists S33a, Álbuns S33h, Artistas S33i, Recentes S33j) switch with L2/R2 (round); L1/R1 stay the tabs. An album (S33f) and a list play from the focused track with the next 50 in `then`; an artist (S33e) plays from a song with its next songs, Y shuffles them, Down reaches the shelf whose A opens the album; Recentes' A plays that track alone. S33c's A on an album or an artist opens its page. S33b is S33l for a playlist of the user's and S33k for one they follow (plays whole: `spotify_play` of the playlist, Y then `set_shuffle`); S33d shows as S33m while the phone signs in and S33n when no page can start (no LAN; A tries again).
## Casa Smart (plan 5, Task 15)

The daemon speaks Tuya's device-sharing protocol (the one Home Assistant's `tuya-device-sharing-sdk` and KPlayer's `tuya_ctl.py` speak) so the app can link a Smart Life account and drive its devices. A worker thread of the daemon owns the only client: the socket loop never waits for the network, and nothing talks to Tuya until a client sends `tuya_list` or `tuya_link_start` (no polling with the app closed). Older daemons refuse the `tuya_*` commands as unknown; older apps ignore the `tuya` field.

- Commands: `tuya_link_start` (`user_code`, 4 to 32 of `[A-Za-z0-9_-]`; the code of Smart Life's "Conta e Segurança"), `tuya_link_cancel`, `tuya_list` (`refresh`: the list is answered from memory when it is under 30 s old, else asked of Tuya), `tuya_set` (`device`, 6 to 64 of `[A-Za-z0-9_-]`, and `set`), `tuya_forget` (asks Tuya to end the session, then deletes it and the user code). The reply is `ok` as soon as the request is valid (`err` for a malformed code or id and without the worker); the result arrives in the snapshot's `tuya`. `device`, not `id`: that is the request's own.
- `set`: `{"power":{"on":true}}`, `{"bright":{"value":600}}` (100 to 1000, steps of 100), `{"color_temp":{"value":300}}` (0 to 1000), `{"ac_temp":{"value":24}}` (16 to 30), `{"timer":{"secs":1800}}` (0, 900, 1800, 3600 or 7200). Values are clamped; a device that lacks the data point (or a timer value outside the five) is refused, nothing is sent. The power data point is the first boolean of `switch_led`, `switch_1`, `switch`, `Power`, `power`, then any boolean whose name has "switch".
- Snapshot `tuya` (absent until asked, and from older daemons): `{"state":..., "user_code":"ab12cd", "rows":[...]}`. `state`: `"not_linked"` (S18c: `user_code` is the one saved, if any), `{"linking":{"qr":"tuyaSmart--qrLogin?token=..."}}` (S18d: the QR content, scanned within 10 minutes; polled every 2.8 s), `"loading"`, `"ready"`, `{"failed":{"error":"bad_user_code|qr_expired|region|network|format|api"}}` (the log has the step, HTTP status and Tuya's code and message). `rows` (at most 48; online first, then by name): `{"id","name","room","category":"light|plug|climate|sensor|other","online","on","bright","color_temp","ac_set","countdown","hidden","state":"80%"}`, every option absent when the device lacks it, `hidden` from `/storage/.config/arch-player/tuya-panel.json` (`{"hidden":[ids]}`, the app's). `state` is the text next to the name: a lit light's brightness in %, an A/C's current (else target) temperature, a sensor's reading ("23.5 °C · 61%"). Tokens, uid, terminal id and the account name never appear in the snapshot.
- Region (multi-region, owner 2026-12-16): the QR login's answer names the user's gateway (`endpoint`); it is kept in the session and used for every call and renewal, but only when it is `https://` and one of Tuya's official API gateways: `apigw.tuyaus.com`, `apigw.tuyaeu.com`, `apigw.tuyacn.com`, `apigw.tuyain.com` or `apigw-<region>.tuya<us|eu|cn|in>.com` (`<region>` lowercase letters), no port, path or userinfo. Any other answer fails the link with `region` (the host is logged, never followed). A session saved without an endpoint, or an answer without one, uses `https://apigw.tuyaus.com`. KPlayer pins the US and discards the answer's.
- Network: the QR broker `https://apigw.iotbing.com` (`POST /v1.0/m/life/home-assistant/qrcode/tokens?clientid=HA_3y9q4ak7g4ephrvke&usercode=<code>&schema=haauthorize`, `GET .../tokens/<token>?clientid=...&usercode=...`) and the session's gateway: `GET /v1.0/m/life/users/homes`, `GET /v1.0/m/life/ha/home/devices` (`{"homeId"}` per home), `GET /v1.0/m/life/ha/access/devices` when every home is empty, `POST /v1.1/m/thing/<id>/commands`, renewal `GET /v1.0/m/token/<refresh_token>`, `POST /v1.0/m/token/terminal/expire`. Through the system curl (config on stdin), https to those hosts only, no redirects. Every authenticated request has a fresh id (`X-requestId`), the query and the body AES-128-GCM encrypted under a secret derived from the id and the refresh token, and an `X-sign` HMAC; the answer's `result` is decrypted the same way. A token is renewed a minute before it ends, and once (with one retry of the call) after Tuya's codes 1010, 28841001 and 1004; a refused renewal ends the session: `tuya.json` keeps only the user code and the state is `not_linked`.
- Secrets: the user code, tokens, uid and terminal id live only in `/storage/.config/arch-player/tuya.json` (0600, directory 0700, written to a temp file then renamed) and in memory (`Secret`: shown as `<secret>`, zeroed on drop). Never in argv, logs, `{:?}`, error texts, the snapshot beyond the user code (S18d shows it), or the automatic error reports. A failure is logged by step (`qr token request`, `qr poll`, `home list`, `device list`, `command`, `token renewal`, `logout`) with the HTTP status and Tuya's code and message, scrubbed: long id-like runs are cut to their last four characters and the known secrets replaced, so a user's report says which step failed.

## Commands

```
{"id":1,"cmd":"load","kind":"music","items":[{"path":"/storage/roms/music/a.flac","title":"A","artist":"B","album":"C"}],"start":0,"at":null,"lang":"pt_BR"}
{"id":27,"cmd":"load","kind":"stream","items":[{"path":"https://dwamdstream102.akamaized.net/hls/live/2015525/dwstream102/master.m3u8","title":"DW English"}],"start":0,"max_height":480}
{"id":26,"cmd":"load","kind":"radio","items":[{"path":"https://stream3.camara.leg.br/radiocamara1t64","title":"Rádio Câmara","headers":[{"name":"User-Agent","value":"ArchPlayer"}]}],"start":0}
{"id":2,"cmd":"play"}
{"id":3,"cmd":"pause"}
{"id":4,"cmd":"toggle"}
{"id":5,"cmd":"stop"}
{"id":6,"cmd":"seek","secs":-10.0,"relative":true}
{"id":7,"cmd":"next"}
{"id":8,"cmd":"prev"}
{"id":9,"cmd":"jump","index":3}
{"id":10,"cmd":"queue_add","items":[{"path":"/storage/roms/music/b.mp3"}]}
{"id":11,"cmd":"queue_remove","index":0}
{"id":12,"cmd":"queue_move","from":0,"to":2}
{"id":13,"cmd":"set_volume","percent":80}
{"id":14,"cmd":"set_shuffle","on":true}
{"id":15,"cmd":"set_repeat","mode":"all"}
{"id":16,"cmd":"set_speed","speed":1.5}
{"id":17,"cmd":"set_eq","preset":"rock"}
{"id":18,"cmd":"set_sleep","minutes":30,"action":"power_off"}
{"id":19,"cmd":"set_aspect","aspect":"fill"}
{"id":20,"cmd":"cycle_track","track":"sub"}
{"id":21,"cmd":"ab_loop"}
{"id":30,"cmd":"set_track","track":"audio","track_id":2}
{"id":31,"cmd":"set_track","track":"sub","track_id":null}
{"id":32,"cmd":"set_variant","variant":2}
{"id":33,"cmd":"set_variant","variant":null}
{"id":22,"cmd":"overlay","path":"/dev/shm/archr-player-osd","x":0,"y":345,"w":640,"h":134,"stride":2560}
{"id":23,"cmd":"overlay_clear"}
{"id":26,"cmd":"sub_lift","permille":150}
{"id":24,"cmd":"get_state"}
{"id":25,"cmd":"subscribe"}
{"id":40,"cmd":"spotify_enable","on":true}
{"id":41,"cmd":"spotify_play","uri":"spotify:playlist:37i9dQZF1DXcBWIGoYBM5M"}
{"id":42,"cmd":"spotify_here"}
{"id":43,"cmd":"spotify_rename","name":"Arch R (R36S)"}
{"id":44,"cmd":"spotify_renew"}
{"id":45,"cmd":"spotify_keep_in_games","on":true}
{"id":46,"cmd":"game_started"}
{"id":50,"cmd":"tuya_link_start","user_code":"ab12cd"}
{"id":51,"cmd":"tuya_link_cancel"}
{"id":52,"cmd":"tuya_list","refresh":false}
{"id":53,"cmd":"tuya_set","device":"bf0000000000000001aaaa","set":{"bright":{"value":600}}}
{"id":54,"cmd":"tuya_forget"}
```

- `kind`: `music`, `video`, `stream`, `radio` (`spotify` only in snapshots, see "Spotify"). `at`: start position in seconds, or null (video resumes from its saved position).
- `mode` (repeat): `off`, `one`, `all`. `action` (sleep): `pause`, `power_off`. `aspect`: `original`, `fill`, `stretch`. `track`: `audio`, `sub`.
- `preset`: an equalizer preset id; `flat` turns the equalizer off.
- `overlay`: a premultiplied BGRA image in a file (usually under `/dev/shm`) that mpv composites over the video; send it again after rewriting the file.
- `sub_lift`: while the video controls show over the bottom of the screen, `permille` lifts the subtitles by that share of the video height (per mille; 0 puts them back). Older daemons refuse it as unknown; the app ignores the refusal.

## Replies

```
{"reply":"ok","id":2}
{"reply":"err","id":16,"error":"speed out of range"}
{"reply":"state","id":24,"state":{"kind":"music","playing":true,"index":0,"queue_len":1,"item":{"path":"/storage/roms/music/a.flac"},"pos":12.5,"dur":215.0,"volume":100,"shuffle":false,"repeat":"off","speed":1.0,"eq":"flat","sleep_left":null,"audio":{"codec":"flac","rate":44100,"channels":2,"bitrate":null}}}
```

- `dur` null = live stream.
- `stream_title` and `reconnect` (radio and streams; absent otherwise and
  from older daemons): see "Radio and streams". `sleep_left`: minutes left, null when off.
- `video` (video only, absent otherwise and from older daemons):
  `{"codec":"h264","w":1280,"h":720}`, mpv's codec name, 0 while unknown.
- `tracks` (absent when empty and from older daemons): audio and subtitle
  tracks in mpv's order, at most 32: `{"track":"audio","id":1,"lang":"por",
  "channels":2,"selected":true}`; `title`, `lang` and `channels` (audio)
  only when known. `set_track` takes an `id` from here (`track_id` null
  turns subtitles off); `cycle_track` still cycles.
- `stopped` (absent when false and from older daemons): nothing is open
  (`stop`, the queue ran out, a video's owner went); `item` is then only
  what played last. Paused is `playing` false without `stopped`.
- `load`'s `lang` (optional): the app's language (`pt_BR`). The daemon
  picks a subtitle in it (mpv `slang` `pt-BR,pt,por`), else the file's
  default or forced one, else none; absent keeps the last one sent.
- `variants`, `variant`, `variant_now` (absent with one size and from
  older daemons): the sizes, tallest first, at most 16
  (`{"height":720,"bitrate":4061313}`, `bitrate` when known, never a
  `path`); the user's pick (absent = Automática); the one playing (mpv's
  selected track for HLS). See "Radio and streams".
- `daemon` (absent from daemons before 0.17.24): the running daemon's
  version. An update replaces the files and systemd keeps the old daemon:
  the app compares it with its own and, once per run and only while
  nothing is in use (nothing plays or is open, no radio waiting), runs
  `systemctl restart --no-block archr-playerd` and reconnects. The
  daemon itself, its file replaced (`/proc/self/exe` "(deleted)", looked
  at every 5 s), exits with 75 once idle (nothing plays, no radio
  waiting, no subscribed client); the unit restarts it on that code
  (`RestartForceExitStatus=75`, `SuccessExitStatus=75`), the new file.

## Events

```
{"event":"state","kind":"music","playing":false,"index":0,"queue_len":1,"item":null,"pos":0.0,"dur":null,"volume":100,"shuffle":false,"repeat":"off","speed":1.0,"eq":"flat","sleep_left":null,"audio":null}
{"event":"position","pos":12.5,"dur":215.0}
{"event":"ended"}
{"event":"error","message":"/storage/roms/music/gone.flac: no such file"}
{"event":"queue","items":[{"path":"/storage/roms/music/a.flac"}],"index":0}
```

- `position` comes at most 4 times per second while playing.
- `error` is followed by the queue moving to the next playable item.
- `ended`: nothing is left to play, at the end of the queue and also when
  no item of it could be opened (the app leaves the video then).
