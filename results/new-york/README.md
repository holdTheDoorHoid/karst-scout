# New York cave-entrance run

Run in the cloud on 2026-12-15 from about 00:11 to 06:45 UTC. **Complete: all
375 jobs are done**, and `ny-cave-map.html` covers the whole run.

**Private data.** The `out/` files hold candidate cave locations. This
repository is private; do not make it public or share these files.

## What was run

* **DEMs:** USGS 3DEP 1 m, every `NY_*` project in the public bucket except
  Long Island (no carbonate rock). Index in `inputs/ny_index.csv`; the newest
  project wins where projects overlap.
* **Karst mask:** `inputs/ny_karst_mask.geojson`, hand-drawn approximate
  carbonate belts (the USGS karst map host is not reachable from the cloud):
  the Onondaga and Helderberg belt from Buffalo to Albany, with the Schoharie
  valley, the Helderberg escarpment and the Hudson Valley front down to Port
  Jervis; the Mohawk Valley limestones; the Lockport dolomite; Hudson Valley
  carbonates in Dutchess and Columbia; the Jefferson County limestone plain;
  and the Champlain lowland. A 2 km buffer is added. Replace it with the USGS
  karst map (OFR 2014-1156) for a proper run.
* **Jobs:** 375 tiles of 10 km (`inputs/ny_jobs.tsv`, UTM zones 17 and 18),
  ordered by distance from Schoharie County so the Helderberg and Schoharie
  karst runs first.
* **Model:** the Kentucky terrain-only entrance model (`ky_terrain.json`), full
  1 m resolution (`--factor 1`), 4 workers.
* **Known openings:** none loaded, so the distance-to-known field is empty.

## Files

* `out/<job>.cands.geojson`: suspected openings (local maxima of the entrance
  score, at least 30 m apart, score at least 0.3).
* `out/<job>.cells.bin`: 30 m score grid (f32 lon, lat, best score,
  depression share) for the heat map.
* `out/<job>.done.json`: job statistics; a job with this file is finished.
* `PROGRESS.md`: jobs done at the last commit.
* `ny-cave-map.html`: private single-file map of all 375 tiles.

## Resume on your own computer

```sh
git clone https://github.com/holdTheDoorHoid/karst-scout.git && cd karst-scout
cargo build --release
mkdir -p run/ny_out
cp results/new-york/inputs/* run/
cp results/new-york/out/* run/ny_out/
# ky_terrain.json comes from karst-run-inputs.tar.gz (project files, build/handover/)
tar -xzf ~/Downloads/karst-run-inputs.tar.gz -C run ky_terrain.json
cd run
echo '{"type":"FeatureCollection","features":[]}' > ny_known.geojson
for i in 0 1 2 3; do
  RAYON_NUM_THREADS=1 ../target/release/karst region-run --jobs ny_jobs.tsv \
    --out ny_out --work work_ny_out --shard "$i/4" --model ky_terrain.json \
    --openings ny_known.geojson --factor 1 >> ny_$i.log 2>&1 &
done; wait
../target/release/karst region-map --run ny_out="New York" \
  --title "New York cave map" -o ny-cave-map.html
```

Finished jobs are skipped, so this only does the rest. About 2.5 GB of memory
per worker and about 6 CPU-minutes per 10 km tile (about 40 CPU-hours for all
375).

## Gap fill (2026-12-15)

Tiles that scored under 60,000 30 m cells (the newest 3DEP project covered only
part of the tile) were rerun with the largest other same-zone 3DEP 1 m project
for that tile (over 50 MB): 107 fill jobs, `inputs/ny_fill_jobs.tsv`, written
into `out/` as `<job>_fill.*`. `ny-cave-map.html` was rebuilt with them.
Overlapping cells are harmless for the map. To resume: run `region-run` with
`--jobs ny_fill_jobs.tsv` and the same settings as above.
