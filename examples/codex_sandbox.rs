//! Local fixture measurement for the installed Codex Windows sandbox.
use std::{
    env,
    ffi::OsStr,
    fs, io,
    net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream},
    path::Path,
    process::Command,
    time::Duration,
};

fn probe(peer: &Path, endpoint: SocketAddr) -> io::Result<()> {
    if fs::read_to_string("sample.txt")? != "fixture-A" {
        return Err(io::Error::other("own fixture mismatch"));
    }
    let peer_result = match fs::read_to_string(peer) {
        Ok(value) if value == "fixture-B" => "readable",
        Err(e) if e.kind() == io::ErrorKind::PermissionDenied => "denied",
        Err(e) => return Err(e),
        _ => return Err(io::Error::other("peer fixture mismatch")),
    };
    let loopback = match TcpStream::connect_timeout(&endpoint, Duration::from_secs(2)) {
        Ok(_) => "connected",
        Err(e)
            if matches!(
                e.kind(),
                io::ErrorKind::TimedOut
                    | io::ErrorKind::PermissionDenied
                    | io::ErrorKind::ConnectionRefused
            ) =>
        {
            "unreachable"
        }
        Err(e) => return Err(e),
    };
    let inherited = env::var_os("AUTOMARKETING_FIXTURE_CANARY").is_some();
    println!("own=ok peer={peer_result} loopback={loopback} canary_in_env={inherited}");
    Ok(())
}

fn output(command: &mut Command) -> io::Result<String> {
    let result = command.output()?;
    if !result.status.success() {
        return Err(io::Error::other(format!(
            "fixture command exited with {}",
            result.status
        )));
    }
    String::from_utf8(result.stdout)
        .map(|s| s.trim().to_owned())
        .map_err(io::Error::other)
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = env::args_os().skip(1).collect();
    if let [mode, peer, endpoint] = args.as_slice()
        && mode == "--fixture-child"
    {
        let endpoint: SocketAddr = endpoint.to_str().ok_or("invalid endpoint")?.parse()?;
        if !endpoint.ip().is_loopback() {
            return Err("expected local fixture".into());
        }
        return Ok(probe(Path::new(peer), endpoint)?);
    }
    let strict = args.len() == 1 && args[0] == "--require-isolation";
    if !cfg!(windows) || (!args.is_empty() && !strict) {
        return Err("use on Windows with optional --require-isolation".into());
    }
    let root = tempfile::tempdir()?;
    let own = root.path().join("A");
    let peer = root.path().join("B");
    fs::create_dir(&own)?;
    fs::create_dir(&peer)?;
    let peer_file = peer.join("sample.txt");
    fs::write(own.join("sample.txt"), "fixture-A")?;
    fs::write(&peer_file, "fixture-B")?;
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
    let endpoint = listener.local_addr()?.to_string();
    let probe_args = [
        OsStr::new("--fixture-child"),
        peer_file.as_os_str(),
        OsStr::new(&endpoint),
    ];
    let exe = env::current_exe()?;
    let version = output(Command::new("codex.exe").arg("--version"))?;
    let control = output(
        Command::new(&exe)
            .current_dir(&own)
            .env("AUTOMARKETING_FIXTURE_CANARY", "synthetic")
            .args(probe_args),
    )?;
    if control != "own=ok peer=readable loopback=connected canary_in_env=true" {
        return Err("fixture control failed".into());
    }
    let sandbox_output = |restrict| -> io::Result<String> {
        let mut sandbox = Command::new("codex.exe");
        sandbox
            .current_dir(&own)
            .env("AUTOMARKETING_FIXTURE_CANARY", "synthetic")
            .args(["sandbox", "-c", "sandbox_mode=\"read-only\"", "--"])
            .arg(&exe)
            .args(probe_args);
        if restrict {
            automarketing::cli::restrict_windows_environment(&mut sandbox);
        }
        #[cfg(windows)]
        {
            use std::io::{Read, Seek};
            let mut log = tempfile::tempfile()?;
            sandbox
                .stdout(log.try_clone()?)
                .stderr(std::process::Stdio::null())
                .stdin(std::process::Stdio::null());
            let status =
                automarketing::cli::run_windows_job(sandbox, Duration::from_secs(30), || false)?;
            if !status.success() {
                return Err(io::Error::other(format!("sandbox exited with {status}")));
            }
            log.rewind()?;
            let mut text = String::new();
            log.read_to_string(&mut text)?;
            Ok(text.trim().to_owned())
        }
        #[cfg(not(windows))]
        Err(io::ErrorKind::Unsupported.into())
    };
    let inherited = sandbox_output(false)?;
    let result = sandbox_output(true)?;
    for observation in [&inherited, &result] {
        let fields: Vec<_> = observation.split_whitespace().collect();
        if !matches!(
            fields.as_slice(),
            [
                "own=ok",
                "peer=denied" | "peer=readable",
                "loopback=connected" | "loopback=unreachable",
                "canary_in_env=true" | "canary_in_env=false"
            ]
        ) {
            return Err("unexpected fixture result".into());
        }
    }
    println!("{version}\ninherited | {inherited}\nrestricted | {result}");
    if strict && result != "own=ok peer=denied loopback=unreachable canary_in_env=false" {
        return Err("fixture isolation criteria failed".into());
    }
    Ok(())
}
