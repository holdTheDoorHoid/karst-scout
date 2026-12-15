# Michigan cave-entrance run

Run in the cloud on 2026-12-15 from about 06:49 to 10:08 UTC. **Complete: all
209 jobs are done**, and `mi-cave-map.html` covers the whole run.

**Private data.** The `out/` files hold candidate cave locations. This
repository is private; do not make it public or share these files.

## What was run

* **DEMs:** USGS 3DEP 1 m, every `MI_*` project in the public bucket (index in
  `inputs/mi_index.csv`; the newest project wins where projects overlap).
  One tile with no readable EPSG code took its UTM zone from its file name.
* **Karst mask:** `inputs/mi_karst_mask.geojson`, hand-drawn (the USGS karst
  map host is not reachable from the cloud), with a 2 km buffer:
  * the Alpena and Presque Isle sinkhole district (northeastern Lower
    Peninsula, Devonian limestones);
  * the Niagaran escarpment of the Upper Peninsula from the Garden Peninsula
    east past Manistique to St. Ignace;
  * St. Ignace, Mackinac Island and Drummond Island.
* **Jobs:** 209 tiles of 10 km (`inputs/mi_jobs.tsv`, UTM zones 16 and 17),
  ordered by distance from Alpena so the sinkhole district runs first.
* **Model:** the Kentucky terrain-only entrance model (`ky_terrain.json`), full
  1 m resolution (`--factor 1`), 4 workers.
* **Known openings:** OpenStreetMap has only 5 cave entrances in the area
  (Mackinac Island caves and two at Grand Island), from Overture Maps, in
  `inputs/mi_osm_caves.geojson`. They are shown on the final map; OSM had no
  sinkholes tagged here.

## Files

* `out/<job>.cands.geojson`: suspected openings (local maxima of the entrance
  score, at least 30 m apart, score at least 0.3).
* `out/<job>.cells.bin`: 30 m score grid (f32 lon, lat, best score,
  depression share) for the heat map.
* `out/<job>.done.json`: job statistics; a job with this file is finished.
* `PROGRESS.md`: jobs done at the last commit.
* `mi-cave-map.html`: private single-file map of all 209 tiles, with the 5 OSM caves as known points.

## Resume on your own computer

```sh
git clone https://github.com/holdTheDoorHoid/karst-scout.git && cd karst-scout
cargo build --release
mkdir -p run/mi_out
cp results/michigan/inputs/* run/
cp results/michigan/out/* run/mi_out/
# ky_terrain.json comes from karst-run-inputs.tar.gz (project files, build/handover/)
tar -xzf ~/Downloads/karst-run-inputs.tar.gz -C run ky_terrain.json
cd run
echo '{"type":"FeatureCollection","features":[]}' > mi_known.geojson
for i in 0 1 2 3; do
  RAYON_NUM_THREADS=1 ../target/release/karst region-run --jobs mi_jobs.tsv \
    --out mi_out --work work_mi_out --shard "$i/4" --model ky_terrain.json \
    --openings mi_known.geojson --factor 1 >> mi_$i.log 2>&1 &
done; wait
../target/release/karst region-map --run mi_out="Michigan" \
  --known mi_osm_caves.geojson --title "Michigan cave map" -o mi-cave-map.html
```

Finished jobs are skipped, so this only does the rest. About 2.5 GB of memory
per worker and about 6 CPU-minutes per 10 km tile.

## Check against OpenStreetMap caves

The 3 OSM caves inside the scored area are on Mackinac Island. The nearest
candidate is 16 m from Cave of the Woods, 86 m from Skull Cave and 229 m from
Eagle Point Cave (125,278 candidates in all). The 2 Grand Island entrances lie
outside the karst mask and were not scored. Three points is far too few to
measure accuracy; it only shows the candidates land in the right places.

## Gap fill

23 tiles were only partly covered by their newest 3DEP project, so they were rerun from the largest other project as `<job>_fill` (`mi_fill_jobs.tsv`, run by the Florida thread on 2026-12-15) and the map was rebuilt.
