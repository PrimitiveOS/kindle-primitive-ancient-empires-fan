#!/bin/sh
# build.sh FREEJ2ME_API_JAR OUTPUT_JAR
set -eu

if [ "$#" -ne 2 ]; then
    printf 'Usage: %s FREEJ2ME_API_JAR OUTPUT_JAR\n' "$0" >&2
    exit 2
fi

api=$1
output=$2
fixture=$(CDPATH= cd "$(dirname "$0")" && pwd)
work=$(mktemp -d "${TMPDIR:-/tmp}/ae2-runtime-probe.XXXXXX")
trap 'rm -rf "$work"' EXIT

javac=javac
jar=jar
if [ -n "${JAVA_HOME:-}" ]; then
    javac=$JAVA_HOME/bin/javac
    jar=$JAVA_HOME/bin/jar
fi

mkdir "$work/classes"
"$javac" --release 8 -encoding UTF-8 -proc:none -classpath "$api" \
    -d "$work/classes" "$fixture/RuntimeProbe.java"
"$jar" cfm "$work/runtime-probe.jar" "$fixture/MANIFEST.MF" -C "$work/classes" .
mkdir -p "$(dirname "$output")"
install -m 644 "$work/runtime-probe.jar" "$output"
