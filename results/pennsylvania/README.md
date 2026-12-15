# Pennsylvania cave-entrance run

Started in the cloud on 2026-12-14 (about 20:57 UTC). Finished on 2026-12-15 at about 00:30 UTC: all 150 jobs are done and
`pa-cave-map.html` is the full map (private: open it locally).

**Private data.** The `out/` files and `inputs/pa_caves.geojson` hold cave and
candidate cave locations. This repository is private; do not make it public or
share these files.

## What was run

* **DEMs:** USGS 3DEP 1 m, every `PA_` project in the public bucket (2,007
  tiles, index in `inputs/pa_index.csv`). One tile had no readable EPSG code and
  was skipped.
* **Karst mask:** `inputs/pa_karst_mask.geojson`, hand-drawn approximate
  carbonate valleys, with a 1 km buffer: Nittany and Penns valleys (Centre
  County), Morrisons Cove (Blair and Bedford), and the Great Valley carbonate
  belt (Cumberland, Lebanon and Lehigh valleys, Franklin to Northampton). It
  leaves out the Lancaster and York carbonate lowlands and smaller valleys such
  as Kishacoquillas. Replace it with the USGS karst map (OFR 2014-1156) or PA
  DCNR karst layers for a proper run.
* **Jobs:** 150 tiles of 10 km (`inputs/pa_jobs.tsv`), ordered so Nittany
  Valley and Morrisons Cove (the first 69) run first, then the Great Valley.
* **Model:** the Kentucky terrain-only entrance model (`ky_terrain.json`, as
  used for Tennessee), full 1 m resolution (`--factor 1`), 4 workers.
* **Known openings:** `inputs/pa_caves.geojson`, 58 OpenStreetMap cave
  entrances in Pennsylvania (via Overture Maps, ODbL), used only for the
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
cargo build --release
mkdir -p run/pa_out
cp results/pennsylvania/inputs/* run/
cp results/pennsylvania/out/* run/pa_out/
# ky_terrain.json comes from karst-run-inputs.tar.gz (project files, build/handover/)
tar -xzf ~/Downloads/karst-run-inputs.tar.gz -C run ky_terrain.json
cd run
for i in 0 1 2 3; do
  RAYON_NUM_THREADS=1 ../target/release/karst region-run --jobs pa_jobs.tsv \
    --out pa_out --work work_pa_out --shard "$i/4" --model ky_terrain.json \
    --openings pa_caves.geojson --factor 1 >> pa_$i.log 2>&1 &
done; wait
# map
../target/release/karst region-map --run pa_out=Pennsylvania \
  --known pa_caves.geojson --title "Pennsylvania cave map" -o pa-cave-map.html
```

Finished jobs are skipped, so this only does the rest. About 2.5 GB of memory
per worker and roughly 6 CPU-minutes per 10 km tile.

## Result summary

* 150 of 150 jobs done, 124,291 suspected openings (the map shows the strongest 40,000).
* Quick check against 34 known OpenStreetMap cave entrances inside the run's
  bounding box (some lie outside the mask, so this over-counts coverage): 11
  have a suspected opening within 100 m, and 5 of those rank in the top 2% of
  all suspected openings. This is a rough sanity check, not a validation.

## Gap fill (2026-12-15)

Tiles that scored under 60,000 30 m cells (the newest 3DEP project covered only
part of the tile) were rerun with the largest other same-zone 3DEP 1 m project
for that tile (over 50 MB): 25 fill jobs, `inputs/pa_fill_jobs.tsv`, written
into `out/` as `<job>_fill.*`. Overlapping cells are harmless for the map,
which was rebuilt with them. To resume: run `region-run` with
`--jobs pa_fill_jobs.tsv` and the same settings as above.
