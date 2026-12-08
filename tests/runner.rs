//! Runner behaviour. The expected slot counts in CASES come from running ccq/runner.py's
//! `target_slots` with `reserve_count` and `load1` replaced by the values in each row; the
//! end-to-end tests encode what the Python runner did with the same fake job command (checked by
//! running both side by side: same queue moves, same log lines, same status.json).

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use ccq_analytic::py::parse_json;
use ccq_queue::runner::{job_cmd, target_slots};

type Case = (
    i64,
    Option<i64>,
    Option<f64>,
    usize,
    bool,
    usize,
    f64,
    usize,
);

const CASES: &[Case] = &[
    (3, Some(2), Some(7.0), 0, false, 0, 0.5, 3),
    (3, Some(2), Some(7.0), 0, false, 0, 3.9, 3),
    (3, Some(2), Some(7.0), 0, false, 0, 7.0, 0),
    (3, Some(2), Some(7.0), 0, false, 0, 9.0, 0),
    (3, Some(2), Some(7.0), 0, false, 1, 0.5, 3),
    (3, Some(2), Some(7.0), 0, false, 1, 3.9, 3),
    (3, Some(2), Some(7.0), 0, false, 1, 7.0, 0),
    (3, Some(2), Some(7.0), 0, false, 1, 9.0, 0),
    (3, Some(2), Some(7.0), 0, false, 3, 0.5, 3),
    (3, Some(2), Some(7.0), 0, false, 3, 3.9, 3),
    (3, Some(2), Some(7.0), 0, false, 3, 7.0, 0),
    (3, Some(2), Some(7.0), 0, false, 3, 9.0, 0),
    (3, Some(2), Some(7.0), 0, true, 0, 0.5, 3),
    (3, Some(2), Some(7.0), 0, true, 0, 3.9, 3),
    (3, Some(2), Some(7.0), 0, true, 0, 7.0, 2),
    (3, Some(2), Some(7.0), 0, true, 0, 9.0, 2),
    (3, Some(2), Some(7.0), 0, true, 1, 0.5, 3),
    (3, Some(2), Some(7.0), 0, true, 1, 3.9, 3),
    (3, Some(2), Some(7.0), 0, true, 1, 7.0, 0),
    (3, Some(2), Some(7.0), 0, true, 1, 9.0, 0),
    (3, Some(2), Some(7.0), 0, true, 3, 0.5, 3),
    (3, Some(2), Some(7.0), 0, true, 3, 3.9, 3),
    (3, Some(2), Some(7.0), 0, true, 3, 7.0, 0),
    (3, Some(2), Some(7.0), 0, true, 3, 9.0, 0),
    (3, Some(2), Some(7.0), 1, false, 0, 0.5, 3),
    (3, Some(2), Some(7.0), 1, false, 0, 3.9, 3),
    (3, Some(2), Some(7.0), 1, false, 0, 7.0, 0),
    (3, Some(2), Some(7.0), 1, false, 0, 9.0, 0),
    (3, Some(2), Some(7.0), 1, false, 1, 0.5, 3),
    (3, Some(2), Some(7.0), 1, false, 1, 3.9, 3),
    (3, Some(2), Some(7.0), 1, false, 1, 7.0, 0),
    (3, Some(2), Some(7.0), 1, false, 1, 9.0, 0),
    (3, Some(2), Some(7.0), 1, false, 3, 0.5, 3),
    (3, Some(2), Some(7.0), 1, false, 3, 3.9, 3),
    (3, Some(2), Some(7.0), 1, false, 3, 7.0, 0),
    (3, Some(2), Some(7.0), 1, false, 3, 9.0, 0),
    (3, Some(2), Some(7.0), 1, true, 0, 0.5, 3),
    (3, Some(2), Some(7.0), 1, true, 0, 3.9, 3),
    (3, Some(2), Some(7.0), 1, true, 0, 7.0, 2),
    (3, Some(2), Some(7.0), 1, true, 0, 9.0, 2),
    (3, Some(2), Some(7.0), 1, true, 1, 0.5, 3),
    (3, Some(2), Some(7.0), 1, true, 1, 3.9, 3),
    (3, Some(2), Some(7.0), 1, true, 1, 7.0, 0),
    (3, Some(2), Some(7.0), 1, true, 1, 9.0, 0),
    (3, Some(2), Some(7.0), 1, true, 3, 0.5, 3),
    (3, Some(2), Some(7.0), 1, true, 3, 3.9, 3),
    (3, Some(2), Some(7.0), 1, true, 3, 7.0, 0),
    (3, Some(2), Some(7.0), 1, true, 3, 9.0, 0),
    (3, Some(2), Some(7.0), 3, false, 0, 0.5, 3),
    (3, Some(2), Some(7.0), 3, false, 0, 3.9, 3),
    (3, Some(2), Some(7.0), 3, false, 0, 7.0, 2),
    (3, Some(2), Some(7.0), 3, false, 0, 9.0, 2),
    (3, Some(2), Some(7.0), 3, false, 1, 0.5, 3),
    (3, Some(2), Some(7.0), 3, false, 1, 3.9, 3),
    (3, Some(2), Some(7.0), 3, false, 1, 7.0, 2),
    (3, Some(2), Some(7.0), 3, false, 1, 9.0, 2),
    (3, Some(2), Some(7.0), 3, false, 3, 0.5, 3),
    (3, Some(2), Some(7.0), 3, false, 3, 3.9, 3),
    (3, Some(2), Some(7.0), 3, false, 3, 7.0, 2),
    (3, Some(2), Some(7.0), 3, false, 3, 9.0, 2),
    (3, Some(2), Some(7.0), 3, true, 0, 0.5, 3),
    (3, Some(2), Some(7.0), 3, true, 0, 3.9, 3),
    (3, Some(2), Some(7.0), 3, true, 0, 7.0, 2),
    (3, Some(2), Some(7.0), 3, true, 0, 9.0, 2),
    (3, Some(2), Some(7.0), 3, true, 1, 0.5, 3),
    (3, Some(2), Some(7.0), 3, true, 1, 3.9, 3),
    (3, Some(2), Some(7.0), 3, true, 1, 7.0, 2),
    (3, Some(2), Some(7.0), 3, true, 1, 9.0, 2),
    (3, Some(2), Some(7.0), 3, true, 3, 0.5, 3),
    (3, Some(2), Some(7.0), 3, true, 3, 3.9, 3),
    (3, Some(2), Some(7.0), 3, true, 3, 7.0, 2),
    (3, Some(2), Some(7.0), 3, true, 3, 9.0, 2),
    (3, None, None, 0, false, 0, 0.5, 3),
    (3, None, None, 0, false, 0, 3.9, 3),
    (3, None, None, 0, false, 0, 7.0, 3),
    (3, None, None, 0, false, 0, 9.0, 3),
    (3, None, None, 0, false, 1, 0.5, 3),
    (3, None, None, 0, false, 1, 3.9, 3),
    (3, None, None, 0, false, 1, 7.0, 3),
    (3, None, None, 0, false, 1, 9.0, 3),
    (3, None, None, 0, false, 3, 0.5, 3),
    (3, None, None, 0, false, 3, 3.9, 3),
    (3, None, None, 0, false, 3, 7.0, 3),
    (3, None, None, 0, false, 3, 9.0, 3),
    (3, None, None, 0, true, 0, 0.5, 3),
    (3, None, None, 0, true, 0, 3.9, 3),
    (3, None, None, 0, true, 0, 7.0, 3),
    (3, None, None, 0, true, 0, 9.0, 3),
    (3, None, None, 0, true, 1, 0.5, 3),
    (3, None, None, 0, true, 1, 3.9, 3),
    (3, None, None, 0, true, 1, 7.0, 3),
    (3, None, None, 0, true, 1, 9.0, 3),
    (3, None, None, 0, true, 3, 0.5, 3),
    (3, None, None, 0, true, 3, 3.9, 3),
    (3, None, None, 0, true, 3, 7.0, 3),
    (3, None, None, 0, true, 3, 9.0, 3),
    (3, None, None, 1, false, 0, 0.5, 3),
    (3, None, None, 1, false, 0, 3.9, 3),
    (3, None, None, 1, false, 0, 7.0, 3),
    (3, None, None, 1, false, 0, 9.0, 3),
    (3, None, None, 1, false, 1, 0.5, 3),
    (3, None, None, 1, false, 1, 3.9, 3),
    (3, None, None, 1, false, 1, 7.0, 3),
    (3, None, None, 1, false, 1, 9.0, 3),
    (3, None, None, 1, false, 3, 0.5, 3),
    (3, None, None, 1, false, 3, 3.9, 3),
    (3, None, None, 1, false, 3, 7.0, 3),
    (3, None, None, 1, false, 3, 9.0, 3),
    (3, None, None, 1, true, 0, 0.5, 3),
    (3, None, None, 1, true, 0, 3.9, 3),
    (3, None, None, 1, true, 0, 7.0, 3),
    (3, None, None, 1, true, 0, 9.0, 3),
    (3, None, None, 1, true, 1, 0.5, 3),
    (3, None, None, 1, true, 1, 3.9, 3),
    (3, None, None, 1, true, 1, 7.0, 3),
    (3, None, None, 1, true, 1, 9.0, 3),
    (3, None, None, 1, true, 3, 0.5, 3),
    (3, None, None, 1, true, 3, 3.9, 3),
    (3, None, None, 1, true, 3, 7.0, 3),
    (3, None, None, 1, true, 3, 9.0, 3),
    (3, None, None, 3, false, 0, 0.5, 3),
    (3, None, None, 3, false, 0, 3.9, 3),
    (3, None, None, 3, false, 0, 7.0, 3),
    (3, None, None, 3, false, 0, 9.0, 3),
    (3, None, None, 3, false, 1, 0.5, 3),
    (3, None, None, 3, false, 1, 3.9, 3),
    (3, None, None, 3, false, 1, 7.0, 3),
    (3, None, None, 3, false, 1, 9.0, 3),
    (3, None, None, 3, false, 3, 0.5, 3),
    (3, None, None, 3, false, 3, 3.9, 3),
    (3, None, None, 3, false, 3, 7.0, 3),
    (3, None, None, 3, false, 3, 9.0, 3),
    (3, None, None, 3, true, 0, 0.5, 3),
    (3, None, None, 3, true, 0, 3.9, 3),
    (3, None, None, 3, true, 0, 7.0, 3),
    (3, None, None, 3, true, 0, 9.0, 3),
    (3, None, None, 3, true, 1, 0.5, 3),
    (3, None, None, 3, true, 1, 3.9, 3),
    (3, None, None, 3, true, 1, 7.0, 3),
    (3, None, None, 3, true, 1, 9.0, 3),
    (3, None, None, 3, true, 3, 0.5, 3),
    (3, None, None, 3, true, 3, 3.9, 3),
    (3, None, None, 3, true, 3, 7.0, 3),
    (3, None, None, 3, true, 3, 9.0, 3),
    (6, Some(1), Some(4.0), 0, false, 0, 0.5, 4),
    (6, Some(1), Some(4.0), 0, false, 0, 3.9, 4),
    (6, Some(1), Some(4.0), 0, false, 0, 7.0, 0),
    (6, Some(1), Some(4.0), 0, false, 0, 9.0, 0),
    (6, Some(1), Some(4.0), 0, false, 1, 0.5, 3),
    (6, Some(1), Some(4.0), 0, false, 1, 3.9, 3),
    (6, Some(1), Some(4.0), 0, false, 1, 7.0, 0),
    (6, Some(1), Some(4.0), 0, false, 1, 9.0, 0),
    (6, Some(1), Some(4.0), 0, false, 3, 0.5, 1),
    (6, Some(1), Some(4.0), 0, false, 3, 3.9, 1),
    (6, Some(1), Some(4.0), 0, false, 3, 7.0, 0),
    (6, Some(1), Some(4.0), 0, false, 3, 9.0, 0),
    (6, Some(1), Some(4.0), 0, true, 0, 0.5, 4),
    (6, Some(1), Some(4.0), 0, true, 0, 3.9, 4),
    (6, Some(1), Some(4.0), 0, true, 0, 7.0, 1),
    (6, Some(1), Some(4.0), 0, true, 0, 9.0, 1),
    (6, Some(1), Some(4.0), 0, true, 1, 0.5, 3),
    (6, Some(1), Some(4.0), 0, true, 1, 3.9, 3),
    (6, Some(1), Some(4.0), 0, true, 1, 7.0, 0),
    (6, Some(1), Some(4.0), 0, true, 1, 9.0, 0),
    (6, Some(1), Some(4.0), 0, true, 3, 0.5, 1),
    (6, Some(1), Some(4.0), 0, true, 3, 3.9, 1),
    (6, Some(1), Some(4.0), 0, true, 3, 7.0, 0),
    (6, Some(1), Some(4.0), 0, true, 3, 9.0, 0),
    (6, Some(1), Some(4.0), 1, false, 0, 0.5, 4),
    (6, Some(1), Some(4.0), 1, false, 0, 3.9, 4),
    (6, Some(1), Some(4.0), 1, false, 0, 7.0, 0),
    (6, Some(1), Some(4.0), 1, false, 0, 9.0, 0),
    (6, Some(1), Some(4.0), 1, false, 1, 0.5, 3),
    (6, Some(1), Some(4.0), 1, false, 1, 3.9, 3),
    (6, Some(1), Some(4.0), 1, false, 1, 7.0, 0),
    (6, Some(1), Some(4.0), 1, false, 1, 9.0, 0),
    (6, Some(1), Some(4.0), 1, false, 3, 0.5, 1),
    (6, Some(1), Some(4.0), 1, false, 3, 3.9, 1),
    (6, Some(1), Some(4.0), 1, false, 3, 7.0, 0),
    (6, Some(1), Some(4.0), 1, false, 3, 9.0, 0),
    (6, Some(1), Some(4.0), 1, true, 0, 0.5, 4),
    (6, Some(1), Some(4.0), 1, true, 0, 3.9, 4),
    (6, Some(1), Some(4.0), 1, true, 0, 7.0, 1),
    (6, Some(1), Some(4.0), 1, true, 0, 9.0, 1),
    (6, Some(1), Some(4.0), 1, true, 1, 0.5, 3),
    (6, Some(1), Some(4.0), 1, true, 1, 3.9, 3),
    (6, Some(1), Some(4.0), 1, true, 1, 7.0, 0),
    (6, Some(1), Some(4.0), 1, true, 1, 9.0, 0),
    (6, Some(1), Some(4.0), 1, true, 3, 0.5, 1),
    (6, Some(1), Some(4.0), 1, true, 3, 3.9, 1),
    (6, Some(1), Some(4.0), 1, true, 3, 7.0, 0),
    (6, Some(1), Some(4.0), 1, true, 3, 9.0, 0),
    (6, Some(1), Some(4.0), 3, false, 0, 0.5, 4),
    (6, Some(1), Some(4.0), 3, false, 0, 3.9, 4),
    (6, Some(1), Some(4.0), 3, false, 0, 7.0, 2),
    (6, Some(1), Some(4.0), 3, false, 0, 9.0, 2),
    (6, Some(1), Some(4.0), 3, false, 1, 0.5, 3),
    (6, Some(1), Some(4.0), 3, false, 1, 3.9, 3),
    (6, Some(1), Some(4.0), 3, false, 1, 7.0, 2),
    (6, Some(1), Some(4.0), 3, false, 1, 9.0, 2),
    (6, Some(1), Some(4.0), 3, false, 3, 0.5, 1),
    (6, Some(1), Some(4.0), 3, false, 3, 3.9, 1),
    (6, Some(1), Some(4.0), 3, false, 3, 7.0, 1),
    (6, Some(1), Some(4.0), 3, false, 3, 9.0, 1),
    (6, Some(1), Some(4.0), 3, true, 0, 0.5, 4),
    (6, Some(1), Some(4.0), 3, true, 0, 3.9, 4),
    (6, Some(1), Some(4.0), 3, true, 0, 7.0, 2),
    (6, Some(1), Some(4.0), 3, true, 0, 9.0, 2),
    (6, Some(1), Some(4.0), 3, true, 1, 0.5, 3),
    (6, Some(1), Some(4.0), 3, true, 1, 3.9, 3),
    (6, Some(1), Some(4.0), 3, true, 1, 7.0, 2),
    (6, Some(1), Some(4.0), 3, true, 1, 9.0, 2),
    (6, Some(1), Some(4.0), 3, true, 3, 0.5, 1),
    (6, Some(1), Some(4.0), 3, true, 3, 3.9, 1),
    (6, Some(1), Some(4.0), 3, true, 3, 7.0, 1),
    (6, Some(1), Some(4.0), 3, true, 3, 9.0, 1),
    (2, Some(0), Some(2.5), 0, false, 0, 0.5, 2),
    (2, Some(0), Some(2.5), 0, false, 0, 3.9, 0),
    (2, Some(0), Some(2.5), 0, false, 0, 7.0, 0),
    (2, Some(0), Some(2.5), 0, false, 0, 9.0, 0),
    (2, Some(0), Some(2.5), 0, false, 1, 0.5, 1),
    (2, Some(0), Some(2.5), 0, false, 1, 3.9, 0),
    (2, Some(0), Some(2.5), 0, false, 1, 7.0, 0),
    (2, Some(0), Some(2.5), 0, false, 1, 9.0, 0),
    (2, Some(0), Some(2.5), 0, false, 3, 0.5, 0),
    (2, Some(0), Some(2.5), 0, false, 3, 3.9, 0),
    (2, Some(0), Some(2.5), 0, false, 3, 7.0, 0),
    (2, Some(0), Some(2.5), 0, false, 3, 9.0, 0),
    (2, Some(0), Some(2.5), 0, true, 0, 0.5, 2),
    (2, Some(0), Some(2.5), 0, true, 0, 3.9, 0),
    (2, Some(0), Some(2.5), 0, true, 0, 7.0, 0),
    (2, Some(0), Some(2.5), 0, true, 0, 9.0, 0),
    (2, Some(0), Some(2.5), 0, true, 1, 0.5, 1),
    (2, Some(0), Some(2.5), 0, true, 1, 3.9, 0),
    (2, Some(0), Some(2.5), 0, true, 1, 7.0, 0),
    (2, Some(0), Some(2.5), 0, true, 1, 9.0, 0),
    (2, Some(0), Some(2.5), 0, true, 3, 0.5, 0),
    (2, Some(0), Some(2.5), 0, true, 3, 3.9, 0),
    (2, Some(0), Some(2.5), 0, true, 3, 7.0, 0),
    (2, Some(0), Some(2.5), 0, true, 3, 9.0, 0),
    (2, Some(0), Some(2.5), 1, false, 0, 0.5, 2),
    (2, Some(0), Some(2.5), 1, false, 0, 3.9, 0),
    (2, Some(0), Some(2.5), 1, false, 0, 7.0, 0),
    (2, Some(0), Some(2.5), 1, false, 0, 9.0, 0),
    (2, Some(0), Some(2.5), 1, false, 1, 0.5, 1),
    (2, Some(0), Some(2.5), 1, false, 1, 3.9, 0),
    (2, Some(0), Some(2.5), 1, false, 1, 7.0, 0),
    (2, Some(0), Some(2.5), 1, false, 1, 9.0, 0),
    (2, Some(0), Some(2.5), 1, false, 3, 0.5, 0),
    (2, Some(0), Some(2.5), 1, false, 3, 3.9, 0),
    (2, Some(0), Some(2.5), 1, false, 3, 7.0, 0),
    (2, Some(0), Some(2.5), 1, false, 3, 9.0, 0),
    (2, Some(0), Some(2.5), 1, true, 0, 0.5, 2),
    (2, Some(0), Some(2.5), 1, true, 0, 3.9, 0),
    (2, Some(0), Some(2.5), 1, true, 0, 7.0, 0),
    (2, Some(0), Some(2.5), 1, true, 0, 9.0, 0),
    (2, Some(0), Some(2.5), 1, true, 1, 0.5, 1),
    (2, Some(0), Some(2.5), 1, true, 1, 3.9, 0),
    (2, Some(0), Some(2.5), 1, true, 1, 7.0, 0),
    (2, Some(0), Some(2.5), 1, true, 1, 9.0, 0),
    (2, Some(0), Some(2.5), 1, true, 3, 0.5, 0),
    (2, Some(0), Some(2.5), 1, true, 3, 3.9, 0),
    (2, Some(0), Some(2.5), 1, true, 3, 7.0, 0),
    (2, Some(0), Some(2.5), 1, true, 3, 9.0, 0),
    (2, Some(0), Some(2.5), 3, false, 0, 0.5, 2),
    (2, Some(0), Some(2.5), 3, false, 0, 3.9, 2),
    (2, Some(0), Some(2.5), 3, false, 0, 7.0, 2),
    (2, Some(0), Some(2.5), 3, false, 0, 9.0, 2),
    (2, Some(0), Some(2.5), 3, false, 1, 0.5, 1),
    (2, Some(0), Some(2.5), 3, false, 1, 3.9, 1),
    (2, Some(0), Some(2.5), 3, false, 1, 7.0, 1),
    (2, Some(0), Some(2.5), 3, false, 1, 9.0, 1),
    (2, Some(0), Some(2.5), 3, false, 3, 0.5, 0),
    (2, Some(0), Some(2.5), 3, false, 3, 3.9, 0),
    (2, Some(0), Some(2.5), 3, false, 3, 7.0, 0),
    (2, Some(0), Some(2.5), 3, false, 3, 9.0, 0),
    (2, Some(0), Some(2.5), 3, true, 0, 0.5, 2),
    (2, Some(0), Some(2.5), 3, true, 0, 3.9, 2),
    (2, Some(0), Some(2.5), 3, true, 0, 7.0, 2),
    (2, Some(0), Some(2.5), 3, true, 0, 9.0, 2),
    (2, Some(0), Some(2.5), 3, true, 1, 0.5, 1),
    (2, Some(0), Some(2.5), 3, true, 1, 3.9, 1),
    (2, Some(0), Some(2.5), 3, true, 1, 7.0, 1),
    (2, Some(0), Some(2.5), 3, true, 1, 9.0, 1),
    (2, Some(0), Some(2.5), 3, true, 3, 0.5, 0),
    (2, Some(0), Some(2.5), 3, true, 3, 3.9, 0),
    (2, Some(0), Some(2.5), 3, true, 3, 7.0, 0),
    (2, Some(0), Some(2.5), 3, true, 3, 9.0, 0),
];

