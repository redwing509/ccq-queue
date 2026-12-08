//! `ccq/runner.py`: the local queue runner. Same queue layout, config keys, pause/yield rules,
//! status.json and log lines as the Python version.
//!
//! ROOT/config.json {"profile","slots","python","min_pending","refill_batch","yield_patterns",
//! "job_timeout_h", optional nice, ionice_class, ionice_classdata, min_slots, load_limit,
//! shrink_patterns, yield_ignore_pace_sleep, min_free_gb}. Additions over the Python runner, all
//! optional: "code_dir" (the directory holding the `ccq` package; the Python derives it from its
//! own file location; default: env CCQ_CODE or the current directory) and "analytic_bin" (path of
//! a `ccq-analytic` binary; when set, tmm_sweep / mie_map / mc_uncertainty jobs run it instead of
//! `python -m ccq.run`).

use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::Write;
use std::os::unix::process::{CommandExt, ExitStatusExt};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use ccq_analytic::jobs::{as_f64, dumps_indent1};
use ccq_analytic::py::{parse_json, J};
use regex::Regex;

use crate::pyjson::round_to;
use crate::refill::refill;
use crate::sys;

const PACE_COMMS: [&str; 4] = ["sleep", "timeout", "nice", "ionice"];
const PACE_SHELLS: [&str; 3] = ["bash", "dash", "sh"];

fn now_s() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs_f64())
        .unwrap_or(0.0)
}

struct Ctx {
    root: PathBuf,
}

impl Ctx {
    fn q(&self, d: &str) -> PathBuf {
        self.root.join("queue").join(d)
    }

    fn log(&self, msg: &str) {
        let line = format!("{}{msg}\n", sys::strftime_now("%Y-%m-%d %H:%M:%S %Z "));
        if let Ok(mut fh) = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(self.root.join("logs/runner.log"))
        {
            let _ = fh.write_all(line.as_bytes());
        }
    }

    fn cfg(&self) -> Result<J, String> {
        let p = self.root.join("config.json");
        parse_json(&fs::read_to_string(&p).map_err(|e| format!("{}: {e}", p.display()))?)
    }

    /// `ls(d)`: sorted *.json names that do not start with a dot.
    fn ls(&self, d: &str) -> Vec<String> {
        let mut v: Vec<String> = fs::read_dir(self.q(d))
            .map(|rd| {
                rd.filter_map(|e| e.ok())
                    .map(|e| e.file_name().to_string_lossy().to_string())
                    .filter(|n| n.ends_with(".json") && !n.starts_with('.'))
                    .collect()
            })
            .unwrap_or_default();
        v.sort();
        v
    }
}

fn load1() -> f64 {
    fs::read_to_string("/proc/loadavg")
        .ok()
        .and_then(|t| t.split_whitespace().next().and_then(|x| x.parse().ok()))
        .unwrap_or(0.0)
}

/// pid -> (ppid, comm, state)
fn proc_meta() -> HashMap<i32, (i32, String, String)> {
    let mut meta = HashMap::new();
    let Ok(rd) = fs::read_dir("/proc") else {
        return meta;
    };
    for e in rd.filter_map(|e| e.ok()) {
        let name = e.file_name().to_string_lossy().to_string();
        let Ok(pid) = name.parse::<i32>() else {
            continue;
        };
        let Ok(st) = fs::read_to_string(format!("/proc/{name}/stat")) else {
            continue;
        };
        let (Some(l), Some(r)) = (st.find('('), st.rfind(')')) else {
            continue;
        };
        if r < l {
            continue;
        }
        let rest: Vec<&str> = st[r + 1..].split_whitespace().collect();
        if rest.len() < 2 {
            continue;
        }
        if let Ok(ppid) = rest[1].parse::<i32>() {
            meta.insert(pid, (ppid, st[l + 1..r].to_string(), rest[0].to_string()));
        }
    }
    meta
}

fn cmdline(pid: i32) -> Option<String> {
    let b = fs::read(format!("/proc/{pid}/cmdline")).ok()?;
    let b: Vec<u8> = b.iter().map(|&c| if c == 0 { b' ' } else { c }).collect();
    Some(String::from_utf8_lossy(&b).replace('\u{fffd}', ""))
}

