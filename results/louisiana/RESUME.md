# Louisiana run: how to resume locally

Cloud run started 2026-12-15 15:53 UTC on 4 workers, USGS 3DEP 1 m, scored at
full resolution with the terrain-only entrance model (`ky_terrain.json`, as
used for the other states). This folder is updated about every 15 minutes.
**Private:** `jobs/*.cands.geojson` hold candidate cave locations. Do not make
this repository public while they are here.

## Area

`la_mask.geojson`: ten boxes about 13 km wide over salt domes with known collapse or dissolution features: the Five Islands (Jefferson Island, Avery Island, Weeks Island, Cote Blanche, Belle Isle), Napoleonville (the 2012 Bayou Corne sinkhole), Bayou Choctaw, Sorrento, Sulphur Mines and Winnfield (Winn Rock caprock limestone). `la_jobs.tsv` lists 40 jobs (one 10 km 3DEP tile each, UTM zone 15).

`la_index.csv` is the full Louisiana 1 m tile index (2326 tiles, 21 projects) and `la_epsg.csv` its EPSG cache. `la_caves.geojson` is empty: Overture/OpenStreetMap lists no cave entrances in Louisiana, so there is no known-cave check.

Note: Louisiana has no carbonate cave karst at the surface. Salt-dome sinkholes come from dissolution or mining at depth and look nothing like Kentucky's cave entrances, so treat the scores as a rough screen for closed depressions over the domes.

## Resume

Follow docs/RUN_LOCAL.md to build and get `ky_terrain.json` (in
`karst-run-inputs.tar.gz`), then:

```sh
mkdir -p run/la_out
cp results/louisiana/la_jobs.tsv results/louisiana/la_caves.geojson run/
cp results/louisiana/jobs/* run/la_out/        # finished jobs are skipped
cd run
for i in 0 1 2 3 4 5; do
  RAYON_NUM_THREADS=1 ../target/release/karst region-run --jobs la_jobs.tsv \
    --out la_out --work work_la_out --shard $i/6 --model ky_terrain.json \
    --openings la_caves.geojson --factor 1 >> la_$i.log 2>&1 &
done
wait
../target/release/karst region-map --run la_out=Louisiana --known la_caves.geojson \
  --title "Louisiana cave map" -o louisiana-cave-map.html
```

Expect about 2.5 GB of memory per worker and roughly 350 CPU-seconds per job
plus a 0.3 to 0.5 GB download each. Re-running the loop retries failed jobs.

To add more areas, add a polygon (with `"KARST": "INTENSE"`) to
`la_mask.geojson` and re-plan:

```sh
karst region-plan --usgs-index la_index.csv --epsg-cache la_epsg.csv \
  --mask la_mask.geojson --buffer-m 0 -o la_jobs.tsv
```


## Status (2026-12-15)

All 40 jobs finished at 16:52 UTC; `louisiana-cave-map.html` is the built
map (34223 candidates). No known-cave check was possible (no OpenStreetMap cave
entrances in Louisiana).
