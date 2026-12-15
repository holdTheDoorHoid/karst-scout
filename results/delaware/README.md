# Delaware cave-entrance run

Run in the cloud on 2026-12-15. Results are committed here about every 15
minutes while it runs.

**Private data.** `out/` holds candidate cave locations. This repository is
private; do not make it public or share these files.

## What was run

* **DEMs:** USGS 3DEP 1 m (`DE_Statewide_B23`, gaps filled from the 2015 Delaware
  Valley projects; index in `inputs/de_index.csv`), UTM zone 18.
* **Karst area:** Delaware's only carbonate rock is the Cockeysville marble of the
  Piedmont (Hockessin and Pleasant Hill valleys, northern New Castle County).
  `inputs/de_karst_mask.geojson` has a box around it, run first, and a box around
  the rest of the Piedmont. The Coastal Plain is not karst and was skipped.
* **Jobs:** 11 tiles of 10 km (`inputs/de_jobs.tsv`).
* **Model:** Kentucky terrain-only entrance model (`ky_terrain.json`), 1 m
  (`--factor 1`), 4 workers.
* **Known openings:** none on OpenStreetMap in Delaware (`inputs/de_caves.geojson`
  is empty), so there is nothing to check against.

## Files

* `out/<job>.cands.geojson`: suspected openings (local maxima of the entrance
  score, at least 30 m apart, score at least 0.3).
* `out/<job>.cells.bin`: 30 m score grid (f32 lon, lat, best score, depression
  share) for the heat map.
* `out/<job>.done.json`: job statistics; a job with this file is finished.
* `PROGRESS.md`: jobs done at the last commit.

## Resume or rerun on your own computer

```sh
git clone https://github.com/holdTheDoorHoid/karst-scout.git && cd karst-scout
git checkout claude/project-thread-n71a00   # or main, once merged
cargo build --release
mkdir -p run/de_out
cp results/delaware/inputs/* run/
cp results/delaware/out/* run/de_out/
# ky_terrain.json comes from karst-run-inputs.tar.gz (project files, build/handover/)
tar -xzf ~/Downloads/karst-run-inputs.tar.gz -C run ky_terrain.json
cd run
for i in 0 1 2 3; do
  RAYON_NUM_THREADS=1 ../target/release/karst region-run --jobs de_jobs.tsv \
    --out de_out --work work_de_out --shard "$i/4" --model ky_terrain.json \
    --openings de_caves.geojson --factor 1 >> de_$i.log 2>&1 &
done; wait
# map
../target/release/karst region-map --run de_out=Delaware \
  --known de_caves.geojson --title "Delaware cave map" -o de-cave-map.html
```

Finished jobs are skipped, so this only does the rest; run it again to retry jobs
that failed on network errors. About 2.5 GB of memory per worker. Change `4`
(and the shard list) to your core count to use more workers.


## Finished run (2026-12-15 13:28 UTC)

All 11 jobs finished. `de-cave-map.html` is the heat map with candidates. There
are no known cave entrances in Delaware to check against, so the scores are only a
ranking; candidates outside the Hockessin/Pleasant Hill marble are unlikely to be
karst.
