//! yieldwatch: a matching process pauses the configured processes, and they resume when it goes.

use std::fs;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

fn state_of(pid: u32) -> String {
    let st = fs::read_to_string(format!("/proc/{pid}/stat")).unwrap_or_default();
    st.rsplit(')')
        .next()
        .unwrap_or("")
        .split_whitespace()
        .next()
        .unwrap_or("")
        .to_string()
}

fn wait(what: &str, f: impl Fn() -> bool) {
    let t = Instant::now();
    while !f() {
        assert!(
            t.elapsed() < Duration::from_secs(30),
            "timeout waiting for {what}"
        );
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[test]
fn pauses_and_resumes_only_what_it_paused() {
    let root = std::env::temp_dir().join(format!("ccq-yw-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(root.join("logs")).unwrap();
    fs::write(
        root.join("config.json"),
        r#"{"yield_patterns": ["sleep 4712[.]5"], "yield_proc_patterns": ["sleep 4711"], "yield_docker_prefixes": []}"#,
    )
    .unwrap();
    let mut target = Command::new("sleep")
        .arg("4711.5")
        .stdout(Stdio::null())
        .spawn()
        .unwrap();
    let mut bystander = Command::new("sleep")
        .arg("4710.5")
        .stdout(Stdio::null())
        .spawn()
        .unwrap();
    let mut yw = Command::new(env!("CARGO_BIN_EXE_ccq-queue"))
        .arg("yieldwatch")
        .arg(&root)
        .env("CCQ_YIELDWATCH_INTERVAL_S", "0.2")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    std::thread::sleep(Duration::from_millis(600));
    assert_ne!(state_of(target.id()), "T", "nothing to yield to yet");
    let mut trigger = Command::new("sleep")
        .arg("4712.5")
        .stdout(Stdio::null())
        .spawn()
        .unwrap();
    wait("target stopped", || state_of(target.id()) == "T");
    assert_ne!(state_of(bystander.id()), "T", "unrelated process untouched");
    let st = fs::read_to_string(root.join("yieldwatch-state.json")).unwrap();
    assert!(
        st.starts_with("{\"paused\": true, \"containers\": [], \"pids\": ["),
        "{st}"
    );
    trigger.kill().unwrap();
    trigger.wait().unwrap();
    wait("target resumed", || state_of(target.id()) != "T");
    wait("state file cleared", || {
        fs::read_to_string(root.join("yieldwatch-state.json"))
            .is_ok_and(|s| s == "{\"paused\": false, \"containers\": [], \"pids\": []}")
    });
    let log = fs::read_to_string(root.join("logs/yieldwatch.log")).unwrap();
    assert!(
        log.contains("PAUSED (sleep 4712.5 ): containers=[] pids=["),
        "{log}"
    );
    assert!(log.contains("RESUMED containers=[] pids=["), "{log}");
    yw.kill().unwrap();
    yw.wait().unwrap();
    for c in [&mut target, &mut bystander] {
        let _ = c.kill();
        let _ = c.wait();
    }
    let _ = fs::remove_dir_all(&root);
}
