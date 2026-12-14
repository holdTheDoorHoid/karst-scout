# Virginia run (USGS 3DEP 1 m, 2026-12-14)

Private results. `va_out/` holds candidate cave locations: never make this
repository or these files public.

* Area: hand-drawn Valley and Ridge polygon (`va_karst_mask.geojson`, east edge
  on the Blue Ridge front, Appalachian Plateau coalfield left out), 2 km buffer.
* Tiles: `va_index.csv` lists all `VA_*` 3DEP 1 m projects; `va_jobs.tsv` has
  344 jobs (one 10 km tile each, newest project wins), ordered so the
  Shenandoah Valley and south-west Virginia come first.
* Model: `ky_terrain.json` (Kentucky terrain-only entrance model) at
  `--factor 1`, the same set-up as Tennessee. Known openings: OpenStreetMap cave
  entrances via Overture (`va_caves.geojson`, in the project-files handover).
* Not covered: tiles in `VA_FEMA-NRCS_SouthCentral_2017_D17`,
  `VA_West_Chesapeake_Bay_Watershed_Lidar_2017_B17` and
  `VA_SouthamptonHenricoWMBG_2019_B19` had no readable EPSG (all east of the
  Blue Ridge, so outside the karst mask anyway).

## Resume

```sh
mkdir -p run && cp results/virginia/va_jobs.tsv run/ && cp -r results/virginia/va_out run/
# plus ky_terrain.json and va_caves.geojson from the handover (build/handover/virginia/)
cd run && for i in 0 1 2 3; do RAYON_NUM_THREADS=1 ../target/release/karst region-run \
  --jobs va_jobs.tsv --out va_out --work work_va_out --shard "$i/4" \
  --model ky_terrain.json --openings va_caves.geojson --factor 1 > va_$i.log 2>&1 & done; wait
../target/release/karst region-map --run va_out=Virginia --known va_caves.geojson \
  --title "Virginia cave map" -o va-cave-map.html
```

Finished jobs (`*.done.json`) are skipped, so this is safe to stop and restart.
Budget about 350 CPU-seconds and 2.5 GB of memory per job.
