# Tennessee west tail (100 tiles)

A share of the western Tennessee run, split off from the detector thread's job
list on 2026-12-15 to finish sooner. Same settings as the rest of Tennessee:
`ky_terrain.json`, `--factor 1`, `--openings tn_caves.geojson`, default window,
margin, stride and bin. Jobs are in `tn_jobs_west_tail.tsv` (ids
3dep_26916_x60y402 to 3dep_26916_x65y406); `out/` uses the same file names as the
other Tennessee parts, so the files can be copied into one `tn_out` folder for
the combined map.

**Private data:** `out/` holds candidate cave locations.

To resume locally, copy `out/*` into `run/tn_out/`, put `ky_terrain.json` and
`tn_caves.geojson` (both in `karst-run-inputs.tar.gz`, project files
build/handover/) in `run/`, and run `karst region-run --jobs
tn_jobs_west_tail.tsv --out tn_out ...` with the settings above; finished jobs
are skipped.
