//! `STACKS`, `body()` and `grid()` / `grid_ext_20261124()` of ccq/refill.py: deterministic job
//! grids per machine profile. Specs are built in the same key order as the Python dicts, because
//! the files written to the queue keep that order.

use ccq_analytic::npy::geomspace;
use ccq_analytic::py::J;

pub fn f(x: f64) -> J {
    J::Float(x)
}
pub fn i(x: i64) -> J {
    J::Int(x)
}
pub fn s(x: &str) -> J {
    J::Str(x.to_string())
}
pub fn l(v: Vec<J>) -> J {
    J::List(v)
}
pub fn o(v: Vec<(&str, J)>) -> J {
    J::Obj(v.into_iter().map(|(k, x)| (k.to_string(), x)).collect())
}

/// `STACKS`: 24 two-layer stacks.
pub fn stacks() -> Vec<J> {
    let mut v = Vec::new();
    for (sn, sd) in [
        ("skin_wet", 0.001),
        ("skin_wet", 0.002),
        ("skin_dry", 0.0015),
    ] {
        for fat in [0.003, 0.01, 0.02, 0.035] {
            for ft in ["fat_not_infiltrated", "fat_infiltrated"] {
                v.push(l(vec![l(vec![s(sn), f(sd)]), l(vec![s(ft), f(fat)])]));
            }
        }
    }
    v
}

/// `body(height_m, mass_kg)`: semi-axes of the equal-volume prolate spheroid.
pub fn body(height_m: f64, mass_kg: f64) -> (f64, f64) {
    let a = height_m / 2.0;
    let vol = mass_kg / 1000.0;
    (a, (3.0 * vol / (4.0 * std::f64::consts::PI * a)).sqrt())
}

/// Sink for generated specs: priority and spec; return false to stop the generator.
pub type Sink<'a> = &'a mut dyn FnMut(i64, J) -> bool;

fn spheroid(label: &str, h: f64, m: f64, fr: f64, ori: &str, mc: f64, kw: &[(&str, i64)]) -> J {
    let (a, b) = body(h, m);
    let mut d = o(vec![
        ("kind", s("spheroid3d")),
        ("freq_hz", f(fr)),
        ("tissue", s("muscle")),
        ("label", s(label)),
        ("semi_long_m", f(a)),
        ("semi_short_m", f(b)),
        ("orientation", s(ori)),
        ("dpml_cap", f(10.0)),
        ("pad", f(3.0)),
        ("max_cells", f(mc)),
    ]);
    if let J::Obj(kv) = &mut d {
        for (k, v) in kw {
            kv.push((k.to_string(), i(*v)));
        }
    }
    d
}

fn shells3(r: f64, ft: &str, t1: f64, t2: f64) -> J {
    l(vec![
        l(vec![s("skin_wet"), f(r)]),
        l(vec![s(ft), f(t1)]),
        l(vec![s("muscle"), f(t2)]),
    ])
}

