#!/bin/sh
# Converts the HTML written by the `snapshot` example to PNG (Chrome in the background).
#
#   usage: scripts/html2png.sh <input.html> <output.png> [scale]
#
# With scale 2 the image is rendered at twice the resolution (the default).
set -eu

in=$1
out=$2
scale=${3:-2}

# Read the cell size from the file: "<!-- chartui snapshot: 200x52 cells, 9x18 px -->"
size=$(sed -n 's/.*snapshot: \([0-9]*\)x\([0-9]*\) cells, \([0-9]*\)x\([0-9]*\) px.*/\1 \2 \3 \4/p' "$in")
[ -n "$size" ] || { echo "not a chartui snapshot file: $in" >&2; exit 1; }
set -- $size
width=$(( $1 * $3 ))
height=$(( $2 * $4 ))

chrome=${CHROME:-/Applications/Google Chrome.app/Contents/MacOS/Google Chrome}
[ -x "$chrome" ] || { echo "Chrome not found: $chrome (set the path with CHROME=...)" >&2; exit 1; }

# Run with a temporary profile, independent of the user's real Chrome profile
profile=$(mktemp -d)
trap 'rm -rf "$profile"' EXIT

"$chrome" --headless=new --disable-gpu --hide-scrollbars --no-first-run --no-default-browser-check \
  --user-data-dir="$profile" --force-device-scale-factor="$scale" \
  --window-size="$width,$height" --screenshot="$out" "file://$in" >/dev/null 2>&1

echo "$out ($(( width * scale ))x$(( height * scale )) px)"
