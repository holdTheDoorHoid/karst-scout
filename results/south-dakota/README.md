# South Dakota (Black Hills) results

Private: these files hold candidate cave locations. Do not merge into a
public branch.

* LiDAR: USGS 3DEP 1 m, project SD_BlackHills_D23 (110 tiles of 10 km,
  UTM 13N, EPSG 26913), the whole Black Hills uplift. Jobs are ordered by
  distance to Wind Cave and Jewel Cave, so the Madison (Pahasapa) Limestone
  and Minnelusa belt around them runs first and the crystalline core last.
* Model: Kentucky terrain-only entrance model (`ky_terrain.json`, project
  files build/handover/karst-run-inputs.tar.gz), `--factor 1`. It was
  trained on Kentucky karst, so expect a rougher ranking here.
* Known caves: 7 OpenStreetMap cave entrances from Overture Maps
  (`sd_caves.geojson`).
* Per tile: `<job>.cands.geojson` (suspected openings), `<job>.cells.bin`
  (score grid), `<job>.done.json`.

## Resume or rebuild

```sh
cargo build --release
mkdir -p run && tar -xzf karst-run-inputs.tar.gz -C run   # ky_terrain.json
cp results/south-dakota/{sd_jobs.tsv,sd_caves.geojson} run/
mkdir -p run/sd_out && cp results/south-dakota/3dep_* run/sd_out/
cd run
for i in 0 1 2 3; do
  RAYON_NUM_THREADS=1 ../target/release/karst region-run --jobs sd_jobs.tsv \
    --out sd_out --work work_sd --shard $i/4 --model ky_terrain.json \
    --openings sd_caves.geojson --factor 1 >> sd_$i.log 2>&1 &
done; wait
../target/release/karst region-map --run sd_out="South Dakota" \
  --known sd_caves.geojson --title "Black Hills cave map" -o black-hills-cave-map.html
```

Finished tiles are skipped. Each tile is about 200 MB to download and about
6.5 CPU-minutes. A copy of everything is also in project files under
build/handover/south-dakota/.
