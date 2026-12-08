# ccq-queue

Rust port of the job-queue tools of the `ccq` (cancer-compute) Python package: deterministic job
grids per machine profile with `refill`, `qstat`, the local queue `runner`, `yieldwatch`, and the
GCI helper. Model-only physics tooling. Depends on
[`ccq-analytic`](https://github.com/redwing509/ccq-analytic) (tissue model, JSON/number helpers)
and `regex`.

```
ccq-queue refill ROOT PROFILE WANT   # ccq.refill.refill: write new specs into ROOT/queue/pending
ccq-queue qstat ROOT                 # python -m ccq.qstat ROOT
ccq-queue runner ROOT                # python -m ccq.runner ROOT
ccq-queue yieldwatch ROOT            # python -m ccq.yieldwatch ROOT
ccq-queue dump-grid PROFILE [STEP]   # TSV of the grid (priority, job id, physics key, est hours, fits)
```

Profiles: `box`, `rig1` (analytic jobs), `mail`, `vps3` (Meep jobs). `gci::three_grid` is the
`ccq.gci.three_grid` function as a library call.

## Compatibility with the Python

* **Grid / refill / qstat.** Same specs in the same key order, same job ids (sha1 of the sorted
  compact JSON), same physics keys, same est core-hours, same files written, same qstat text.
  Checked against the Python on a machine without AVX512 (numpy 2.4.4, glibc 2.39): the whole 352,000
  job `box` grid is identical (sha1 of the full dump), the other grids row by row
  (`tests/golden`), and a refill/qstat session byte for byte. `CCQ_STRICT=1 cargo test` requires
  every column to match; the default accepts 1e-12 on the est-hours column.
  *Known difference:* the mail/vps3 grids contain `np.geomspace` frequencies. On AVX512 hosts numpy
  uses SIMD pow there, which can differ from libm in the last bit, so a few job ids differ (the
  physics key, which rounds to 6 digits, never does, so nothing is queued twice). The box and rig1
  grids contain only constants and are identical everywhere.
* **Runner.** Same queue layout, config keys, pause file, yield patterns, slot rules
  (`target_slots` checked on 288 cases against the Python), start/finish/failure handling, job
  timeout, graceful stop with requeue, `status.json` and log lines. Run side by side with the
  Python on a fake job command: same queue moves, same log lines, same status file. Optional
  additions: `code_dir` (where the Python version derives it from its file location) and
  `analytic_bin` (path of a `ccq-analytic` binary; tmm_sweep / mie_map / mc_uncertainty jobs then run
  it instead of `python -m ccq.run`). Yield/shrink patterns use the Rust `regex` syntax; one that
  does not compile pauses the queue with a visible reason (fail safe).
* **Yieldwatch.** Same pause/resume rules, state file and log lines. A missing `docker` binary
  counts as "no containers" instead of a crash; `CCQ_YIELDWATCH_INTERVAL_S` shortens the 15 s loop
  for tests.

Not ported: the Meep/openEMS job code itself, `enqueue_openems_analytic.py`.

MIT licensed.
