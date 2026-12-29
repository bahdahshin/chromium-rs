// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/host/setup/daemon_controller_delegate_linux_single_process.{h,cc}`.
//!
//! The delegate runs the host through the
//! `chrome-remote-desktop` script, and reads and writes the host config file.
//!
//! The C++ reads the command line and the host hash from globals. Here they
//! are parameters: `host_config_switch` is the value of `--host-config`, and
//! `host_hash` is `GetHostHash()`, which needs the hash primitives. The
//! process spawn of `base::GetAppOutputAndError` and
//! `base::GetAppOutputWithExitCode` is `std::process::Command`. The C++ runs
//! `access(X_OK)` on the script, and this port checks the execute bits of the
//! file mode. Its `getuid()` reads `/proc/self/status`.
//!
//! The C++ `start_host_after_setup` is a process global. It is a thread-local
//! here, so that tests on other threads do not share it.

use std::cell::Cell;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;

use chromium_base::value::{Dict, Value};
use remoting_base_s1::branding::get_config_dir;
use remoting_host_s1::host_config::{
    host_config_from_json_file, host_config_to_json_file, DEPRECATED_XMPP_LOGIN_CONFIG_PATH,
    HOST_ID_CONFIG_PATH, SERVICE_ACCOUNT_CONFIG_PATH,
};
use remoting_host_s6::setup::daemon_controller::{
    AsyncResult, BoolCallback, CompletionCallback, Delegate, State, UsageStatsConsent,
};

/// `kDaemonDevScript`: the script next to the executable, in debug builds.
#[cfg(debug_assertions)]
const DAEMON_DEV_SCRIPT: &str = "remoting/chrome-remote-desktop";
/// `kDaemonScript`.
const DAEMON_SCRIPT: &str = "/opt/google/chrome-remote-desktop/chrome-remote-desktop";
/// `kHostConfigSwitchName`.
pub const HOST_CONFIG_SWITCH_NAME: &str = "host-config";

thread_local! {
    /// `start_host_after_setup`. Set by `set_start_host_after_setup`.
    static START_HOST_AFTER_SETUP: Cell<bool> = const { Cell::new(true) };
}

/// The uid of the process, from `/proc/self/status`. `None` if it can't be read.
fn current_uid() -> Option<u32> {
    let status = fs::read_to_string("/proc/self/status").ok()?;
    let line = status.lines().find(|line| line.starts_with("Uid:"))?;
    line.split_whitespace().nth(1)?.parse().ok()
}

/// `base::TrimWhitespaceASCII(TRIM_ALL)`: trims space, tab, newline, vertical
/// tab, form feed and carriage return from both ends.
fn trim_ascii_whitespace(text: &str) -> &str {
    text.trim_matches(|c: char| c == ' ' || ('\t'..='\r').contains(&c))
}

/// `access(path, X_OK) == 0`, approximated by the file type and mode bits.
fn is_executable(path: &Path) -> bool {
    match fs::metadata(path) {
        Ok(metadata) => metadata.is_file() && metadata.permissions().mode() & 0o111 != 0,
        Err(_) => false,
    }
}

/// `GetScriptPath`. Debug builds look for the script next to the executable
/// first, as the C++ does when `NDEBUG` is not defined.
pub fn get_script_path() -> Option<PathBuf> {
    #[cfg(debug_assertions)]
    {
        if let Some(out_dir) = std::env::current_exe()
            .ok()
            .and_then(|exe| exe.parent().map(Path::to_path_buf))
        {
            let dev_exe = out_dir.join(DAEMON_DEV_SCRIPT);
            if is_executable(&dev_exe) {
                return Some(dev_exe);
            }
        }
    }
    let candidate = PathBuf::from(DAEMON_SCRIPT);
    if is_executable(&candidate) {
        return Some(candidate);
    }
    None
}

/// The result of running a command: the captured output and the exit code.
struct CommandOutput {
    output: String,
    exit_code: Option<i32>,
}

/// Runs `command` and returns its stdout, or stdout and stderr together when
/// `include_stderr` is true, and its exit code. `None` if it could not run.
fn get_app_output(command: &mut Command, include_stderr: bool) -> Option<CommandOutput> {
    let result = command.output().ok()?;
    let mut output = String::from_utf8_lossy(&result.stdout).into_owned();
    if include_stderr {
        output.push_str(&String::from_utf8_lossy(&result.stderr));
    }
    Some(CommandOutput {
        output,
        exit_code: result.status.code(),
    })
}

/// `RunHostScript`: runs the script with `args`. It refuses to run as root. If
/// the uid can't be read, the script is not run either, since the uid check
/// can't be made.
fn run_host_script(args: &[String]) -> bool {
    // As long as the binary is run from the PATH, don't do it as root.
    if current_uid().is_none_or(|uid| uid == 0) {
        // The C++ logs "Refusing to run script as root."
        return false;
    }
    let Some(script_path) = get_script_path() else {
        // The C++ logs "GetScriptPath() failed."
        return false;
    };
    let mut command = Command::new(script_path);
    command.args(args);
    match get_app_output(&mut command, true) {
        // `GetAppOutputAndError` succeeds only with exit code 0. The C++ logs
        // the output either way.
        Some(CommandOutput {
            exit_code: Some(0), ..
        }) => true,
        _ => false,
    }
}

