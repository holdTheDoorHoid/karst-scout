# Arkansas run (Ozark Plateaus)

Started in the cloud on 2026-12-14 at about 20:57 UTC, with 4 workers, and
stopped when the cloud credit ran out. Results are committed as jobs finish to
`results/arkansas/` on branch `claude/project-thread-yee265` (private repo:
these are candidate cave locations, do not make them public).

## What was run

* **Area:** the Springfield and Salem plateaus of the Arkansas Ozarks, from a
  hand-drawn polygon (`results/arkansas/inputs/ar_mask.geojson`) with a 2 km
  buffer. It runs along the state line from -94.6 to -90.2 and south to the
  edge of the Boston Mountains (about 35.75-36.0 N). It is approximate: a
  geologic map would sharpen it.
* **DEM:** USGS 3DEP 1 m tiles from projects named `AR_` (2,689 tiles in
  `ar_index.csv`, 286 jobs in the mask; one tile, AR_NRCS_A2_2016 x45y369, had
  no EPSG code and was skipped).
* **Model:** `ky_terrain.json`, the terrain-only Kentucky entrance model, the
  same one used for Tennessee. Scores are a ranking within Arkansas, not a
  probability.
* **Known caves:** only 12 OpenStreetMap cave entrances in Arkansas (from
  Overture, `scripts/overture_cave_entrances.py --bbox=-94.62,34.9,-90.0,36.5`).
  Jobs are ordered nearest these caves first, so the cloud run covers the best
  known cave country before the rest.
* **Speed:** about 3 minutes per 10 km tile per worker (about 1.8 CPU-s/km²).

## Resume on your own computer

Follow docs/RUN_LOCAL.md for the tools and `run/` folder, then:

```sh
git fetch origin claude/project-thread-yee265
git checkout claude/project-thread-yee265
mkdir -p run/ar_out
cp results/arkansas/inputs/* run/
cp results/arkansas/out/* run/ar_out/        # finished jobs are skipped
tar -xzf ~/Downloads/karst-run-inputs.tar.gz -C run   # for ky_terrain.json
RUN_DIR=$PWD/run WORKERS=6 scripts/run_region.sh ar
RUN_DIR=$PWD/run scripts/run_region.sh map    # map now includes Arkansas
```

`results/arkansas/STATUS.md` says how many jobs were done at the last commit.
