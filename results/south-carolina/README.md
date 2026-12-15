# South Carolina run (Santee Limestone belt)

Started in the cloud on 2026-12-15 at 12:29 UTC with 4 workers. Results are
pushed here as jobs finish (private: candidate cave locations, never make
them public). `STATUS.md` gives the count at the last push.

## What was run

* **Area:** one rectangle over the Santee Limestone karst of the inner coastal
  plain (`inputs/sc_mask.geojson`): -81.0 to -79.75, 32.85 to 33.6, covering
  Orangeburg, Calhoun, Berkeley and Dorchester counties and Lakes Marion and
  Moultrie. Rough: it includes non-karst ground, and leaves out smaller karst
  around Aiken and the coast.
* **DEM:** USGS 3DEP 1 m, all `SC_` projects (1,092 tiles in
  `sc_index.csv`), 117 jobs in the box. EPSG from the filename where it has a
  zone (`USGS_1M_17` = 26917), otherwise read from the file.
* **Model:** `ky_terrain.json`, terrain-only Kentucky entrance model,
  `--factor 1`. Scores rank within this area; they are not probabilities.
  Coastal-plain karst is mostly shallow, soil-covered sinkholes and
  Carolina-bay-like hollows, so expect many depressions and few caves.
* **Known caves:** only 3 OpenStreetMap cave entrances in the state, none in
  the box. Jobs run nearest Santee Cave (Santee State Park) and Eutaw
  Springs first.

## Resume on your own computer

Set up as in docs/RUN_LOCAL.md (you need `ky_terrain.json` from
`karst-run-inputs.tar.gz`), then on branch `claude/project-thread-yee265`:

```sh
mkdir -p run/sc_out
cp results/south-carolina/inputs/* run/
cp results/south-carolina/out/* run/sc_out/      # finished jobs are skipped
RUN_DIR=$PWD/run WORKERS=6 scripts/run_region.sh sc
./target/release/karst region-map --run run/sc_out="South Carolina" --known run/sc_caves.geojson \
  --title "South Carolina cave map" -o run/sc-cave-map.html
```
