# Oklahoma run: how to resume locally

**Status: all 492 jobs finished on 2026-12-15 (10:10 UTC).** The map is
`oklahoma-cave-map.html`. The steps below are only needed to rerun or extend it.

Cloud run started 2026-12-15 00:08 UTC on 4 workers, USGS 3DEP 1 m, scored at
full resolution with the terrain-only entrance model (`ky_terrain.json`, as
used for Tennessee and Texas). This folder is updated about every 15 minutes;
`PROGRESS.txt` says how far it got.
**Private:** `jobs/*.cands.geojson` hold candidate cave locations. Do not make
this repository public while they are here.

## Area

`ok_mask.geojson` holds three hand-drawn areas, run in this order:

1. **Arbuckle Mountains** (limestone, Murray, Carter, Johnston, Pontotoc): 80 jobs.
2. **Ozark edge** in the northeast (Delaware, Adair, Cherokee, Mayes, Ottawa): 92 jobs.
3. **Western gypsum karst** (Blaine Formation belt from Woods and Woodward
   counties to Greer and Harmon, including Alabaster Caverns): 320 jobs.

`ok_jobs.tsv` lists the 492 jobs (one 10 km 3DEP tile each). Tile EPSG codes
come from the tile names (UTM zone 14 unless the name says 13 or 15).
`ok_caves.geojson`: only 7 OpenStreetMap cave entrances (via Overture, ODbL),
so there is little public data to check Oklahoma against.

Gypsum caves form differently from limestone caves, and the model was trained
on Kentucky limestone, so treat the western scores as a rough ranking.

## Resume

Follow docs/RUN_LOCAL.md to build and get `ky_terrain.json` (in
`karst-run-inputs.tar.gz`), then:

```sh
mkdir -p run/ok_out
cp results/oklahoma/ok_jobs.tsv results/oklahoma/ok_caves.geojson run/
cp results/oklahoma/jobs/* run/ok_out/        # finished jobs are skipped
cd run
for i in 0 1 2 3 4 5; do
  RAYON_NUM_THREADS=1 ../target/release/karst region-run --jobs ok_jobs.tsv \
    --out ok_out --work work_ok_out --shard $i/6 --model ky_terrain.json \
    --openings ok_caves.geojson --factor 1 >> ok_$i.log 2>&1 &
done
wait
../target/release/karst region-map --run ok_out=Oklahoma --known ok_caves.geojson \
  --title "Oklahoma cave map" -o oklahoma-cave-map.html
```

About 2.5 GB of memory per worker and about 5 minutes per job per worker,
plus a 0.3 to 0.5 GB download each.
