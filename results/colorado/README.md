# Colorado cave-entrance run

Started in the cloud on 2026-12-15 at about 05:55 UTC. Results are committed here
about every 15 minutes while it runs.

**Private data.** The `out/` files and `inputs/co_caves.geojson` hold cave and
candidate cave locations. This repository is private; do not make it public or
share these files.

## What was run

* **DEMs:** USGS 3DEP 1 m, `CO_` projects in the public bucket (4,316 tiles
  listed, index in `inputs/co_index.csv`). UTM zone 13 only; newer `USGS_1M_13`
  tiles are preferred, older `USGS_one_meter` tiles (mostly
  `CO_Central_Western_2016`) fill the gaps.
* **Karst areas:** `inputs/co_karst_mask.geojson`, four hand-drawn boxes, run in
  this order: White River Plateau and Glenwood Canyon (Leadville limestone,
  Glenwood Caverns, Groaning Cave), Eagle Valley evaporites (gypsum karst),
  Sawatch and Mosquito range flanks around Leadville and Fairplay, Williams Fork
  Mountains. Tiles within about 1 km of a box were kept.
* **Jobs:** 139 tiles of 10 km (`inputs/co_jobs.tsv`), nearest each box centre first.
* **Model:** Kentucky terrain-only entrance model (`ky_terrain.json`), 1 m
  (`--factor 1`), 4 workers, one thread each.
* **Known openings:** `inputs/co_caves.geojson`, 20 OpenStreetMap cave entrances
  in Colorado (via Overture Maps, ODbL), used only for the distance-to-known field.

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
mkdir -p run/co_out
cp results/colorado/inputs/* run/
cp results/colorado/out/* run/co_out/
# ky_terrain.json comes from karst-run-inputs.tar.gz (project files, build/handover/)
tar -xzf ~/Downloads/karst-run-inputs.tar.gz -C run ky_terrain.json
cd run
for i in 0 1 2 3; do
  RAYON_NUM_THREADS=1 ../target/release/karst region-run --jobs co_jobs.tsv \
    --out co_out --work work_co_out --shard "$i/4" --model ky_terrain.json \
    --openings co_caves.geojson --factor 1 >> co_$i.log 2>&1 &
done; wait
# map
../target/release/karst region-map --run co_out=Colorado \
  --known co_caves.geojson --title "Colorado cave map" -o co-cave-map.html
```

Finished jobs are skipped, so this only does the rest; run it again to retry jobs
that failed on network errors. About 2.5 GB of memory per worker. Change `4`
(and the shard list) to your core count to use more workers.


## Finished run (2026-12-15 08:44 UTC)

All 139 jobs finished: 98,810 suspected openings. `co-cave-map.html` is the heat
map with candidates and known entrances.

Only 3 OpenStreetMap entrances fall inside the four areas, so the check is thin:
Rifle Caverns has a candidate 11 m away (score 0.81, top 3% of candidates);
Fairy Cave (Glenwood Caverns) and Kings Row Cave are about 200 to 230 m from the
nearest candidate. Treat the scores as a ranking to look through, not as a tested
predictor, until more known caves are available for Colorado.

## Gap fill (2026-12-15 16:25 UTC)

32 of 33 tiles where the newest survey covered only part of the tile were rerun
from an older, fuller survey (job ids ending `_fill`, list in
`inputs/co_fill_jobs.tsv`). The map above includes them. `3dep_26913_x33y436_fill`
failed: that GeoTIFF uses LZW with horizontal differencing on float32, which the
reader does not support yet, so that tile keeps only its partial original result.