#[test]
fn target_slots_matches_python() {
    use ccq_analytic::py::J;
    for &(slots, min_slots, limit, nprocs, has_work, reserved, load, want) in CASES {
        let mut kv = vec![("slots".to_string(), J::Int(slots))];
        if let Some(m) = min_slots {
            kv.push(("min_slots".into(), J::Int(m)));
        }
        if let Some(l) = limit {
            kv.push(("load_limit".into(), J::Float(l)));
        }
        let c = J::Obj(kv);
        assert_eq!(
            target_slots(&c, nprocs, has_work, reserved, load),
            want,
            "slots={slots} min={min_slots:?} limit={limit:?} nprocs={nprocs} work={has_work} reserved={reserved} load={load}"
        );
    }
}

#[test]
fn job_cmd_shapes() {
    let c = parse_json(
        r#"{"python": "/usr/bin/python3", "nice": 10, "ionice_class": 2, "ionice_classdata": 4}"#,
    )
    .unwrap();
    let cmd = job_cmd(&c, "S.json", "O.json", "mc_uncertainty").unwrap();
    let nice_now = ccq_queue::sys::current_nice();
    let mut want: Vec<String> = Vec::new();
    if 10 - nice_now > 0 {
        want.extend(["nice".into(), "-n".into(), (10 - nice_now).to_string()]);
    }
    want.extend(
        [
            "ionice",
            "-c",
            "2",
            "-n",
            "4",
            "/usr/bin/python3",
            "-m",
            "ccq.run",
            "S.json",
            "O.json",
        ]
        .map(String::from),
    );
    assert_eq!(cmd, want);
    // optional Rust analytic binary
    let c = parse_json(
        r#"{"python": "p", "analytic_bin": "/x/ccq-analytic", "nice": 0, "ionice_class": 3}"#,
    )
    .unwrap();
    let cmd = job_cmd(&c, "S", "O", "tmm_sweep").unwrap();
    assert_eq!(&cmd[cmd.len() - 4..], ["/x/ccq-analytic", "run", "S", "O"]);
    let cmd = job_cmd(&c, "S", "O", "sphere3d").unwrap();
    assert_eq!(&cmd[cmd.len() - 5..], ["p", "-m", "ccq.run", "S", "O"]);
}

