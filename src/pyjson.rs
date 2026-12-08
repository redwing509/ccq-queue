//! `json.dumps(..., sort_keys=True)` (compact, default separators) and Python's `sum()` over
//! JSON numbers.

use ccq_analytic::py::{dumps, J};

pub fn dumps_sorted(v: &J) -> String {
    let mut out = String::new();
    put(v, &mut out);
    out
}

fn put(v: &J, out: &mut String) {
    match v {
        J::List(l) => {
            out.push('[');
            for (i, x) in l.iter().enumerate() {
                if i > 0 {
                    out.push_str(", ");
                }
                put(x, out);
            }
            out.push(']');
        }
        J::Obj(kv) => {
            let mut idx: Vec<usize> = (0..kv.len()).collect();
            idx.sort_by(|&a, &b| kv[a].0.cmp(&kv[b].0));
            out.push('{');
            for (n, &i) in idx.iter().enumerate() {
                if n > 0 {
                    out.push_str(", ");
                }
                out.push_str(&dumps(&J::Str(kv[i].0.clone())));
                out.push_str(": ");
                put(&kv[i].1, out);
            }
            out.push('}');
        }
        other => out.push_str(&dumps(other)),
    }
}

/// Python 3.12+ `sum()` of numbers: ints are added exactly until the first float, then floats use
/// Neumaier compensation (ints met afterwards are added plainly).
pub fn py_sum_j(items: &[J]) -> J {
    let mut int_sum: i64 = 0;
    let mut i = 0;
    while i < items.len() {
        match &items[i] {
            J::Int(v) => {
                int_sum += v;
                i += 1;
            }
            _ => break,
        }
    }
    if i == items.len() {
        return J::Int(int_sum);
    }
    let mut f = int_sum as f64;
    let mut comp = 0.0f64;
    for it in &items[i..] {
        match it {
            J::Float(x) => {
                let x = *x;
                let t = f + x;
                if f.abs() >= x.abs() {
                    comp += (f - t) + x;
                } else {
                    comp += (x - t) + f;
                }
                f = t;
            }
            J::Int(v) => f += *v as f64,
            _ => {}
        }
    }
    if comp != 0.0 && comp.is_finite() {
        f += comp;
    }
    J::Float(f)
}

/// Python `round(x, ndigits)` for ndigits in 1..=3 (correctly rounded, ties to even).
pub fn round_to(x: f64, nd: usize) -> f64 {
    format!("{x:.nd$}").parse().unwrap_or(x)
}

/// `json.dumps(v)` with default separators and insertion order.
pub fn dumps_compact(v: &J) -> String {
    match v {
        J::List(l) => format!(
            "[{}]",
            l.iter().map(dumps_compact).collect::<Vec<_>>().join(", ")
        ),
        J::Obj(kv) => format!(
            "{{{}}}",
            kv.iter()
                .map(|(k, x)| format!("{}: {}", dumps(&J::Str(k.clone())), dumps_compact(x)))
                .collect::<Vec<_>>()
                .join(", ")
        ),
        other => dumps(other),
    }
}
