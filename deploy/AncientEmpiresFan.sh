#!/bin/sh
# Name: Ancient Empires II Fan
# Author: Primitive AI
# DontUseFBInk

app=/mnt/us/ancient-empires-fan/bin/ae2-kindle
[ -x "$app" ] || exit 1
export FONTCONFIG_FILE=/mnt/us/ancient-empires-fan/fonts.conf
if [ -n "${KL_NATIVE_APP_RUN:-}" ]; then
    cp "$app" "$KL_NATIVE_APP_RUN/run" && chmod 755 "$KL_NATIVE_APP_RUN/run" || exit 1
    cd / || exit 1
    exec "$KL_NATIVE_APP_RUN/run"
fi

# Launchers without a shared RAM work directory start a temporary copy of this entry.
case "$0" in
    /var/tmp/primitive-ancient-empires-fan.*/launch) work=${0%/launch} ;;
    *)
        work=$(mktemp -d /var/tmp/primitive-ancient-empires-fan.XXXXXX) || exit 1
        if ! cp "$0" "$work/launch"; then
            rmdir "$work"
            exit 1
        fi
        cd / || exit 1
        exec /bin/sh "$work/launch"
        ;;
esac
trap 'rm -rf "$work"' EXIT
cp "$app" "$work/run" && chmod 755 "$work/run" || exit 1
"$work/run"
