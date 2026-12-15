#!/usr/bin/env bash
# Run the Kentucky and Tennessee cave-entrance scoring on this machine, then
# build the private map. Safe to stop (Ctrl-C) and start again: finished jobs
# are skipped. See docs/RUN_LOCAL.md.
#
# Usage: scripts/run_region.sh [ky|tn|<state code>|map|all]   (default: all = ky, tn, map)
#   State codes (run only when named): al ar ca mo nj nv oh or sc wy
#   Each <code> step reads <code>_jobs.tsv and <code>_caves.geojson from RUN_DIR and
#   writes <code>_out/, using the terrain-only Kentucky model at full resolution.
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

# Single-state USGS 3DEP 1 m runs: terrain-only Kentucky model, full resolution,
# jobs ordered nearest known caves first. Masks and notes are in each
# results/<state>/README.md (Arkansas: docs/ARKANSAS.md).
#   al  north Alabama (UTM northing >= 3,700 km), nearest Jackson County first
#   ar  Arkansas Ozark Plateaus (Springfield/Salem plateaus)
#   ca  California: Sierra foothill and Sequoia marble, McCloud Limestone, Lava Beds
#   mo  Missouri Ozarks and NE bluffs
#   nj  New Jersey Kittatinny Valley and Highlands carbonate valleys
#   nv  eastern Nevada carbonate ranges and Spring Mountains
#   oh  Ohio carbonate karst (Bellevue-Castalia, Silurian belt, Columbus Ls, Adams/Highland)
#   or  Oregon Caves marble, Bend/Newberry, Fort Rock, Klamath lava tubes (lava tubes
#       are not karst: the Kentucky model is untested there)
#   sc  South Carolina Santee Limestone belt
#   wy  Wyoming Madison Limestone belt
STATES="al ar ca mo nj nv oh or sc wy"
state_name() {
  case "$1" in
    al) echo Alabama ;; ar) echo Arkansas ;; ca) echo California ;;
    mo) echo Missouri ;; nj) echo "New Jersey" ;; nv) echo Nevada ;;
    oh) echo Ohio ;; or) echo Oregon ;; sc) echo "South Carolina" ;;
    wy) echo Wyoming ;;
  esac
}
case " $STATES " in
  *" $STEP "*)
    run_jobs "${STEP}_jobs.tsv" "${STEP}_out" --model ky_terrain.json \
      --openings "${STEP}_caves.geojson" --factor 1 ;;
esac

if [ "$STEP" = map ] || [ "$STEP" = all ]; then
  runs=()
  [ -d ky_out ] && runs+=(--run ky_out=Kentucky)
  [ -d tn_out ] && runs+=(--run tn_out=Tennessee)
  known=()
  for k in openings.geojson tn_caves.geojson; do
    [ -f "$k" ] && known+=(--known "$k")
  done
  for code in $STATES; do
    [ -d "${code}_out" ] && runs+=(--run "${code}_out=$(state_name "$code")")
    [ -f "${code}_caves.geojson" ] && known+=(--known "${code}_caves.geojson")
  done
  # ${a[@]+...} keeps empty arrays safe under set -u on macOS bash 3.2.
  "$BIN" region-map ${runs[@]+"${runs[@]}"} ${known[@]+"${known[@]}"} \
    --title "Cave map" -o cave-map.html
  echo "Map written to $RUN_DIR/cave-map.html (private: it holds candidate cave locations)."
fi
