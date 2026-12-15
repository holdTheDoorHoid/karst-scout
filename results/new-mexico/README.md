# New Mexico run

**Finished 2026-12-15 02:03 UTC: all 133 jobs done.** Map:
`new-mexico-cave-map.html` (open in a browser; private, holds candidate
locations). 114,178 candidate cells over about 13,000 km².

## Check against known caves

19 OpenStreetMap cave entrances lie in the area. For 17 of them the model put
a candidate within 15 m (Carlsbad Cavern 9 m, score 0.995; Lechuguilla 2 m,
0.85; Fort Stanton Cave 5 m, 0.99; Parks Ranch Cave 4 m, 0.995). Candidates
cover about 0.6% of the ground within 15 m of a random point, so this is far
above chance. Misses: Slaughter Canyon Cave (47 m) and The Grotto (3.2 km,
which looks like a mislocated OSM point). The model does not see the known
caves, but 19 points is a small and well-known sample, so treat this as
encouraging rather than proof.

**Gap-fill (2026-12-15):** 9 partly covered tiles around Fort Stanton and the
upper Rio Hondo were rerun from NM_RioHondo_2014 (`jobs/*_fill.*`, list in
`build/handover/gap-fill/nm_fill_jobs.tsv`). The map was rebuilt: 122,752
candidates, known-cave results unchanged.

## Resume or re-run

Cloud run started 2026-12-14 21:36 UTC on 4 workers: USGS 3DEP 1 m tiles
(projects NM_SouthEast_2018_D19, NM_RioHondo_2014), one 10 km job per tile,
scored at full resolution with the terrain-only entrance model
(`ky_terrain.json`, `--factor 1`). This folder is pushed about every 15 minutes.
**Private:** `jobs/*.cands.geojson` hold candidate cave locations. Do not make
this repository public while they are here.

**Reliability caveat:** the model was trained on humid Kentucky karst. Arid
gypsum and reef-limestone karst looks different (fewer soil-covered sinkholes,
more fissures, collapse pits in bare rock, playas and wind deflation hollows
that are not karst). Treat New Mexico scores as a rough ranking only.

## Area

`nm_mask.geojson`, hand-drawn (no public karst map was fetched):
1. Guadalupe Mountains, Capitan reef and Carlsbad Caverns
2. Gypsum Plain (Castile Formation) south and east of Carlsbad
3. Pecos valley gypsum karst, Carlsbad north to Roswell and Bottomless Lakes
4. Fort Stanton and Capitan area (Rio Hondo), lower priority

`nm_jobs.tsv`: 133 jobs, nearest first to Carlsbad Caverns, the Pecos north
of Carlsbad and Bottomless Lakes. Tile EPSG from the file name (UTM 13N,
26913). `nm_caves.geojson`: 19 OpenStreetMap cave entrances (via Overture,
ODbL) for the distance-to-known-cave column; few, so validation here is weak.

## Resume

Follow docs/RUN_LOCAL.md to build and get `ky_terrain.json` (in
`karst-run-inputs.tar.gz`), then:

```sh
mkdir -p run/nm_out
cp results/new-mexico/nm_jobs.tsv results/new-mexico/nm_caves.geojson run/
cp results/new-mexico/jobs/* run/nm_out/        # finished jobs are skipped
cd run
for i in 0 1 2 3 4 5; do
  RAYON_NUM_THREADS=1 ../target/release/karst region-run --jobs nm_jobs.tsv \
    --out nm_out --work work_nm_out --shard $i/6 --model ky_terrain.json \
    --openings nm_caves.geojson --factor 1 >> nm_$i.log 2>&1 &
done
wait
../target/release/karst region-map --run nm_out=NewMexico --known nm_caves.geojson \
  --title "New Mexico cave map" -o new-mexico-cave-map.html
```

Expect about 2.5 GB of memory per worker and roughly 350 CPU-seconds per job
plus a 0.3 to 0.5 GB download each.

To add more of New Mexico (for example the Sacramento Mountains, the San
Andres, or the Roosevelt/Chaves gypsum), add polygons to `nm_mask.geojson`,
list tiles with `curl "https://prd-tnm.s3.amazonaws.com/?list-type=2&prefix=StagedProducts/Elevation/1m/Projects/NM_"`
and append `3dep_269ZZ_xXXyYYY<TAB>url` lines to `nm_jobs.tsv`.
