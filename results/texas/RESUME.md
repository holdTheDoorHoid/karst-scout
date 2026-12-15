# Texas run: how to resume locally

**Status: all 147 jobs finished on 2026-12-14 (23:55 UTC).** The map is
`texas-cave-map.html`. The steps below are only needed to rerun or extend it.

Cloud run started 2026-12-14 21:06 UTC on 4 workers, USGS 3DEP 1 m, scored at
full resolution with the terrain-only entrance model (`ky_terrain.json`, as
used for Tennessee). This folder is updated about every 15 minutes.
**Private:** `jobs/*.cands.geojson` hold candidate cave locations. Do not make
this repository public while they are here.

## Area

`tx_mask.geojson`: a hand-drawn band over the Balcones escarpment and the
eastern Edwards Plateau (Bexar, Comal, Hays, Travis, Williamson, Kendall,
Medina and neighbours). `tx_jobs.tsv` lists 147 jobs (one 10 km 3DEP tile
each), ordered nearest the San Antonio to Austin line first. Tiles were
assigned UTM EPSG codes from their names (zone 14 unless the name says 13 or
15). `tx_caves.geojson`: 86 OpenStreetMap cave entrances (via Overture, ODbL)
used for the distance-to-known-cave column.

## Resume

Follow docs/RUN_LOCAL.md to build and get `ky_terrain.json` (in
`karst-run-inputs.tar.gz`), then:

```sh
mkdir -p run/tx_out
cp results/texas/tx_jobs.tsv results/texas/tx_caves.geojson run/
cp results/texas/jobs/* run/tx_out/        # finished jobs are skipped
cd run
for i in 0 1 2 3 4 5; do
  RAYON_NUM_THREADS=1 ../target/release/karst region-run --jobs tx_jobs.tsv \
    --out tx_out --work work_tx_out --shard $i/6 --model ky_terrain.json \
    --openings tx_caves.geojson --factor 1 >> tx_$i.log 2>&1 &
done
wait
../target/release/karst region-map --run tx_out=Texas --known tx_caves.geojson \
  --title "Texas cave map" -o texas-cave-map.html
```

Expect about 2.5 GB of memory per worker and roughly 3.5 CPU-seconds per km²
(about 350 CPU-seconds per job, plus a 0.3 to 0.5 GB download each).

To cover more of Texas, add polygons to `tx_mask.geojson` (for example the
western Edwards Plateau, the Llano Uplift edges, or the Guadalupe Mountains
near Carlsbad) and re-plan:

```sh
karst fetch-3dep --points any_tx_point.geojson --project-prefix TX_ --index tx_index.csv -o /tmp/x
karst region-plan --usgs-index tx_index.csv --epsg-cache tx_epsg.csv --mask tx_mask.geojson --buffer-m 0 -o tx_jobs.tsv
```
