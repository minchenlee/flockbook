#!/bin/sh
# Renders the Resources launch video on your machine: brag.mp4 (16:9, 1920x1080) and brag-4x5.mp4 (4:5, 1080x1350),
# each with its poster as frame 0 and as a .jpg, into brag-output/.
#
# Needs: Node 18+, ffmpeg, Python 3 with numpy, and the music at work/track/minimal-abstraction.mp3
# (not in the repo). The first run installs Playwright and its Chromium into work/node_modules (not committed).
#
#   sh brag-output/work/make.sh                 # both formats, frames captured at 2x (the finished look)
#   FORMATS=169 sh brag-output/work/make.sh     # 16:9 only; FORMATS=45 for 4:5 only
#   DSF=1 sh brag-output/work/make.sh           # capture at 1x: 3-4x faster, softer text in close-ups (for trying music)
#   JOBS=6 sh brag-output/work/make.sh          # browsers in parallel (default: the number of CPUs)
set -e
cd "$(dirname "$0")"
FORMATS=${FORMATS:-"169 45"}
DSF=${DSF:-2}
JOBS=${JOBS:-$(sysctl -n hw.ncpu 2>/dev/null || nproc)}
TOTAL=${TOTAL:-956}      # frames: 30 fps x 31.846 s (69 beats at 130 BPM, timemap.json)
POSTER=${POSTER:-0357}   # "All of them, one shortcut away. ⌘⇧R": the list open, settled

[ -f track/minimal-abstraction.mp3 ] || { echo "Put the track at $(pwd)/track/minimal-abstraction.mp3 first." >&2; exit 1; }
if [ ! -d node_modules/playwright ]; then
  npm install --no-save --no-package-lock playwright@1.49.1
  npx playwright install chromium
fi

echo "music"; python3 soundtrack.py

render() {   # $1: 169 or 45, $2: frames folder
  rm -rf "$2"; per=$(( (TOTAL + JOBS - 1) / JOBS )); i=0
  while [ $i -lt "$JOBS" ]; do
    s=$(( i * per )); e=$(( (i + 1) * per )); [ $e -gt "$TOTAL" ] && e=$TOTAL
    [ $s -lt $e ] && FORMAT=$1 TIMEMAP=timemap.json DSF=$DSF FRAMES=$2 START=$s END=$e node render.mjs all > "render_$1_$i.log" 2>&1 &
    i=$(( i + 1 ))
  done
  wait
  n=$(ls "$2" | wc -l | tr -d ' '); [ "$n" -eq "$TOTAL" ] || { echo "$2: $n of $TOTAL frames; see render_$1_*.log" >&2; exit 1; }
}

encode() {   # $1: frames folder, $2: size, $3: output name
  cp "$1/f0000.jpg" "$1/first.jpg"; cp "$1/f$POSTER.jpg" "$1/f0000.jpg"   # the poster as frame 0, for thumbnails
  ffmpeg -loglevel error -y -framerate 30 -i "$1/f%04d.jpg" -i music.wav -vf "scale=$2:flags=lanczos,format=yuv420p" \
    -c:v libx264 -preset slow -crf 16 -c:a aac -b:a 256k -shortest -movflags +faststart "../$3.mp4"
  mv "$1/first.jpg" "$1/f0000.jpg"
  ffmpeg -loglevel error -y -i "$1/f$POSTER.jpg" -vf "scale=$2:flags=lanczos" -q:v 2 "../$3.jpg"
  echo "$3.mp4: $(ffprobe -v error -show_entries format=duration -of csv=p=0 "../$3.mp4") s"
}

for f in $FORMATS; do
  case $f in
    169) echo "16:9 frames ($TOTAL)"; render 169 frames; encode frames 1920:1080 brag ;;
    45)  echo "4:5 frames ($TOTAL)"; render 45 frames45; encode frames45 1080:1350 brag-4x5 ;;
    *)   echo "unknown format $f (169 or 45)" >&2; exit 1 ;;
  esac
done
