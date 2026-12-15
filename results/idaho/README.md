# Idaho cave-entrance run

Run in the cloud on 2026-12-15 from about 04:58 to 07:46 UTC. All 153 jobs are
done and `id-cave-map.html` is the full map (private: open it locally).

**Private data.** The `out/` files and `inputs/id_caves.geojson` hold cave and
candidate cave locations. This repository is private; do not make it public or
share these files.

## What was run

* **DEMs:** USGS 3DEP 1 m. The planned jobs use `ID_SouthernID_2018_D19`
  (110), `ID_Franklin_Bear_2017` (26), `ID_SouthernGaps_D23` (9) and
  `ID_2023BlaineCaribou_C25` (8). `inputs/id_index.csv` lists just those
  projects' tiles (the full `ID_` index had 3,275 tiles).
* **Mask:** `inputs/id_karst_mask.geojson`, hand-drawn approximate areas with
  a 1 km buffer: the Craters of the Moon lava field (lava tubes, `kind=lava`),
  and carbonate areas (`kind=carbonate`) in the Bear River Range, the Portneuf
  and Bannock ranges, and the southern Lost River and Lemhi ranges. The ranges
  are only partly covered by 1 m LiDAR.
* **Jobs:** 153 tiles of 10 km (`inputs/id_jobs.tsv`), ordered outward from
  Craters of the Moon.
* **Model:** the Kentucky terrain-only entrance model (`ky_terrain.json`),
  full 1 m resolution (`--factor 1`), 4 workers. Lava-tube skylights and
  collapse trenches are not karst, so expect the model to rank them only
  roughly.
* **Known openings:** `inputs/id_caves.geojson`, 76 OpenStreetMap cave
  entrances across Idaho (via Overture Maps, ODbL), used only for the
  distance-to-known field.

## Files

* `out/<job>.cands.geojson`: suspected openings (local maxima of the entrance
  score, at least 30 m apart, score at least 0.3).
* `out/<job>.cells.bin`: 30 m score grid for the heat map.
* `out/<job>.done.json`: job statistics; a job with this file is finished.
* `PROGRESS.md`: jobs done at the last commit.
* `id-cave-map.html`: the map, once the run is done.

## Resume on your own computer

```sh
git clone https://github.com/holdTheDoorHoid/karst-scout.git && cd karst-scout
cargo build --release
mkdir -p run/id_out
cp results/idaho/inputs/* run/
cp results/idaho/out/* run/id_out/
# ky_terrain.json comes from karst-run-inputs.tar.gz (project files, build/handover/)
tar -xzf ~/Downloads/karst-run-inputs.tar.gz -C run ky_terrain.json
cd run
for i in 0 1 2 3; do
  RAYON_NUM_THREADS=1 ../target/release/karst region-run --jobs id_jobs.tsv \
    --out id_out --work work_id_out --shard "$i/4" --model ky_terrain.json \
    --openings id_caves.geojson --factor 1 >> id_$i.log 2>&1 &
done; wait
../target/release/karst region-map --run id_out=Idaho \
  --known id_caves.geojson --title "Idaho cave map" -o id-cave-map.html
```

Finished jobs are skipped, so this only does the rest. About 2.5 GB of memory
per worker and roughly 5 CPU-minutes per 10 km tile.

## Result summary

* 153 of 153 jobs done, 123,277 suspected openings (the map shows the strongest 40,000).
* Quick check: 10 of the 76 OpenStreetMap cave entrances lie inside the scored
  area. 6 of them have a suspected opening within 100 m, ranked in the top
  1%, 4%, 7% (three) and 29%. A rough sanity check on few caves, not a validation.

## Gap fill (2026-12-15)

Tiles that scored under 60,000 30 m cells (the newest 3DEP project covered only
part of the tile) were rerun with the largest other same-zone 3DEP 1 m project
for that tile (over 50 MB): 22 fill jobs, `inputs/id_fill_jobs.tsv`, written
into `out/` as `<job>_fill.*`. Overlapping cells are harmless for the map,
which was rebuilt with them. To resume: run `region-run` with
`--jobs id_fill_jobs.tsv` and the same settings as above.
