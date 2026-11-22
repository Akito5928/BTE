#!/usr/bin/env bash
# Generates copyright-free test media with FFmpeg's built-in generators.
# Usage: scripts/make-test-media.sh [output-dir]   (default: ./test-media)
set -euo pipefail
out="${1:-test-media}"
mkdir -p "$out"
ff() { ffmpeg -v error -y "$@"; }

# Still images
ff -f lavfi -i smptebars=size=640x360 -frames:v 1 "$out/colorbars.png"
ff -f lavfi -i "gradients=size=640x360:duration=1:speed=0.00001" -frames:v 1 "$out/gradient.png"
ff -f lavfi -i "color=c=white:size=320x240,format=gray" -vf "drawbox=x=40:y=40:w=240:h=160:color=black:t=fill,drawbox=x=100:y=90:w=120:h=60:color=white:t=fill" -frames:v 1 "$out/silhouette.png"
ff -f lavfi -i "color=c=0x202040:size=64x64" -vf "drawbox=x=8:y=8:w=16:h=16:color=red:t=fill,drawbox=x=40:y=8:w=16:h=16:color=yellow:t=fill,drawbox=x=8:y=40:w=48:h=8:color=lime:t=fill,scale=512:512:flags=neighbor" -frames:v 1 "$out/pixelart.png"

# Animated GIF (also used for the README demo)
ff -f lavfi -i "testsrc2=duration=3:size=160x120:rate=10" "$out/testsrc.gif"

# Video: constant frame rate with audio, bright/dark/high-contrast variants
ff -f lavfi -i "testsrc=duration=10:size=640x360:rate=30" -f lavfi -i "sine=frequency=440:duration=10" \
   -c:v libx264 -pix_fmt yuv420p -c:a aac -shortest "$out/cfr_audio.mp4"
ff -f lavfi -i "testsrc=duration=5:size=320x180:rate=30" -c:v libvpx-vp9 "$out/cfr_vp9.webm"
ff -f lavfi -i "color=c=0x101010:size=320x180:rate=30:duration=5,drawbox=x='mod(t*60,300)':y=70:w=20:h=40:color=white:t=fill" \
   -c:v libx264 -pix_fmt yuv420p "$out/dark_motion.mp4"
ff -f lavfi -i "color=c=black:size=320x180:rate=30:duration=5,drawbox=x='mod(t*120,300)':y=0:w=20:h=180:color=white:t=fill" \
   -c:v libx264 -pix_fmt yuv420p "$out/high_contrast.mkv"

# Variable frame rate: keep an irregular subset of frames with their original timestamps
ff -i "$out/cfr_audio.mp4" -an -vf "select='lt(mod(n,10),3)+gte(mod(n,10),8)'" -fps_mode passthrough \
   -c:v libx264 -pix_fmt yuv420p "$out/vfr.mp4"

# Rotation metadata (a "portrait" phone video)
ff -display_rotation 90 -i "$out/dark_motion.mp4" -c copy "$out/rotated.mp4"

echo "Wrote test media to $out/"
ls -la "$out"
