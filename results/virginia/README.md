# Virginia run (USGS 3DEP 1 m, 2026-12-14 to 15): complete, 456 of 456 jobs

Private results. `va_out/` holds candidate cave locations: never make this
repository or these files public.

* Area: hand-drawn Valley and Ridge polygon (`va_karst_mask.geojson`, east edge
  on the Blue Ridge front, Appalachian Plateau coalfield left out), 2 km buffer.
* Tiles: `va_index.csv` lists all `VA_*` 3DEP 1 m projects; `va_jobs.tsv` has
  456 jobs (one 10 km tile each, newest project wins). The first plan had
  344; 112 more (central Valley and Ridge, Rockbridge to Alleghany and the
  Roanoke area) were added on 2026-12-14 once `USGS_1M_<zone>_` tiles got their
  EPSG from the file name.
* Model: `ky_terrain.json` (Kentucky terrain-only entrance model) at
  `--factor 1`, the same set-up as Tennessee. Known openings: OpenStreetMap cave
  entrances via Overture (`va_caves.geojson`, in the project-files handover).
* Not covered: West Virginia tiles inside the hand-drawn polygon (only
  `VA_*` projects were listed).

## Resume

```sh
mkdir -p run && cp results/virginia/va_jobs.tsv run/ && cp -r results/virginia/va_out run/
# or unpack the handover: cat va-handover.tar.gz.part* | tar -xzf - -C run
# (build/handover/virginia/; it also has ky_terrain.json and va_caves.geojson)
cd run && for i in 0 1 2 3; do RAYON_NUM_THREADS=1 ../target/release/karst region-run \
  --jobs va_jobs.tsv --out va_out --work work_va_out --shard "$i/4" \
  --model ky_terrain.json --openings va_caves.geojson --factor 1 > va_$i.log 2>&1 & done; wait
../target/release/karst region-map --run va_out=Virginia --known va_caves.geojson \
  --title "Virginia cave map" -o va-cave-map.html
```

Finished jobs (`*.done.json`) are skipped, so this is safe to stop and restart.
Budget about 350 CPU-seconds and 2.5 GB of memory per job.
