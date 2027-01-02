#![cfg(feature = "quickjs")]

//! Pi durable kill/resume proof across two real processes
//! (refs #846 slice 2): `start` submits with the fake
//! provider/tools and blocks mid-tool; the test kills it
//! (SIGKILL on Unix via Child::kill), then `resume` must
//! show the finished call not rerun, the replay-safe call
//! rerun, the unsafe call interrupted and never replayed,
//! and the parked approve/ask signalled after the restart.
//! Fake provider/tools only; live provider UNVERIFIED.

use std::io::Read;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

const BIN: &str = env!("CARGO_BIN_EXE_herdr-rtui");

fn wait_for_counters(dir: &std::path::Path, child: &mut Child) -> String {
    let counters = dir.join("counters.log");
    let deadline = Instant::now() + Duration::from_secs(60);
    loop {
        if let Ok(text) = std::fs::read_to_string(&counters) {
            if text.contains("finished_read")
                && text.contains("safe_read")
                && text.contains("unsafe_act")
                && text.contains("ask_parked")
            {
                // Let the park commit land before the kill.
                std::thread::sleep(Duration::from_millis(500));
                return text;
            }
        }
        if let Some(status) = child.try_wait().expect("poll start child") {
            let mut out = String::new();
            if let Some(mut stdout) = child.stdout.take() {
                let _ = stdout.read_to_string(&mut out);
            }
            panic!("durable-proof start exited early ({status}): {out}");
        }
        assert!(
            Instant::now() < deadline,
            "durable-proof start never reached parked/mid-tool state"
        );
        std::thread::sleep(Duration::from_millis(100));
    }
}

#[test]
fn durable_proof_kill_and_resume() {
    let dir = std::env::temp_dir().join(format!(
        "rtui-durable-proof-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();

    // Plugin-able boundary: export the embedded brain
    // package in installed shape, then run start/resume
    // loading it from that directory, not embedded.
    let pkg = dir.join("brain-package");
    let export = Command::new(BIN)
        .args(["--durable-proof", pkg.to_str().unwrap(), "export-package"])
        .output()
        .expect("export brain package");
    assert!(
        export.status.success(),
        "export-package failed: {}",
        String::from_utf8_lossy(&export.stdout)
    );
    assert!(pkg.join("manifest.json").exists());

    let mut start = Command::new(BIN)
        .args([
            "--durable-proof",
            dir.to_str().unwrap(),
            "start",
            "--brain-package",
            pkg.to_str().unwrap(),
        ])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn durable-proof start");
    let before_kill = wait_for_counters(&dir, &mut start);
    assert_eq!(before_kill.matches("finished_read").count(), 1);
    assert_eq!(before_kill.matches("safe_read").count(), 1);
    assert_eq!(before_kill.matches("unsafe_act").count(), 1);
    assert_eq!(before_kill.matches("ask_approve").count(), 1);

    // The kill is the proof: no graceful close, no cleanup.
    start.kill().expect("kill durable-proof start");
    let _ = start.wait();

    let resume = Command::new(BIN)
        .args([
            "--durable-proof",
            dir.to_str().unwrap(),
            "resume",
            "--brain-package",
            pkg.to_str().unwrap(),
        ])
        .output()
        .expect("run durable-proof resume");
    let stdout = String::from_utf8_lossy(&resume.stdout).into_owned();
    let stderr = String::from_utf8_lossy(&resume.stderr).into_owned();
    assert!(
        resume.status.success(),
        "resume failed: {stdout} {stderr}"
    );
    assert!(stdout.contains("durable-proof: PASS"), "{stdout}");

    let counters = std::fs::read_to_string(dir.join("counters.log")).unwrap();
    assert_eq!(counters.matches("finished_read").count(), 1, "{counters}");
    assert_eq!(counters.matches("safe_read").count(), 2, "{counters}");
    assert_eq!(counters.matches("unsafe_act").count(), 1, "{counters}");
    assert_eq!(counters.matches("ask_approve").count(), 2, "{counters}");
    assert_eq!(counters.matches("ask_parked").count(), 1, "{counters}");

    let _ = std::fs::remove_dir_all(&dir);
}
