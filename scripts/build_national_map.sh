#!/usr/bin/env bash
# Build the nationwide cave map site from every results/<state>/ folder.
#
#   scripts/build_national_map.sh OUT_DIR [EXTRA_DIR]
#
# EXTRA_DIR (optional) holds what is not in git:
#   ky/  tn/             Kentucky and Tennessee .cells.bin grids (from the
#                        project-file archives under build/handover/)
#   fl-cave-map.html     Florida and Kansas state maps (their heat images
#   ks-cave-map.html     stand in for the missing .cells.bin grids)
#   known/*.geojson      extra known openings (KGS Kentucky openings,
#                        nationwide OSM entrances from
#                        scripts/overture_cave_entrances.py)
#
# Set KARST_MAP_PASSWORD to encrypt every data file; the page then asks for
# the password. Without it the site is plain and anyone who can reach it can
# read the candidate locations.
set -euo pipefail
cd "$(dirname "$0")/.."
OUT=${1:?usage: build_national_map.sh OUT_DIR [EXTRA_DIR]}
EXTRA=${2:-}

args=()
for d in results/*/; do
  s=$(basename "$d")
  dirs=$d
  [ "$s" = kentucky ] && [ -d "$EXTRA/ky" ] && dirs="$dirs,$EXTRA/ky"
  [ "$s" = tennessee ] && [ -d "$EXTRA/tn" ] && dirs="$dirs,$EXTRA/tn"
  args+=(--run "$s=$dirs")
done
[ -f "$EXTRA/fl-cave-map.html" ] && args+=(--heat-html "florida=$EXTRA/fl-cave-map.html")
[ -f "$EXTRA/ks-cave-map.html" ] && args+=(--heat-html "kansas=$EXTRA/ks-cave-map.html")
while IFS= read -r k; do args+=(--known "$k"); done < <(
  find results -name '*cave*.geojson' ! -name '*.cands.geojson' | sort
  [ -n "$EXTRA" ] && [ -d "$EXTRA/known" ] && find "$EXTRA/known" -name '*.geojson' | sort
)
pw=()
[ -n "${KARST_MAP_PASSWORD:-}" ] && pw=(--password-env KARST_MAP_PASSWORD)

rm -rf "$OUT"
cargo run --release -q -p karst-cli -- national-map "${args[@]}" "${pw[@]}" \
  --meta site/states.json --title "Cave finder: known and suspected caves" -o "$OUT"
