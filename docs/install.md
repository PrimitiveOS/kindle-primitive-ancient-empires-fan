# Install Ancient Empires and Ancient Empires II

Both games are Rust ports of the Android editions for a Kindle with PrimitiveOS. After [setting up PrimitiveOS](https://github.com/PrimitiveOS/kindle-primitive-launcher/blob/main/docs/INSTALL.md#first-time-setup-over-usb), open **Store** from Launcher, find **Ancient Empires** or **Ancient Empires II** under **Games**, tap **Get**, then open the game from the Launcher grid.

Each package installs one game:

| Game | Store id | Folder on the Kindle | Library entry |
|---|---|---|---|
| Ancient Empires | `primitive-ancient-empires` | `ancient-empires-1/` | `documents/AncientEmpires1Rust.sh` |
| Ancient Empires II | `primitive-ancient-empires-ii` | `ancient-empires-fan/` | `documents/AncientEmpiresRust.sh` |

The folder holds the game (`bin/`), its tile icon, the game files of the Android web edition and the maps and texts exported from them in one archive the game reads in place (`game.tar`, with the web edition's licence beside it in `LICENSE-game-files`), and, for the second game, its music and sounds (`sounds/`). Settings, campaign progress, saved games and the second game's own maps are kept beside them (`settings.json`, `progress.json`, `saves/`, `usermaps/`); an update or a reinstall leaves them in place.

The second game plays its music through Bluetooth headphones connected in Launcher. Nothing plays without headphones.

## Install by hand

Close the game if it is open, then connect the Kindle over USB. Extract the package ZIP and copy its game folder and its `documents/` entry to the same paths on the Kindle user storage volume. Open Launcher again so the entry appears.

## Remove

Uninstall the game in Store or in Launcher's **Settings › Apps › Installed apps**: it removes the installed files and keeps your settings, progress, saves and maps in the folder. To remove it by hand, delete its library entry and its folder; deleting the folder also deletes its saves.

The [project licence](LICENSE) covers the Rust ports. The game files in `game.tar` are the Android web edition's, under their own licence (`LICENSE-game-files`).
