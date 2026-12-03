#!/bin/sh
# `snapshot` örneğinin ürettiği HTML'i PNG'ye çevirir (arka planda Chrome).
#
#   kullanım: scripts/html2png.sh <giriş.html> <çıkış.png> [ölçek]
#
# Ölçek 2 olduğunda görüntü iki kat çözünürlükte üretilir (varsayılan).
set -eu

in=$1
out=$2
scale=${3:-2}

# Dosya adındaki hücre boyutunu oku: "<!-- tui-btc snapshot: 200x52 hücre, 9x18 px -->"
size=$(sed -n 's/.*snapshot: \([0-9]*\)x\([0-9]*\) hücre, \([0-9]*\)x\([0-9]*\) px.*/\1 \2 \3 \4/p' "$in")
[ -n "$size" ] || { echo "bu bir tui-btc snapshot dosyası değil: $in" >&2; exit 1; }
set -- $size
width=$(( $1 * $3 ))
height=$(( $2 * $4 ))

chrome=${CHROME:-/Applications/Google Chrome.app/Contents/MacOS/Google Chrome}
[ -x "$chrome" ] || { echo "Chrome bulunamadı: $chrome (CHROME=... ile yol verin)" >&2; exit 1; }

# Kullanıcının gerçek Chrome profilinden bağımsız, geçici bir profille çalış
profile=$(mktemp -d)
trap 'rm -rf "$profile"' EXIT

"$chrome" --headless=new --disable-gpu --hide-scrollbars --no-first-run --no-default-browser-check \
  --user-data-dir="$profile" --force-device-scale-factor="$scale" \
  --window-size="$width,$height" --screenshot="$out" "file://$in" >/dev/null 2>&1

echo "$out ($(( width * scale ))x$(( height * scale )) px)"
