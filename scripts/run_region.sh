#!/usr/bin/env bash
# Run the Kentucky and Tennessee cave-entrance scoring on this machine, then
# build the private map. Safe to stop (Ctrl-C) and start again: finished jobs
# are skipped. See docs/RUN_LOCAL.md.
#
# Usage: scripts/run_region.sh [ky|tn|ar|nv|wy|sc|map|all]   (default: all; ar runs only when asked)
# Environment:
#   RUN_DIR   folder holding the unpacked run inputs (default: ./run)
#   WORKERS   parallel workers (default: number of CPU cores)
set -euo pipefail

STEP="${1:-all}"
REPO="$(cd "$(dirname "$0")/.." && pwd)"
RUN_DIR="${RUN_DIR:-$PWD/run}"
BIN="$REPO/target/release/karst"
if command -v nproc >/dev/null; then CORES=$(nproc); else CORES=$(sysctl -n hw.ncpu); fi
WORKERS="${WORKERS:-$CORES}"

[ -x "$BIN" ] || (cd "$REPO" && cargo build --release)
cd "$RUN_DIR"
mkdir -p logs

# run_jobs <jobs.tsv> <out dir> <extra args...>
run_jobs() {
  local jobs="$1" out="$2"; shift 2
  local pids=()
  for ((i = 0; i < WORKERS; i++)); do
    # One thread per worker: several single-threaded workers use the cores best
    # and let downloads overlap with computing.
    RAYON_NUM_THREADS=1 "$BIN" region-run --jobs "$jobs" --out "$out" \
      --work "work_$(basename "$out")" --shard "$i/$WORKERS" "$@" \
      >> "logs/$(basename "$out")_$i.log" 2>&1 &
    pids+=($!)
  done
  trap 'kill "${pids[@]}" 2>/dev/null' INT TERM
  local total; total=$(wc -l < "$jobs")
  while kill -0 "${pids[@]}" 2>/dev/null; do
    sleep 60
    echo "$(date +%H:%M) $(basename "$out"): $(ls "$out"/*.done.json 2>/dev/null | wc -l | tr -d ' ') of $total jobs done"
  done
  wait || true
  echo "$(basename "$out"): $(ls "$out"/*.done.json 2>/dev/null | wc -l | tr -d ' ') of $total jobs done"
  echo "Jobs that failed (network errors) are retried by running the script again."
}

if [ "$STEP" = ky ] || [ "$STEP" = all ]; then
  run_jobs ky_jobs.tsv ky_out --model ky_model.json --openings openings.geojson \
    --sinkholes sinkhole_pts.geojson --springs springs.geojson
fi

if [ "$STEP" = tn ] || [ "$STEP" = all ]; then
  # Tennessee: USGS 3DEP 1 m, scored at full resolution with the terrain-only model.
  run_jobs tn_jobs.tsv tn_out --model ky_terrain.json --openings tn_caves.geojson --factor 1
fi

if [ "$STEP" = ar ]; then
  # Arkansas Ozark Plateaus: USGS 3DEP 1 m, terrain-only Kentucky model, full
  # resolution. Jobs are ordered nearest known caves first. See docs/ARKANSAS.md.
  run_jobs ar_jobs.tsv ar_out --model ky_terrain.json --openings ar_caves.geojson --factor 1
fi

if [ "$STEP" = nv ]; then
  # Eastern Nevada carbonate ranges: USGS 3DEP 1 m, terrain-only Kentucky
  # model, full resolution, nearest known caves first. See docs/NEVADA.md.
  run_jobs nv_jobs.tsv nv_out --model ky_terrain.json --openings nv_caves.geojson --factor 1
fi

if [ "$STEP" = wy ]; then
  # Wyoming, second half (Laramie Range and Casper Mountain, lines 363-505 of
  # the Wyoming job list, run last line first). See results/wyoming/README.md.
  run_jobs wy_jobs.tsv wy_out --model ky_terrain.json --openings wy_caves.geojson --factor 1
fi

if [ "$STEP" = sc ]; then
  # South Carolina Santee Limestone belt: USGS 3DEP 1 m, terrain-only Kentucky
  # model, full resolution, nearest Santee Cave first. See results/south-carolina/README.md.
  run_jobs sc_jobs.tsv sc_out --model ky_terrain.json --openings sc_caves.geojson --factor 1
fi

if [ "$STEP" = map ] || [ "$STEP" = all ]; then
  runs=(--run ky_out=Kentucky)
  [ -d tn_out ] && runs+=(--run tn_out=Tennessee)
  [ -d ar_out ] && runs+=(--run ar_out=Arkansas)
  [ -d nv_out ] && runs+=(--run nv_out=Nevada)
  [ -d sc_out ] && runs+=(--run sc_out=South\ Carolina)
  "$BIN" region-map "${runs[@]}" --known openings.geojson --known tn_caves.geojson \
    --title "Kentucky and Tennessee cave map" -o cave-map.html
  echo "Map written to $RUN_DIR/cave-map.html (private: it holds candidate cave locations)."
fi
