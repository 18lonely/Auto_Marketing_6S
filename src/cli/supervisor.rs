use process_wrap::std::{CommandWrap, JobObject, KillOnDrop};
use std::{
    io,
    process::{Command, ExitStatus},
    thread,
    time::{Duration, Instant},
};

/// Wait for the entire job. Cancellation is sampled by the supervising thread.
/// Redirect large output to a file or a concurrently drained stream before calling.
pub fn run_windows_job(
    command: Command,
    timeout: Duration,
    mut cancelled: impl FnMut() -> bool,
) -> io::Result<ExitStatus> {
    let start = Instant::now();
    let stop_reason = |cancelled: bool| {
        if cancelled {
            Some(io::ErrorKind::Interrupted)
        } else if start.elapsed() >= timeout {
            Some(io::ErrorKind::TimedOut)
        } else {
            None
        }
    };
    if let Some(reason) = stop_reason(cancelled()) {
        return Err(reason.into());
    }
    let mut job = CommandWrap::from(command)
        .wrap(JobObject)
        .wrap(KillOnDrop)
        .spawn()?;
    loop {
        if let Some(status) = job.try_wait()? {
            return Ok(status);
        }
        if let Some(reason) = stop_reason(cancelled()) {
            job.kill()?;
            return Err(reason.into());
        }
        thread::sleep(Duration::from_millis(25).min(timeout.saturating_sub(start.elapsed())));
    }
}
