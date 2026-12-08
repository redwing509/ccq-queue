//! `ccq/yieldwatch.py`: pause Fan/Digester work for outside-PR checks or a manual pause file.
//!
//! Every 15 s: want_pause = ROOT/PAUSE-FAN-DIG exists, or any process command line matches
//! config.json "yield_patterns". Pause: `docker pause` running containers whose name starts with
//! one of "yield_docker_prefixes"; SIGSTOP processes whose command line starts with one of
//! "yield_proc_patterns". Resume: undo only what this watcher paused (ROOT/yieldwatch-state.json).
//!
//! Differences from the Python: a missing `docker` binary counts as "no containers" instead of a
//! crash; CCQ_YIELDWATCH_INTERVAL_S (seconds, default 15) exists for tests.

use std::fs;
use std::io::Write;
use std::path::Path;
use std::process::Command;
use std::time::Duration;

use ccq_analytic::py::{parse_json, str_repr, J};
use regex::Regex;

use crate::pyjson::dumps_compact;
use crate::sys;

fn log(root: &Path, m: &str) {
    if let Ok(mut fh) = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(root.join("logs/yieldwatch.log"))
    {
        let _ = writeln!(fh, "{}{m}", sys::strftime_now("%Y-%m-%d %H:%M:%S %Z "));
    }
}

fn procs() -> Vec<(i32, String)> {
    let me = std::process::id() as i32;
    let mut v = Vec::new();
    if let Ok(rd) = fs::read_dir("/proc") {
        for e in rd.filter_map(|e| e.ok()) {
            let Ok(pid) = e.file_name().to_string_lossy().parse::<i32>() else {
                continue;
            };
            if pid == me {
                continue;
            }
            if let Ok(b) = fs::read(format!("/proc/{pid}/cmdline")) {
                let b: Vec<u8> = b.iter().map(|&c| if c == 0 { b' ' } else { c }).collect();
                let cmd = String::from_utf8_lossy(&b).replace('\u{fffd}', "");
                if !cmd.is_empty() {
                    v.push((pid, cmd));
                }
            }
        }
    }
    v
}

fn strs(c: &J, k: &str) -> Vec<String> {
    c.get(k)
        .and_then(|l| l.as_list())
        .map(|l| {
            l.iter()
                .filter_map(|x| x.as_str().map(String::from))
                .collect()
        })
        .unwrap_or_default()
}

struct State {
    paused: bool,
    containers: Vec<String>,
    pids: Vec<i64>,
    why: Option<String>,
}

impl State {
    fn json(&self) -> J {
        let mut kv = vec![
            ("paused".to_string(), J::Bool(self.paused)),
            (
                "containers".to_string(),
                J::List(self.containers.iter().map(|c| J::Str(c.clone())).collect()),
            ),
            (
                "pids".to_string(),
                J::List(self.pids.iter().map(|p| J::Int(*p)).collect()),
            ),
        ];
        if let Some(w) = &self.why {
            kv.push(("why".into(), J::Str(w.clone())));
        }
        J::Obj(kv)
    }

    fn from_json(j: &J) -> State {
        State {
            paused: j.get("paused").is_some_and(|p| p.truthy()),
            containers: strs(j, "containers"),
            pids: j
                .get("pids")
                .and_then(|l| l.as_list())
                .map(|l| l.iter().filter_map(|x| x.as_i64()).collect())
                .unwrap_or_default(),
            why: None,
        }
    }
}

fn pid_list(p: &[i64]) -> String {
    format!(
        "[{}]",
        p.iter()
            .map(|x| x.to_string())
            .collect::<Vec<_>>()
            .join(", ")
    )
}

fn str_list(v: &[String]) -> String {
    format!(
        "[{}]",
        v.iter().map(|x| str_repr(x)).collect::<Vec<_>>().join(", ")
    )
}

/// One pass of the loop body. Returns the new state.
fn step(root: &Path, st: State) -> Result<State, String> {
    let state_path = root.join("yieldwatch-state.json");
    let cfg_path = root.join("config.json");
    let c = parse_json(
        &fs::read_to_string(&cfg_path).map_err(|e| format!("{}: {e}", cfg_path.display()))?,
    )?;
    let mut why: Option<String> = None;
    if root.join("PAUSE-FAN-DIG").exists() {
        why = Some("PAUSE-FAN-DIG file".into());
    } else {
        let pats = strs(&c, "yield_patterns");
        if !pats.is_empty() {
            let rx = Regex::new(&pats.join("|")).map_err(|e| e.to_string())?;
            for (_, cmd) in procs() {
                if !cmd.contains("ccq.") && rx.is_match(&cmd) {
                    why = Some(cmd.chars().take(80).collect());
                    break;
                }
            }
        }
    }
    if let (Some(w), false) = (&why, st.paused) {
        let names: Vec<String> = Command::new("docker")
            .args(["ps", "--filter", "status=running", "--format", "{{.Names}}"])
            .output()
            .map(|o| {
                String::from_utf8_lossy(&o.stdout)
                    .split_whitespace()
                    .map(String::from)
                    .collect()
            })
            .unwrap_or_default();
        let pref = strs(&c, "yield_docker_prefixes");
        let ctrs: Vec<String> = names
            .into_iter()
            .filter(|n| pref.iter().any(|p| n.starts_with(p.as_str())))
            .collect();
        for n in &ctrs {
            let _ = Command::new("docker").args(["pause", n]).output();
        }
        let pp = strs(&c, "yield_proc_patterns");
        let pids: Vec<i64> = procs()
            .into_iter()
            .filter(|(_, cmd)| pp.iter().any(|p| cmd.starts_with(p.as_str())))
            .map(|(pid, _)| pid as i64)
            .collect();
        for &pid in &pids {
            sys::kill_sig(pid as i32, sys::SIGSTOP);
        }
        let ns = State {
            paused: true,
            containers: ctrs.clone(),
            pids: pids.clone(),
            why: Some(w.clone()),
        };
        fs::write(&state_path, dumps_compact(&ns.json())).map_err(|e| e.to_string())?;
        log(
            root,
            &format!(
                "PAUSED ({w}): containers={} pids={}",
                str_list(&ctrs),
                pid_list(&pids)
            ),
        );
        return Ok(ns);
    }
    if why.is_none() && st.paused {
        for n in &st.containers {
            let _ = Command::new("docker").args(["unpause", n]).output();
        }
        for &pid in &st.pids {
            sys::kill_sig(pid as i32, sys::SIGCONT);
        }
        log(
            root,
            &format!(
                "RESUMED containers={} pids={}",
                str_list(&st.containers),
                pid_list(&st.pids)
            ),
        );
        let ns = State {
            paused: false,
            containers: vec![],
            pids: vec![],
            why: None,
        };
        fs::write(&state_path, dumps_compact(&ns.json())).map_err(|e| e.to_string())?;
        return Ok(ns);
    }
    Ok(st)
}

pub fn run(root_arg: &str) -> Result<(), String> {
    let root = Path::new(root_arg);
    let state_path = root.join("yieldwatch-state.json");
    let mut st = State {
        paused: false,
        containers: vec![],
        pids: vec![],
        why: None,
    };
    if state_path.exists() {
        st = State::from_json(&parse_json(
            &fs::read_to_string(&state_path).map_err(|e| e.to_string())?,
        )?);
    }
    let interval = std::env::var("CCQ_YIELDWATCH_INTERVAL_S")
        .ok()
        .and_then(|v| v.parse::<f64>().ok())
        .unwrap_or(15.0);
    loop {
        st = step(root, st)?;
        std::thread::sleep(Duration::from_secs_f64(interval));
    }
}
