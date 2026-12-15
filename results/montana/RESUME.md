# Montana run: how to resume locally

Cloud run started 2026-12-15 04:00 UTC on 4 workers, USGS 3DEP 1 m, scored at
full resolution with the terrain-only entrance model (`ky_terrain.json`, as
used for the other states). This folder is updated about every 15 minutes.
**Private:** `jobs/*.cands.geojson` hold candidate cave locations. Do not make
this repository public while they are here.

## Area

`mt_mask.geojson`: six hand-drawn boxes over Madison Limestone ranges:
Tobacco Root foothills and London Hills (Lewis and Clark Caverns), Bridger
Range, Little Belt Mountains, Big Snowy Mountains, Pryor Mountains and Little
Rocky Mountains. `mt_jobs.tsv` lists 169 jobs (one 10 km 3DEP tile each,
mostly the MT_Statewide 2020-2023 projects, UTM zone 12 with a few in zone
13). The boxes are coarse: they include granite and shale as well as
limestone, so expect candidates off the Madison outcrop too.
`mt_index.csv` is the full Montana tile index (4,249 tiles, 13 projects) and
`mt_epsg.csv` its EPSG cache. `mt_caves.geojson`: 15 OpenStreetMap cave
entrances (via Overture, ODbL) for the distance-to-known-cave column.

Note: the entrance model was trained on Kentucky's humid karst. Montana's
alpine and semi-arid limestone looks very different, so the scores are a
rough first pass here.

## Resume

Follow docs/RUN_LOCAL.md to build and get `ky_terrain.json` (in
`karst-run-inputs.tar.gz`), then:

```sh
mkdir -p run/mt_out
cp results/montana/mt_jobs.tsv results/montana/mt_caves.geojson run/
cp results/montana/jobs/* run/mt_out/        # finished jobs are skipped
cd run
for i in 0 1 2 3 4 5; do
  RAYON_NUM_THREADS=1 ../target/release/karst region-run --jobs mt_jobs.tsv \
    --out mt_out --work work_mt_out --shard $i/6 --model ky_terrain.json \
    --openings mt_caves.geojson --factor 1 >> mt_$i.log 2>&1 &
done
wait
../target/release/karst region-map --run mt_out=Montana --known mt_caves.geojson \
  --title "Montana cave map" -o montana-cave-map.html
```

Expect about 2.5 GB of memory per worker and roughly 350 CPU-seconds per job
plus a 0.3 to 0.5 GB download each. Re-running the loop retries failed jobs.

To add more ranges, add a polygon (with `"KARST": "INTENSE"`) to
`mt_mask.geojson` and re-plan:

```sh
karst region-plan --usgs-index mt_index.csv --epsg-cache mt_epsg.csv \
  --mask mt_mask.geojson --buffer-m 0 -o mt_jobs.tsv
```

## Status (2026-12-15)

All 169 jobs finished at 07:01 UTC; `montana-cave-map.html` is the built map
(127,583 candidates, top 40,000 drawn). Of the 13 OpenStreetMap entrances
inside the covered tiles, only 2 have a candidate within 100 m (both within
30 m, ranked in the top 6.3% and 8.3%). Most Montana caves open on cliffs and
steep canyon walls that this depression-and-slope model was not trained for;
treat the ranking as unvalidated here.

Gap fill (2026-12-15): 20 partial-coverage tiles were rerun from the next
largest 3DEP project as `<job>_fill` jobs (list in
build/handover/gap-fill/mt_fill_jobs.tsv; 10 here, 10 by another thread) and
the map rebuilt: 15.97 million 30 m cells, up from 14.41 million.
