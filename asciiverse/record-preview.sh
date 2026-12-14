#!/bin/sh
# Records the catalog preview, asciiverse/terminal-orbit.cast: 100x30
# (hub/RECORDING.md). The title, the first briefing, then Earth in the
# default Mosaic surface, G for the orbit autopilot down into standard
# orbit, and C for the second orbit shot. Runs from the repo root, where
# the planet maps are (maps/); a throwaway HOME keeps real saves and
# settings untouched. The take is re-encoded at 15 fps (aftershock's
# recast.py): about 9 MB instead of 25. Needs pyte.
#
#   cargo build --release && sh asciiverse/record-preview.sh
set -eu
cd "$(dirname "$0")/.."
hub=${HUB:-../../hub}
recast=${RECAST:-../aftershock/asciiverse/recast.py}
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
HOME=$tmp XDG_DATA_HOME=$tmp/d XDG_STATE_HOME=$tmp/s XDG_CONFIG_HOME=$tmp/c \
  python3 "$hub/tools/castrec.py" "$tmp/raw.cast" . \
  "w3;kenter;w4;kenter;w5;kg;w14;kc;w10" -- ./target/release/terminal-orbit
python3 "$recast" "$tmp/raw.cast" asciiverse/terminal-orbit.cast 15 8
ls -la asciiverse/terminal-orbit.cast
