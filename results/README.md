# Region results (private)

Candidate cave openings from `region-run`, one GeoJSON per job (block of
KyFromAbove tiles or one 3DEP tile), pushed as the cloud run finishes them.
Properties: `entrance_score` (model score, 0-1), `nearest_known_m`, `job`.

These are suspected cave locations. Keep this repository private and do not
share these files. The 30 m score grids (`*.cells.bin`) are too large for git
and are in the project files (`build/handover/`).

Michael asked on 2026-12-14 for findings to be pushed to GitHub as they
complete. On 2026-12-15 the finished state runs were merged into `main`; each
`results/<state>/` folder has its own README with the mask, job list and
resume steps. States still running (and the newest additions) keep arriving
on their threads' branches and are merged as they finish.
