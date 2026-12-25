# Changelog

## 0.2.5

- Both games install from Store in seconds. The game files (the web edition's art and maps and the data exported from them) now come as one file, `game.tar`, which the game reads in place, so a package holds a handful of files instead of 146 (first game) or 1211 (second game); the second game took over 20 minutes to install, because Store records and moves each file on its own. An update from 0.2.4 removes the old `www/` and `data/` folders and keeps settings, progress, saves and user maps.
- The web edition's licence is installed beside the game files as `LICENSE-game-files`.

## 0.2.4

- First Store release: Ancient Empires (`primitive-ancient-empires`) and Ancient Empires II (`primitive-ancient-empires-ii`) install from Store as two apps, each with the web edition's game files and its own icon. Settings, progress, saves and user maps are kept across updates.
- Pinch zoom works on the Kindle: the app kit now tells two fingers apart and reports a pinch or a spread to the game (it only declared the gesture before, so two fingers did nothing on the device).
- Second game: the map's own picture shows on every map. Nearly half the maps (115 of 242, missions 2, 3, 4 and 7 among them) are drawn at 2.5, 3.5 or 4.5 times the art, and those showed flat grey squares; they are now scaled down to the board.
- Second game: the original's action icons show on the square where you tap for the action: a castle gate to take a farm or castle, a hammer to rebuild a ruined farm, a $ for the store, an arrow to confirm a move and a sword to confirm an attack. A taking or rebuilding was a plain frame before, hidden under the selection frame of the unit's own square.
- Second game: a flag on each farm and castle tells whose it is: black for yours, white for the computer's, none for a neutral one. The info box shows the building on the square, in its colour or ruined.
- The simulators play the whole campaign of both games by touch: every mission is won (from a set-up board where the scripted player cannot win it), the win opens the next mission and is saved; a lost mission is restarted from its end screen.

## 0.2.3

- Fill the screen with the map: the squares now scale to the board, so a map fills it, instead of stopping at whole multiples of the art (which left white bands). Zoom steps through sizes in both games and the map editor.
- Mark whose units are whose: the player's own units have a solid outline and the computer's a dashed one, as the greys alone could not tell the sides apart on the board.

## 0.2.2

- Play the second game's music and sounds through Bluetooth headphones, as the original does: the menu theme, each side's turn music, the story music of briefings, victory and game over, and a click on buttons. A Music switch is in Settings. Nothing plays without headphones, or while the Kindle sleeps.
- Pinch the map to zoom out and spread two fingers to zoom in, in both games and in the map editor.
- Needs the app kit branch feature/game-sound (the primitive-sound crate and the two-finger gestures of feature/multitouch-api).

## 0.2.1

- Slide units to their squares and fly the attack mark to its target, as both originals do; a tap skips the slide.
- Use each game's original launcher icon for its tile, made at install time from the Android release (not kept in the repository).
- In the first game, keep the status bar usable while a story note is on screen, as in the original.
- Add scripts/kindle-bundle.sh: one bundle and one command install both games, keeping settings, saves and user maps.
- Compare mission battles with the original as well (CPU on both sides): all match.

## 0.2.0

- Add the first Ancient Empires as its own app (Launcher entry "Ancient Empires", shield icon): the campaign's seven missions with their story, skirmish on three maps, the store, settings in English and Russian. CPU games match the original step for step.
- Add the map editor to Ancient Empires II: paint terrain, place units and buildings, grow or shrink the map at any edge, name, save, open, delete and clear maps.
- Add User maps to the play menu: play your own maps against the CPU or another player.
- Sort the skirmish map list as the original does, by players and then name in the language in use.
- Rename the second game's Launcher entry to "Ancient Empires II".

## 0.1.6

- Add the app icon (a castle with a banner) to the Launcher tile.
- Add the language setting (English, Русский, Español) from the original text tables.
- Show damage numbers and the level-up banner after a fight, as the original does.
- Add the help button: mission help pages, and the unit and terrain notes.
- Type save names on the on-screen keyboard; replace or delete saves, and confirm before loading.
- Set the CPU's step time from the game speed setting, as in the original.
- Drop the empty brackets that stripped icons left in help text.

## 0.1.5

- Show saved-game times in the Kindle's local time.
- Name the Rust port's Launcher entry "Ancient Empires" so it is told apart from the Java ME entry.

## 0.1.4

- Add a Rust port of the web and Android edition with touch controls, beside the Java ME build. It reads the web edition's pictures and exported maps from the app folder.

## 0.1.3

- Use Primitive Launcher's Noto Sans fonts for Java ME text on Kindle with an app-local Fontconfig file.

## 0.1.2

- Keep a pending emulator frame alive through a temporary Launcher process-group freeze.
- Add a separate Java ME probe for soft keys, clean exit, and record-store persistence before device playtesting.

## 0.1.1

- Keep numbered guest-frame captures so a single test session can record several checkpoints.
- Add a raw RGB comparison script and a headless Java text-rendering probe for device verification.

## 0.1.0

- Add a Primitive Launcher entry and local ARMHF package for the Rust adapter.
- Load the original Ancient Empires II Java ME release through a separately installed FreeJ2ME runtime.
