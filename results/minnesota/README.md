# Minnesota cave-entrance run

Run in the cloud on 2026-12-15 from about 01:50 to 04:50 UTC. All 161 jobs are
done and `mn-cave-map.html` is the full map (private: open it locally).

**Private data.** The `out/` files and `inputs/mn_caves.geojson` hold cave and
candidate cave locations. This repository is private; do not make it public or
share these files.

## What was run

* **DEMs:** USGS 3DEP 1 m, every `MN_` project in the public bucket (2,938
  tiles, index in `inputs/mn_index.csv`). The planned jobs use
  `MN_SE_Driftless_2021_B21` (148) and `MN_GoodhueCounty_2020_A20` (13).
* **Karst mask:** `inputs/mn_karst_mask.geojson`, one hand-drawn polygon
  around the eight southeastern karst counties (Goodhue, Wabasha, Winona,
  Houston, Fillmore, Mower, Dodge, Olmsted) with a 1 km buffer. It is coarse:
  it includes non-karst uplands and floodplain. Replace it with the Minnesota
  karst lands layer (DNR / MGS) for a proper run.
* **Jobs:** 161 tiles of 10 km (`inputs/mn_jobs.tsv`), ordered outward from
  Fillmore County (Mystery Cave and Niagara Cave area).
* **Model:** the Kentucky terrain-only entrance model (`ky_terrain.json`),
  full 1 m resolution (`--factor 1`), 4 workers.
* **Known openings:** `inputs/mn_caves.geojson`, only 4 OpenStreetMap cave
  entrances. The Minnesota DNR Karst Feature Inventory would be a much better
  check, but its host (resources.gisdata.mn.gov) is blocked from this cloud
  environment; download it locally and pass it to `karst validate`.

## Files

* `out/<job>.cands.geojson`: suspected openings (local maxima of the entrance
  score, at least 30 m apart, score at least 0.3).
* `out/<job>.cells.bin`: 30 m score grid for the heat map.
* `out/<job>.done.json`: job statistics; a job with this file is finished.
* `PROGRESS.md`: jobs done at the last commit.
* `mn-cave-map.html`: the map, once the run is done.

## Resume on your own computer

```sh
git clone https://github.com/holdTheDoorHoid/karst-scout.git && cd karst-scout
cargo build --release
mkdir -p run/mn_out
cp results/minnesota/inputs/* run/
cp results/minnesota/out/* run/mn_out/
# ky_terrain.json comes from karst-run-inputs.tar.gz (project files, build/handover/)
tar -xzf ~/Downloads/karst-run-inputs.tar.gz -C run ky_terrain.json
cd run
for i in 0 1 2 3; do
  RAYON_NUM_THREADS=1 ../target/release/karst region-run --jobs mn_jobs.tsv \
    --out mn_out --work work_mn_out --shard "$i/4" --model ky_terrain.json \
    --openings mn_caves.geojson --factor 1 >> mn_$i.log 2>&1 &
done; wait
../target/release/karst region-map --run mn_out=Minnesota \
  --known mn_caves.geojson --title "Minnesota cave map" -o mn-cave-map.html
```

Finished jobs are skipped, so this only does the rest. About 2.5 GB of memory
per worker and roughly 5 CPU-minutes per 10 km tile.

## Result summary

* 161 of 161 jobs done, 136,393 suspected openings (the map shows the strongest 40,000).
* Known-cave check: only 2 of the 4 OpenStreetMap cave entrances lie in the
  scored area, and neither has a suspected opening within 100 m. That is far
  too few to judge the model; check against the Minnesota DNR Karst Feature
  Inventory locally.

## Gap fill (2026-12-15)

Tiles that scored under 60,000 30 m cells (the newest 3DEP project covered only
part of the tile) were rerun with the largest other same-zone 3DEP 1 m project
for that tile (over 50 MB): 8 fill jobs, `inputs/mn_fill_jobs.tsv`, written
into `out/` as `<job>_fill.*`. Overlapping cells are harmless for the map,
which was rebuilt with them. To resume: run `region-run` with
`--jobs mn_fill_jobs.tsv` and the same settings as above.