fn all_pids() -> Vec<i32> {
    fs::read_dir("/proc")
        .map(|rd| {
            rd.filter_map(|e| e.ok())
                .filter_map(|e| e.file_name().to_string_lossy().parse().ok())
                .collect()
        })
        .unwrap_or_default()
}

fn descendants(pid: i32, children: &HashMap<i32, Vec<i32>>) -> Vec<i32> {
    let mut out = vec![pid];
    let mut stack = vec![pid];
    let mut seen: HashSet<i32> = HashSet::from([pid]);
    while let Some(p) = stack.pop() {
        if let Some(cs) = children.get(&p) {
            for &c in cs {
                if seen.insert(c) {
                    out.push(c);
                    stack.push(c);
                }
            }
        }
    }
    out
}

/// True if the process tree is only shells/timeout/nice plus a sleep (or a flock wait).
pub fn tree_is_pace_sleep(root_pid: i32, meta: &HashMap<i32, (i32, String, String)>) -> bool {
    if !meta.contains_key(&root_pid) {
        return false;
    }
    let mut children: HashMap<i32, Vec<i32>> = HashMap::new();
    for (&pid, (ppid, _, _)) in meta {
        children.entry(*ppid).or_default().push(pid);
    }
    let mut has_sleep = false;
    for pid in descendants(root_pid, &children) {
        let Some((_, comm, _)) = meta.get(&pid) else {
            continue;
        };
        if comm == "sleep" || comm == "flock" {
            has_sleep = true;
            continue;
        }
        if PACE_COMMS.contains(&comm.as_str()) || PACE_SHELLS.contains(&comm.as_str()) {
            continue;
        }
        return false;
    }
    has_sleep
}

fn patterns(c: &J, key: &str) -> Vec<String> {
    c.get(key)
        .and_then(|p| p.as_list())
        .map(|l| {
            l.iter()
                .filter_map(|x| x.as_str().map(String::from))
                .collect()
        })
        .unwrap_or_default()
}

fn build_rx(pats: &[String]) -> Result<Regex, String> {
    Regex::new(&pats.join("|")).map_err(|e| e.to_string())
}

/// First command line (cut to 80 chars) that matches a yield pattern, as `yield_hit`.
pub fn yield_hit(pats: &[String], ignore_pace_sleep: bool) -> Option<String> {
    if pats.is_empty() {
        return None;
    }
    let rx = match build_rx(pats) {
        Ok(r) => r,
        // fail safe: a pattern this engine cannot compile pauses the queue, visibly
        Err(e) => {
            return Some(
                format!("invalid yield pattern: {e}")
                    .chars()
                    .take(80)
                    .collect(),
            )
        }
    };
    let me = std::process::id() as i32;
    let meta = if ignore_pace_sleep {
        Some(proc_meta())
    } else {
        None
    };
    for pid in all_pids() {
        if pid == me {
            continue;
        }
        let Some(cmd) = cmdline(pid) else { continue };
        if !cmd.is_empty()
            && !cmd.contains("ccq.runner")
            && !cmd.contains("ccq-queue runner")
            && rx.is_match(&cmd)
        {
            if let Some(m) = &meta {
                if tree_is_pace_sleep(pid, m) {
                    continue;
                }
            }
            return Some(cmd.chars().take(80).collect());
        }
    }
    None
}

/// Number of processes that should shrink compute slots (Codex, cargo, rustc).
pub fn reserve_count(pats: &[String]) -> usize {
    if pats.is_empty() {
        return 0;
    }
    let Ok(rx) = build_rx(pats) else { return 0 };
    let me = std::process::id() as i32;
    all_pids()
        .into_iter()
        .filter(|&pid| pid != me)
        .filter_map(cmdline)
        .filter(|cmd| {
            !cmd.is_empty()
                && !cmd.contains("ccq.runner")
                && !cmd.contains("ccq-queue runner")
                && !cmd.contains("ccq.run")
                && rx.is_match(cmd)
        })
        .count()
}

fn opt_f(c: &J, k: &str) -> Option<f64> {
    match c.get(k) {
        Some(J::Null) | None => None,
        Some(v) => Some(as_f64(v)),
    }
}

