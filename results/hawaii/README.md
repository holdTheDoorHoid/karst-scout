# Hawaii run

**Finished 2026-12-15 15:45 UTC: all 246 jobs done** (lines 1-134 by the
NM/AZ/WA thread, lines 135-246 by the Kentucky/Tennessee thread, same settings).
Map: `hawaii-cave-map.html` (open in a browser; private, holds candidate
locations). 168,023 candidate cells over about 16,700 km² of LiDAR.

## Check against known caves

21 of the 25 OpenStreetMap cave entrances fall near covered tiles. 5 have a
candidate within 15 m (Gulch Cave 6 m, Waiū o Hina Lava Tube 8 m, Emesine Cave
10 m, an unnamed lava tube 11 m, Delissea Cave 15 m), where chance would give
under 1%; 10 are within 100 m. Six points, including Hana Lava Tube, are 4.5
to 5.7 km from any candidate, which looks like gaps in 1 m coverage rather
than scoring misses. Weaker than Washington, but well above chance.

## Resume or re-run

Cloud run started 2026-12-15 ~12:35 UTC on 4 workers: USGS 3DEP 1 m tiles, one
10 km job per tile, scored at full resolution with the terrain-only entrance
model (`ky_terrain.json`, `--factor 1`). This folder is pushed about every 15
minutes. **Private:** `jobs/*.cands.geojson` hold candidate cave locations.
Do not make this repository public while they are here.

**Reliability caveat:** the model was trained on Kentucky limestone karst. In
Washington it still found lava-tube entrances well (7 of 23 known entrances
within 15 m, including both Ape Cave entrances), but treat Hawaiian scores as
a rough ranking. Many Hawaiian caves are on private or culturally sensitive
land: candidates are for desk study, not an invitation to visit.

## Area

`hi_mask.geojson`: the whole Island of Hawaii and East Maui (Haleakala).
`hi_jobs.tsv`: 246 jobs (203 from HI_Hawaii_Island_Lidar_NOAA_2017_B17, 43
from HI_NOAAMauiOahu_2020_B20), ordered nearest first to the Kazumura area
(Puna), Kona, Ocean View and Hana. 3DEP names all these tiles in UTM zone 4
(the Big Island tiles use an extended zone 4 grid); `region-run` reads the
real CRS from each file, so the `26904` in job ids is only a label.
`hi_caves.geojson`: 25 OpenStreetMap cave entrances (via Overture, ODbL).

## Resume

Follow docs/RUN_LOCAL.md to build and get `ky_terrain.json` (in
`karst-run-inputs.tar.gz`), then:

```sh
mkdir -p run/hi_out
cp results/hawaii/hi_jobs.tsv results/hawaii/hi_caves.geojson run/
cp results/hawaii/jobs/* run/hi_out/        # finished jobs are skipped
cd run
for i in 0 1 2 3 4 5; do
  RAYON_NUM_THREADS=1 ../target/release/karst region-run --jobs hi_jobs.tsv \
    --out hi_out --work work_hi_out --shard $i/6 --model ky_terrain.json \
    --openings hi_caves.geojson --factor 1 >> hi_$i.log 2>&1 &
done
wait
../target/release/karst region-map --run hi_out=Hawaii --known hi_caves.geojson \
  --title "Hawaii cave map" -o hawaii-cave-map.html
```

About 350 CPU-seconds and a 0.3 to 0.5 GB download per full job, 2.5 GB memory per worker.
