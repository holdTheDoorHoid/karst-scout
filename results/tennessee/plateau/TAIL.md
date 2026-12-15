# Tennessee plateau: west tail

Helper run for the Cumberland Plateau share (see that folder's README on
branch `claude/project-thread-rbe7eo`). This branch runs lines 151 to 221 of
`tn_plateau_jobs.tsv` (71 westernmost tiles, x = 66 to 68), from line 221
backwards, with the same settings: `ky_terrain.json`, `--factor 1`,
`--openings tn_caves.geojson`. File names in `out/` match the main plateau
folder, so merging is a plain copy. Job list: `tn_plateau_tail_jobs.tsv`.

**Private data.** `out/` holds candidate cave locations.
