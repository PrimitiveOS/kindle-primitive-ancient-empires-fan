#!/bin/sh
# Name: Ancient Empires
# Icon: /mnt/us/ancient-empires-1/icon.png
# Author: Primitive AI
# DontUseFBInk
# PrimitiveUSBLease
# Wake: redraw

app=/mnt/us/ancient-empires-1/bin/ancient-empires-1-kindle
[ -x "$app" ] || exit 1
[ "${PRIMITIVE_LAUNCHER:-0}" = 1 ] && trap '' USR1
if [ -n "${KL_NATIVE_APP_RUN:-}" ]; then
    cp "$app" "$KL_NATIVE_APP_RUN/run" && chmod 755 "$KL_NATIVE_APP_RUN/run" || exit 1
    cd / || exit 1
    exec "$KL_NATIVE_APP_RUN/run"
fi

# Older launchers and the stock library start this entry without a shared RAM work directory.
case "$0" in
    /var/tmp/primitive-ancient-empires-1.*/launch) work=${0%/launch} ;;
    *)
        work=$(mktemp -d /var/tmp/primitive-ancient-empires-1.XXXXXX) || exit 1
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
