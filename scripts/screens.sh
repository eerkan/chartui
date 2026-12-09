#!/bin/sh
# Draws the screenshots the README shows, from live data, into assets/ as lossless WebP.
#
#   usage: scripts/screens.sh [name ...]
#
# Without a name every screenshot is drawn; a name is the file name in assets/ without
# `.webp`. The frames come from the exchange, so the network has to reach it, and each frame
# waits a few seconds for its data. Nothing of the user is read: the account keys are left out,
# and so are the settings and the paper file. A picture is twice the size of the terminal when
# the README shows it alone, and once when it is one of a row of smaller ones. Needs Google
# Chrome (scripts/html2png.sh) and cwebp (Homebrew: webp).
set -eu

root=$(cd "$(dirname "$0")/.." && pwd)
assets=$root/assets
snapshot=$root/target/debug/examples/snapshot
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

# Seconds a frame waits for the live data
wait_secs=25
# The screenshots to draw; empty means all of them
only=$*

command -v cwebp >/dev/null 2>&1 || {
    echo "cwebp is not installed (brew install webp)" >&2
    exit 1
}
command -v cargo >/dev/null 2>&1 || PATH="$HOME/.cargo/bin:$PATH"
export PATH
(cd "$root" && cargo build --features dev --example snapshot)

# Draws one screenshot:
#
#   "name WxH scale crop [options of the snapshot]"
#
# `crop` is `-` for the whole frame, or the part of it the README shows, as
# `x,y,width,height` in cells counted from the top left corner.
draw() {
    set -- $1
    name=$1
    if [ -n "$only" ]; then
        case " $only " in
            *" $name "*) ;;
            *) return 0 ;;
        esac
    fi
    size=$2
    scale=$3
    crop=$4
    shift 4
    html=$work/$name.html
    # The history of the exchange can be late; a frame that came without candles is drawn again
    attempt=0
    while :; do
        attempt=$((attempt + 1))
        env -u CHARTUI_API_KEY -u CHARTUI_API_SECRET -u TUI_BTC_API_KEY -u TUI_BTC_API_SECRET \
            CHARTUI_NO_CONFIG=1 CHARTUI_NO_NOTIFY=1 \
            CHARTUI_PAPER="$work/paper.toml" CHARTUI_EXPORT_DIR="$work" \
            "$snapshot" "$size" "$html" --live "$wait_secs" "$@" 2> "$work/$name.log"
        grep -q ' 0 candles ' "$work/$name.log" || break
        if [ "$attempt" -ge 3 ]; then
            echo "$name: the exchange sent no candles; draw it again later" >&2
            exit 1
        fi
    done
    cat "$work/$name.log" >&2
    "$root/scripts/html2png.sh" "$html" "$work/$name.png" "$scale"
    if [ "$crop" = - ]; then
        cwebp -quiet -lossless -m 6 -z 9 "$work/$name.png" -o "$assets/$name.webp"
        return 0
    fi
    # The size of a cell in pixels, as the snapshot wrote it in its HTML
    cell=$(sed -n 's/.*snapshot: [0-9]*x[0-9]* cells, \([0-9]*\)x\([0-9]*\) px.*/\1 \2/p' "$html")
    set -- $(echo "$crop" | tr ',' ' ')
    x=$1
    y=$2
    width=$3
    height=$4
    set -- $cell
    cwebp -quiet -lossless -m 6 -z 9 \
        -crop "$((x * $1 * scale))" "$((y * $2 * scale))" \
        "$((width * $1 * scale))" "$((height * $2 * scale))" \
        "$work/$name.png" -o "$assets/$name.webp"
}

# Draws its screenshots at the same time, and stops the script when one of them fails
group() {
    pids=
    for screenshot in "$@"; do
        draw "$screenshot" &
        pids="$pids $!"
    done
    failed=0
    for pid in $pids; do
        wait "$pid" || failed=1
    done
    [ "$failed" = 0 ] || exit 1
}

# ---- The charts of BTC/USDT, shown alone ---------------------------------------------------

group \
    "chart-main 200x54 2 -" \
    "timeframes-mtf 200x54 2 - --split mtf" \
    "chart-indicators 200x54 2 - --tf 2 --ema --bb --vwap --sub macd" \
    "chart-ichimoku 200x54 2 - --tf 2 --ichi --structure" \
    "chart-drawings 200x54 2 - --tf 2 --drawings --ruler --fib --vpvr" \
    "interface-turkish 200x54 2 - --tf 2 --lang tr --ema --vwap"

# ---- The windows, shown alone --------------------------------------------------------------

group \
    "heatmap 170x46 2 - --tf 3 --heatmap" \
    "backtest 170x46 2 - --tf 3 --backtest" \
    "command-palette 170x46 2 0,39,170,7 --cmd" \
    "alerts 170x46 2 50,13,70,21 --alert"

# ---- The rows of smaller pictures ----------------------------------------------------------

group \
    "timeframe-1w 200x54 1 - --tf 0" \
    "timeframe-1d 200x54 1 - --tf 1" \
    "timeframe-4h 200x54 1 - --tf 2" \
    "timeframe-1h 200x54 1 - --tf 3" \
    "chart-renko 200x54 1 - --tf 3 --mode renko" \
    "chart-replay 200x54 1 - --tf 2 --replay 150 --ema"

group \
    "scanner 170x46 1 - --tf 3 --scanner" \
    "exchanges 170x46 1 - --tf 3 --exchanges" \
    "depth 170x46 1 - --tf 3 --depth" \
    "funding 170x46 1 - --tf 3 --funding" \
    "backtest-matrix 170x46 1 - --tf 3 --matrix" \
    "position 170x46 1 - --tf 3 --position"

group \
    "theme-binance 120x32 1 - --tf 3" \
    "theme-catppuccin 120x32 1 - --tf 3 --theme catppuccin" \
    "theme-tokyo 120x32 1 - --tf 3 --theme tokyo" \
    "theme-amber 120x32 1 - --tf 3 --theme amber" \
    "theme-mono 120x32 1 - --tf 3 --theme mono" \
    "theme-light 120x32 1 - --tf 3 --theme light"
