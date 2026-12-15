# Tennessee: Cumberland Plateau share

Part of the Tennessee run, split three ways on 2026-12-15 to finish faster:

* `3dep_26916` jobs with x <= 65 (west and Highland Rim): the entrance-detector
  thread, `results/tennessee/` on branch `claude/project-thread-0qd32e`.
* `3dep_26917` jobs (east of 84°W, Valley and Ridge): the Pennsylvania thread,
  `results/tennessee/east/`.
* `3dep_26916` jobs with x >= 66 (Cumberland Plateau and escarpment, 221
  tiles): this folder. The job list is `tn_plateau_jobs.tsv`, run east to west.
  Lines 1-150 run here; lines 151-221 (the western tail) were taken by the
  West Virginia thread on 2026-12-15 10:10 UTC, pushed to the same layout on
  branch `claude/tn-plateau-tail`.

Same settings as the rest of Tennessee: `tn_jobs.tsv` from
`karst-run-inputs.tar.gz` (project files, build/handover/), Kentucky
terrain-only model `ky_terrain.json`, `--factor 1`, `--openings
tn_caves.geojson`, default window, stride and bins.

**Private data.** `out/` holds candidate cave locations. Keep the repository
private.

## Files

* `out/<job>.cands.geojson`: suspected openings (score at least 0.3).
* `out/<job>.cells.bin`: 30 m score grid for the heat map.
* `out/<job>.done.json`: job statistics; a job with this file is finished.
* `PROGRESS.md`: jobs done at the last commit.

## Resume on your own computer

```sh
cargo build --release
mkdir -p run/tn_out
cp results/tennessee/plateau/tn_plateau_jobs.tsv run/
cp results/tennessee/plateau/out/* run/tn_out/
tar -xzf ~/Downloads/karst-run-inputs.tar.gz -C run ky_terrain.json tn_caves.geojson
cd run
for i in 0 1 2 3; do
  RAYON_NUM_THREADS=1 ../target/release/karst region-run --jobs tn_plateau_jobs.tsv \
    --out tn_out --work work_tn_out --shard "$i/4" --model ky_terrain.json \
    --openings tn_caves.geojson --factor 1 >> tn_$i.log 2>&1 &
done; wait
```

Finished jobs are skipped.
