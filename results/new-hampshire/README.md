# New Hampshire cave finder results (private)

Candidate cave openings from the karst-scout run of 2026-12-15 on USGS 3DEP 1 m
LiDAR. **These are candidate cave locations: keep this repository private.**

* One combined Maine + New Hampshire run of 125 jobs (10 km tiles within 1 km of
  three boxes, `menh_mask.geojson` in results/maine/): Knox County lime belt
  (Thomaston, Rockland, Camden; 20 tiles), Haverhill / Lisbon marble along the
  Connecticut River (NH, 40 tiles; the 72°W zone line means some area is scored
  in both UTM 18 and 19) and the Aroostook limestone (65 tiles). All finished.
  `menh_state.tsv` says which job belongs to which state.
* Model: Kentucky terrain-only entrance model (`ky_terrain.json`, `--factor 1`).
  These are small carbonate pockets in mostly crystalline rock, so read the
  scores as a rough ranking only.
* None of the 27 OpenStreetMap caves in Maine and New Hampshire (mostly talus
  and sea caves) fall in the scored area, so there is no check against known caves.
* Files per job in `out/`: `<job>.cands.geojson`, `<job>.cells.bin`, `<job>.done.json`.
* Map: project files build/maps/new-hampshire-cave-map.html.

## Rerun

Inputs: project files build/handover/maine-nh/menh-run-inputs.tar.gz. Unpack into
`run/` with `ky_terrain.json`, then run `karst region-run --jobs menh_jobs.tsv
--out menh_out --model ky_terrain.json --openings menh_caves.geojson --factor 1`
(add `--shard i/N` per worker). Finished jobs are skipped.
