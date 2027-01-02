# Themes, modules and boot screens from the games card

**Goal:** who has no internet installs from a folder what others install from the stores.

**Spec:** approved screens (Douglas, Telegram 3023/3027): item 229. Modules without the
badge install the same way; files are separate, no single pack.

**Architecture:** `card.rs` reads what is in `roms/{themes,modules,bootscreens}` of either
card (`.zip`, `.tar.gz`, folder). Each store lists it in its Installed tab and installs it
through its own checks. GitHub's archives say owner, repository and commit, so a theme
installed from the card is a store theme and is updated like one.

## Constraints

- Files stay on the card as they were; an install copies into the console.
- Same limits and allowed files as a download. Links refused, nothing executed.
- The badge comes only from the signed list (the kept one or the one shipped with the
  system, whichever is newer and valid).
- A store module is never replaced by a file without the badge (`modules.other_source`).
- No slower start: folders are listed, archives are read only on the store's page.
- Screens as in the mock-ups: badge "No cartão", note "pasta themes do cartão", footer
  "Sem internet", empty text, notice "3 itens novos no cartão".

## Tasks

1. `crates/archr-launcher/src/card.rs`: `dirs`, `items`, `Item::{look, unpack, digest, stamp}`;
   the writing half of `github::unpack` shared. Tests `tests/card.rs`.
2. Themes: `Card.theme`, `Card.loose`; listing, details, install, update, removal.
   Tests `tests/themestore.rs` and `settings/store.rs`.
3. Modules: list shipped in the system, offer and install from the card. Tests
   `tests/module_store.rs` and `settings/modules.rs`.
4. Boot screens: second card, badge, offline tab.
5. Screens: badge, note, footer, empty text, copy step; the languages; goldens; compare
   with the mock-ups.
6. Notice of new items, once per item.
7. System: folders made on the card, panel places, list shipped by the package.
8. Site: download buttons in the three showcases, docs, skills.
9. Measure the start and memory, try on the .22 (real card, no network), publish.

## Review focus

- Archive damaged or cut short: listed, its page says why, nothing installed.
- Card pulled out during the copy: clear error, nothing left behind, old version kept.
- `roms/themes` bound to the launcher's own folder: nothing listed twice, an archive there installs.
- Same theme installed from GitHub and an older file on the card: not offered.
- Names with spaces, accents, `(1)`, `__MACOSX`, a folder inside a folder: work.
