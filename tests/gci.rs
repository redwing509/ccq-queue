//! `three_grid` against the Python `ccq.gci.three_grid` outputs (tests/golden/gci.json).

use ccq_analytic::py::{dumps, parse_json, J};
use ccq_queue::gci::three_grid;

#[test]
fn three_grid_matches_python() {
    let text = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/golden/gci.json"
    ))
    .unwrap();
    let cases = parse_json(&text).unwrap();
    for case in cases.as_list().unwrap() {
        let a: Vec<f64> = case
            .get("args")
            .and_then(|a| a.as_list())
            .unwrap()
            .iter()
            .map(ccq_analytic::jobs::as_f64)
            .collect();
        let got = three_grid(a[0], a[1], a[2], a[3], 1.25).unwrap();
        let want = case.get("out").unwrap();
        assert_eq!(dumps(&got), dumps(want), "args {a:?}");
    }
    assert!(three_grid(1.0, 2.0, 3.0, 1.0, 1.25).is_err());
    let _: J = J::Null;
}
