#![cfg(windows)]

use automarketing::cli::run_windows_job;
use std::{
    env, fs, io,
    os::windows::fs::OpenOptionsExt,
    path::Path,
    process::{Command, Stdio},
    thread,
    time::Duration,
};

fn fixture(name: &str, dir: &Path) -> Command {
    let mut child = Command::new(env::current_exe().unwrap());
    child.env("AUTOMARKETING_JOB_FIXTURE", "1");
    child
        .current_dir(dir)
        .args(["--ignored", "--exact", name])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    child
}

#[test]
#[ignore = "launched in a private directory by supervisor tests"]
fn parent() {
    if env::var_os("AUTOMARKETING_JOB_FIXTURE").is_none() {
        return;
    }
    let mut leaf = fixture("leaf", Path::new(".")).spawn().unwrap();
    // Leave the descendant alive after the root exits.
    assert!(leaf.try_wait().unwrap().is_none());
    std::process::exit(17);
}

#[test]
#[ignore = "launched by parent"]
fn leaf() {
    if env::var_os("AUTOMARKETING_JOB_FIXTURE").is_none() {
        return;
    }
    let _lock = fs::File::options()
        .write(true)
        .create_new(true)
        .share_mode(0)
        .open("held")
        .unwrap();
    fs::write("ready", []).unwrap();
    thread::sleep(Duration::from_secs(30));
}

#[test]
fn cleans_up_descendant_after_root_exit() {
    for cancel in [true, false] {
        let dir = tempfile::tempdir().unwrap();
        let ready = dir.path().join("ready");
        let error = run_windows_job(
            fixture("parent", dir.path()),
            Duration::from_secs(2),
            || cancel && ready.exists(),
        )
        .unwrap_err();
        let expected = if cancel {
            io::ErrorKind::Interrupted
        } else {
            io::ErrorKind::TimedOut
        };
        assert_eq!(error.kind(), expected);
        assert!(ready.exists(), "descendant must have started");
        let deadline = std::time::Instant::now() + Duration::from_secs(1);
        loop {
            match fs::remove_file(dir.path().join("held")) {
                Ok(()) => break,
                Err(e) if e.raw_os_error() == Some(32) && std::time::Instant::now() < deadline => {
                    thread::sleep(Duration::from_millis(10));
                }
                Err(e) => panic!("descendant file still unavailable: {e}"),
            }
        }
    }
}

#[test]
fn preserves_exit_status_and_checks_cancellation_before_launch() {
    let dir = tempfile::tempdir().unwrap();
    let mut missing = Command::new(dir.path().join("missing.exe"));
    missing.current_dir(dir.path());
    assert_eq!(
        run_windows_job(missing, Duration::from_secs(5), || true)
            .unwrap_err()
            .kind(),
        io::ErrorKind::Interrupted
    );
    let mut command = Command::new(env::current_exe().unwrap());
    command.arg("--list").stdout(Stdio::null());
    assert!(
        run_windows_job(command, Duration::from_secs(5), || false)
            .unwrap()
            .success()
    );
}

#[test]
fn cancelling_one_job_preserves_the_other_profile_lock() {
    let a = tempfile::tempdir().unwrap();
    let b = tempfile::tempdir().unwrap();
    let ready_a = a.path().join("ready");
    let ready_b = b.path().join("ready");
    let stop_b = std::sync::atomic::AtomicBool::new(false);
    thread::scope(|scope| {
        let first = scope.spawn(|| {
            run_windows_job(fixture("parent", a.path()), Duration::from_secs(10), || {
                ready_a.exists() && ready_b.exists()
            })
        });
        let second = scope.spawn(|| {
            run_windows_job(fixture("parent", b.path()), Duration::from_secs(10), || {
                stop_b.load(std::sync::atomic::Ordering::Acquire)
            })
        });
        assert_eq!(
            first.join().unwrap().unwrap_err().kind(),
            io::ErrorKind::Interrupted
        );
        // Job termination can release file handles just after the supervisor returns.
        let deadline = std::time::Instant::now() + Duration::from_secs(1);
        loop {
            match fs::File::open(a.path().join("held")) {
                Ok(_) => break,
                Err(e) if e.raw_os_error() == Some(32) && std::time::Instant::now() < deadline => {
                    thread::sleep(Duration::from_millis(10))
                }
                Err(e) => panic!("cancelled job kept its profile: {e}"),
            }
        }
        assert_eq!(
            fs::File::open(b.path().join("held"))
                .unwrap_err()
                .raw_os_error(),
            Some(32)
        );
        stop_b.store(true, std::sync::atomic::Ordering::Release);
        assert_eq!(
            second.join().unwrap().unwrap_err().kind(),
            io::ErrorKind::Interrupted
        );
    });
}
