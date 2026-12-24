#!/bin/sh
# Opens the window that installs the app. "Install Glimpi" starts this.
# Programs can't be started from most USB sticks, so it runs a copy.
cd "$(dirname "$0")" || exit 1

if [ "$(uname -m)" != "aarch64" ]; then
    zenity --error --title="Glimpi" \
        --text="Glimpi needs the 64-bit version of Raspberry Pi OS."
    exit 1
fi

copy="$(mktemp -d)" || exit 1
trap 'rm -rf "$copy"' EXIT
cp glimpi "$copy/glimpi"
chmod +x "$copy/glimpi"
"$copy/glimpi" --setup
