# Mississippi run: how to resume locally

Cloud run started 2026-12-15 12:31 UTC on 4 workers, USGS 3DEP 1 m, scored at
full resolution with the terrain-only entrance model (`ky_terrain.json`, as
used for the other states). This folder is updated about every 15 minutes.
**Private:** `jobs/*.cands.geojson` hold candidate cave locations. Do not make
this repository public while they are here.

## Area

`ms_mask.geojson`: two hand-drawn polygons: the Mississippian limestone of Tishomingo County in the far northeast (Tuscumbia and Fort Payne, the state's only real cave country), and the Oligocene Vicksburg Group / Byram limestone outcrop belt from Vicksburg east through Rankin and Smith counties to Wayne County. `ms_jobs.tsv` lists 144 jobs (one 10 km 3DEP tile each, UTM zones 15 and 16; near 90°W both zones are published, so a little area is scored twice).

`ms_index.csv` is the full Mississippi 1 m tile index (1745 tiles, 13 projects) and `ms_epsg.csv` its EPSG cache. `ms_caves.geojson` is empty: Overture/OpenStreetMap lists no cave entrances in Mississippi, so there is no known-cave check.

Note: outside Tishomingo County, Mississippi karst is subdued (small sinks and solution features in thin limestone under loess and clay), and the entrance model was trained on Kentucky. Read scores as "possible solution depressions".

## Resume

Follow docs/RUN_LOCAL.md to build and get `ky_terrain.json` (in
`karst-run-inputs.tar.gz`), then:

```sh
mkdir -p run/ms_out
cp results/mississippi/ms_jobs.tsv results/mississippi/ms_caves.geojson run/
cp results/mississippi/jobs/* run/ms_out/        # finished jobs are skipped
cd run
for i in 0 1 2 3 4 5; do
  RAYON_NUM_THREADS=1 ../target/release/karst region-run --jobs ms_jobs.tsv \
    --out ms_out --work work_ms_out --shard $i/6 --model ky_terrain.json \
    --openings ms_caves.geojson --factor 1 >> ms_$i.log 2>&1 &
done
wait
../target/release/karst region-map --run ms_out=Mississippi --known ms_caves.geojson \
  --title "Mississippi cave map" -o mississippi-cave-map.html
```

Expect about 2.5 GB of memory per worker and roughly 350 CPU-seconds per job
plus a 0.3 to 0.5 GB download each. Re-running the loop retries failed jobs.

To add more areas, add a polygon (with `"KARST": "INTENSE"`) to
`ms_mask.geojson` and re-plan:

```sh
karst region-plan --usgs-index ms_index.csv --epsg-cache ms_epsg.csv \
  --mask ms_mask.geojson --buffer-m 0 -o ms_jobs.tsv
```


## Status (2026-12-15)

All 144 jobs finished at 15:53 UTC; `mississippi-cave-map.html` is the built
map (117224 candidates, top 40,000 drawn). No known-cave check was possible (no
OpenStreetMap cave entrances in Mississippi).
