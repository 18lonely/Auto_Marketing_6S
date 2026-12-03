use std::{env, process::Command};

pub mod codex_tool;

#[cfg(windows)]
mod supervisor;
#[cfg(windows)]
pub use supervisor::run_windows_job;

/// Environment for an offline Windows CLI probe. Supply credentials separately
/// only when an adapter has an explicit credential contract.
pub fn restrict_windows_environment(command: &mut Command) {
    command.env_clear();
    for key in [
        "SystemRoot",
        "WINDIR",
        "TEMP",
        "TMP",
        "USERPROFILE",
        "LOCALAPPDATA",
        "APPDATA",
        "ProgramData",
    ] {
        if let Some(value) = env::var_os(key) {
            command.env(key, value);
        }
    }
}