/// Adaptive slot count: floor min_slots, cap slots, load_limit, shrink_patterns.
pub fn target_slots(c: &J, nprocs: usize, has_work: bool, reserved: usize, load: f64) -> usize {
    let mx = opt_f(c, "slots").unwrap_or(2.0) as i64;
    let mn = opt_f(c, "min_slots").unwrap_or(0.0) as i64;
    let limit = opt_f(c, "load_limit");
    let mut want = mx;
    if let Some(lim) = limit {
        let room = (lim as i64 - reserved as i64).max(0);
        want = want.min(room);
        if load >= lim {
            let floor = if reserved > 0 {
                0
            } else if has_work {
                mn
            } else {
                0
            };
            want = want.min((nprocs as i64 - 1).max(floor));
        }
    }
    if has_work && reserved == 0 && limit.is_none_or(|lim| load < lim) {
        want = want.max(mn);
    }
    want.min(mx).max(0) as usize
}

/// Job argv (see runner.py `job_cmd`): `nice -n inc` only when the runner is not already at the
/// configured niceness.
pub fn job_cmd(c: &J, spec_path: &str, out_path: &str, kind: &str) -> Result<Vec<String>, String> {
    let target = opt_f(c, "nice").unwrap_or(19.0) as i32;
    let inc = target - sys::current_nice();
    let ioclass = opt_f(c, "ionice_class").unwrap_or(3.0) as i64;
    let mut cmd: Vec<String> = Vec::new();
    if inc > 0 {
        cmd.extend(["nice".into(), "-n".into(), inc.to_string()]);
    }
    cmd.extend(["ionice".into(), "-c".into(), ioclass.to_string()]);
    if let Some(d) = opt_f(c, "ionice_classdata") {
        if ioclass == 2 {
            cmd.extend(["-n".into(), (d as i64).to_string()]);
        }
    }
    let analytic = matches!(kind, "tmm_sweep" | "mie_map" | "mc_uncertainty");
    match c.get("analytic_bin").and_then(|b| b.as_str()) {
        Some(bin) if analytic => {
            cmd.extend([bin.into(), "run".into(), spec_path.into(), out_path.into()])
        }
        _ => {
            let py = c
                .get("python")
                .and_then(|p| p.as_str())
                .ok_or("KeyError: 'python'")?;
            cmd.extend([
                py.into(),
                "-m".into(),
                "ccq.run".into(),
                spec_path.into(),
                out_path.into(),
            ]);
        }
    }
    Ok(cmd)
}

fn kind_of(name: &str) -> &str {
    // NN-kind_<id>.json
    let stem = name.strip_suffix(".json").unwrap_or(name);
    let stem = stem.split_once('-').map_or(stem, |x| x.1);
    stem.rsplit_once('_').map_or(stem, |x| x.0)
}

struct Running {
    child: Child,
    t0: f64,
}

fn rc_of(status: std::process::ExitStatus) -> i32 {
    status
        .code()
        .unwrap_or_else(|| -status.signal().unwrap_or(0))
}

