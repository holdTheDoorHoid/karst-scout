# Iowa cave-entrance run (northeast Iowa Driftless)

Run in the cloud 2026-12-14 21:35 UTC to 2026-12-15 02:06 UTC.

**Private data.** The `out/` files, the map and `inputs/ia_caves.geojson` hold
cave and candidate cave locations. This repository is private; do not make it
public or share these files.

## What was run

* **DEMs:** USGS 3DEP 1 m, project `IA_EasternIA_2019_B19` (445 tiles, index in
  `inputs/ia_index.csv`, UTM zone 15). Other Iowa projects are outside the Driftless.
* **Karst mask:** `inputs/ia_karst_mask.geojson`, a hand-drawn approximation of
  the Paleozoic Plateau (Winneshiek, Allamakee, Clayton, Fayette, Dubuque and
  the edges of neighbouring counties), tiles within about 1 km kept. No public
  karst map was reachable from the cloud.
* **Jobs:** 140 tiles of 10 km (`inputs/ia_jobs.tsv`), nearest Decorah, Waukon,
  Elkader/Guttenberg, Dubuque, Spillville first.
* **Model:** Kentucky terrain-only entrance model (`ky_terrain.json`), 1 m
  (`--factor 1`), 4 workers.
* **Known openings:** `inputs/ia_caves.geojson`, 20 OpenStreetMap cave entrances
  (via Overture Maps, ODbL), used only for the distance-to-known field.

## Files

* `out/<job>.cands.geojson`: suspected openings (local maxima of the entrance
  score, at least 30 m apart, score at least 0.3).
* `out/<job>.cells.bin`: 30 m score grid (f32 lon, lat, best score, depression
  share) for the heat map.
* `out/<job>.done.json`: job statistics; a job with this file is finished.
* `PROGRESS.md`: jobs done at the last commit.

## Resume or rerun on your own computer

```sh
git clone https://github.com/holdTheDoorHoid/karst-scout.git && cd karst-scout
git checkout claude/project-thread-n71a00   # or main, once merged
cargo build --release
mkdir -p run/ia_out
cp results/iowa/inputs/* run/
cp results/iowa/out/* run/ia_out/
# ky_terrain.json comes from karst-run-inputs.tar.gz (project files, build/handover/)
tar -xzf ~/Downloads/karst-run-inputs.tar.gz -C run ky_terrain.json
cd run
for i in 0 1 2 3; do
  RAYON_NUM_THREADS=1 ../target/release/karst region-run --jobs ia_jobs.tsv \
    --out ia_out --work work_ia_out --shard "$i/4" --model ky_terrain.json \
    --openings ia_caves.geojson --factor 1 >> ia_$i.log 2>&1 &
done; wait
# map
../target/release/karst region-map --run ia_out=Iowa \
  --known ia_caves.geojson --title "Iowa cave map" -o ia-cave-map.html
```

Finished jobs are skipped, so this only does the rest; run it again to retry jobs
that failed on network errors. About 2.5 GB of memory per worker. Change `4`
(and the shard list) to your core count to use more workers.

## Finished run (2026-12-15 02:06 UTC)
## Finished run (2026-12-15 02:06 UTC)

All 140 jobs finished: 126,574 suspected openings over about 14,000 km².
Tiles with lots of terrain hit the per-tile cap of about 1,015 candidates, so
treat the list as a ranking (sort by `entrance_score`), not a count.
`ia-cave-map.html` is the heat map with candidates and known entrances.

Quick check against the 20 OpenStreetMap entrances (several are in Minnesota or
Wisconsin, outside the run): only Pictured Rock Cave has a candidate within
100 m (score 0.55, top 90% of candidates); Niagara Cave and an unnamed
entrance have one within about 100 to 200 m, Crystal Lake Cave within 320 m.
The Maquoketa Caves entrances (Jackson County) sit about 4 km outside the
hand-drawn mask. The Kentucky model clearly transfers only weakly to the
Driftless bluffs; a local model or Iowa sinkhole labels would help.
