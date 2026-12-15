# Tennessee east cave-entrance run

Part of the Tennessee run, split between two cloud workers so no tile runs
twice. This folder holds the **eastern share**: every job in the handover
`tn_jobs.tsv` whose id starts `3dep_26917` (UTM zone 17, east of 84°W: Valley
and Ridge and East Tennessee), 224 jobs, listed in `inputs/tne_jobs.tsv`. The `3dep_26916` jobs with tile
x >= 66 (Cumberland Plateau) are run by a third worker in
`results/tennessee/plateau/`; those with x <= 65 by the main Tennessee run. Run on 2026-12-15 from about 07:47 to 12:52 UTC: all done.

**Private data.** `out/` holds candidate cave locations. This repository is
private; do not make it public or share these files.

Same setup as the main Tennessee run: USGS 3DEP 1 m tiles, the Kentucky
terrain-only model (`ky_terrain.json`), `--factor 1`, known openings
`tn_caves.geojson`, 4 workers.

## Resume on your own computer

```sh
git clone https://github.com/holdTheDoorHoid/karst-scout.git && cd karst-scout
cargo build --release
mkdir -p run/tne_out
cp results/tennessee/east/inputs/* run/
cp results/tennessee/east/out/* run/tne_out/
# ky_terrain.json and tn_caves.geojson come from karst-run-inputs.tar.gz
# (project files, build/handover/)
tar -xzf ~/Downloads/karst-run-inputs.tar.gz -C run ky_terrain.json tn_caves.geojson
cd run
for i in 0 1 2 3; do
  RAYON_NUM_THREADS=1 ../target/release/karst region-run --jobs tne_jobs.tsv \
    --out tne_out --work work_tne_out --shard "$i/4" --model ky_terrain.json \
    --openings tn_caves.geojson --factor 1 >> tne_$i.log 2>&1 &
done; wait
```

To map all of Tennessee, copy this folder's `out/` and the other worker's
Tennessee outputs into one `tn_out` folder and run
`karst region-map --run tn_out=Tennessee --known tn_caves.geojson -o tn-cave-map.html`.

## Fill jobs

The planner picks the newest 3DEP project per tile, which sometimes covers only
a sliver of it. For the 67 tiles with under 60,000 scored 30 m cells, a fill job
`<job>_fill` reran the tile with the largest other project for the same tile
(same UTM zone, over 50 MB) where one existed: 27 fill jobs, all in
`inputs/tne_jobs.tsv` and `out/`. The other 40 thin tiles are mostly on the
state border, with no fuller project. Overlapping cells are harmless for the map.

## Result

251 of 251 jobs done (224 tiles plus 27 fills). The `out/` folder is also in the
project files at `build/handover/tennessee-east/` (tar.gz split in 85 MB parts:
`cat tennessee-east-out.tar.gz.part* | tar -xzf -` gives `tne_out/`).
