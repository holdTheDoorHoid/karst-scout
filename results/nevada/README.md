# Eastern Nevada run (carbonate ranges)

Started in the cloud on 2026-12-15 at 04:20 UTC with 4 workers. Results are
pushed here as jobs finish (private: candidate cave locations, never make
them public). `STATUS.md` gives the count at the last push.

## What was run

* **Area:** rectangles around five carbonate ranges
  (`inputs/nv_mask.geojson`): Snake Range (Lehman Caves, Great Basin NP),
  Schell Creek, Egan, Pahranagat and the Spring Mountains. The boxes are rough
  and include some non-carbonate ground.
* **DEM:** USGS 3DEP 1 m, all `NV_` projects (3,785 tiles in
  `nv_index.csv`), 194 jobs in the boxes, mostly NV_EastCentral_2021_D21.
  The EPSG code comes from the filename (`USGS_1M_11_...` = EPSG 26911), in
  `nv_epsg.csv`.
* **Model:** `ky_terrain.json`, the terrain-only Kentucky entrance model,
  `--factor 1`. Scores rank within Nevada; they are not probabilities. Desert
  ranges are very different terrain from Kentucky, so treat this as a first
  look.
* **Known caves:** 84 OpenStreetMap cave entrances in Nevada (from Overture,
  `scripts/overture_cave_entrances.py --bbox=-120.0,35.0,-114.0,42.0`), 8 in
  the boxes plus Lehman Caves. Jobs run nearest those first.

## Resume on your own computer

Set up as in docs/RUN_LOCAL.md (you need `ky_terrain.json` from
`karst-run-inputs.tar.gz`), then on branch `claude/project-thread-yee265`:

```sh
mkdir -p run/nv_out
cp results/nevada/inputs/* run/
cp results/nevada/out/* run/nv_out/      # finished jobs are skipped
RUN_DIR=$PWD/run WORKERS=6 scripts/run_region.sh nv
./target/release/karst region-map --run run/nv_out=Nevada --known run/nv_caves.geojson \
  --title "Eastern Nevada cave map" -o run/nv-cave-map.html
```
