# West Virginia cave-entrance run

Run in the cloud on 2026-12-14 from about 20:55 to 23:50 UTC. **Complete: all 143
jobs are done**, and `wv-cave-map.html` covers the whole run.

**Private data.** The `out/` files hold candidate cave locations. This
repository is private; do not make it public or share these files.

## What was run

* **DEMs:** USGS 3DEP 1 m, projects `WV_FEMA_R3_East_2016`,
  `WV_FEMAR3_Southcentral_2018_D19` (index in `inputs/wv_index.csv`).
  `WV_FEMAHQ_2018_D18` (around Tucker and Grant counties) has no EPSG code the
  planner can read, but its file names say UTM zone 17, so it was added as
  EPSG 26917 (`inputs/wv_epsg2.csv`). Its 23 tiles that no other project covers
  were appended to the end of `inputs/wv_jobs.tsv` (143 jobs in all).
* **Karst mask:** `inputs/wv_karst_mask.geojson`, hand-drawn approximate
  carbonate belts (the USGS karst map host was not reachable from the cloud):
  Greenbrier belt south (Mercer, Monroe, Greenbrier, Pocahontas), Greenbrier
  belt north (Randolph, Tucker, Preston), Valley and Ridge (Pendleton, Grant,
  Hardy) and the Great Valley (Berkeley, Jefferson), with a 2 km buffer.
  Replace it with the USGS karst map (OFR 2014-1156) for a proper run.
* **Jobs:** 120 tiles (plus 23 appended later) of 10 km (`inputs/wv_jobs.tsv`), ordered so the southern
  Greenbrier belt (Greenbrier and Monroe counties first) runs first.
* **Model:** the Kentucky terrain-only entrance model (`ky_terrain.json`, as
  used for Tennessee), full 1 m resolution (`--factor 1`), 4 workers.
* **Known openings:** none loaded (no public WV cave layer was at hand), so
  the distance-to-known field is empty.

## Files

* `out/<job>.cands.geojson`: suspected openings (local maxima of the entrance
  score, at least 30 m apart, score at least 0.3).
* `out/<job>.cells.bin`: 30 m score grid (f32 lon, lat, best score,
  depression share) for the heat map.
* `out/<job>.done.json`: job statistics; a job with this file is finished.
* `PROGRESS.md`: jobs done at the last commit.
* `wv-cave-map.html`: private single-file map of all 143 tiles (open locally in a browser; rebuild it with `region-map` after resuming).

## Resume on your own computer

```sh
git clone https://github.com/holdTheDoorHoid/karst-scout.git && cd karst-scout
cargo build --release
mkdir -p run/wv_out
cp results/west-virginia/inputs/* run/
cp results/west-virginia/out/* run/wv_out/
# ky_terrain.json comes from karst-run-inputs.tar.gz (project files, build/handover/)
tar -xzf ~/Downloads/karst-run-inputs.tar.gz -C run ky_terrain.json
cd run
echo '{"type":"FeatureCollection","features":[]}' > wv_known.geojson
for i in 0 1 2 3; do
  RAYON_NUM_THREADS=1 ../target/release/karst region-run --jobs wv_jobs.tsv \
    --out wv_out --work work_wv_out --shard "$i/4" --model ky_terrain.json \
    --openings wv_known.geojson --factor 1 >> wv_$i.log 2>&1 &
done; wait
# map
../target/release/karst region-map --run wv_out="West Virginia" \
  --title "West Virginia cave map" -o wv-cave-map.html
```

Finished jobs are skipped, so this only does the rest. Keep the shard count
the same (4) or jobs are simply re-split; done jobs are still skipped. About
2.5 GB of memory per worker; about 6 CPU-minutes per 10 km tile.

## Gap fill

Tile `3dep_26917_x56y425` was only partly covered by its project, so it was rerun as `3dep_26917_x56y425_fill` (`wv_fill_jobs.tsv`, 89,027 cells, 775 candidates) and the map was rebuilt on 2026-12-15.
