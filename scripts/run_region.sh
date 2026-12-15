#!/usr/bin/env bash
# Run the Kentucky and Tennessee cave-entrance scoring on this machine, then
# build the private map. Safe to stop (Ctrl-C) and start again: finished jobs
# are skipped. See docs/RUN_LOCAL.md.
#
# Usage: scripts/run_region.sh [ky|tn|al|or|map|all]   (default: all; al and or are not in all)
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

if [ "$STEP" = al ]; then
  # Alabama: USGS 3DEP 1 m, north Alabama (UTM northing >= 3,700 km), jobs
  # ordered nearest Jackson County first, terrain-only model as for Tennessee.
  run_jobs al_jobs.tsv al_out --model ky_terrain.json --openings al_caves.geojson --factor 1
fi

if [ "$STEP" = or ]; then
  # Oregon: USGS 3DEP 1 m in four boxes (Oregon Caves marble; Bend/Newberry,
  # Fort Rock/Christmas Valley and Klamath lava-tube country). Lava tubes are
  # not karst: the Kentucky terrain model is untested there.
  run_jobs or_jobs.tsv or_out --model ky_terrain.json --openings or_caves.geojson --factor 1
fi

if [ "$STEP" = map ] || [ "$STEP" = all ]; then
  runs=()
  [ -d ky_out ] && runs+=(--run ky_out=Kentucky)
  [ -d tn_out ] && runs+=(--run tn_out=Tennessee)
  [ -d al_out ] && runs+=(--run al_out=Alabama)
  [ -d or_out ] && runs+=(--run or_out=Oregon)
  known=()
  for k in openings.geojson tn_caves.geojson al_caves.geojson or_caves.geojson; do
    [ -f "$k" ] && known+=(--known "$k")
  done
  "$BIN" region-map "${runs[@]}" "${known[@]}" \
    --title "Cave map" -o cave-map.html
  echo "Map written to $RUN_DIR/cave-map.html (private: it holds candidate cave locations)."
fi