pub fn run(root_arg: &str) -> Result<(), String> {
    let root = fs::canonicalize(root_arg)
        .or_else(|_| std::path::absolute(root_arg))
        .map_err(|e| e.to_string())?;
    let cx = Ctx { root: root.clone() };
    for d in ["pending", "running", "done", "failed"] {
        fs::create_dir_all(cx.q(d)).map_err(|e| e.to_string())?;
    }
    fs::create_dir_all(root.join("results")).map_err(|e| e.to_string())?;
    fs::create_dir_all(root.join("logs/jobs")).map_err(|e| e.to_string())?;
    for n in cx.ls("running") {
        fs::rename(cx.q("running").join(&n), cx.q("pending").join(&n))
            .map_err(|e| e.to_string())?;
        cx.log(&format!("requeued interrupted {n}"));
    }
    sys::install_sigterm();
    let mut procs: Vec<(String, Running)> = Vec::new();
    let mut paused = false;
    cx.log(&format!(
        "runner start pid={} root={}",
        std::process::id(),
        root.display()
    ));
    let mut last_disk_log = 0.0f64;
    while !sys::stop_requested() {
        let c = cx.cfg()?;
        let code_dir = c
            .get("code_dir")
            .and_then(|d| d.as_str())
            .map(String::from)
            .or_else(|| std::env::var("CCQ_CODE").ok())
            .unwrap_or_else(|| ".".into());
        // reap
        let mut i = 0;
        while i < procs.len() {
            let timeout_s = c.get("job_timeout_h").map_or(48.0, as_f64) * 3600.0;
            let name = procs[i].0.clone();
            let t0 = procs[i].1.t0;
            let mut rc = procs[i]
                .1
                .child
                .try_wait()
                .map_err(|e| e.to_string())?
                .map(rc_of);
            if rc.is_none() && (now_s() - t0) > timeout_s && !paused {
                sys::killpg_sig(procs[i].1.child.id(), sys::SIGKILL);
                rc = Some(rc_of(procs[i].1.child.wait().map_err(|e| e.to_string())?));
                cx.log(&format!("timeout {name}"));
            }
            if let Some(rc) = rc {
                let dest = if rc == 0 { "done" } else { "failed" };
                fs::rename(cx.q("running").join(&name), cx.q(dest).join(&name))
                    .map_err(|e| e.to_string())?;
                cx.log(&format!("{dest} {name} rc={rc} {:.0}s", now_s() - t0));
                procs.remove(i);
            } else {
                i += 1;
            }
        }
        // pause / yield
        let why: Option<String> = if root.join("PAUSE").exists() {
            Some("PAUSE file".into())
        } else {
            yield_hit(
                &patterns(&c, "yield_patterns"),
                c.get("yield_ignore_pace_sleep").is_some_and(|v| v.truthy()),
            )
        };
        let want_pause = why.is_some();
        if want_pause != paused {
            let sig = if want_pause {
                sys::SIGSTOP
            } else {
                sys::SIGCONT
            };
            for (_, r) in &procs {
                sys::killpg_sig(r.child.id(), sig);
            }
            paused = want_pause;
            cx.log(&if paused {
                format!("PAUSED: {}", why.clone().unwrap_or_default())
            } else {
                "RESUMED".to_string()
            });
        }
        let has_work = !cx.ls("pending").is_empty() || !procs.is_empty();
        let reserved = reserve_count(&patterns(&c, "shrink_patterns"));
        let load = load1();
        let want = target_slots(&c, procs.len(), has_work, reserved, load);
        // refill + start (never kill running jobs if the disk is low)
        let free = sys::free_gb(&root.to_string_lossy());
        let mut refill_blocked: Option<&str> = None;
        let min_free = opt_f(&c, "min_free_gb");
        if min_free.is_some_and(|m| free < m) {
            refill_blocked = Some("disk");
            let now = now_s();
            if now - last_disk_log >= 60.0 {
                cx.log(&format!(
                    "skip refill: {free:.2} GiB free < min_free_gb {}",
                    ccq_analytic::py::float_repr(min_free.unwrap_or(0.0))
                ));
                last_disk_log = now;
            }
        } else if (cx.ls("pending").len() as f64) < c.get("min_pending").map_or(20.0, as_f64) {
            let profile = c
                .get("profile")
                .and_then(|p| p.as_str())
                .ok_or("KeyError: 'profile'")?;
            let batch = c.get("refill_batch").map_or(50.0, as_f64) as usize;
            let n = refill(&root.to_string_lossy(), profile, batch)?;
            if n > 0 {
                cx.log(&format!("refill +{n}"));
            }
        }
        while !paused && procs.len() < want {
            let pend = cx.ls("pending");
            let Some(name) = pend.first().cloned() else {
                break;
            };
            fs::rename(cx.q("pending").join(&name), cx.q("running").join(&name))
                .map_err(|e| e.to_string())?;
            let stem = name.strip_suffix(".json").unwrap_or(&name);
            let jid = stem.rsplit('_').next().unwrap_or(stem).to_string();
            let argv = job_cmd(
                &c,
                &cx.q("running").join(&name).to_string_lossy(),
                &root
                    .join("results")
                    .join(format!("{jid}.json"))
                    .to_string_lossy(),
                kind_of(&name),
            )?;
            let lf = fs::File::create(root.join("logs/jobs").join(format!("{jid}.log")))
                .map_err(|e| e.to_string())?;
            let lf2 = lf.try_clone().map_err(|e| e.to_string())?;
            let mut cmd = Command::new(&argv[0]);
            cmd.args(&argv[1..])
                .current_dir(&code_dir)
                .env("OMP_NUM_THREADS", "1")
                .env("OPENBLAS_NUM_THREADS", "1")
                .env("MKL_NUM_THREADS", "1")
                .env("PYTHONPATH", &code_dir)
                .stdout(Stdio::from(lf))
                .stderr(Stdio::from(lf2));
            // SAFETY: setsid is async-signal-safe; this is Python's start_new_session=True.
            unsafe {
                cmd.pre_exec(|| {
                    sys::setsid();
                    Ok(())
                });
            }
            let child = cmd.spawn().map_err(|e| format!("{}: {e}", argv[0]))?;
            let nice_v = c.get("nice").map_or(19, |v| as_f64(v) as i64);
            cx.log(&format!(
                "start {name} pid={} nice={nice_v} want={want}",
                child.id()
            ));
            procs.push((name, Running { child, t0: now_s() }));
        }
        // status
        let mut est = 0.0f64;
        for n in cx.ls("pending") {
            if let Some(j) = fs::read_to_string(cx.q("pending").join(&n))
                .ok()
                .and_then(|t| parse_json(&t).ok())
            {
                est += j.get("est_core_h").map_or(0.0, as_f64);
            }
        }
        let slots_j = c.get("slots").cloned().unwrap_or(J::Int(0));
        let wall_div = if want > 0 {
            want as f64
        } else {
            as_f64(&slots_j)
        }
        .max(1.0);
        let st = J::Obj(vec![
            (
                "time".into(),
                J::Str(sys::strftime_now("%Y-%m-%d %H:%M:%S %Z")),
            ),
            (
                "profile".into(),
                c.get("profile").cloned().unwrap_or(J::Null),
            ),
            ("paused".into(), J::Bool(paused)),
            ("pause_reason".into(), why.map_or(J::Null, J::Str)),
            ("slots".into(), slots_j),
            ("effective_slots".into(), J::Int(want as i64)),
            ("reserved".into(), J::Int(reserved as i64)),
            ("load1".into(), J::Float(round_to(load, 2))),
            ("free_gb".into(), J::Float(round_to(free, 2))),
            (
                "refill_blocked".into(),
                refill_blocked.map_or(J::Null, |s| J::Str(s.into())),
            ),
            (
                "running".into(),
                J::List(
                    procs
                        .iter()
                        .map(|(n, r)| {
                            J::Obj(vec![
                                ("job".into(), J::Str(n.clone())),
                                ("pid".into(), J::Int(r.child.id() as i64)),
                                ("elapsed_s".into(), J::Int((now_s() - r.t0) as i64)),
                            ])
                        })
                        .collect(),
                ),
            ),
            ("pending".into(), J::Int(cx.ls("pending").len() as i64)),
            ("done".into(), J::Int(cx.ls("done").len() as i64)),
            ("failed".into(), J::Int(cx.ls("failed").len() as i64)),
            ("pending_est_core_h".into(), J::Float(round_to(est, 1))),
            (
                "pending_est_wall_h".into(),
                J::Float(round_to(est / wall_div, 1)),
            ),
        ]);
        let tmp = root.join(".status.tmp");
        fs::write(&tmp, dumps_indent1(&st)).map_err(|e| e.to_string())?;
        fs::rename(&tmp, root.join("status.json")).map_err(|e| e.to_string())?;
        for _ in 0..15 {
            if sys::stop_requested() {
                break;
            }
            // wake early when a job exits so a replacement can start within 1 s
            let mut exited = false;
            for (_, r) in procs.iter_mut() {
                if matches!(r.child.try_wait(), Ok(Some(_))) {
                    exited = true;
                }
            }
            if exited {
                break;
            }
            std::thread::sleep(Duration::from_secs(1));
        }
    }
    // graceful stop: kill jobs, requeue (they restart from scratch; jobs are atomic)
    for (_, r) in &procs {
        sys::killpg_sig(r.child.id(), sys::SIGCONT);
        sys::killpg_sig(r.child.id(), sys::SIGTERM);
    }
    std::thread::sleep(Duration::from_secs(3));
    for (name, r) in procs.iter_mut() {
        sys::killpg_sig(r.child.id(), sys::SIGKILL);
        let _ = r.child.wait();
        fs::rename(cx.q("running").join(&*name), cx.q("pending").join(&*name))
            .map_err(|e| e.to_string())?;
    }
    cx.log("runner stop; running jobs requeued");
    Ok(())
}

/// Path helper for tests.
pub fn runner_log(root: &Path) -> PathBuf {
    root.join("logs/runner.log")
}
