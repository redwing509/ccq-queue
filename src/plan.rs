//! `ccq/plan.py`: cell-count and core-hour estimate for Meep jobs.

use ccq_analytic::jobs::as_f64;
use ccq_analytic::py::J;
use ccq_analytic::tissue::{eps_phys, SPEED_OF_LIGHT};

pub const CELL_STEPS_PER_S: f64 = 3.0e7;

fn getf(spec: &J, k: &str, default: f64) -> f64 {
    spec.get(k).map(as_f64).unwrap_or(default)
}

fn need_f(spec: &J, k: &str) -> Result<f64, String> {
    spec.get(k)
        .map(as_f64)
        .ok_or_else(|| format!("KeyError: '{k}'"))
}

/// `(cells_after_symmetry, est_core_hours)` for sphere3d / spheroid3d.
pub fn scatter_cost(spec: &J) -> Result<(f64, f64), String> {
    let f = need_f(spec, "freq_hz")?;
    let kind = spec.get("kind").and_then(|k| k.as_str()).unwrap_or("");
    let (a, size, eps, char_);
    if kind == "sphere3d" {
        a = 0.01;
        let shells = spec
            .get("shells")
            .and_then(|s| s.as_list())
            .ok_or("shells")?;
        let first = shells
            .first()
            .and_then(|s| s.as_list())
            .ok_or("shells[0]")?;
        let r = as_f64(first.get(1).ok_or("shells[0][1]")?) / a;
        size = [2.0 * r; 3];
        let mut e = Vec::new();
        for sh in shells {
            let name = sh
                .as_list()
                .and_then(|l| l.first())
                .and_then(|n| n.as_str())
                .ok_or("shell tissue")?;
            e.push(eps_phys(name, f, 1.0, 1.0)?);
        }
        eps = e;
        char_ = 2.0 * r;
    } else {
        a = 0.1;
        let l = need_f(spec, "semi_long_m")? / a;
        let b = need_f(spec, "semi_short_m")? / a;
        size = [2.0 * l, 2.0 * b, 2.0 * b];
        let t = spec
            .get("tissue")
            .and_then(|t| t.as_str())
            .ok_or("KeyError: 'tissue'")?;
        eps = vec![eps_phys(t, f, 1.0, 1.0)?];
        char_ = 2.0 * b;
    }
    let fm = f * a / SPEED_OF_LIGHT;
    let lam0 = 1.0 / fm;
    let nmax = eps
        .iter()
        .map(|e| e.abs().sqrt())
        .fold(f64::NEG_INFINITY, f64::max);
    let res = (getf(spec, "points_per_wavelength", 12.0) * nmax / lam0)
        .max(getf(spec, "min_cells_across", 24.0) / char_);
    let maxsize = size.iter().cloned().fold(f64::NEG_INFINITY, f64::max);
    let dpml =
        getf(spec, "dpml", (0.5 * lam0).max(0.25 * maxsize)).min(getf(spec, "dpml_cap", 1e9));
    let pad = getf(spec, "pad", 0.25 * maxsize);
    let mut cells = 1.0f64;
    for s in size {
        cells *= (s + 2.0 * pad + 2.0 * dpml) * res;
    }
    cells /= 4.0;
    let steps = 2.0 * res * (70.0 / fm);
    Ok((cells, 2.0 * cells * steps / CELL_STEPS_PER_S / 3600.0))
}
