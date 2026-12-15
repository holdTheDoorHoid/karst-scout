# Oregon cave finder results (private)

Candidate cave openings from the karst-scout run of 2026-12-15 on USGS 3DEP 1 m
LiDAR. **These are candidate cave locations: keep this repository private.**

* 136 jobs (10 km 3DEP tiles), all finished. Areas, in run order: Oregon Caves
  marble in the Siskiyous (25 tiles), Bend / Newberry Volcano (21; 1 m coverage
  around Bend itself has gaps), Fort Rock / Christmas Valley (58), Klamath Basin
  next to Lava Beds (32).
* Model: Kentucky terrain-only entrance model (`ky_terrain.json`, `--factor 1`).
  Lava tubes are not karst, so this ranking is untested for lava-tube openings.
* Files per job: `<job>.cands.geojson` (local maxima of the entrance score, at
  least 30 m apart), `<job>.cells.bin` (score grid), `<job>.done.json`.
* First check: 11 OpenStreetMap cave entrances fall in the scored area; 4 have
  a candidate within 50 m (5 within 100 m). By chance about 6% would.
  The sample is tiny.

## Rerun or extend

Inputs are in the project files under `build/handover/oregon/` (RUN_OREGON.md).

```sh
RUN_DIR=$PWD/run scripts/run_region.sh or    # skips finished jobs
RUN_DIR=$PWD/run scripts/run_region.sh map   # builds run/cave-map.html
```
