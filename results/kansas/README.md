# Kansas cave-entrance run (cloud, 2026-12-15, finished)

Private results: these files hold candidate cave locations. Do not make this
repository public or share these files.

## What is being run

* **Area** (`inputs/ks_mask_*.geojson`), in this order:
  1. Gypsum Hills / Red Hills: rough boxes around Barber, Comanche and Clark
     counties (93 jobs);
  2. Cherokee County, the Ozark-edge corner (27 jobs);
  3. the Flint Hills, a hand-drawn outline (335 jobs).
  455 USGS 3DEP 1 m tiles (10 km squares) in `inputs/ks_jobs.tsv`.
* **Model:** the Kentucky terrain-only entrance model (`ky_terrain.json`),
  full 1 m resolution (`--factor 1`). It learned Kentucky limestone caves, so
  in the gypsum hills and the Flint Hills (thin cherty limestones and shales)
  treat scores as a rough ranking within Kansas only.
* **Known openings:** only 3 OpenStreetMap cave entrances exist in Kansas
  (`inputs/ks_caves.geojson`, via Overture, ODbL), so there is almost nothing
  public to check the scores against.

## Files

`out/` holds one set per finished job, copied about every 15 minutes:
`<id>.done.json`, `<id>.cands.geojson` (suspected openings) and
`<id>.cells.bin.gz` (30 m heat-map bins, gzip). `PROGRESS.txt` gives the count
at the last sync.

## Resume on your own computer

Follow `docs/RUN_LOCAL.md` steps 1 and 2 (build, unpack the run inputs into
`run/`, which gives `ky_terrain.json`), then:

```sh
mkdir -p run/ks_out
cp results/kansas/inputs/* run/
cp results/kansas/out/*.done.json results/kansas/out/*.cands.geojson run/ks_out/
for f in results/kansas/out/*.cells.bin.gz; do gunzip -c "$f" > "run/ks_out/$(basename "$f" .gz)"; done
cd run
for i in 0 1 2 3 4 5; do
  RAYON_NUM_THREADS=1 ../target/release/karst region-run --jobs ks_jobs.tsv --out ks_out \
    --work work_ks --shard $i/6 --model ky_terrain.json --openings ks_caves.geojson \
    --factor 1 >> ks_$i.log 2>&1 &
done; wait
../target/release/karst region-map --run ks_out=Kansas --known ks_caves.geojson \
  --title "Kansas cave map" -o ks-cave-map.html
```

Finished jobs are skipped. About 2.5 GB of memory per worker and roughly
7 CPU-minutes per tile.

## Finished (2026-12-15 09:49 UTC)

All 455 jobs are done; the last ~140 were shared with a second cloud machine
working from the end of the job list. `ks-cave-map.html` (private) shows the
strongest 40,000 suspected openings and the heat layer. None of the 3 known
OpenStreetMap caves in Kansas lie in the run area, so the scores are unchecked.
