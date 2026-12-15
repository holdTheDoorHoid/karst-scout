# Maryland cave-entrance run

Started in the cloud on 2026-12-15 (about 00:29 UTC). Finished at about 01:50 UTC: all 67 jobs are done and `md-cave-map.html`
is the full map (private: open it locally).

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

## Result summary

* 67 of 67 jobs done, 50,826 suspected openings (the map shows the strongest 40,000).
* Quick check: only 5 of the 29 OpenStreetMap cave entrances lie inside the
  scored area. 4 of them have a suspected opening within 100 m, and one of
  those is the top-ranked opening in the state. Too few to call a validation.

## Gap fill (2026-12-15)

Tiles that scored under 60,000 30 m cells (the newest 3DEP project covered only
part of the tile) were rerun with the largest other same-zone 3DEP 1 m project
for that tile (over 50 MB): 3 fill jobs, `inputs/md_fill_jobs.tsv`, written
into `out/` as `<job>_fill.*`. Overlapping cells are harmless for the map,
which was rebuilt with them. To resume: run `region-run` with
`--jobs md_fill_jobs.tsv` and the same settings as above.
