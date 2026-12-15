# Arizona run

**Finished 2026-12-15 06:42 UTC: all 242 jobs done.** Map:
`arizona-cave-map.html` (open in a browser; private, holds candidate
locations). 162,253 candidate cells over about 17,500 km² of LiDAR.

## Check against known caves

Only 7 of the 55 OpenStreetMap cave entrances fall on tiles covered here, so
this check is weak. 4 of the 7 have a candidate within 50 m (Wolf Hole Cave
10 m, score 0.99; Footbridge Cave 28 m; two unnamed at 5 m and 40 m), where
chance would give about 7%. Misses: Thunder Cave (240 m), Stantons Cave (3 km,
in the Marble Canyon wall, which a 1 m bare-earth DEM cannot see well) and one
unnamed point. Kartchner Caverns has no 1 m LiDAR yet (see Area).

## Resume or re-run

Cloud run started 2026-12-15 02:12 UTC on 4 workers: USGS 3DEP 1 m tiles, one
10 km job per tile, scored at full resolution with the terrain-only entrance
model (`ky_terrain.json`, `--factor 1`). This folder is pushed about every 15
minutes. **Private:** `jobs/*.cands.geojson` hold candidate cave locations.
Do not make this repository public while they are here.

**Reliability caveat:** the model was trained on humid Kentucky karst. In New
Mexico it still put a candidate within 15 m of 17 of 19 known entrances, but
arid plateau karst, breccia pipes and salt-collapse features differ, so treat
Arizona scores as a rough ranking.

## Area

`az_mask.geojson`, hand-drawn:
1. Kartchner Caverns and the Whetstone Mountains. **Gap:** 3DEP has no 1 m
   tiles yet for the central Whetstones (tiles x56y353, x56y354), so Kartchner
   itself is not covered; only the western flank (Pima County tiles) is.
2. Grand Canyon South Rim and Coconino Plateau (Kaibab and Redwall limestone)
3. Kaibab Plateau and North Rim
4. Arizona Strip: Kanab, Uinkaret and Shivwits plateaus (breccia pipes, sinkholes)
5. Holbrook basin salt-dissolution collapse features

`az_jobs.tsv`: 242 jobs from 14 3DEP projects (newest project wins where tiles
overlap), ordered nearest first to Holbrook, the Kaibab Plateau, the South Rim,
the Arizona Strip and the Whetstones. UTM 12N (26912) from the tile names.
`az_caves.geojson`: 55 OpenStreetMap cave entrances (via Overture, ODbL).

## Resume

Follow docs/RUN_LOCAL.md to build and get `ky_terrain.json` (in
`karst-run-inputs.tar.gz`), then:

```sh
mkdir -p run/az_out
cp results/arizona/az_jobs.tsv results/arizona/az_caves.geojson run/
cp results/arizona/jobs/* run/az_out/        # finished jobs are skipped
cd run
for i in 0 1 2 3 4 5; do
  RAYON_NUM_THREADS=1 ../target/release/karst region-run --jobs az_jobs.tsv \
    --out az_out --work work_az_out --shard $i/6 --model ky_terrain.json \
    --openings az_caves.geojson --factor 1 >> az_$i.log 2>&1 &
done
wait
../target/release/karst region-map --run az_out=Arizona --known az_caves.geojson \
  --title "Arizona cave map" -o arizona-cave-map.html
```

About 350 CPU-seconds and a 0.3 to 0.5 GB download per job, 2.5 GB memory per worker.
