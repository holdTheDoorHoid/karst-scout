# Western Massachusetts cave-entrance run

Part of the New England marble belt run (Vermont, western Massachusetts,
northwest Connecticut), started in the cloud on 2026-12-15 at about 12:30 UTC.
**Massachusetts is complete: all 24 jobs are done.** See `OSM_CHECK.md` for
the check against OpenStreetMap caves.

**Private data.** The `out/` files hold candidate cave locations. This
repository is private; do not make it public or share these files.

## What was run

* **DEMs:** USGS 3DEP 1 m from the VT, MA and CT projects in the public bucket
  (index in `inputs/ne_index.csv`). For each 10 km tile the **largest** file
  among overlapping projects is used (not the newest), so a project that only
  covers a sliver of a tile does not leave a blank patch.
* **Karst mask:** `inputs/ne_mask.geojson`, hand-drawn (the USGS karst map host
  is not reachable from the cloud): the Berkshire Valley Stockbridge marble (Sheffield, Great Barrington, Stockbridge, Lenox, Pittsfield, Adams), with a 2 km buffer. Tiles near the
  New York line include some Taconic carbonates on the New York side.
* **Jobs:** 24 tiles of 10 km in `inputs/massachusetts_jobs.tsv`.
* **Model:** the Kentucky terrain-only entrance model (`ky_terrain.json`), full
  1 m resolution (`--factor 1`), 4 workers. Connecticut runs first, then
  Massachusetts, then Vermont.
* **Known openings:** 23 OpenStreetMap cave entrances from Overture Maps for
  the whole belt (`inputs/ne_osm_caves.geojson`).

## Files

* `out/<job>.cands.geojson`: suspected openings (score at least 0.3).
* `out/<job>.cells.bin`: 30 m score grid for the heat map.
* `out/<job>.done.json`: job statistics; a job with this file is finished.
* `PROGRESS.md`: jobs done at the last commit.
* `massachusetts-cave-map.html`: private single-file map of all 24 tiles.

## Resume on your own computer

```sh
git clone https://github.com/holdTheDoorHoid/karst-scout.git && cd karst-scout
cargo build --release
mkdir -p run/massachusetts_out
cp results/massachusetts/inputs/* run/
cp results/massachusetts/out/* run/massachusetts_out/
# ky_terrain.json comes from karst-run-inputs.tar.gz (project files, build/handover/)
tar -xzf ~/Downloads/karst-run-inputs.tar.gz -C run ky_terrain.json
cd run
for i in 0 1 2 3; do
  RAYON_NUM_THREADS=1 ../target/release/karst region-run --jobs massachusetts_jobs.tsv \
    --out massachusetts_out --work work_massachusetts --shard "$i/4" --model ky_terrain.json \
    --openings ne_osm_caves.geojson --factor 1 >> massachusetts_$i.log 2>&1 &
done; wait
../target/release/karst region-map --run massachusetts_out="western Massachusetts" \
  --known ne_osm_caves.geojson --title "western Massachusetts cave map" -o massachusetts-cave-map.html
```

Finished jobs are skipped. About 2.5 GB of memory per worker and about 6
CPU-minutes per tile.
