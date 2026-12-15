#!/usr/bin/env bash
# Run the Kentucky and Tennessee cave-entrance scoring on this machine, then
# build the private map. Safe to stop (Ctrl-C) and start again: finished jobs
# are skipped. See docs/RUN_LOCAL.md.
#
# Usage: scripts/run_region.sh [ky|tn|oh|ca|nj|map|all]   (default: all)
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

if [ "$STEP" = oh ]; then
  # Ohio: USGS 3DEP 1 m on a hand-drawn carbonate karst mask (Bellevue-Castalia,
  # west-central Silurian belt, Columbus Limestone, Adams/Highland), nearest
  # known cave areas first, terrain-only model; known caves from OpenStreetMap.
  run_jobs oh_jobs.tsv oh_out --model ky_terrain.json --openings oh_caves.geojson --factor 1
fi

if [ "$STEP" = ca ]; then
  # California: USGS 3DEP 1 m on a hand-drawn mask (Sierra foothill marble belt,
  # Sequoia/Kings Canyon marble, McCloud Limestone at Shasta Lake, Lava Beds lava
  # tubes), nearest known caves first, terrain-only Kentucky model.
  run_jobs ca_jobs.tsv ca_out --model ky_terrain.json --openings ca_caves.geojson --factor 1
fi

if [ "$STEP" = nj ]; then
  # New Jersey: USGS 3DEP 1 m on a hand-drawn mask of the Kittatinny Valley and
  # Highlands carbonate valleys, terrain-only Kentucky model.
  run_jobs nj_jobs.tsv nj_out --model ky_terrain.json --openings nj_caves.geojson --factor 1
fi

if [ "$STEP" = map ] || [ "$STEP" = all ]; then
  runs=(--run ky_out=Kentucky)
  [ -d tn_out ] && runs+=(--run tn_out=Tennessee)
  [ -d oh_out ] && runs+=(--run oh_out=Ohio --known oh_caves.geojson)
  [ -d ca_out ] && runs+=(--run ca_out=California --known ca_caves.geojson)
  [ -d nj_out ] && runs+=(--run nj_out=New\ Jersey --known nj_caves.geojson)
  "$BIN" region-map "${runs[@]}" --known openings.geojson --known tn_caves.geojson \
    --title "Kentucky and Tennessee cave map" -o cave-map.html
  echo "Map written to $RUN_DIR/cave-map.html (private: it holds candidate cave locations)."
fi