/// `GetConfigPath`: the `--host-config` value, or the file named after the host
/// hash in the config directory.
pub fn get_config_path(host_config_switch: Option<&Path>, host_hash: &str) -> PathBuf {
    if let Some(path) = host_config_switch {
        return path.to_path_buf();
    }
    get_config_dir().join(format!("{host_hash}.json"))
}

/// The value of `kHostIdConfigPath` or the other string keys of a config.
fn find_str<'a>(dict: &'a Dict, key: &str) -> Option<&'a str> {
    dict.get(key).and_then(Value::as_str)
}

/// `base::DictValue::Merge`: copies the entries of `source` into `target`. A
/// dictionary value that exists in both is merged recursively.
fn merge_dict(target: &mut Dict, source: Dict) {
    for (key, value) in source {
        match (target.get_mut(&key), value) {
            (Some(Value::Dict(existing)), Value::Dict(incoming)) => {
                merge_dict(existing, incoming);
            }
            (_, value) => {
                target.insert(key, value);
            }
        }
    }
}

/// `DaemonControllerDelegateLinuxSingleProcess`.
pub struct DaemonControllerDelegateLinuxSingleProcess {
    host_config_switch: Option<PathBuf>,
    host_hash: String,
}

impl DaemonControllerDelegateLinuxSingleProcess {
    /// The constructor. `host_config_switch` is the value of `--host-config`,
    /// and `host_hash` is `GetHostHash()`.
    pub fn new(host_config_switch: Option<PathBuf>, host_hash: String) -> Self {
        Self {
            host_config_switch,
            host_hash,
        }
    }

    /// `GetConfigPath`, for this delegate.
    pub fn config_path(&self) -> PathBuf {
        get_config_path(self.host_config_switch.as_deref(), &self.host_hash)
    }

    /// `set_start_host_after_setup`: if true (the default), `set_config_and_start`
    /// also starts the host. That step needs root, and so an interactive way
    /// of elevating privileges. If false, it only writes the config.
    pub fn set_start_host_after_setup(start_host: bool) {
        START_HOST_AFTER_SETUP.with(|flag| flag.set(start_host));
    }
}

/// `HostConfigFromJsonFile`, with the keys that `GetConfig` copies.
fn read_config(path: &Path) -> Option<Dict> {
    host_config_from_json_file(path)
}

impl Delegate for DaemonControllerDelegateLinuxSingleProcess {
    /// `GetState`: asks the script for the status.
    fn get_state(&mut self) -> State {
        let Some(script_path) = get_script_path() else {
            // The C++ logs "GetScriptPath() failed."
            return State::Unknown;
        };
        let config = self.config_path();
        let config_arg = format!("--config={}", config.display());
        let mut command = Command::new(script_path);
        command.arg("--get-status").arg(&config_arg);
        let result = match get_app_output(&mut command, false) {
            Some(result) if result.exit_code == Some(0) => result,
            // The C++ logs the failed command and its exit code.
            _ => return State::Unknown,
        };
        match trim_ascii_whitespace(&result.output) {
            "STARTED" => State::Started,
            "STOPPED" => State::Stopped,
            // Chrome Remote Desktop is not supported on this Linux distribution.
            "NOT_IMPLEMENTED" => State::NotImplemented,
            // The C++ logs the unknown status string.
            _ => State::Unknown,
        }
    }

    /// `GetConfig`: the host id and the service account of the config.
    fn get_config(&mut self) -> Option<Dict> {
        let host_config = read_config(&self.config_path())?;
        let mut result = Dict::new();
        if let Some(value) = find_str(&host_config, HOST_ID_CONFIG_PATH) {
            result.insert(
                HOST_ID_CONFIG_PATH.to_string(),
                Value::String(value.to_string()),
            );
        }
        if let Some(value) = find_str(&host_config, SERVICE_ACCOUNT_CONFIG_PATH) {
            // Set both keys for compatibility purposes.
            result.insert(
                SERVICE_ACCOUNT_CONFIG_PATH.to_string(),
                Value::String(value.to_string()),
            );
            result.insert(
                DEPRECATED_XMPP_LOGIN_CONFIG_PATH.to_string(),
                Value::String(value.to_string()),
            );
        }
        Some(result)
    }

    /// `CheckPermission`: always allowed on this delegate.
    fn check_permission(&mut self, _it2me: bool, callback: BoolCallback) {
        callback(true);
    }

