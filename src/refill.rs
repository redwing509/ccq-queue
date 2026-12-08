//! `refill()`, `phys_key()`, `est_hours()` and friends of ccq/refill.py, and `ccq/qstat.py`.

use std::collections::HashSet;
use std::fs;
use std::path::Path;

use ccq_analytic::jobs::{as_f64, dumps_indent1, fmt_g};
use ccq_analytic::py::{parse_json, J};

use crate::grid::grid;
use crate::plan::scatter_cost;
use crate::pyjson::{dumps_sorted, py_sum_j, round_to};
use crate::sha1::hexdigest;

/// `_jid(spec)`: first 12 hex digits of sha1(json.dumps(spec, sort_keys=True)).
pub fn jid(spec: &J) -> String {
    hexdigest(dumps_sorted(spec).as_bytes())[..12].to_string()
}

fn kind(spec: &J) -> &str {
    spec.get("kind").and_then(|k| k.as_str()).unwrap_or("")
}

fn geti(spec: &J, k: &str) -> Result<i64, String> {
    spec.get(k)
        .and_then(|v| v.as_i64())
        .ok_or_else(|| format!("KeyError: '{k}'"))
}

pub fn est_hours(spec: &J) -> Result<f64, String> {
    Ok(match kind(spec) {
        "sphere3d" | "spheroid3d" => scatter_cost(spec)?.1,
        "slab1d" => 0.15,
        "tmm_sweep" => {
            let na = spec
                .get("angles_deg")
                .and_then(|a| a.as_list())
                .map_or(0, |a| a.len() as i64);
            let np = spec
                .get("pols")
                .and_then(|a| a.as_list())
                .map_or(0, |a| a.len() as i64);
            (geti(spec, "nfreq")? * na * np) as f64 * 3e-3 / 3600.0
        }
        "mie_map" => (geti(spec, "nrad")? * geti(spec, "nfreq")?) as f64 * 2e-3 / 3600.0,
        _ => (geti(spec, "nfreq")? * geti(spec, "samples")?) as f64 * 3e-3 / 3600.0,
    })
}

pub fn fits(spec: &J) -> Result<bool, String> {
    if matches!(kind(spec), "sphere3d" | "spheroid3d") {
        let cap = spec.get("max_cells").map(as_f64).unwrap_or(6e7);
        return Ok(scatter_cost(spec)?.0 <= cap);
    }
    Ok(true)
}

const NOPHYS: [&str; 5] = ["job_id", "est_core_h", "note", "queued_note", "max_cells"];

fn rnd(v: &J) -> J {
    match v {
        // float(f"{v:.6g}")
        J::Float(x) if x.is_finite() => J::Float(fmt_g(*x).parse().unwrap_or(*x)),
        J::List(l) => J::List(l.iter().map(rnd).collect()),
        other => other.clone(),
    }
}

/// Physics identity of a spec: ignores ids, notes and the max_cells cap.
pub fn phys_key(spec: &J) -> String {
    let kv = match spec {
        J::Obj(kv) => kv
            .iter()
            .filter(|(k, _)| !NOPHYS.contains(&k.as_str()))
            .map(|(k, v)| (k.clone(), rnd(v)))
            .collect(),
        _ => Vec::new(),
    };
    dumps_sorted(&J::Obj(kv))
}

const DIRS: [&str; 4] = ["pending", "running", "done", "failed"];

fn queue_files(root: &str, d: &str) -> Vec<String> {
    let p = Path::new(root).join("queue").join(d);
    match fs::read_dir(&p) {
        Ok(rd) => rd
            .filter_map(|e| e.ok())
            .map(|e| e.file_name().to_string_lossy().to_string())
            .collect(),
        Err(_) => Vec::new(),
    }
}

pub fn existing_keys(root: &str) -> HashSet<String> {
    let mut keys = HashSet::new();
    for d in DIRS {
        for n in queue_files(root, d) {
            if n.ends_with(".json") && !n.starts_with('.') {
                let p = Path::new(root).join("queue").join(d).join(&n);
                if let Ok(txt) = fs::read_to_string(p) {
                    if let Ok(j) = parse_json(&txt) {
                        keys.insert(phys_key(&j));
                    }
                }
            }
        }
    }
    keys
}

pub fn existing(root: &str) -> HashSet<String> {
    let mut ids = HashSet::new();
    for d in DIRS {
        for n in queue_files(root, d) {
            if let Some(stem) = n.strip_suffix(".json") {
                ids.insert(stem.rsplit('_').next().unwrap_or(stem).to_string());
            }
        }
    }
    ids
}