/// `grid_ext_20261124(profile)`.
fn grid_ext(profile: &str, sink: Sink) -> bool {
    let fg = geomspace(3e7, 4e8, 20);
    let mid: Vec<f64> = fg.windows(2).map(|w| (w[0] * w[1]).sqrt()).collect();
    let sg = geomspace(1e8, 3e9, 12);
    if profile == "mail" {
        let mc = 1.2e7;
        let band: Vec<f64> = fg
            .iter()
            .cloned()
            .filter(|&x| (4.4e7..=1.6e8).contains(&x))
            .collect();
        for &fr in &band {
            if !sink(
                65,
                spheroid("adult_1.60m_55kg", 1.60, 55.0, fr, "E", mc, &[]),
            ) {
                return false;
            }
        }
        for &fr in &fg {
            if (5.5e7..=9.5e7).contains(&fr) {
                let sp = spheroid(
                    "adult_1.75m_70kg",
                    1.75,
                    70.0,
                    fr,
                    "E",
                    mc,
                    &[("min_cells_across", 30), ("points_per_wavelength", 15)],
                );
                if !sink(65, sp) {
                    return false;
                }
            }
        }
        for (label, h, m) in [
            ("adult_1.60m_55kg", 1.60, 55.0),
            ("child_1.30m_30kg", 1.30, 30.0),
        ] {
            let oris: &[&str] = if label == "adult_1.60m_55kg" {
                &["H", "K"]
            } else {
                &["E", "H", "K"]
            };
            for ori in oris {
                for &fr in &band {
                    if !sink(65, spheroid(label, h, m, fr, ori, mc, &[])) {
                        return false;
                    }
                }
            }
        }
    } else if profile == "vps3" {
        let mc = 6e6;
        for r in [0.05, 0.1] {
            for &fr in &sg {
                let sp = o(vec![
                    ("kind", s("sphere3d")),
                    ("freq_hz", f(fr)),
                    ("max_cells", f(mc)),
                    (
                        "shells",
                        shells3(r, "fat_infiltrated", r - 0.002, r - 0.012),
                    ),
                ]);
                if !sink(32, sp) {
                    return false;
                }
            }
        }
        for &fr in &sg {
            let sp = o(vec![
                ("kind", s("sphere3d")),
                ("freq_hz", f(fr)),
                ("max_cells", f(mc)),
                ("shells", shells3(0.1, "fat_not_infiltrated", 0.098, 0.078)),
            ]);
            if !sink(32, sp) {
                return false;
            }
        }
        for &fr in &mid {
            if fr >= 1.8e8 {
                for ori in ["E", "H", "K"] {
                    if !sink(
                        32,
                        spheroid("teen_1.50m_45kg", 1.50, 45.0, fr, ori, mc, &[]),
                    ) {
                        return false;
                    }
                }
            }
        }
        for &fr in &sg {
            let sp = o(vec![
                ("kind", s("sphere3d")),
                ("freq_hz", f(fr)),
                ("shells", l(vec![l(vec![s("muscle"), f(0.075)])])),
                ("max_cells", f(mc)),
                ("points_per_wavelength", i(16)),
            ]);
            if !sink(32, sp) {
                return false;
            }
        }
        for &fr in &sg {
            let sp = o(vec![
                ("kind", s("sphere3d")),
                ("freq_hz", f(fr)),
                ("max_cells", f(mc)),
                ("shells", shells3(0.075, "fat_infiltrated", 0.073, 0.063)),
            ]);
            if !sink(32, sp) {
                return false;
            }
        }
        for (label, h, m) in [
            ("adult_1.60m_55kg", 1.60, 55.0),
            ("child_1.30m_30kg", 1.30, 30.0),
            ("teen_1.50m_45kg", 1.50, 45.0),
        ] {
            for &fr in &fg {
                if fr >= 2.2e8
                    && !sink(
                        32,
                        spheroid(label, h, m, fr, "E", mc, &[("points_per_wavelength", 16)]),
                    )
                {
                    return false;
                }
            }
        }
    }
    true
}

