# Florida cave-entrance run (cloud, 2026-12-14)

Private results: these files hold candidate cave locations. Do not make this
repository public or share these files.

## What was run

* **Area:** USGS 3DEP 1 m DEM tiles (10 km squares) over rough boxes around
  Jackson, Marion, Alachua and Citrus counties (`inputs/fl_mask.geojson`):
  177 jobs in `inputs/fl_jobs.tsv`, from the projects FL_HurricaneMichael_2020_D20,
  FL_Peninsular_2018_D18 and FL_Peninsular_FDEM_2018_D19_DRRA.
* **Model:** the Kentucky terrain-only entrance model (`ky_terrain.json`, from
  `build/handover/karst-run-inputs.tar.gz` in the project files), scored at
  full 1 m resolution (`--factor 1`), the same settings as Tennessee.
* **Known openings:** 51 OpenStreetMap cave entrances in Florida
  (`inputs/fl_caves.geojson`, via Overture, ODbL), used only for the distance
  to the nearest known opening.
* Florida karst is very different from Kentucky's (flat, covered, water table
  near the surface; many caves are underwater), so treat scores as a ranking
  within Florida only. This model has not been validated here.

## Files

`out/` holds one set per finished job, copied from the run about every 15
minutes: `<id>.done.json` (statistics), `<id>.cands.geojson` (suspected
openings) and `<id>.cells.bin.gz` (30 m heat-map bins, gzip). `PROGRESS.txt`
says how many jobs were done at the last sync.

## Resume on your own computer

Follow `docs/RUN_LOCAL.md` steps 1 and 2 (build, unpack the run inputs into
`run/`), then:

```sh
mkdir -p run/fl_out
cp results/florida/inputs/* run/
cp results/florida/out/*.done.json results/florida/out/*.cands.geojson run/fl_out/
for f in results/florida/out/*.cells.bin.gz; do gunzip -c "$f" > "run/fl_out/$(basename "$f" .gz)"; done
cd run
for i in 0 1 2 3 4 5; do
  RAYON_NUM_THREADS=1 ../target/release/karst region-run --jobs fl_jobs.tsv --out fl_out \
    --work work_fl --shard $i/6 --model ky_terrain.json --openings fl_caves.geojson \
    --factor 1 >> fl_$i.log 2>&1 &
done; wait
../target/release/karst region-map --run fl_out=Florida --known fl_caves.geojson \
  --title "Florida cave map" -o fl-cave-map.html
```

Finished jobs are skipped. Each worker needs about 2.5 GB of memory; a 10 km
job takes roughly 6 CPU-minutes plus the download (100-300 MB per tile).

## First check (31 tiles, 2026-12-14)

Of the 51 OpenStreetMap cave entrances, 13 fall in the finished tiles, all in
the Florida Caverns State Park area (Jackson County). Scored by the best 30 m
bin at each entrance, 9 of the 13 are in the top 2% of all scored bins
(98th-99.5th percentile) and the other 4 sit at the 68th-76th. These caves are
clustered in one park, so this is a single-site check, not a validation.

## Final check (all 177 tiles, 2026-12-15)

The run finished at 01:46 UTC: 177 tiles, 17.7 million 30 m bins, 40,000
strongest suspected openings on the map (`fl-cave-map.html`, private).
16 of the 51 OpenStreetMap entrances fall in scored bins: 12 at Florida
Caverns State Park (Jackson), 2 near the Citrus/Hernando line and 1 near
Gainesville. Median percentile of their best bin: 98.9; 11 of 16 are in the
top 5%; the rest sit at the 62nd-88th. Still mostly one park, so read it as
encouraging, not as a validation of Florida scores.
