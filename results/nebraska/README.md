# Nebraska results

Private: these files hold candidate cave locations. Do not merge into a
public branch.

Nebraska has little true karst, so this run covers four small areas with
caves or pseudokarst (boxes in `ne_boxes.json`, drawn by hand without a
geologic map):

* `se_limestone`: Pennsylvanian limestone bluffs along the Missouri River
  (Cass, Otoe, Nemaha, Richardson counties; Indian Cave area), 69 tiles.
* `niobrara_chalk`: Niobrara Chalk bluffs on the Missouri River (Knox and
  Cedar counties), 47 tiles.
* `pine_ridge`: Pine Ridge sandstone escarpment (piping and rock shelters),
  55 tiles.
* `wildcat_hills`: Wildcat Hills escarpment, 10 tiles.

181 USGS 3DEP 1 m tiles in all (NE_Northeast_2020_D20, NE_Statewide_D23,
NE_NRCS_OrthoLidar_B1_2017, NE_SouthernNE_2018_D19, NE_Sandhills_B4_2016,
NE_Southwest_2020_D20; UTM 13/14/15, EPSG checked per project; newest project
used where they overlap). Scored with the Kentucky terrain-only model
(`ky_terrain.json`, in project files build/handover/karst-run-inputs.tar.gz),
`--factor 1`. That model learned from Kentucky sinkhole karst, so treat
the ranking here as rough. Overture Maps (OpenStreetMap) lists only one cave
entrance in Nebraska (`ne_caves.geojson`).

## Resume or rebuild

```sh
cargo build --release
mkdir -p run && tar -xzf karst-run-inputs.tar.gz -C run   # ky_terrain.json
cp results/nebraska/{ne_jobs.tsv,ne_caves.geojson} run/
mkdir -p run/ne_out && cp results/nebraska/3dep_* run/ne_out/
cd run
for i in 0 1 2 3; do
  RAYON_NUM_THREADS=1 ../target/release/karst region-run --jobs ne_jobs.tsv \
    --out ne_out --work work_ne --shard $i/4 --model ky_terrain.json \
    --openings ne_caves.geojson --factor 1 >> ne_$i.log 2>&1 &
done; wait
../target/release/karst region-map --run ne_out=Nebraska \
  --known ne_caves.geojson --title "Nebraska cave map" -o nebraska-cave-map.html
```

Finished tiles are skipped. Tile lists were made with
scripts/plan_state_tiles.py (index CSV from a bucket listing of the NE_
projects, plus the boxes file).
