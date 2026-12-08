//! `ccq/gci.py`: Richardson extrapolation / Grid Convergence Index (ASME V&V 20).

use ccq_analytic::py::J;

pub fn observed_order(f1: f64, f2: f64, f3: f64, r: f64) -> Result<Option<f64>, String> {
    if r <= 1.0 {
        return Err("ValueError: refinement ratio r must be > 1".into());
    }
    let e21 = f2 - f1;
    let e32 = f3 - f2;
    if e21 == 0.0 || e32 == 0.0 || (e21 * e32) < 0.0 {
        return Ok(None);
    }
    Ok(Some((e32 / e21).abs().ln() / r.ln()))
}

pub fn gci_fine(f1: f64, f2: f64, p: f64, r: f64, safety: f64) -> Result<f64, String> {
    if p <= 0.0 {
        return Err("ValueError: observed order p must be positive".into());
    }
    if f1 == 0.0 {
        return Err("ValueError: finest value is zero; GCI is undefined".into());
    }
    Ok(safety * (f2 - f1).abs() / (ccq_analytic::npy::libm_pow(r, p) - 1.0) / f1.abs())
}

pub fn three_grid(f1: f64, f2: f64, f3: f64, r: f64, safety: f64) -> Result<J, String> {
    let p = observed_order(f1, f2, f3, r)?;
    let mut monotonic = p.is_some();
    let mut gci = J::Null;
    let mut note = String::from("MODEL-ONLY. ASME V&V 20 three-grid GCI.");
    match p {
        Some(pv) if pv > 0.0 && f1 != 0.0 => gci = J::Float(gci_fine(f1, f2, pv, r, safety)?),
        None => note += " Sequence not monotonic; GCI not declared.",
        Some(pv) if pv <= 0.0 => {
            note += " Observed order was not positive; GCI not declared.";
            monotonic = false;
        }
        _ => {}
    }
    Ok(J::Obj(vec![
        ("f_fine".into(), J::Float(f1)),
        ("f_mid".into(), J::Float(f2)),
        ("f_coarse".into(), J::Float(f3)),
        ("r".into(), J::Float(r)),
        ("safety".into(), J::Float(safety)),
        ("p".into(), p.map_or(J::Null, J::Float)),
        ("monotonic".into(), J::Bool(monotonic)),
        ("gci_fine".into(), gci),
        ("note".into(), J::Str(note)),
    ]))
}
