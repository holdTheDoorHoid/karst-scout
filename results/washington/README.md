# Washington run

**Finished 2026-12-15 07:58 UTC: all 59 jobs done.** Map:
`washington-cave-map.html` (open in a browser; private, holds candidate
locations). 46,849 candidate cells over about 4,700 km² of LiDAR.

## Check against known caves

23 of the 68 OpenStreetMap cave entrances fall on covered tiles. 7 have a
candidate within 15 m, where chance would give under 1%: both Ape Cave
entrances (6 m and 10 m), Guler Ice Cave (15 m) and four unnamed Trout Lake
tube openings. Gardner Cave (limestone) is 155 m from the nearest candidate.
The Cheese, Butter and Christmas Tree caves near Trout Lake are 1.3 to 2.1 km
from any candidate. That is a LiDAR coverage gap: their tile (x61y510) is only
about 12% covered by WA_Mount_Adams_LiDAR_2016_D16 and no other 3DEP 1 m
project covers it.

**Gap-fill (2026-12-15):** 5 partly covered tiles near Mount St. Helens and
Indian Heaven were rerun from WA_FEMAHQ_2018_D18 (`jobs/*_fill.*`, list in
`build/handover/gap-fill/wa_fill_jobs.tsv`). The map was rebuilt: 50,955
candidates, known-cave results unchanged.

## Resume or re-run

Cloud run started 2026-12-15 on 4 workers: USGS 3DEP 1 m tiles, one 10 km job
per tile, scored at full resolution with the terrain-only entrance model
(`ky_terrain.json`, `--factor 1`). This folder is pushed about every 15
minutes. **Private:** `jobs/*.cands.geojson` hold candidate cave locations.
Do not make this repository public while they are here.

**Reliability caveat:** the model was trained on Kentucky limestone karst.
Two of the three areas here are lava-tube country, where caves show as
collapse skylights and sinuous trenches on basalt flows, not sinkholes. Treat
lava-tube scores as a rough ranking; the northeastern carbonate belt is closer
to what the model knows.

## Area

`wa_mask.geojson`, hand-drawn:
1. Mount St. Helens south flank: Ape Cave and the Cave Basalt flow
2. Mount Adams, Trout Lake and Indian Heaven lava-tube country
3. Metaline and Pend Oreille carbonate belt (Gardner Cave, Metaline Falls)
4. Colville and Northport carbonate belt (lower priority)

`wa_jobs.tsv`: 59 jobs (24 in UTM 10N for the Cascades, 35 in UTM 11N for the
northeast; EPSG from the tile names, unzoned names are zone 10), from
WA_Mount_Adams_LiDAR_2016_D16, WA_NorthEast_B22, WA_Western_South_2016 and
WA_FEMAHQ_2018_D18, nearest first to Ape Cave, Trout Lake and Gardner Cave.
`wa_caves.geojson`: 68 OpenStreetMap cave entrances (via Overture, ODbL).

## Resume

Follow docs/RUN_LOCAL.md to build and get `ky_terrain.json` (in
`karst-run-inputs.tar.gz`), then:

```sh
mkdir -p run/wa_out
cp results/washington/wa_jobs.tsv results/washington/wa_caves.geojson run/
cp results/washington/jobs/* run/wa_out/        # finished jobs are skipped
cd run
for i in 0 1 2 3 4 5; do
  RAYON_NUM_THREADS=1 ../target/release/karst region-run --jobs wa_jobs.tsv \
    --out wa_out --work work_wa_out --shard $i/6 --model ky_terrain.json \
    --openings wa_caves.geojson --factor 1 >> wa_$i.log 2>&1 &
done
wait
../target/release/karst region-map --run wa_out=Washington --known wa_caves.geojson \
  --title "Washington cave map" -o washington-cave-map.html
```

About 350 CPU-seconds and a 0.3 to 0.5 GB download per job, 2.5 GB memory per worker.
