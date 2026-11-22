# Generates copyright-free test media with FFmpeg (Windows / PowerShell).
# Usage: .\scripts\make-test-media.ps1 [-Out test-media]
param([string]$Out = "test-media")
$ErrorActionPreference = "Stop"
New-Item -ItemType Directory -Force -Path $Out | Out-Null
function ff { & ffmpeg -v error -y @args; if ($LASTEXITCODE -ne 0) { throw "ffmpeg failed" } }

ff -f lavfi -i "smptebars=size=640x360" -frames:v 1 "$Out/colorbars.png"
ff -f lavfi -i "testsrc2=duration=3:size=160x120:rate=10" "$Out/testsrc.gif"
ff -f lavfi -i "testsrc=duration=10:size=640x360:rate=30" -f lavfi -i "sine=frequency=440:duration=10" `
   -c:v libx264 -pix_fmt yuv420p -c:a aac -shortest "$Out/cfr_audio.mp4"
ff -f lavfi -i "testsrc=duration=5:size=320x180:rate=30" -c:v libvpx-vp9 "$Out/cfr_vp9.webm"
Write-Host "Wrote test media to $Out"
