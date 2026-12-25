#!/bin/sh
# Build the install bundle for both Rust ports and, with --host, install it on a Kindle.
#
# Usage: scripts/kindle-bundle.sh --bins <dir with ae1-native and ae2-native for ARMHF> --out <bundle.tar>
#                                 [--host <ip>]
#
# Needs Node (exports the data) and afconvert (macOS) or ffmpeg (makes the WAV sounds).
# The bundle holds, for each game, the binary, the Launcher entry, the tile icon
# made from the release's own launcher icon (scripts/apk-icon.py), game.tar with the web
# edition's files and the data exported from them, and the second game's sounds as WAV (sounds/),
# staged by scripts/stage-port.sh. Game art, maps and icons come from the copies in upstream/
# and are never kept in this repository.
# On the Kindle, install.sh refuses while a game is open, replaces those files by
# checksum-verified copies, keeps settings, saves and user maps, and restarts the
# Launcher so the entries appear. With --host this script uploads and runs it
# (ssh asks for the password twice).
set -eu

repo=$(cd "$(dirname "$0")/.." && pwd)
bins=""
out=""
host=""
while [ $# -gt 0 ]; do
    case "$1" in
        --bins) bins=$2; shift 2 ;;
        --out) out=$2; shift 2 ;;
        --host) host=$2; shift 2 ;;
        *) echo "unknown argument: $1" >&2; exit 2 ;;
    esac
done
[ -n "$bins" ] && [ -n "$out" ] || { sed -n '2,6p' "$0" >&2; exit 2; }
for b in ae1-native ae2-native; do
    [ -x "$bins/$b" ] || { echo "missing $bins/$b (cargo zigbuild --release -p $b --target armv7-unknown-linux-musleabihf)" >&2; exit 1; }
done
bins=$(cd "$bins" && pwd)

stage=$(mktemp -d "${TMPDIR:-/tmp}/ae-bundle.XXXXXX")
trap 'rm -rf "$stage"' EXIT
root="$stage/ae-install"
# the same staging as the Store packages (scripts/stage-port.sh)
AE_BIN="$bins/ae1-native" sh "$repo/scripts/stage-port.sh" ae1 armhf "$root" >/dev/null
AE_BIN="$bins/ae2-native" sh "$repo/scripts/stage-port.sh" ae2 armhf "$root" >/dev/null

cat > "$root/install.sh" <<'EOF'
#!/bin/sh
# Install both Ancient Empires ports from this folder into /mnt/us (run on the Kindle).
set -e
here=$(cd "$(dirname "$0")" && pwd)
cd "$here"
sha256sum -c SHA256SUMS >/dev/null || { echo "checksums do not match; nothing installed"; exit 1; }
# a game in front (the supervisor's app.pid and app-request) is left alone: close it first
run=/var/tmp/kl
pid=$(cat "$run/app.pid" 2>/dev/null || true)
if [ -n "$pid" ] && kill -0 "$pid" 2>/dev/null && grep -q 'AncientEmpires.*Rust\.sh' "$run/app-request" 2>/dev/null; then
    echo "a game is open; close it, then install again"
    exit 1
fi
for app in ancient-empires-1 ancient-empires-fan; do
    dest=/mnt/us/$app
    mkdir -p "$dest/bin"
    if [ -d "$app/sounds" ]; then
        rm -rf "$dest/sounds.new"
        cp -r "$app/sounds" "$dest/sounds.new"
        rm -rf "$dest/sounds"
        mv "$dest/sounds.new" "$dest/sounds"
    fi
    for f in "$app"/bin/* "$app"/*; do
        [ -f "$f" ] || continue
        name=${f#"$app"/}
        cp "$f" "$dest/$name.new" && mv "$dest/$name.new" "$dest/$name"
    done
    chmod 755 "$dest"/bin/*
    # 0.2.4 and older kept the game files as folders; game.tar holds them now
    rm -rf "$dest/www" "$dest/data"
done
for f in documents/*.sh; do
    cp "$f" "/mnt/us/$f.new" && mv "/mnt/us/$f.new" "/mnt/us/$f"
done
sync
# the Launcher reads the entries when it starts; the supervisor starts it again
pid=$(pidof kl-launcher || true)
[ -n "$pid" ] && kill -TERM $pid
echo "installed: $(grep -c . SHA256SUMS) files"
EOF
chmod 755 "$root/install.sh"
(cd "$root" && find . -type f ! -name SHA256SUMS ! -name install.sh | sort | while read -r f; do shasum -a 256 "$f"; done > SHA256SUMS)
(cd "$stage" && COPYFILE_DISABLE=1 tar -cf "$out" ae-install)
echo "bundle: $out ($(grep -c . "$root/SHA256SUMS") files)"

if [ -n "$host" ]; then
    ssh -p 2222 "root@$host" 'cat > /mnt/us/ae-install.tar' < "$out"
    ssh -p 2222 "root@$host" 'cd /mnt/us && rm -rf ae-install && tar -xf ae-install.tar && rm ae-install.tar && sh ae-install/install.sh && rm -rf ae-install'
fi
