# North Carolina run: how to resume locally

Cloud run started 2026-12-15 07:02 UTC on 4 workers, USGS 3DEP 1 m, scored at
full resolution with the terrain-only entrance model (`ky_terrain.json`, as
used for the other states). This folder is updated about every 15 minutes.
**Private:** `jobs/*.cands.geojson` hold candidate cave locations. Do not make
this repository public while they are here.

## Area

`nc_mask.geojson`: two hand-drawn polygons: the coastal plain Castle Hayne
limestone karst (sinkholes and sinkhole ponds in Pender, New Hanover, Onslow,
Jones, Craven and Duplin counties) and the Murphy marble belt from Cherokee
County to the Nantahala area. `nc_jobs.tsv` lists 219 jobs (one 10 km 3DEP
tile each): 173 coastal (`NC_HurricaneFlorence_2020_D20`, UTM zones 17 and
18) and 46 in the mountains (`NC_Phase5_2018_A18`; the belt straddles 84°W, so
USGS has both zone 16 and 17 tiles there and some area is scored twice).
`nc_index.csv` is the full North Carolina 1 m tile index (1,396 tiles, 4
projects) and `nc_epsg.csv` its EPSG cache. `nc_caves.geojson`: 4
OpenStreetMap cave entrances (via Overture, ODbL) in the wider area, for the
distance-to-known-cave column.

Note: the coastal karst is shallow sinkholes and ponds, not caves you can
enter, and the entrance model was trained on Kentucky. Read the coastal
scores as "likely solution depressions" rather than cave entrances.

## Resume

Follow docs/RUN_LOCAL.md to build and get `ky_terrain.json` (in
`karst-run-inputs.tar.gz`), then:

```sh
mkdir -p run/nc_out
cp results/north-carolina/nc_jobs.tsv results/north-carolina/nc_caves.geojson run/
cp results/north-carolina/jobs/* run/nc_out/        # finished jobs are skipped
cd run
for i in 0 1 2 3 4 5; do
  RAYON_NUM_THREADS=1 ../target/release/karst region-run --jobs nc_jobs.tsv \
    --out nc_out --work work_nc_out --shard $i/6 --model ky_terrain.json \
    --openings nc_caves.geojson --factor 1 >> nc_$i.log 2>&1 &
done
wait
../target/release/karst region-map --run nc_out=North_Carolina --known nc_caves.geojson \
  --title "North Carolina cave map" -o north-carolina-cave-map.html
```

Expect about 2.5 GB of memory per worker and roughly 350 CPU-seconds per job
plus a 0.3 to 0.5 GB download each. Re-running the loop retries failed jobs.

To add more areas, add a polygon (with `"KARST": "INTENSE"`) to
`nc_mask.geojson` and re-plan:

```sh
karst region-plan --usgs-index nc_index.csv --epsg-cache nc_epsg.csv \
  --mask nc_mask.geojson --buffer-m 0 -o nc_jobs.tsv
```


## Status (2026-12-15)

All 219 jobs finished at 11:10 UTC (from about 09:50 a second thread ran the
list from the far end; its jobs were merged in here). `north-carolina-cave-map.html`
is the built map (209,571 candidates, top 40,000 drawn). None of the 29
OpenStreetMap cave entrances in North Carolina has a candidate within 100 m;
most of them lie outside these two areas, and the coastal karst has
sinkholes rather than enterable caves. The coastal scores are best read as
"likely solution depressions"; there is no cave-level check for this state.
