# SW Georgia, Dougherty Plain (USGS 3DEP 1 m, 2026-12-15): complete, 297 of 297 jobs

Private results: `ga_out/` holds candidate cave locations. Keep this repository private.

* Area: hand-drawn Dougherty Plain / upper Floridan aquifer karst polygon
  (`ga_dougherty_mask.geojson`, Albany area, Flint River basin south to the
  Florida line), 1 km buffer. The earlier Georgia run covered only north-west
  Georgia.
* Tiles: `ga_index.csv` lists all `GA_*` 3DEP 1 m projects; `ga_jobs.tsv` has
  297 jobs (one 10 km tile each, newest project wins, mostly
  `GA_Central_2019_B19`), ordered nearest-first from Albany. Lines 1-124 run here, 125-148 by the Ohio/California/NJ thread (branch claude/project-thread-eojxh2); lines 149-297 by the Florida/Kansas thread (branch claude/project-thread-o9xpgl). The full list is `ga_jobs_full.tsv`.
* Model: `ky_terrain.json` at `--factor 1`, as for Tennessee and Virginia.
  Known openings: OpenStreetMap cave entrances via Overture (only 1 in the box).
* Map: project files `build/maps/georgia-dougherty-cave-map.html` (private).

## Resume

```sh
mkdir -p run && cp results/georgia-dougherty/ga_jobs.tsv run/ && cp -r results/georgia-dougherty/ga_out run/
# plus ky_terrain.json (build/handover/karst-run-inputs.tar.gz) and the Overture
# cave file: scripts/overture_cave_entrances.py --bbox=-85.2,30.6,-83.5,32.2 -o run/ga_sw_caves.geojson
cd run && for i in 0 1 2 3; do RAYON_NUM_THREADS=1 ../target/release/karst region-run \
  --jobs ga_jobs.tsv --out ga_out --work work_ga_out --shard "$i/4" \
  --model ky_terrain.json --openings ga_sw_caves.geojson --factor 1 > ga_$i.log 2>&1 & done; wait
```
