# Maryland cave-entrance run

Started in the cloud on 2026-12-15 (about 00:29 UTC). Results are committed here
about every 15 minutes while it runs.

**Private data.** The `out/` files and `inputs/md_caves.geojson` hold cave and
candidate cave locations. This repository is private; do not make it public or
share these files.

## What was run

* **DEMs:** USGS 3DEP 1 m, every `MD_` project in the public bucket (598
  tiles, index in `inputs/md_index.csv`). The planned jobs use
  `MD_Western_2021_D21` and `MD_Garret_Co_2014`.
* **Karst mask:** `inputs/md_karst_mask.geojson`, hand-drawn approximate
  carbonate areas with a 1 km buffer: Hagerstown Valley (Great Valley,
  Washington County), Frederick Valley, the western Maryland limestone belts of
  Allegany and western Washington counties, and the Greenbrier limestone belt
  in Garrett County. Replace it with the USGS karst map (OFR 2014-1156) or
  Maryland Geological Survey layers for a proper run.
* **Jobs:** 67 tiles of 10 km (`inputs/md_jobs.tsv`), ordered so the
  Hagerstown and Frederick valleys (UTM zone 18) run first.
* **Model:** the Kentucky terrain-only entrance model (`ky_terrain.json`),
  full 1 m resolution (`--factor 1`), 4 workers.
* **Known openings:** `inputs/md_caves.geojson`, 29 OpenStreetMap cave
  entrances in a box around Maryland (via Overture Maps, ODbL), used only for
  the distance-to-known field.

## Files

* `out/<job>.cands.geojson`: suspected openings (local maxima of the entrance
  score, at least 30 m apart, score at least 0.3).
* `out/<job>.cells.bin`: 30 m score grid for the heat map.
* `out/<job>.done.json`: job statistics; a job with this file is finished.
* `PROGRESS.md`: jobs done at the last commit.
* `md-cave-map.html`: the map, once the run is done.

## Resume on your own computer

```sh
git clone https://github.com/holdTheDoorHoid/karst-scout.git && cd karst-scout
cargo build --release
mkdir -p run/md_out
cp results/maryland/inputs/* run/
cp results/maryland/out/* run/md_out/
# ky_terrain.json comes from karst-run-inputs.tar.gz (project files, build/handover/)
tar -xzf ~/Downloads/karst-run-inputs.tar.gz -C run ky_terrain.json
cd run
for i in 0 1 2 3; do
  RAYON_NUM_THREADS=1 ../target/release/karst region-run --jobs md_jobs.tsv \
    --out md_out --work work_md_out --shard "$i/4" --model ky_terrain.json \
    --openings md_caves.geojson --factor 1 >> md_$i.log 2>&1 &
done; wait
../target/release/karst region-map --run md_out=Maryland \
  --known md_caves.geojson --title "Maryland cave map" -o md-cave-map.html
```

Finished jobs are skipped, so this only does the rest. About 2.5 GB of memory
per worker and roughly 5 CPU-minutes per 10 km tile.
