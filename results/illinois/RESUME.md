# Illinois run: how to resume locally

Cloud run started 2026-12-15 00:54 UTC on 4 workers, USGS 3DEP 1 m, scored at
full resolution with the terrain-only entrance model (`ky_terrain.json`, as
used for Tennessee, Georgia and the other states). This folder is updated
about every 15 minutes. **Private:** `jobs/*.cands.geojson` hold candidate
cave locations. Do not make this repository public while they are here.

## Area

`il_mask.geojson`: three hand-drawn polygons:

1. the southwestern Illinois sinkhole plain (Monroe, southern St. Clair and
   western Randolph counties),
2. the Shawnee Hills and Hardin County fluorspar karst (Union to Hardin
   counties),
3. the Driftless area in Jo Daviess County.

`il_jobs.tsv` lists 163 jobs (one 10 km 3DEP tile each), mostly
`IL_HicksDome_FluorsparDistrict_2019_D19` in the south and
`IL_8County_PlusChampaign_2019_B19` in Jo Daviess. Areas west of 90°W are in
UTM zone 15 and the rest in zone 16; USGS publishes both zones' tiles near the
boundary, so a few tiles there are scored twice. `il_index.csv` is the full
Illinois tile index (3,245 tiles, 34 projects) and `il_epsg.csv` its EPSG
cache (from the zone in the tile name, or the tile column for older names).
`il_caves.geojson`: 30 OpenStreetMap cave entrances (via Overture, ODbL)
inside the three areas, for the distance-to-known-cave column.

## Resume

Follow docs/RUN_LOCAL.md to build and get `ky_terrain.json` (in
`karst-run-inputs.tar.gz`), then:

```sh
mkdir -p run/il_out
cp results/illinois/il_jobs.tsv results/illinois/il_caves.geojson run/
cp results/illinois/jobs/* run/il_out/        # finished jobs are skipped
cd run
for i in 0 1 2 3 4 5; do
  RAYON_NUM_THREADS=1 ../target/release/karst region-run --jobs il_jobs.tsv \
    --out il_out --work work_il_out --shard $i/6 --model ky_terrain.json \
    --openings il_caves.geojson --factor 1 >> il_$i.log 2>&1 &
done
wait
../target/release/karst region-map --run il_out=Illinois --known il_caves.geojson \
  --title "Illinois cave map" -o illinois-cave-map.html
```

Expect about 2.5 GB of memory per worker and roughly 350 CPU-seconds per job
plus a 0.3 to 0.5 GB download each. Re-running the loop retries failed jobs.

To cover more of Illinois, add a polygon (with `"KARST": "INTENSE"`) to
`il_mask.geojson` and re-plan:

```sh
karst region-plan --usgs-index il_index.csv --epsg-cache il_epsg.csv \
  --mask il_mask.geojson --buffer-m 0 -o il_jobs.tsv
```

## Status (2026-12-15)

All 163 jobs finished at 03:58 UTC; `illinois-cave-map.html` is the built map
(133,392 candidates, top 40,000 drawn). Check against the 30 OpenStreetMap
entrances inside the areas: 10 have a candidate within 30 m and 17 within
100 m. For those 10, the nearest candidate's rank among all candidates is
0.9%, 3.1%, 14%, 19%, 32%, 38%, 67%, 93%, 99% and 100%: two rank very high,
but overall the Kentucky terrain model does not separate Illinois caves well
from other candidates. Treat the ranking as weak here.

Gap fill (2026-12-15): 10 partial-coverage tiles were rerun from the next
largest 3DEP project as `<job>_fill` jobs by another thread (list in
build/handover/gap-fill/il_fill_jobs.tsv) and the map rebuilt.
