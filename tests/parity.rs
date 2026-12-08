//! Parity against the original Python (ccq.refill / ccq.plan / ccq.qstat), goldens made on a
//! machine without AVX512 (numpy 2.4.4, glibc 2.39) by tests/golden/gen_grid.py and gen_queue.py.
//!
//! Job ids hash the exact bits of every float in a spec. The box and rig1 grids use only constants
//! and are identical everywhere. The mail/vps3 Meep grids contain `np.geomspace` frequencies,
//! which numpy computes with SIMD pow on AVX512 hosts and with libm elsewhere, so a handful of
//! ids can differ in the last bit there; the physics key (6 significant digits) never does. Set
//! CCQ_STRICT=1 to require all ids to match.

use std::fs;
use std::path::PathBuf;

use ccq_queue::refill::{dump_grid, qstat, refill};

fn golden() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/golden")
}

fn strict() -> bool {
    std::env::var("CCQ_STRICT").is_ok_and(|v| v == "1")
}

fn check_grid(profile: &str, step: usize, ids_must_match: bool) {
    let got = dump_grid(profile, step).unwrap();
    let want = fs::read_to_string(golden().join(format!("grid_{profile}.tsv"))).unwrap();
    let (g, w): (Vec<_>, Vec<_>) = (got.lines().collect(), want.lines().collect());
    assert_eq!(g.len(), w.len(), "{profile}: row count");
    let mut id_diffs = 0;
    for (n, (a, b)) in g.iter().zip(&w).enumerate() {
        let (fa, fb): (Vec<_>, Vec<_>) = (a.split('\t').collect(), b.split('\t').collect());
        assert_eq!(fa[0], fb[0], "{profile} row {n}: priority");
        assert_eq!(fa[2], fb[2], "{profile} row {n}: physics key");
        assert_eq!(fa[4], fb[4], "{profile} row {n}: fits");
        if ids_must_match {
            assert_eq!(fa[1], fb[1], "{profile} row {n}: job id");
        } else if fa[1] != fb[1] {
            id_diffs += 1;
        }
        if strict() {
            assert_eq!(a, b, "{profile} row {n}");
        } else {
            let (x, y): (f64, f64) = (fa[3].parse().unwrap(), fb[3].parse().unwrap());
            assert!(
                (x - y).abs() <= 1e-12 * x.abs().max(y.abs()),
                "{profile} row {n}: est_hours"
            );
        }
    }
    assert!(
        id_diffs * 10 < g.len().max(1),
        "{profile}: too many id differences"
    );
}

#[test]
fn box_grid() {
    check_grid("box", 97, true);
}

#[test]
fn rig1_grid() {
    check_grid("rig1", 1, true);
}

#[test]
fn mail_grid() {
    check_grid("mail", 1, strict());
}

#[test]
fn vps3_grid() {
    check_grid("vps3", 1, strict());
}

fn sorted_names(dir: &std::path::Path) -> Vec<String> {
    let mut v: Vec<_> = fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().to_string())
        .collect();
    v.sort();
    v
}

#[test]
fn refill_and_qstat_match_python() {
    let root = std::env::temp_dir().join(format!("ccq-queue-test-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    for d in ["pending", "running", "done", "failed"] {
        fs::create_dir_all(root.join("queue").join(d)).unwrap();
    }
    fs::write(
        root.join("config.json"),
        r#"{"profile": "box", "slots": 3}"#,
    )
    .unwrap();
    fs::write(
        root.join("status.json"),
        "{\n \"paused\": false,\n \"pause_reason\": null,\n \"time\": \"2026-12-07 12:00:00 PST\",\n \"running\": [{\"job\": \"30-mc_uncertainty_x.json\", \"pid\": 1, \"elapsed_s\": 2}]\n}",
    )
    .unwrap();
    let r = root.to_str().unwrap();
    assert_eq!(refill(r, "box", 5).unwrap(), 5);
    assert_eq!(refill(r, "box", 7).unwrap(), 7);
    assert_eq!(refill(r, "box", 0).unwrap(), 0);
    let first = sorted_names(&root.join("queue/pending")).remove(0);
    fs::rename(
        root.join("queue/pending").join(&first),
        root.join("queue/done").join(&first),
    )
    .unwrap();
    assert_eq!(refill(r, "box", 3).unwrap(), 3);

    let got = sorted_names(&root.join("queue/pending"));
    let gold_dir = golden().join("queue/pending");
    assert_eq!(got, sorted_names(&gold_dir), "pending file names");
    for n in &got {
        assert_eq!(
            fs::read(root.join("queue/pending").join(n)).unwrap(),
            fs::read(gold_dir.join(n)).unwrap(),
            "{n}"
        );
    }
    let q = qstat(r).unwrap();
    let want_q = fs::read_to_string(golden().join("qstat.txt")).unwrap();
    assert_eq!(q.trim_end(), want_q.trim_end());
    let _ = fs::remove_dir_all(&root);
}
