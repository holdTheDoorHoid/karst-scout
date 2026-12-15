# Wisconsin cave-entrance run

Run in the cloud from 2026-12-14 21:37 UTC to 2026-12-15 08:11 UTC; all 516 jobs
finished. Results were committed here
about every 15 minutes while it runs; the cloud run stops when the cloud credit
ends (about 22:20 UTC), so most jobs are left for a local resume.

**Private data.** The `out/` files and `inputs/wi_caves.geojson` hold cave and
candidate cave locations. This repository is private; do not make it public or
share these files.

## What was run

* **DEMs:** USGS 3DEP 1 m, every `WI_` project in the public bucket (2,775
  tiles, `inputs/wi_index.csv`), pre-filtered to the karst mask
  (`inputs/wi_index_karst.csv`, 838 tiles). Where projects overlap,
  `region-plan` keeps the newest. 103 `WI_Statewide_2019_A19` tiles gave no
  readable EPSG code; their zone was taken from the file name (`USGS_1M_16_`)
  and written into `inputs/wi_epsg.csv`. If those jobs fail, that is why.
* **Karst mask:** `inputs/wi_karst_mask.geojson`, hand-drawn approximate
  carbonate karst, 2 km buffer: the Driftless Area (Prairie du Chien and
  Galena-Platteville dolomite uplands, Pierce/St Croix south to Grant and
  Lafayette counties) and the Door Peninsula plus the Niagara Escarpment
  (Silurian dolomite) south to Fond du Lac County. Replace it with the USGS
  karst map (OFR 2014-1156) or WGNHS karst layers for a proper run.
* **Jobs:** 516 tiles of 10 km (`inputs/wi_jobs.tsv`), ordered nearest-first to
  known caves (Cave of the Mounds, Eagle Cave, Crystal Cave, Door County,
  Kickapoo valley, Grant County, plus the OSM entrances).
* **Model:** the Kentucky terrain-only entrance model (`ky_terrain.json`, as
  used for Tennessee), full 1 m resolution (`--factor 1`), 4 workers.
* **Known openings:** `inputs/wi_caves.geojson`, 43 OpenStreetMap cave
  entrances in a box around Wisconsin (via Overture Maps, ODbL), used for the
  distance-to-known field.

## Files

* `out/<job>.cands.geojson`: suspected openings (local maxima of the entrance
  score, at least 30 m apart, score at least 0.3).
* `out/<job>.cells.bin`: 30 m score grid (f32 lon, lat, best score,
  depression share) for the heat map.
* `out/<job>.done.json`: job statistics; a job with this file is finished.
* `PROGRESS.md`: jobs done at the last commit.

## Resume on your own computer

```sh
git clone https://github.com/holdTheDoorHoid/karst-scout.git && cd karst-scout
git checkout claude/project-thread-rbe7eo   # or main, once merged
cargo build --release
mkdir -p run/wi_out
cp results/wisconsin/inputs/* run/
cp results/wisconsin/out/* run/wi_out/
# ky_terrain.json comes from karst-run-inputs.tar.gz (project files, build/handover/)
tar -xzf ~/Downloads/karst-run-inputs.tar.gz -C run ky_terrain.json
cd run
W=4   # workers; about 2.5 GB of memory each
for i in $(seq 0 $((W-1))); do
  RAYON_NUM_THREADS=1 ../target/release/karst region-run --jobs wi_jobs.tsv \
    --out wi_out --work work_wi_out --shard "$i/$W" --model ky_terrain.json \
    --openings wi_caves.geojson --factor 1 >> wi_$i.log 2>&1 &
done; wait
# map
../target/release/karst region-map --run wi_out=Wisconsin --known wi_caves.geojson \
  --title "Wisconsin cave map" -o wi-cave-map.html
```

Finished jobs are skipped, so this only does the rest; run it again to retry
jobs that failed on a network error. About 6 CPU-minutes per 10 km tile, so
the full 516 jobs are roughly 50 CPU-hours.
