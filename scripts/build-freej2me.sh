#!/bin/sh
# build-freej2me.sh [OUTPUT_DIR]
set -eu
cd "$(dirname "$0")/.."

revision=eb4ac87e9a0b212ba701691eb67ee4892b2b1173
output=${1:-local/runtime}
mkdir -p "$output"
output=$(cd "$output" && pwd)
work=$(mktemp -d "${TMPDIR:-/tmp}/ae2-freej2me.XXXXXX")
trap 'rm -rf "$work"' EXIT

javac=javac
jar=jar
if [ -n "${JAVA_HOME:-}" ]; then
    javac=$JAVA_HOME/bin/javac
    jar=$JAVA_HOME/bin/jar
fi

git init -q "$work/source"
git -C "$work/source" fetch -q --depth 1 https://github.com/hex007/freej2me.git "$revision"
git -C "$work/source" checkout -q --detach "$revision"

mkdir "$work/classes"
cd "$work/source"
find src -type f -name '*.java' -print | LC_ALL=C sort > "$work/sources.txt"
"$javac" --release 8 -encoding UTF-8 -proc:none -d "$work/classes" @"$work/sources.txt"
cp -R META-INF "$work/classes/"
"$jar" cfe "$work/freej2me-lr.jar" org.recompile.freej2me.Libretro \
    -C "$work/classes" . -C resources .

install -m 644 "$work/freej2me-lr.jar" "$output/freej2me-lr.jar"
install -m 644 LICENSE "$output/FreeJ2ME-LICENSE"
printf 'Built FreeJ2ME %s at %s\n' "$revision" "$output/freej2me-lr.jar"
