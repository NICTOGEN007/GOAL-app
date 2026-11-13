#!/usr/bin/env bash
# Renders the scripted tour to PNGs. Usage: tools/shots.sh <data dir> <out dir> [scale]
set -euo pipefail
cd "$(dirname "$0")/.."
ROADMAP_DATA_DIR="$1" ROADMAP_TODAY="${ROADMAP_TODAY:-2026-11-12}" ROADMAP_SHOTS="$2" \
SLINT_SCALE_FACTOR="${3:-1}" SLINT_BACKEND=winit-skia-software RUST_BACKTRACE=0 \
  timeout 180 xvfb-run -a -s "-screen 0 1400x2400x24" target/debug/roadmap-desktop