/// `grid(profile)`: calls `sink(priority, spec)` in priority order until it returns false.
pub fn grid(profile: &str, sink: Sink) {
    let st = stacks();
    if profile == "mail" || profile == "vps3" {
        let mail = profile == "mail";
        let mc = if mail { 1.2e7 } else { 6e6 };
        let radii: &[f64] = if mail {
            &[0.02, 0.05, 0.1]
        } else {
            &[0.03, 0.075]
        };
        for &r in radii {
            for fr in geomspace(1e8, 3e9, 12) {
                let sp = o(vec![
                    ("kind", s("sphere3d")),
                    ("freq_hz", f(fr)),
                    ("shells", l(vec![l(vec![s("muscle"), f(r)])])),
                    ("max_cells", f(mc)),
                ]);
                if !sink(10, sp) {
                    return;
                }
            }
        }
        if !mail {
            for stk in &st {
                for fr in geomspace(1e8, 1e11, 31) {
                    let sp = o(vec![
                        ("kind", s("slab1d")),
                        ("freq_hz", f(fr)),
                        ("layers", stk.clone()),
                        ("last", s("muscle")),
                    ]);
                    if !sink(5, sp) {
                        return;
                    }
                }
            }
            for r in [0.05, 0.1] {
                for fr in geomspace(1e8, 3e9, 12) {
                    let sp = o(vec![
                        ("kind", s("sphere3d")),
                        ("freq_hz", f(fr)),
                        ("max_cells", f(mc)),
                        (
                            "shells",
                            shells3(r, "fat_not_infiltrated", r - 0.002, r - 0.012),
                        ),
                    ]);
                    if !sink(20, sp) {
                        return;
                    }
                }
            }
        }
        let fg = geomspace(3e7, 4e8, 20);
        let mid: Vec<f64> = fg.windows(2).map(|w| (w[0] * w[1]).sqrt()).collect();
        let bodies: Vec<(&str, (f64, f64), &Vec<f64>)> = if mail {
            vec![("adult_1.75m_70kg", body(1.75, 70.0), &fg)]
        } else {
            vec![
                ("child_1.15m_20kg", body(1.15, 20.0), &fg),
                ("adult_1.75m_70kg", body(1.75, 70.0), &mid),
            ]
        };
        for (name, (a, b), freqs) in bodies {
            for &fr in freqs {
                for ori in ["E", "H", "K"] {
                    let sp = o(vec![
                        ("kind", s("spheroid3d")),
                        ("freq_hz", f(fr)),
                        ("tissue", s("muscle")),
                        ("label", s(name)),
                        ("semi_long_m", f(a)),
                        ("semi_short_m", f(b)),
                        ("orientation", s(ori)),
                        ("dpml_cap", f(10.0)),
                        ("pad", f(3.0)),
                        ("max_cells", f(mc)),
                    ]);
                    if !sink(30, sp) {
                        return;
                    }
                }
            }
        }
        if mail {
            for fr in geomspace(1e8, 2e9, 10) {
                let sp = o(vec![
                    ("kind", s("sphere3d")),
                    ("freq_hz", f(fr)),
                    ("shells", l(vec![l(vec![s("muscle"), f(0.15)])])),
                    ("max_cells", f(mc)),
                ]);
                if !sink(40, sp) {
                    return;
                }
            }
        }
        grid_ext(profile, sink);
    } else {
        let big = profile == "rig1";
        for stk in &st {
            let sp = o(vec![
                ("kind", s("tmm_sweep")),
                ("layers", stk.clone()),
                ("last", s("muscle")),
                ("fmin_hz", f(1e8)),
                ("fmax_hz", f(1e11)),
                ("nfreq", i(if big { 400 } else { 200 })),
                ("angles_deg", l((0..90).step_by(5).map(i).collect())),
                ("pols", l(vec![s("TE"), s("TM")])),
            ]);
            if !sink(10, sp) {
                return;
            }
        }
        for t in ["muscle", "skin_wet", "fat_not_infiltrated"] {
            let sp = o(vec![
                ("kind", s("mie_map")),
                ("tissue", s(t)),
                ("rmin_m", f(0.005)),
                ("rmax_m", f(0.3)),
                ("nrad", i(if big { 120 } else { 60 })),
                ("fmin_hz", f(1e7)),
                ("fmax_hz", f(1e10)),
                ("nfreq", i(if big { 300 } else { 150 })),
            ]);
            if !sink(20, sp) {
                return;
            }
        }
        let nseeds: i64 = if big { 1000 } else { 352000 };
        for seed in 0..nseeds {
            let sp = o(vec![
                ("kind", s("mc_uncertainty")),
                ("layers", st[(seed as usize) % st.len()].clone()),
                ("last", s("muscle")),
                ("fmin_hz", f(1e8)),
                ("fmax_hz", f(1e11)),
                ("nfreq", i(60)),
                ("samples", i(if big { 1000 } else { 150 })),
                ("rel_sd", f(0.1)),
                ("thick_sd", f(0.2)),
                ("seed", i(seed + if big { 0 } else { 100000 })),
                ("pol", s("TE")),
                ("angle_deg", f(0.0)),
            ]);
            if !sink(30, sp) {
                return;
            }
        }
    }
}
