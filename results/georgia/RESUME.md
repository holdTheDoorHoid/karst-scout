# Georgia run: how to resume locally

Cloud run started 2026-12-14 21:35 UTC on 4 workers, USGS 3DEP 1 m, scored at full
resolution with the terrain-only entrance model (`ky_terrain.json`, as used
for Tennessee, Missouri and Texas). This folder is updated about every 15
minutes. **Private:** `jobs/*.cands.geojson` hold candidate cave locations. Do
not make this repository public while they are here.

## Area

`ga_mask.geojson`: a hand-drawn polygon over northwest Georgia's Valley and
Ridge and Cumberland Plateau limestone (Dade, Walker, Catoosa, Chattooga,
Whitfield, Floyd, Gordon, Bartow and parts of Murray and Polk), ending west of
the Blue Ridge. `ga_jobs.tsv` lists 100 jobs, one per 10 km 3DEP tile, ordered
nearest the Pigeon/Lookout Mountain cave belt first. Mostly
`GA_Statewide_2018_B18_DRRA` (UTM zone 16, EPSG 26916; the zone is in the tile
name, `USGS_1M_16_...`). `ga_index.csv` is the full Georgia tile index (2,631
tiles, 7 projects) and `ga_epsg.csv` its EPSG cache, so re-planning needs no
header reads. `ga_caves.geojson`: 10 OpenStreetMap cave entrances (via Overture,
ODbL) for the distance-to-known-cave column.

## Resume

Follow docs/RUN_LOCAL.md to build and get `ky_terrain.json` (in
`karst-run-inputs.tar.gz`), then:

```sh
mkdir -p run/ga_out
cp results/georgia/ga_jobs.tsv results/georgia/ga_caves.geojson run/
cp results/georgia/jobs/* run/ga_out/        # finished jobs are skipped
cd run
for i in 0 1 2 3 4 5; do
  RAYON_NUM_THREADS=1 ../target/release/karst region-run --jobs ga_jobs.tsv \
    --out ga_out --work work_ga_out --shard $i/6 --model ky_terrain.json \
    --openings ga_caves.geojson --factor 1 >> ga_$i.log 2>&1 &
done
wait
../target/release/karst region-map --run ga_out=Georgia --known ga_caves.geojson \
  --title "Georgia cave map" -o georgia-cave-map.html
```

Expect about 2.5 GB of memory per worker and roughly 350 CPU-seconds per job
plus a 0.3 to 0.5 GB download each. Re-running the loop retries failed jobs.

To cover more of Georgia (for example the Dougherty Plain sinkhole karst
around Albany, in `GA_SW_Georgia_22_County_Lidar_2017_B17`), add a polygon to
`ga_mask.geojson` and re-plan:

```sh
karst region-plan --usgs-index ga_index.csv --epsg-cache ga_epsg.csv \
  --mask ga_mask.geojson --buffer-m 0 -o ga_jobs.tsv
```

## Status (2026-12-15)

All 100 jobs finished at 00:52 UTC; `georgia-cave-map.html` is the built map
(88,732 candidates, top 40,000 drawn). Check against the 6 OpenStreetMap
entrances inside the area: 1 has a candidate within 30 m and 3 within 100 m,
the best ranking in the top 9.4% of candidates. Six points is too few to
judge accuracy here; treat the ranking as unvalidated for Georgia.
