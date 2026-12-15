# Tennessee plateau: west tail

Helper run for the Cumberland Plateau share (see that folder's README on
branch `claude/project-thread-rbe7eo`). This branch runs lines 151 to 221 of
`tn_plateau_jobs.tsv` (71 westernmost tiles, x = 66 to 68), from line 221
backwards, with the same settings: `ky_terrain.json`, `--factor 1`,
`--openings tn_caves.geojson`. File names in `out/` match the main plateau
folder, so merging is a plain copy. Job list: `tn_plateau_tail_jobs.tsv`.

**Private data.** `out/` holds candidate cave locations.

## Fill jobs

12 tail tiles had under 60,000 scored cells because the newest 3DEP project
covers only part of the tile. Each got a `<job>_fill` job from the largest
other project for the same x, y and EPSG (`tn_tail_fill_jobs.tsv`), written to
the same `out/`. Two partial tiles, `3dep_26916_x68y406` and
`3dep_26916_x69y406`, have no other source over 50 MB.
