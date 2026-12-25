# Ancient Empires for Kindle

**The two Ancient Empires strategy games, ported to Rust for a Kindle with PrimitiveOS.**

A noncommercial fan project. It ports the Android (web) editions of **Ancient Empires** and **Ancient Empires II: Strike Back** to native PrimitiveOS apps, with the same rules, computer player, campaigns and screens, laid out for the e-ink screen and played by touch.

| | Ancient Empires | Ancient Empires II |
|---|---|---|
| Store id | `primitive-ancient-empires` | `primitive-ancient-empires-ii` |
| Version | 0.2.5 | 0.2.5 |
| Tested on | Kindle Oasis 3, firmware 5.18.2 | Kindle Oasis 3, firmware 5.18.2 |

[Install](docs/install.md) · [Changelog](CHANGELOG.md) · [Port design and checks](docs/rust-port.md)

## The games

- **Ancient Empires**: the seven-mission campaign with its story, and battles on the skirmish maps against the computer or another person on the same Kindle.
- **Ancient Empires II**: the eight-mission campaign, 234 skirmish maps for two to four players (people or the computer), a map editor for your own maps, saved games, English, Russian and Spanish, and the original music through Bluetooth headphones.

## How to play

- Tap one of your units to see where it can go and what it can attack; tap a square to move there, and a marked enemy to attack it.
- An icon on a square is an action to tap: a castle gate to take a farm or castle, a hammer to rebuild a ruined farm, a $ for the store, an arrow to confirm a move, a sword to confirm an attack.
- Buy units in your castles. Your own units have a solid outline and the computer's a dashed one; in the second game a black flag marks your farms and castles and a white one the computer's.
- Hold a unit for its details. Swipe to move the map, pinch to zoom out and spread two fingers to zoom in; the zoom box in the bottom bar steps through sizes.
- End your turn with the button at the bottom right.

## Screenshots

<table>
<tr>
<td align="center"><img src="docs/images/ae1-battle.png" width="250" alt="A battle of the first game"><br><sub>Ancient Empires</sub></td>
<td align="center"><img src="docs/images/ae2-battle.png" width="250" alt="A skirmish of the second game"><br><sub>Ancient Empires II</sub></td>
</tr>
<tr>
<td align="center"><img src="docs/images/ae2-occupy.png" width="250" alt="The castle gate icon on a farm the soldier can take"><br><sub>Taking a farm</sub></td>
<td align="center"><img src="docs/images/ae2-editor.png" width="250" alt="The map editor of the second game"><br><sub>Map editor</sub></td>
</tr>
</table>

Desktop simulation captures at 1264 × 1680 pixels.

## Install

After setting up PrimitiveOS, open **Store** from Launcher, find the game under **Games** and choose **Get**. See the [installation guide](docs/install.md) for what each package installs and where your saves are kept.

## Develop locally

Keep the Tools and Launcher checkouts next to this repository (`../doannt-kindle-tools`, `../doannt-kindle-launcher`), and the two upstream checkouts in `upstream/`:

```sh
git clone https://github.com/ancient-empires/Android-web-backup upstream/Android-web-backup
git clone https://github.com/ancient-empires/games-download upstream/games-download
cargo test --workspace --locked
```

The game files are not kept in this repository. `scripts/stage-port.sh ae1|ae2` stages a game as it is installed: the binary, the tile icon made from the Android release's own icon, `game.tar` with the web edition's files and the data exported from them by `scripts/js-reference/` (Node), packed by `crates/ae-pack` into one file the game reads in place, and the second game's sounds as WAV. The release workflow builds both Store packages with the same script; `scripts/kindle-bundle.sh` makes one install bundle of both games for a Kindle over SSH.

The desktop drivers play each game by touch through the app kit's lifecycle, check the pressed feedback of every control, and write screenshots. They take an app folder with `www/` and `data/`, which they pack into `game.tar` for each run, or a staged folder with `game.tar`:

```sh
mkdir -p build/ae2app
ln -s "$PWD/upstream/Android-web-backup/docs/AE2/www" build/ae2app/www
node scripts/js-reference/export-data.mjs upstream/Android-web-backup/docs/AE2/www build/ae2app/data
cargo run --release -p ae2-desktop -- build/ae2app build/previews
```

`ae1-desktop` works the same way with `docs/AE1/www` and `ae1-export.mjs`. Both play the whole campaign by touch. The rules and the computer player are checked against the original JavaScript, game by game (`scripts/js-reference/parity.mjs`, `ae1-parity.mjs`); see [the port's design and checks](docs/rust-port.md).

## Game files and licences

The Rust ports are under the [PolyForm Noncommercial licence](LICENSE). The game files the packages carry (art, maps, texts, music and sounds) come from the Android web edition as published in [ancient-empires/Android-web-backup](https://github.com/ancient-empires/Android-web-backup), which states the GNU GPL 3.0; each package installs that licence beside them (`LICENSE-game-files`). The tile icons are made from the Android releases in [ancient-empires/games-download](https://github.com/ancient-empires/games-download). Ancient Empires and its characters belong to their original makers; this project is not affiliated with them.

## Earlier Java ME adapter

Before the ports, this repository ran the original Java ME release of the second game through FreeJ2ME (`crates/ae2-runtime`, `ae2-view`, `ae2-reference`, `ae2-kindle`; [its install notes](INSTALL.md) and [parity log](docs/parity.md)). The ports replace it on the Kindle; its code is kept for reference.
