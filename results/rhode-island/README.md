# Rhode Island cave-entrance run

Run in the cloud on 2026-12-15. Results are committed here about every 15
minutes while it runs.

**Private data.** `out/` holds candidate cave locations. This repository is
private; do not make it public or share these files.

## What was run

* **DEMs:** USGS 3DEP 1 m, `RI_Statewide_D22` (index in `inputs/ri_index.csv`),
  UTM zone 19 tiles only (3 zone 18 edge tiles skipped).
* **Karst area:** Rhode Island has little carbonate rock; the main belt is the
  marble of Lincoln, Smithfield and Cumberland (old lime quarries, small solution
  features). That box (`inputs/ri_karst_mask.geojson`) runs first, then the rest
  of the state, since the whole state is only 51 tiles. Expect most candidates
  outside the marble to be glacial kettles, quarries and boulders, not caves.
* **Jobs:** 51 tiles of 10 km (`inputs/ri_jobs.tsv`).
* **Model:** Kentucky terrain-only entrance model (`ky_terrain.json`), 1 m
  (`--factor 1`), 4 workers.
* **Known openings:** 1 OpenStreetMap cave entrance (`inputs/ri_caves.geojson`).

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
mkdir -p run/ri_out
cp results/rhode-island/inputs/* run/
cp results/rhode-island/out/* run/ri_out/
# ky_terrain.json comes from karst-run-inputs.tar.gz (project files, build/handover/)
tar -xzf ~/Downloads/karst-run-inputs.tar.gz -C run ky_terrain.json
cd run
for i in 0 1 2 3; do
  RAYON_NUM_THREADS=1 ../target/release/karst region-run --jobs ri_jobs.tsv \
    --out ri_out --work work_ri_out --shard "$i/4" --model ky_terrain.json \
    --openings ri_caves.geojson --factor 1 >> ri_$i.log 2>&1 &
done; wait
# map
../target/release/karst region-map --run ri_out=Rhode Island \
  --known ri_caves.geojson --title "Rhode Island cave map" -o ri-cave-map.html
```

Finished jobs are skipped, so this only does the rest; run it again to retry jobs
that failed on network errors. About 2.5 GB of memory per worker. Change `4`
(and the shard list) to your core count to use more workers.


## Finished run (2026-12-15 14:30 UTC)

All 51 jobs finished: 29,590 candidates (2,232 in the Lincoln/Smithfield marble
box). `ri-cave-map.html` is the heat map. The one OpenStreetMap entrance, Bear
Cave near Hopkinton (a granite boulder cave, not karst), is 5.8 km from the nearest
candidate, so there is nothing to validate against here. Outside the marble,
candidates are mostly glacial kettles, quarries and boulder piles.