struct Rig {
    root: PathBuf,
    child: Option<Child>,
}

impl Rig {
    fn new(tag: &str, pending: &[&str], extra_cfg: &str) -> Rig {
        let root = std::env::temp_dir().join(format!("ccq-runner-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("queue/pending")).unwrap();
        let fake = root.join("fakepy");
        fs::write(
            &fake,
            "#!/bin/sh\nspec=\"$3\"; out=\"$4\"\ncase \"$spec\" in *slow*) sleep 5;; esac\ncase \"$spec\" in *hang*) sleep 60;; esac\ncase \"$spec\" in *fail*) echo boom >&2; exit 3;; esac\necho '{\"ok\": 1}' > \"$out\"\n",
        )
        .unwrap();
        Command::new("chmod").arg("+x").arg(&fake).status().unwrap();
        for n in pending {
            fs::write(
                root.join("queue/pending").join(format!("{n}.json")),
                "{\"kind\": \"x\"}",
            )
            .unwrap();
        }
        fs::write(
            root.join("config.json"),
            format!(
                "{{\"profile\": \"box\", \"slots\": 2, \"min_slots\": 1, \"load_limit\": 1000.0, \"nice\": 10, \"ionice_class\": 2, \"ionice_classdata\": 4, \"python\": \"{}\", \"min_pending\": 0, \"job_timeout_h\": 8, \"yield_patterns\": [\"zzqq-no-such-process\"]{extra_cfg}}}",
                fake.display()
            ),
        )
        .unwrap();
        let child = Command::new(env!("CARGO_BIN_EXE_ccq-queue"))
            .arg("runner")
            .arg(&root)
            .env("CCQ_CODE", &root)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        Rig {
            root,
            child: Some(child),
        }
    }

    fn count(&self, d: &str) -> usize {
        fs::read_dir(self.root.join("queue").join(d))
            .map(|r| r.filter_map(|e| e.ok()).count())
            .unwrap_or(0)
    }

    fn wait(&self, what: &str, f: impl Fn(&Rig) -> bool) {
        let t = Instant::now();
        while !f(self) {
            assert!(
                t.elapsed() < Duration::from_secs(60),
                "timeout waiting for {what}"
            );
            std::thread::sleep(Duration::from_millis(100));
        }
    }

    fn term(&mut self) {
        if let Some(mut ch) = self.child.take() {
            Command::new("kill")
                .arg("-TERM")
                .arg(ch.id().to_string())
                .status()
                .unwrap();
            let t = Instant::now();
            while ch.try_wait().unwrap().is_none() {
                assert!(t.elapsed() < Duration::from_secs(30), "runner did not stop");
                std::thread::sleep(Duration::from_millis(100));
            }
        }
    }

    fn log(&self) -> String {
        fs::read_to_string(self.root.join("logs/runner.log")).unwrap_or_default()
    }
}

impl Drop for Rig {
    fn drop(&mut self) {
        if let Some(mut c) = self.child.take() {
            let _ = c.kill();
            let _ = c.wait();
        }
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn state_of(pid: i64) -> String {
    let st = fs::read_to_string(format!("/proc/{pid}/stat")).unwrap_or_default();
    st.rsplit(')')
        .next()
        .unwrap_or("")
        .split_whitespace()
        .next()
        .unwrap_or("")
        .to_string()
}

fn status(root: &Path) -> ccq_analytic::py::J {
    parse_json(&fs::read_to_string(root.join("status.json")).unwrap()).unwrap()
}

#[test]
fn runs_jobs_moves_files_and_requeues_on_term() {
    let mut rig = Rig::new(
        "e2e",
        &[
            "10-tmm_sweep_aaa",
            "10-tmm_sweep_bbb",
            "10-tmm_sweep_fail1",
            "30-mc_uncertainty_ccc",
            "40-mie_map_hang1",
        ],
        "",
    );
    rig.wait("4 finished + hang running", |r| {
        r.count("done") == 3 && r.count("failed") == 1 && r.count("running") == 1
    });
    for id in ["aaa", "bbb", "ccc"] {
        assert!(
            rig.root.join("results").join(format!("{id}.json")).exists(),
            "{id}"
        );
    }
    assert_eq!(
        fs::read_to_string(rig.root.join("logs/jobs/fail1.log")).unwrap(),
        "boom\n"
    );
    rig.wait("status shows the hanging job", |r| {
        r.root.join("status.json").exists()
            && status(&r.root)
                .get("running")
                .and_then(|x| x.as_list())
                .is_some_and(|l| l.len() == 1)
    });
    let st = status(&rig.root);
    assert_eq!(st.get("done").and_then(|x| x.as_i64()), Some(3));
    assert_eq!(st.get("failed").and_then(|x| x.as_i64()), Some(1));
    assert_eq!(st.get("effective_slots").and_then(|x| x.as_i64()), Some(2));
    rig.term();
    let log = rig.log();
    assert!(log.contains("done 10-tmm_sweep_aaa.json rc=0"), "{log}");
    assert!(log.contains("failed 10-tmm_sweep_fail1.json rc=3"), "{log}");
    assert!(log.contains("start 40-mie_map_hang1.json pid="), "{log}");
    assert!(
        log.trim_end()
            .ends_with("runner stop; running jobs requeued"),
        "{log}"
    );
    // the interrupted job is back in pending, nothing left running
    assert_eq!(rig.count("running"), 0);
    assert!(rig
        .root
        .join("queue/pending/40-mie_map_hang1.json")
        .exists());
}

#[test]
fn pause_file_stops_and_resumes_jobs() {
    // like the Python runner, a PAUSE file is noticed on the next loop pass (up to 15 s)
    let mut rig = Rig::new("pause", &["10-tmm_sweep_hang1"], "");
    rig.wait("job running", |r| {
        r.count("running") == 1 && r.root.join("status.json").exists()
    });
    let pid = status(&rig.root)
        .get("running")
        .and_then(|l| l.as_list())
        .and_then(|l| l.first().cloned())
        .and_then(|j| j.get("pid").and_then(|p| p.as_i64()))
        .unwrap();
    fs::write(rig.root.join("PAUSE"), "").unwrap();
    rig.wait("paused status", |r| {
        status(&r.root).get("paused").is_some_and(|p| p.truthy())
    });
    let st = status(&rig.root);
    assert_eq!(
        st.get("pause_reason").and_then(|x| x.as_str()),
        Some("PAUSE file")
    );
    assert_eq!(state_of(pid), "T", "job stopped");
    fs::remove_file(rig.root.join("PAUSE")).unwrap();
    rig.wait("resume", |r| r.log().contains("RESUMED"));
    assert_ne!(state_of(pid), "T", "job continued");
    let log = rig.log();
    assert!(log.contains("PAUSED: PAUSE file"), "{log}");
    rig.term();
    assert!(rig
        .root
        .join("queue/pending/10-tmm_sweep_hang1.json")
        .exists());
}