    /// `SetConfigAndStart`: writes `config` and, if enabled, starts the host.
    fn set_config_and_start(&mut self, config: Dict, _consent: bool, done: CompletionCallback) {
        let config_path = self.config_path();
        // Ensure the configuration directory exists.
        if let Some(config_dir) = config_path.parent() {
            if !config_dir.is_dir() && fs::create_dir_all(config_dir).is_err() {
                // The C++ logs the error with base::File::ErrorToString.
                done(AsyncResult::Failed);
                return;
            }
        }
        // Write config.
        if !host_config_to_json_file(&config, &config_path) {
            done(AsyncResult::Failed);
            return;
        }
        if START_HOST_AFTER_SETUP.with(Cell::get) {
            // Finally start the host. If that fails, e.g. because there is no
            // policy kit agent running, the user is not told what to do.
            let args = vec!["--enable-and-start".to_string()];
            if !run_host_script(&args) {
                done(AsyncResult::Failed);
                return;
            }
        }
        done(AsyncResult::Ok);
    }

    /// `UpdateConfig`: merges `config` into the file and reloads the host.
    fn update_config(&mut self, config: Dict, done: CompletionCallback) {
        let config_path = self.config_path();
        let Some(mut new_config) = read_config(&config_path) else {
            // The C++ logs "Failed to read existing config file."
            done(AsyncResult::Failed);
            return;
        };
        merge_dict(&mut new_config, config);
        if !host_config_to_json_file(&new_config, &config_path) {
            done(AsyncResult::Failed);
            return;
        }
        let args = vec![
            "--reload".to_string(),
            format!("--config={}", config_path.display()),
        ];
        let result = if run_host_script(&args) {
            AsyncResult::Ok
        } else {
            AsyncResult::Failed
        };
        done(result);
    }

    /// `Stop`: stops the host.
    fn stop(&mut self, done: CompletionCallback) {
        let args = vec![
            "--stop".to_string(),
            format!("--config={}", self.config_path().display()),
        ];
        let result = if run_host_script(&args) {
            AsyncResult::Ok
        } else {
            AsyncResult::Failed
        };
        done(result);
    }

    /// `GetUsageStatsConsent`: crash dump collection is not implemented on
    /// Linux, so it is not supported and not allowed.
    fn get_usage_stats_consent(&mut self) -> UsageStatsConsent {
        UsageStatsConsent {
            supported: false,
            allowed: false,
            set_by_policy: false,
        }
    }

    fn is_privileged(&self) -> bool {
        true
    }

    fn is_multi_process(&self) -> bool {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn explicit_config_switch_wins() {
        let path = get_config_path(Some(Path::new("/tmp/x.json")), "host#abc");
        assert_eq!(path, PathBuf::from("/tmp/x.json"));
    }

    #[test]
    fn config_path_is_named_after_the_host_hash() {
        let path = get_config_path(None, "host#abc");
        assert_eq!(
            path.file_name().and_then(|n| n.to_str()),
            Some("host#abc.json")
        );
    }

    #[test]
    fn merge_replaces_values_and_merges_dictionaries() {
        let mut target = Dict::new();
        target.insert("a".into(), Value::String("old".into()));
        let mut inner = Dict::new();
        inner.insert("x".into(), Value::String("1".into()));
        target.insert("d".into(), Value::Dict(inner));

        let mut source = Dict::new();
        source.insert("a".into(), Value::String("new".into()));
        let mut inner_source = Dict::new();
        inner_source.insert("y".into(), Value::String("2".into()));
        source.insert("d".into(), Value::Dict(inner_source));

        merge_dict(&mut target, source);
        assert_eq!(target.get("a").and_then(Value::as_str), Some("new"));
        let merged = target.get("d").and_then(Value::as_dict).expect("dict");
        assert_eq!(merged.len(), 2);
        assert_eq!(merged.get("x").and_then(Value::as_str), Some("1"));
        assert_eq!(merged.get("y").and_then(Value::as_str), Some("2"));
    }

    #[test]
    fn status_is_trimmed_like_trim_whitespace_ascii() {
        assert_eq!(trim_ascii_whitespace("\x0bSTARTED\r\n"), "STARTED");
        assert_eq!(trim_ascii_whitespace(" \t\x0c"), "");
        // Other whitespace is not trimmed.
        assert_eq!(trim_ascii_whitespace("\u{a0}STARTED"), "\u{a0}STARTED");
    }

    #[test]
    fn usage_stats_consent_is_not_supported() {
        let mut delegate =
            DaemonControllerDelegateLinuxSingleProcess::new(None, "host#x".to_string());
        let consent = delegate.get_usage_stats_consent();
        assert!(!consent.supported && !consent.allowed && !consent.set_by_policy);
        assert!(delegate.is_privileged());
        assert!(!delegate.is_multi_process());
    }

    #[test]
    fn start_host_flag_is_per_thread() {
        DaemonControllerDelegateLinuxSingleProcess::set_start_host_after_setup(false);
        assert!(!START_HOST_AFTER_SETUP.with(Cell::get));
        DaemonControllerDelegateLinuxSingleProcess::set_start_host_after_setup(true);
        assert!(START_HOST_AFTER_SETUP.with(Cell::get));
    }
}
