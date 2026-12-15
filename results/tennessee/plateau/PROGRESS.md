# Tennessee plateau progress

All 150 jobs of lines 1-150 done, plus 39 fill jobs (<job>_fill) for tiles under 60,000 scored cells, at 2026-12-15 12:36 UTC.
Lines 151-221 were run by the West Virginia thread (branch claude/tn-plateau-tail).
10 edge tiles have no second project: x71-x77 y406, x78y393, x77y391, x74y388.

2026-12-15: the candidate files (`*.cands.geojson`) for the 150 jobs of lines 1-150
were missing from git (`.gitignore` excludes `*.geojson`). They were added from a
separate local run of the same jobs and settings on Michael's PC; its `cells.bin`
files are byte-identical to the ones here. The 39 fill jobs still have no
candidate files in git: that local run did not include fill jobs.
