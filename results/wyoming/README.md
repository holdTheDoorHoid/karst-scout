# Wyoming results

Private: these files hold candidate cave locations. Do not merge into a
public branch.

* LiDAR: USGS 3DEP 1 m tiles from WY_FEMA_East_2019_D19, WY_North_Converse_2020_D20,
  WY_SouthCentral_2020_D20, WY_Sheridan_2020_D20, WY_LaramieLidar_2021_D21 and
  WY_Casper_Natrona_2015 (10 km tiles, UTM 12N/13N, EPSG 26912/26913).
* Area: 505 tiles in rough boxes around the Madison Limestone belts, in this
  order: Bighorn Mountains (174), Bear Lodge (30), Wyoming Black Hills (8),
  Pryor Mountains edge (6), Wind River Range NE flank (144), Laramie Range
  (133), Casper Mountain (10). The boxes are drawn by hand
  (scripts/plan_wyoming_tiles.py), with no geologic map, so they include some
  basin and granite core. Where two projects overlap, the newer one is used.
* Model: Kentucky terrain-only entrance model (`ky_terrain.json`, project
  files build/handover/karst-run-inputs.tar.gz), `--factor 1`. It was
  trained on Kentucky karst, so expect a rougher ranking here.
* Known caves: 13 OpenStreetMap cave entrances from Overture Maps
  (`wy_caves.geojson`).
* Per tile: `<job>.cands.geojson`, `<job>.cells.bin` (score grid),
  `<job>.done.json`.

## Resume or rebuild

```sh
cargo build --release
mkdir -p run && tar -xzf karst-run-inputs.tar.gz -C run   # ky_terrain.json
cp results/wyoming/{wy_jobs.tsv,wy_caves.geojson} run/
mkdir -p run/wy_out && cp results/wyoming/3dep_* run/wy_out/
cd run
for i in 0 1 2 3; do
  RAYON_NUM_THREADS=1 ../target/release/karst region-run --jobs wy_jobs.tsv \
    --out wy_out --work work_wy --shard $i/4 --model ky_terrain.json \
    --openings wy_caves.geojson --factor 1 >> wy_$i.log 2>&1 &
done; wait
../target/release/karst region-map --run wy_out=Wyoming \
  --known wy_caves.geojson --title "Wyoming cave map" -o wyoming-cave-map.html
```

Finished tiles are skipped. Each tile is about 230 MB to download and about
5-7 CPU-minutes, so all 505 take about 50 CPU-hours. A copy is also in
project files under build/handover/wyoming/.
