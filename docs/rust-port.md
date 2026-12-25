# Rust ports of the Android editions

Both games are ported: Ancient Empire: Strike Back (the second game, `ae2-*` crates, below) and the first Ancient Empires (`ae1-*` crates, see [Ancient Empires (the first game)](#ancient-empires-the-first-game)).

The Android releases in `upstream/games-download/Android/` are WebView wrappers: the game is the JavaScript web edition by webbestmaster (`upstream/Android-web-backup/docs/AE2/www`). This port re-implements that game in Rust and draws it with the PrimitiveOS app kit, with touch controls and screens that follow the Android version. It replaces the emulator path (Java ME MIDlet through FreeJ2ME) for users who choose it; both entries can live in the same app folder.

## Crates

| Crate | Role |
| --- | --- |
| `ae2-core` | The game: unit, building and terrain tables, path finding, combat, buildings, graves, poison, wisp aura, store, turns, skirmish defeat and victory, mission scripts, the CPU player, save data. No drawing, no device code. |
| `ae2-render` | The `App`: title, play menu, campaign levels, skirmish and user map lists and setup, the battle (map, bottom bar, store, battle menu, popups, briefings and story pages), saved games, settings, instructions, about, and the map editor (`editor.rs`, with `tiles.rs` composing user-map terrain from the 24-pixel tiles as `drawMap` does). Loads and converts the original art. |
| `ae2-desktop` | The simulator driver: `ae2-desktop <app-folder> <output>` plays a session by touch through the kit's lifecycle, asserts on the way, and writes screenshots. |
| `ae2-native` | Kindle entry point (`primitive_app::run`). |

`ae2-runtime`, `ae2-view`, `ae2-reference` and `ae2-kindle` remain the Java ME path.

## Faithfulness

The core follows `model/battle.js`, `model/unit/*.js`, `cpu/cpu.js` and the store's `buyUnit` line by line, including behaviour a rewrite would "fix":

- The attack roll is not random. It is derived from the state of every other unit on the map, as in `getAttackToUnit`.
- Backbone change listeners have game effects and are reproduced: a move re-checks mission scripts and wisp auras once per changed coordinate, a commander whose health reaches zero is marked dead, a moved catapult becomes inactive.
- The CPU caches enemy reach for the whole turn even after its own units move, and some of its sums become `NaN` (a catapult attacking a building). Both affect its choices and are kept.
- `Array.prototype.sort` is ported from V8 (binary insertion below 8 elements, TimSort above), because the CPU sorts with inconsistent and random comparators. `crates/ae2-core/tests/v8_sort.rs` checks it against Node on about 900 cases.

The map editor follows `view/map-editor.js`: squares under a building turn to road (grass under a farm) and stay so when the building is erased; shrinking keeps what was cut off until the map is saved; saving closes gaps in the player numbers with the original's loop, which merges two players when only the second and later colours are used (red and green, say). User maps are stored in `usermaps/` in the app folder, one file per name (the file name is a hash, as FAT names are case-insensitive and short).

Moves and attacks slide as in the original (`transition: transform 0.2s ease-out`): the unit glides to its square and the attack mark flies to its target, drawn as a few frames (`ae2-render/src/anim.rs`, shared by both games); a tap skips a slide. Deliberate differences: a battle step never races its animation, which the original's timers could; a store purchase with a single free square no longer fails.

## Parity check

`scripts/js-reference/reference.mjs` runs the original model, unit, CPU and store scripts in a Node `vm` context with a stub view, a timer queue and a seeded `Math.random`. `scripts/js-reference/parity.mjs` plays the same CPU-only battle there and in `ae2-core` (`cargo run --release -p ae2-core --example trace`) and compares every unit, building, grave and player after each CPU decision and each turn.

```sh
node scripts/js-reference/export-data.mjs upstream/Android-web-backup/docs/AE2/www <data-dir>
cargo build --release -p ae2-core --example trace
node scripts/js-reference/parity.mjs --www upstream/Android-web-backup/docs/AE2/www --data <data-dir> \
  --bin <target>/release/examples/trace --maps skirmish_001_001,skirmish_001_013 --seeds 1,2 \
  --difficulty easy,normal,hard --turns 40
```

Missions are compared too, with a CPU on both sides so the scripts run without a person (`--missions`; 500 gold, the map's unit limit, blue against red, as `skirmish-setup-map.js` starts them): 32 of 32 match on 2026-12-23 (all eight missions, seeds 1 and 2, easy and hard, 30 turns).

## App folder

The app ships no game art or maps. The Kindle folder `/mnt/us/ancient-empires-fan/` holds:

- `game.tar`: one archive, read in place (`crates/ae-pack`), with `www/`, the web edition's `www` folder (`i/`, `img/`, `map/` are read), and `data/`: `maps.json`, `maps/*.json` and `lang/*.json` from `scripts/js-reference/export-data.mjs`. `LICENSE-game-files` beside it is the web edition's licence.
- `settings.json`, `progress.json`, `saves/`: written by the app.

The art is reduced to its 24-pixel base and scaled by whole numbers (48, 72 or 96 pixels a square). Team colours become grey levels on the sprites' team pixels, and each unit carries a corner flag in its team's grey (blue black, red white, green middle grey, black dark grey).

## Touch controls

| Action | Touch |
| --- | --- |
| Select a unit, move, attack, capture, repair, raise | Tap the unit, then a marked square |
| Unit details and reach | Long press a unit |
| Store | Tap your castle |
| Undo the last move | `<-` |
| End turn | `>|` |
| Pan the map | Swipe |
| Zoom | Tap the square info box, or the page buttons |
| Battle menu (objective, settings, save, load, restart, quit) | `Menu` |

## Status

| Area | State |
| --- | --- |
| Rules, CPU, store, skirmish, missions, saves | Ported. CPU-only skirmish battles match the original step for step. |
| Map editor and user maps | Ported (0.2.0): terrain, unit and building brushes with colours, eraser, size buttons at each edge (4 to 25 squares), name on the kit keyboard, save or replace, open, delete with confirmation, clear, exit with confirmation; the brush is kept for the session as in the original. User maps list with previews, setup and battle. |
| Screens | Title, play, levels, skirmish list and setup, battle, store, battle menu, popups, briefings, story, saves (named on the kit keyboard, replace, delete, confirm before loading), settings (language, difficulty, speed, help, confirmations, auto save), instructions, about, the in-battle help pages, damage numbers and the level-up banner. |
| Languages | English, Russian and Spanish from the original text tables; the port's own strings are in `ae2-render/src/i18n.rs`. Chinese is left out: the Noto Sans fonts have no CJK glyphs. |
| Simulator (2026-12-22) | `ae2-desktop` plays through the kit's `Lifecycle` by touch only: menus, settings, skirmish setup, confirm move and move back, zoom, unit details, save, a full skirmish and 30 turns of mission 1 against the CPU, load, sleep and wake during the CPU's turn, dark mode, exit. Every tapped control's pressed frame is checked (209 taps as of 0.1.6, which adds the language cycle, typing a save name, deleting and loading with confirmation, the mission help pages and a frame right after an attack). 0.2.0 adds the map editor (name typed on the keyboard, water, road and bridge painted, commanders, soldiers and castles placed, resized at two edges, zoomed and panned, saved, cleared, opened again), a battle on the saved map from User maps, and deleting it (about 220 to 340 taps, depending on how long the random battles last). Workspace tests pass with `--locked`; `clippy -D warnings` is clean. |
| Package | A staged ARMHF archive (binary `bin/ancient-empires-fan-kindle`, entry `AncientEmpiresFan.sh` with `PrimitiveUSBLease`) passes `verify-local-packages.py`, the Store unpacker test and the install-and-remove package-set test. The repo has no `LICENSE-DOCS`, which `--check-licenses` requires. |
| Kindle (2026-12-23, Oasis 3, Launcher 0.8.9) | 0.1.5 installed by hand beside the Java ME build: entry `deploy/AncientEmpiresRust.sh` ("Ancient Empires"), binary `bin/ancient-empires-fan-kindle`, `www/` and `data/` in `/mnt/us/ancient-empires-fan/`. Played by injected touch (held upside down, rotation 2): title, skirmish list and setup, select and move, store, zoom, long press, a CPU turn, sleep and wake during the CPU's turn (frozen and resumed by the Launcher, no stray input), save and load, the mission 1 story, briefings and battle, clean exit (`rc=0`). A hand-copied entry appears only after the Launcher restarts. Panning was not exercised: both maps fitted the screen. 0.1.6 (binary, entry with `# Icon:`, `icon.png`) installed with matching checksums; not yet tried by touch, because the Kindle was in use. |
| Kindle 0.2.0 (2026-12-23) | Both apps installed by hand with matching checksums (AE1: binary, entry, icon and 146 `www`/`data` files in `/mnt/us/ancient-empires-1/`; AE2: binary, entry renamed "Ancient Empires II", refreshed `data/maps.json`). By injected touch: AE1 title, create game, River, select, store opened by the second castle tap, buy, move, end turn, a CPU turn, exit with confirmation, mission 1 story and objective; AE2 map editor (water, two commanders, name typed, saved), User maps list, a battle on the saved map, quit. Both exited with `rc=0`; test map removed. Story notes hide after 7 s (alerts 21 s) as in the original, so a slow reader can miss one. |

Sound (0.2.2): the second game plays its music and sounds as `soundMaster` does, on its roads: road 0 the music (`main-theme` on the title, play, levels and skirmish lists; `bg-good` or `bg-bad` at each turn by the player's kind; the `playSound` of briefing pages when they come up; `victory` or `game-over` with the end of the game), road 3 the click of buttons (`data-sound`; map squares do not click). The Music switch in Settings turns it off; the Kindle asleep is silent. Playback is the app kit's `primitive-sound` crate: WAV files through the Kindle's `mplay`, which the stock audio manager sends to the Bluetooth headphones (the Music app's path), scaled by the shared media volume, and nothing while no headphones are connected. The WAV files (`sounds/` in the app folder, 16-bit mono 22 kHz) are made from the web edition's MP3s by `scripts/kindle-bundle.sh` (macOS `afconvert`). The first game has no sounds: its original ships none and hides its sound setting.

Board size (0.2.3): the squares are sized to fit the whole map in the board (`ae2-render/src/board.rs` `fit`), not to whole multiples of the 24-pixel art, so a map fills its screen in one direction; the art is resampled to the size, which can make a few pixel edges uneven. Units carry an outline that tells the sides apart: solid for the player's own units, dashed for the computer's (`team_frame`).

Pinch zoom (0.2.2): two fingers together zoom out, apart zoom in, on the battle map of both games and in the map editor (`App::multi_touch`, `MultiTouch::Pinch` and `Spread`). Until 0.2.4 the kit only declared the gesture: its touch reader followed one contact, so on the Kindle two fingers did nothing. The kit branch now keeps the panel's contacts apart (multi-touch slots, `primitive-input` `Fingers`), and when the last of two fingers lifts it reports a spread or a pinch (80 pixels apart or together) to `App::multi_touch`; a contact that became two fingers reports no tap or swipe.

Map pictures, action icons and building flags (0.2.4, AE2): the map pictures in `www/map` are drawn at 2.5 to 8 times the art, and 115 of the 242 at a scale that is not a whole number (3.5, 4.5, ...); those are averaged down to 24 pixels a square (`Rgba::resample`) instead of falling back to flat greys. The actions of `showAvailableActions` are drawn with the original's `i/ux` icons (`occupy-building`, `fix-building`, `open-store`, `confirm-move`, `confirm-attack`) on top of everything on the square, the selection frame too, with a white edge; graves to raise share the attack mark, as in `map.css`. Farms and castles carry a flag in the square's top-right corner for their owner, black for a person's and white for the computer's (`owner_flag`), as the team greys cannot tell a red farm from a neutral one on e-ink; the flag is left off a ruined farm and under a poisoned unit's mark. The info box draws the building over the square's terrain (`autoSetSquareInfo`). The AE2 simulator checks the actions by touch (`buildings_by_touch`): a soldier takes an enemy farm, a catapult ruins another from two squares, a soldier rebuilds the ruin (neutral again) and the commander takes the enemy's castle, each icon checked to be drawn on its square.

Campaign check (0.2.4): both simulators play the whole campaign by touch. The scripted player wins no mission past the first (the CPU's own rating, tried as a player for the person's side, loses every mission too), so each mission is won from a set-up board: the board is changed so that one more step wins (AE1: the castle to take, the third unit to buy, or every castle ours and one weak enemy beside one of our units; AE2: every castle ours, one weak enemy left, and in mission 5 a unit placed one move from each of the four places), and that step and everything after it are taps: the attack or the move, the end of the turn, the closing story, the end screen. Each win must open the next mission and save it: AE1 goes on through the end screen's Next mission, AE2 through the level list; AE1's last mission ends in the closing story and the thanks note. Lost missions are restarted from the end screen (AE1 missions 2 to 7; AE2 mission 2, lost by its commander) and play their story again. That a person can win each mission on the real board is the original's design: the rules and the CPU are the parity-checked port.

Both build against the app kit's `main` from commit `2eada7d` on (the two-finger gestures of `feature/multitouch-api` and the `primitive-sound` crate of `feature/game-sound`, merged 2026-12-24); the release workflow pins that commit.

Left out: the fight animation (hidden in this build of the original), building smoke and unit idle animation (both off by default in the original), the font choice, and Chinese (by the owner's choice; the kit's Noto Sans has no CJK glyphs).

Packages (0.2.4): `scripts/stage-port.sh ae1|ae2 [arch] [stage]` stages one game as it is installed (its binary, Launcher entry, tile icon, `www/` with the web edition's `LICENSE`, exported `data/`, and the second game's WAV sounds, by afconvert or ffmpeg). The release workflow (`.github/workflows/release.yml`) checks out the two upstream repositories at pinned commits, builds both games, stages each with that script and packages it with `kindle-primitive-build`'s `package.py`: `primitive-ancient-empires` (folder `ancient-empires-1`) and `primitive-ancient-empires-ii` (folder `ancient-empires-fan`), one GitHub release with both.

Game files in one archive (0.2.5): Store journals and moves each file of a package on its own, and rewrites its journal after every file, so the 1211 files of the second game's 0.2.4 package took over 20 minutes to install on the Oasis 3 (the storage daemon `fsp` at 77% CPU; about 100 files a minute at first, 25 a minute after 800). The games now read `www/` and `data/` from `game.tar` in place: a plain uncompressed tar (`tar tf` lists it) whose first member, `PACK-INDEX`, lists every member's offset, size and name, so opening it reads two blocks; without the index the reader walks the headers, and a damaged header or a member past the end of the file is refused. The writer sorts the names and zeroes dates and owners, so the same files give the same bytes. `scripts/stage-port.sh` packs it with `ae-pack OUT www=DIR data=DIR`; the desktop drivers pack the source's folders for each run, or copy a staged `game.tar`. The packages hold 5 files (first game) and 15 (second game); the player's settings, progress, saves and maps stay ordinary files.

Installing: `scripts/kindle-bundle.sh --bins <armv7 release dir> --out <bundle.tar> [--host <ip>]` builds one bundle for both games from the copies in `upstream/` (binaries, entries, `www/`, exported `data/`, and tile icons made from each release's own launcher icon by `scripts/apk-icon.py`, which are not kept in the repo), and with `--host` uploads it and runs its `install.sh` on the Kindle: it refuses while a game is open, checks every file's checksum, replaces the program, game files and icon, keeps settings, saves and user maps, and restarts the Launcher. The Java ME build was removed from the Kindle on 2026-12-23 (its save is backed up on the SanDisk). The web edition backup states GPL-3.0; check how that bears on distributing a port before publishing.

## Ancient Empires (the first game)

`upstream/games-download/Android/Ancient Empires_v1.1.6_apkpure.com.apk` wraps the web edition by Statlex in `upstream/Android-web-backup/docs/AE1/www` (the two differ only in two lines of web setup). It is a separate, smaller game: two players (blue and red), eleven units, farms and castles, no saved games.

| Crate | Role |
| --- | --- |
| `ae1-core` | `battle-controller.js`, `base-unit.js` and its subclasses, `cpu.js`, the store's buying, and the seven campaign scripts (`missions.rs`: opening story, scripted reinforcements, how each mission is won or lost). The original's `setTimeout` callbacks (an attack lands after its animation, the answer after another, the CPU shows its path, moves, then acts) are a queue of timers run in the browser's order. |
| `ae1-render` | Title, companies, create game (players and maps), instruction, settings (end-turn confirmation, English or Russian, game speed), credits, and the battle: map, status bar, store, battle menu, notifications with portraits, the end-of-game box. |
| `ae1-desktop` | Simulator driver: settings, instruction, credits, a skirmish against the CPU by touch (store, zoom, 14 turns), mission 1 with its story and battle menu, played to a win. |
| `ae1-native` | Kindle entry point; app folder `/mnt/us/ancient-empires-1/`, entry `deploy/AncientEmpires1Rust.sh` ("Ancient Empires", icon `assets/icons/apps/ancient-empires-1.png`). |

Kept from the original: path finding spends floating-point move costs (road 0.8) in its own walk order, counts squares off the map as one point and drops them afterwards; lizards pay one point on land and half on water; poison and auras reset at every end of turn; graves last three turn changes; bought units may act at once; the CPU buys before each unit's move, picks a castle at random, rates scenarios adding its terms in the original's key order, keeps the previous enemy's answer damage in an attack scenario, and looks for graves from the first square of a wizard's path only.

Notifications do not block the status bar, as in the original (the bar is drawn after them, so its buttons stay on top of the kit's modal pop-up). Deliberate differences: during the CPU's turn a tap only closes a notification (the original let a tap move the CPU's units); a tap that moves a unit closes one notification, not two; a mission win whose winner the original could not find (the first building has no owner) shows the win instead of stopping on an error; a decided mission does not test itself again.

```sh
node scripts/js-reference/ae1-export.mjs upstream/Android-web-backup/docs/AE1/www <app>/data
cargo build --release -p ae1-core --example ae1_trace
node scripts/js-reference/ae1-parity.mjs upstream/Android-web-backup/docs/AE1/www <app>/data <target>/release/examples/ae1_trace 10 60
node scripts/js-reference/ae1-parity.mjs upstream/Android-web-backup/docs/AE1/www <app>/data <target>/release/examples/ae1_trace 3 60 missions
```

Parity (2026-12-23): 30 of 30 CPU-only games match the original at every `cpu.run` (River, Island Cross and Rocky Bay, seeds 1 to 10, up to 60 half-turns), most played to a winner; and 21 of 21 mission games with a CPU on both sides (all seven missions, seeds 1 to 3), which runs their scripted reinforcements and their endings (notifications hide at once on both sides, so the endings that wait for a story note are reached too). The AE1 app folder holds the AE1 `www/` and the exported `data/` (maps, `lang/en.json` and `ru.json`, and `tiles/`, the terrain tiles the original keeps as data URIs).
