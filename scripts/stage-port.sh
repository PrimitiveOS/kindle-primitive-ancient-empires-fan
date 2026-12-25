#!/bin/sh
# Stage one of the Rust ports as it is installed on the Kindle, for the Store packager
# (kindle-primitive-build scripts/package.py) and for scripts/kindle-bundle.sh.
#
# Usage: scripts/stage-port.sh ae1|ae2 [armhf|armel] [STAGE_DIR]
#
# Build the game first: cargo zigbuild --release -p ae1-native (or ae2-native) --target <the arch's target>.
# The stage gets, under the game's folder: the binary, the tile icon made from the Android
# release's own launcher icon (scripts/apk-icon.py), game.tar with the web edition's files
# (www/) and the data exported from them (data/), the web edition's licence beside it
# (LICENSE-game-files) and, for the second game, its sounds as WAV (sounds/); and the Launcher
# entry under documents/. game.tar is one file the game reads in place (crates/ae-pack), so the
# Store installs a handful of files instead of a thousand. The game files come from the upstream
# checkouts: AE_WEB (default upstream/Android-web-backup) and AE_APKS (default
# upstream/games-download/Android). AE_PACK is the ae-pack command (default: built and run by
# cargo). Needs Python 3, Node, rsync, and afconvert (macOS) or ffmpeg.
set -eu
cd "$(dirname "$0")/.."

game=${1:-}
case "${2:-armhf}" in
    armhf|armv7-unknown-linux-musleabihf) target=armv7-unknown-linux-musleabihf ;;
    armel|armv7-unknown-linux-musleabi) target=armv7-unknown-linux-musleabi ;;
    *) echo "Unsupported package architecture: $2" >&2; exit 1 ;;
esac
stage=${3:-build/stage}
target_dir=${CARGO_TARGET_DIR:-target}
web=${AE_WEB:-upstream/Android-web-backup}
apks=${AE_APKS:-upstream/games-download/Android}

case "$game" in
    ae1)
        dir=ancient-empires-1
        crate=ae1-native
        entry=AncientEmpires1Rust.sh
        www=$web/docs/AE1/www
        apk="$apks/Ancient Empires_v1.1.6_apkpure.com.apk"
        exporter=scripts/js-reference/ae1-export.mjs
        ;;
    ae2)
        dir=ancient-empires-fan
        crate=ae2-native
        entry=AncientEmpiresRust.sh
        www=$web/docs/AE2/www
        apk="$apks/Ancient Empire Strike Back_v1.9.5_apkpure.com.apk"
        exporter=scripts/js-reference/export-data.mjs
        ;;
    *) echo "usage: scripts/stage-port.sh ae1|ae2 [armhf|armel] [STAGE_DIR]" >&2; exit 2 ;;
esac

built=${AE_BIN:-$target_dir/$target/release/$crate}
if [ -n "${AE_PACK:-}" ]; then
    pack() { "$AE_PACK" "$@"; }
else
    pack() { cargo run --locked --release -q -p ae-pack -- "$@"; }
fi
[ -x "$built" ] || { echo "Build $built before staging." >&2; exit 1; }
for f in "$www" "$apk" "$web/LICENSE"; do
    [ -e "$f" ] || { echo "missing $f" >&2; exit 1; }
done

app=$stage/$dir
install -d "$app/bin" "$stage/documents"
install -m 755 "$built" "$app/bin/$dir-kindle"
install -m 755 "deploy/$entry" "$stage/documents/$entry"
python3 -I scripts/apk-icon.py "$apk" "$app/icon.png" >/dev/null
# the web edition, without the favicons and manifests the games do not read, and the exported
# data, gathered in a scratch folder and packed into game.tar
files=$(mktemp -d "${TMPDIR:-/tmp}/ae-files.XXXXXX")
trap 'rm -rf "$files"' EXIT
rsync -a --exclude 'favicon*' --exclude 'apple-touch-icon.png' --exclude 'site.webmanifest' \
    --exclude 'web-app-manifest-*' "$www/" "$files/www/"
install -m 644 "$web/LICENSE" "$files/www/LICENSE"
node "$exporter" "$www" "$files/data" >/dev/null
rm -rf "$app/www" "$app/data"
pack "$app/game.tar" "www=$files/www" "data=$files/data" >/dev/null
install -m 644 "$web/LICENSE" "$app/LICENSE-game-files"

if [ "$game" = ae2 ]; then
    # the music and clicks as 16-bit mono WAV at 22 050 Hz, which the Kindle's player reads
    # (the Bluetooth stream is mono)
    rm -rf "$app/sounds"
    mkdir -p "$app/sounds"
    for mp3 in "$www"/sounds/*.mp3; do
        name=$(basename "$mp3" .mp3)
        if command -v afconvert >/dev/null 2>&1; then
            afconvert -f WAVE -d LEI16@22050 -c 1 "$mp3" "$app/sounds/$name.wav"
        else
            ffmpeg -nostdin -loglevel error -y -i "$mp3" -ac 1 -ar 22050 -c:a pcm_s16le "$app/sounds/$name.wav"
        fi
    done
fi
echo "staged $dir: $(find "$app" -type f | wc -l | tr -d ' ') files"
