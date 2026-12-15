# North Dakota results

Private: these files hold candidate cave locations. Do not merge into a
public branch.

North Dakota has no carbonate karst at the surface, so this run covers
pseudokarst only (boxes in `nd_boxes.json`, drawn by hand):

* `badlands_south_unit` and `little_missouri_north`: the Little Missouri
  badlands (Theodore Roosevelt NP units), where piping forms caves and
  sinks in the Fort Union clays, 60 tiles.
* `killdeer_mtns`: Killdeer Mountains (Medicine Hole fissure cave), 4 tiles.

64 USGS 3DEP 1 m tiles (ND_SouthWest_2021_D21, ND_Phase11_C24,
ND_Lidar_Phase10; UTM 13N, EPSG 26913, checked). Scored with the Kentucky
terrain-only model (`ky_terrain.json`, project files
build/handover/karst-run-inputs.tar.gz), `--factor 1`, so the ranking is
rough for piping features. Overture Maps (OpenStreetMap) has one cave
entrance in North Dakota (`nd_caves.geojson`).

## Resume or rebuild

```sh
cargo build --release
mkdir -p run && tar -xzf karst-run-inputs.tar.gz -C run   # ky_terrain.json
cp results/north-dakota/{nd_jobs.tsv,nd_caves.geojson} run/
mkdir -p run/nd_out && cp results/north-dakota/3dep_* run/nd_out/
cd run
for i in 0 1 2 3; do
  RAYON_NUM_THREADS=1 ../target/release/karst region-run --jobs nd_jobs.tsv \
    --out nd_out --work work_nd --shard $i/4 --model ky_terrain.json \
    --openings nd_caves.geojson --factor 1 >> nd_$i.log 2>&1 &
done; wait
../target/release/karst region-map --run nd_out="North Dakota" \
  --known nd_caves.geojson --title "North Dakota pseudokarst map" -o north-dakota-cave-map.html
```