/// Writes up to `want` new specs into queue/pending, skipping job ids and physics already present.
pub fn refill(root: &str, profile: &str, want: usize) -> Result<usize, String> {
    let mut have = existing(root);
    let mut keys = existing_keys(root);
    let mut n = 0usize;
    let mut err: Option<String> = None;
    let pending = Path::new(root).join("queue").join("pending");
    grid(profile, &mut |pri, mut spec| {
        if n >= want {
            return false;
        }
        let id = jid(&spec);
        if have.contains(&id) {
            return true;
        }
        let pk = phys_key(&spec);
        if keys.contains(&pk) {
            return true;
        }
        let res = (|| -> Result<bool, String> {
            let est = round_to(est_hours(&spec)?, 3);
            if let J::Obj(kv) = &mut spec {
                kv.push(("job_id".into(), J::Str(id.clone())));
                kv.push(("est_core_h".into(), J::Float(est)));
            }
            if matches!(kind(&spec), "sphere3d" | "spheroid3d") {
                let cap = spec.get("max_cells").map(as_f64).unwrap_or(6e7);
                if scatter_cost(&spec)?.0 > cap {
                    return Ok(false);
                }
            }
            let name = format!("{pri:02}-{}_{id}.json", kind(&spec));
            let tmp = pending.join(format!(".{name}"));
            fs::write(&tmp, dumps_indent1(&spec)).map_err(|e| format!("{}: {e}", tmp.display()))?;
            fs::rename(&tmp, pending.join(&name)).map_err(|e| e.to_string())?;
            Ok(true)
        })();
        match res {
            Ok(true) => {
                have.insert(id);
                keys.insert(pk);
                n += 1;
                true
            }
            Ok(false) => true,
            Err(e) => {
                err = Some(e);
                false
            }
        }
    });
    match err {
        Some(e) => Err(e),
        None => Ok(n),
    }
}

/// `python -m ccq.qstat ROOT`: queue depth summary, as the JSON text Python prints.
pub fn qstat(root: &str) -> Result<String, String> {
    let cfg_path = Path::new(root).join("config.json");
    let c = parse_json(
        &fs::read_to_string(&cfg_path).map_err(|e| format!("{}: {e}", cfg_path.display()))?,
    )?;
    let profile = c
        .get("profile")
        .and_then(|p| p.as_str())
        .ok_or("KeyError: 'profile'")?
        .to_string();
    let slots = c
        .get("slots")
        .and_then(|p| p.as_i64())
        .ok_or("KeyError: 'slots'")?;
    let count = |d: &str| {
        queue_files(root, d)
            .iter()
            .filter(|n| n.ends_with(".json"))
            .count() as i64
    };
    let mut pend_items = Vec::new();
    let mut pend_names = queue_files(root, "pending");
    pend_names.retain(|n| n.ends_with(".json"));
    for n in &pend_names {
        let p = Path::new(root).join("queue/pending").join(n);
        let j = parse_json(&fs::read_to_string(&p).map_err(|e| format!("{}: {e}", p.display()))?)?;
        pend_items.push(j.get("est_core_h").cloned().unwrap_or(J::Int(0)));
    }
    let pend_h = py_sum_j(&pend_items);
    let have = existing(root);
    let mut grid_items: Vec<J> = Vec::new();
    let mut err = None;
    grid(&profile, &mut |_, spec| {
        if have.contains(&jid(&spec)) {
            return true;
        }
        match (fits(&spec), est_hours(&spec)) {
            (Ok(true), Ok(h)) => grid_items.push(J::Float(h)),
            (Ok(false), _) => {}
            (Err(e), _) | (_, Err(e)) => {
                err = Some(e);
                return false;
            }
        }
        true
    });
    if let Some(e) = err {
        return Err(e);
    }
    let grid_h = py_sum_j(&grid_items);
    let st = fs::read_to_string(Path::new(root).join("status.json"))
        .ok()
        .and_then(|t| parse_json(&t).ok())
        .unwrap_or(J::Obj(vec![]));
    let tot = as_f64(&py_sum_j(&[pend_h.clone(), grid_h.clone()]));
    let g = |k: &str| st.get(k).cloned().unwrap_or(J::Null);
    let out = J::Obj(vec![
        ("profile".into(), J::Str(profile)),
        ("slots".into(), J::Int(slots)),
        ("pending".into(), J::Int(count("pending"))),
        ("running".into(), J::Int(count("running"))),
        ("done".into(), J::Int(count("done"))),
        ("failed".into(), J::Int(count("failed"))),
        ("paused".into(), g("paused")),
        ("pause_reason".into(), g("pause_reason")),
        ("status_time".into(), g("time")),
        (
            "pending_est_core_h".into(),
            J::Float(round_to(as_f64(&pend_h), 1)),
        ),
        (
            "grid_remaining_est_core_h".into(),
            J::Float(round_to(as_f64(&grid_h), 1)),
        ),
        (
            "total_queued_est_wall_h".into(),
            J::Float(round_to(tot / (slots.max(1) as f64), 1)),
        ),
        (
            "running_jobs".into(),
            st.get("running").cloned().unwrap_or(J::List(vec![])),
        ),
    ]);
    Ok(dumps_indent1(&out))
}

/// One TSV line per grid entry (every `step`-th): priority, job id, first 12 hex of sha1(phys_key),
/// est_hours, fits. The Python twin is tests/golden/gen_grid.py.
pub fn dump_grid(profile: &str, step: usize) -> Result<String, String> {
    let mut out = String::new();
    let mut idx = 0usize;
    let mut err = None;
    grid(profile, &mut |pri, spec| {
        if idx % step == 0 {
            match (est_hours(&spec), fits(&spec)) {
                (Ok(h), Ok(ft)) => {
                    out += &format!(
                        "{pri}\t{}\t{}\t{}\t{}\n",
                        jid(&spec),
                        &hexdigest(phys_key(&spec).as_bytes())[..12],
                        ccq_analytic::py::float_repr(h),
                        u8::from(ft)
                    );
                }
                (Err(e), _) | (_, Err(e)) => {
                    err = Some(e);
                    return false;
                }
            }
        }
        idx += 1;
        true
    });
    match err {
        Some(e) => Err(e),
        None => Ok(out),
    }
}
