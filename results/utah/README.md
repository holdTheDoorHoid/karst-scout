# Utah cave-entrance run

Started in the cloud on 2026-12-15 at about 02:08 UTC. Results are committed here
about every 15 minutes while it runs.

**Private data.** The `out/` files and `inputs/ut_caves.geojson` hold cave and
candidate cave locations. This repository is private; do not make it public or
share these files.

## What was run

* **DEMs:** USGS 3DEP 1 m, every `UT_` project in the public bucket (3,753
  tiles listed, index in `inputs/ut_index.csv`). Only UTM zone 12 tiles; where
  projects overlap, the most recent project year is used.
* **Karst areas:** `inputs/ut_karst_mask.geojson`, four hand-drawn boxes, run in
  this order: Wasatch carbonate belt (Timpanogos Cave, American Fork, Provo and
  Cottonwood canyons), Bear River Range and Logan Canyon, Markagunt Plateau,
  House and Confusion ranges. Tiles within about 1 km of a box were kept.
* **Jobs:** 183 tiles of 10 km (`inputs/ut_jobs.tsv`), nearest each box centre first.
* **Model:** Kentucky terrain-only entrance model (`ky_terrain.json`), 1 m
  (`--factor 1`), 4 workers, one thread each.
* **Known openings:** `inputs/ut_caves.geojson`, 103 OpenStreetMap cave entrances
  in Utah (via Overture Maps, ODbL), used only for the distance-to-known field.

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
mkdir -p run/ut_out
cp results/utah/inputs/* run/
cp results/utah/out/* run/ut_out/
# ky_terrain.json comes from karst-run-inputs.tar.gz (project files, build/handover/)
tar -xzf ~/Downloads/karst-run-inputs.tar.gz -C run ky_terrain.json
cd run
for i in 0 1 2 3; do
  RAYON_NUM_THREADS=1 ../target/release/karst region-run --jobs ut_jobs.tsv \
    --out ut_out --work work_ut_out --shard "$i/4" --model ky_terrain.json \
    --openings ut_caves.geojson --factor 1 >> ut_$i.log 2>&1 &
done; wait
# map
../target/release/karst region-map --run ut_out=Utah \
  --known ut_caves.geojson --title "Utah cave map" -o ut-cave-map.html
```

Finished jobs are skipped, so this only does the rest; run it again to retry jobs
that failed on network errors. About 2.5 GB of memory per worker. Change `4`
(and the shard list) to your core count to use more workers.

## Finished run (2026-12-15 05:43 UTC)

All 183 jobs finished: 114,372 suspected openings. `ut-cave-map.html` is the
heat map with candidates and known entrances.

Quick check against the 12 OpenStreetMap entrances inside the four areas: 4 have
a candidate within 100 m and 7 within 300 m. The Logan Canyon caves score well
(Ricks Spring Cave 0.82, top 3% of candidates; Logan Cave top 7%; Providence
Cave top 8%). Timpanogos Cave's exit is 214 m from the nearest candidate (steep
canyon wall). Mammoth Cave on the Markagunt is a lava tube, so a karst model
is not expected to find it. With candidates covering roughly a fifth of the
ground within 100 m, this is a modest signal, not a strong one.

## Gap fill (2026-12-15 15:30 UTC)

53 tiles where the newest survey covered only part of the tile were rerun from an
older survey that covers all of it (job ids ending `_fill`, list in
`inputs/ut_fill_jobs.tsv`). The map above includes them.
