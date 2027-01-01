// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/enterprise/connectors/core/process_extractor.{h,cc}`.
//!
//! The C++ file reads the process table through macOS calls (`libproc`,
//! `sysctl`). Those calls are behind the [`ProcessLookup`] trait, which the
//! caller supplies. Everything else is ported as it is: the ancestry walk,
//! the `KERN_PROCARGS2` parser, the interpreter and script rules, and the
//! path scrubbing. The home directory is read from the `HOME` variable, as
//! `base::DIR_HOME` is on POSIX.

use std::collections::BTreeSet;

use net_base_s1::ip_address::IPAddress;
use net_base_s2::ip_endpoint::IPEndPoint;

/// `kMaxProcessAncestryDepth`: process nodes walked up from the start.
pub const MAX_PROCESS_ANCESTRY_DEPTH: usize = 16;

/// `kMaxProcessPathLength`: bytes kept of a sanitized path.
pub const MAX_PROCESS_PATH_LENGTH: usize = 1024;

/// `kMaxKernProcArgs2BufferSize`: largest `KERN_PROCARGS2` buffer accepted.
pub const MAX_KERN_PROC_ARGS2_BUFFER_SIZE: usize = 32 * 1024;

/// `kMaxProcessArgCount`: `argv` tokens inspected per process.
pub const MAX_PROCESS_ARG_COUNT: i32 = 128;

/// `base::ProcessId`, which is `pid_t` on POSIX.
pub type ProcessId = i32;

/// `base::kNullProcessId`.
pub const NULL_PROCESS_ID: ProcessId = 0;

/// A single resolved node in an external process's OS ancestry.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ProcessNode {
    pub process_id: ProcessId,
    pub parent_process_id: ProcessId,
    pub executable_path: String,
    pub script_path: String,
}

impl ProcessNode {
    pub fn new(
        process_id: ProcessId,
        parent_process_id: ProcessId,
        executable_path: String,
        script_path: String,
    ) -> Self {
        Self {
            process_id,
            parent_process_id,
            executable_path,
            script_path,
        }
    }
}

/// Extracted process ancestry for an external process, ordered from the
/// immediate process (index 0) up to the root ancestor (bounded to
/// `MAX_PROCESS_ANCESTRY_DEPTH`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ProcessTree {
    pub process_nodes: Vec<ProcessNode>,
    pub is_truncated: bool,
}

impl ProcessTree {
    pub fn empty(&self) -> bool {
        self.process_nodes.is_empty()
    }
}

/// A TCP socket of a process that is connected, over IPv4 or IPv6.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TcpSocket {
    pub local_port: u16,
    pub local_address: IPAddress,
    pub foreign_address: IPAddress,
}

/// The OS calls that the C++ makes with `libproc`, `sysctl` and `base`. The
/// caller supplies them. A call that fails returns the "unknown" value of its
/// C++ counterpart.
pub trait ProcessLookup {
    /// `base::GetCurrentProcId()`.
    fn current_process_id(&self) -> ProcessId;
    /// `base::GetParentProcessId(base::GetCurrentProcessHandle())`.
    fn current_process_parent_id(&self) -> ProcessId;
    /// `base::GetParentProcessId(pid)`. Returns `NULL_PROCESS_ID` when unknown.
    fn parent_process_id(&self, pid: ProcessId) -> ProcessId;
    /// `base::GetProcessExecutablePath(pid)`. Empty when unknown.
    fn executable_path(&self, pid: ProcessId) -> String;
    /// `proc_pidinfo(pid, PROC_PIDTBSDINFO)`: the `pbi_ppid` field, if the call
    /// succeeds.
    fn bsd_parent_process_id(&self, pid: ProcessId) -> Option<ProcessId>;
    /// `proc_pidpath(pid)`, if the call succeeds.
    fn pid_path(&self, pid: ProcessId) -> Option<String>;
    /// `sysctl(KERN_PROCARGS2)` for `pid`: the bytes it wrote, if the call
    /// succeeds.
    fn kern_procargs2(&self, pid: ProcessId) -> Option<Vec<u8>>;
    /// `proc_listpids(PROC_ALL_PIDS)`. Empty when the call fails.
    fn all_pids(&self) -> Vec<ProcessId>;
    /// The TCP sockets of `pid` that are in the established state and have an
    /// IPv4 or IPv6 address. The C++ skips other sockets, and so does the
    /// caller of this trait.
    fn established_tcp_sockets(&self, pid: ProcessId) -> Vec<TcpSocket>;
}

/// `ProcessInfoProvider`: the unsanitized process metadata of a pid.
pub type ProcessInfoProvider<'a> = &'a dyn Fn(ProcessId) -> Option<RawProcessInfo>;

/// Unsanitized process metadata returned by an OS lookup or test provider.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RawProcessInfo {
    pub parent_process_id: ProcessId,
    pub executable_path: String,
    pub argv: Vec<String>,
}

impl RawProcessInfo {
    pub fn new(parent_process_id: ProcessId, executable_path: String, argv: Vec<String>) -> Self {
        Self {
            parent_process_id,
            executable_path,
            argv,
        }
    }
}

/// Parsed output of a macOS sysctl `KERN_PROCARGS2` buffer.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ParsedKernProcArgs2 {
    pub executable_path: String,
    pub argv: Vec<String>,
}

/// Extracts the process ancestry starting from `start_pid` up to
/// `MAX_PROCESS_ANCESTRY_DEPTH` nodes.
pub fn extract_process_tree_from_pid(start_pid: ProcessId, os: &dyn ProcessLookup) -> ProcessTree {
    if !internal::is_valid_user_process_id(start_pid) {
        return ProcessTree::default();
    }
    internal::extract_process_tree_with_provider(start_pid, &|pid| query_os_process_info(pid, os))
}

/// Extracts the process ancestry for a pipe-based remote debugging client,
/// starting from the browser's parent process.
pub fn extract_process_tree_for_pipe(os: &dyn ProcessLookup) -> ProcessTree {
    extract_process_tree_from_pid(os.current_process_parent_id(), os)
}

/// Extracts the process ancestry for a WebSocket remote debugging client
/// connected from `peer_endpoint`.
pub fn extract_process_tree_for_web_socket(
    peer_endpoint: &IPEndPoint,
    os: &dyn ProcessLookup,
) -> ProcessTree {
    let peer_pid = internal::resolve_web_socket_peer_pid(peer_endpoint, os);
    if !internal::is_valid_user_process_id(peer_pid) {
        return ProcessTree::default();
    }
    extract_process_tree_from_pid(peer_pid, os)
}

/// `enterprise_connectors::internal`.
pub mod internal {
    use super::*;

    /// The home directory that `base::DIR_HOME` gives. `None` when it cannot be
    /// resolved. Tests override it with [`HomeOverride`].
    pub(super) fn home_dir() -> Option<String> {
        #[cfg(test)]
        if let Some(dir) = test_home::current() {
            return dir;
        }
        std::env::var("HOME").ok().filter(|home| !home.is_empty())
    }

    /// Sanitizes a raw process or script path for telemetry reporting. See the
    /// C++ header for the rules. Returns an empty string when the path fails
    /// closed.
    pub fn sanitize_process_path(raw_path: &str) -> String {
        if raw_path.is_empty() {
            return String::new();
        }
        truncate_path_from_front_utf8(
            scrub_home_and_user_components(raw_path),
            MAX_PROCESS_PATH_LENGTH,
        )
    }

    /// Sanitizes both `executable_path` and `script_path` on `node`.
    pub fn sanitize_process_node_paths(node: &mut ProcessNode) {
        if !node.executable_path.is_empty() {
            node.executable_path = sanitize_process_path(&node.executable_path);
        }
        if !node.script_path.is_empty() {
            node.script_path = sanitize_process_path(&node.script_path);
        }
    }

    /// Returns true if `executable_path` resolves to an allowlisted interpreter
    /// binary family.
    pub fn is_allowlisted_interpreter(executable_path: &str) -> bool {
        is_allowlisted_interpreter_name(&normalize_interpreter_name(executable_path))
    }

    /// Extracts and sanitizes the script file argument from `argv` when
    /// `executable_path` is an allowlisted interpreter.
    pub fn extract_interpreter_script(executable_path: &str, argv: &[String]) -> String {
        if argv.len() <= 1 {
            return String::new();
        }
        let interp_name = normalize_interpreter_name(executable_path);
        if !is_allowlisted_interpreter_name(&interp_name) {
            return String::new();
        }
        for (i, arg) in argv.iter().enumerate().skip(1) {
            if arg == "--" {
                return match argv.get(i + 1) {
                    Some(next) if looks_like_script_target(next) => sanitize_process_path(next),
                    _ => String::new(),
                };
            }
            if is_inline_execution_flag(arg, &interp_name) {
                return String::new();
            }
            if looks_like_script_target(arg) {
                return sanitize_process_path(arg);
            }
        }
        String::new()
    }

    /// Defensively parses a macOS sysctl `KERN_PROCARGS2` buffer: `[int argc]`,
    /// the null-terminated `exec_path`, null padding, then null-terminated
    /// `argv` strings. Rejects buffers larger than
    /// `MAX_KERN_PROC_ARGS2_BUFFER_SIZE`, non-positive `argc`, and an empty or
    /// unterminated `exec_path`. An `argv` string that is not valid UTF-8 makes
    /// the whole buffer unparseable, because paths are kept as `String`.
    pub fn parse_kern_proc_args2_buffer(buffer: &[u8]) -> Option<ParsedKernProcArgs2> {
        if buffer.len() < std::mem::size_of::<i32>()
            || buffer.len() > MAX_KERN_PROC_ARGS2_BUFFER_SIZE
        {
            return None;
        }
        let argc_bytes: [u8; 4] = buffer.get(..4)?.try_into().ok()?;
        let argc = i32::from_ne_bytes(argc_bytes);
        if argc <= 0 {
            return None;
        }
        let argc = argc.min(MAX_PROCESS_ARG_COUNT);

        let payload = buffer.get(4..)?;
        let exec_end = payload.iter().position(|&b| b == 0)?;
        if exec_end == 0 {
            return None;
        }
        let executable_path = std::str::from_utf8(payload.get(..exec_end)?)
            .ok()?
            .to_owned();
        let mut result = ParsedKernProcArgs2 {
            executable_path,
            argv: Vec::new(),
        };

        let view = payload.get(exec_end..)?;
        let args_start = match view.iter().position(|&b| b != 0) {
            Some(start) => start,
            None => return Some(result),
        };
        let mut view = view.get(args_start..)?;
        for _ in 0..argc {
            if view.is_empty() {
                break;
            }
            let Some(arg_end) = view.iter().position(|&b| b == 0) else {
                break;
            };
            let arg = std::str::from_utf8(view.get(..arg_end)?).ok()?;
            result.argv.push(arg.to_owned());
            view = view.get(arg_end + 1..)?;
        }
        Some(result)
    }

    /// Runs the ancestry walk and path scrubber against `provider`.
    pub fn extract_process_tree_with_provider(
        start_pid: ProcessId,
        provider: ProcessInfoProvider<'_>,
    ) -> ProcessTree {
        let mut tree = ProcessTree::default();
        if !is_valid_user_process_id(start_pid) {
            return tree;
        }

        let mut visited_pids = BTreeSet::new();
        let mut current_pid = start_pid;
        while is_valid_user_process_id(current_pid)
            && tree.process_nodes.len() < MAX_PROCESS_ANCESTRY_DEPTH
            && visited_pids.insert(current_pid)
        {
            let Some(raw) = provider(current_pid) else {
                break;
            };
            let parent_pid = raw.parent_process_id;
            let script_path = extract_interpreter_script(&raw.executable_path, &raw.argv);
            let mut node =
                ProcessNode::new(current_pid, parent_pid, raw.executable_path, script_path);
            sanitize_process_node_paths(&mut node);
            tree.process_nodes.push(node);

            if !is_valid_user_process_id(parent_pid)
                || parent_pid == current_pid
                || visited_pids.contains(&parent_pid)
            {
                break;
            }
            if tree.process_nodes.len() >= MAX_PROCESS_ANCESTRY_DEPTH {
                tree.is_truncated = true;
                break;
            }
            current_pid = parent_pid;
        }
        tree
    }

    /// Resolves the local process ID that owns the client TCP socket connected
    /// from `peer_endpoint`. Returns `NULL_PROCESS_ID` when the endpoint is
    /// invalid, not loopback, or cannot be resolved.
    pub fn resolve_web_socket_peer_pid(
        peer_endpoint: &IPEndPoint,
        os: &dyn ProcessLookup,
    ) -> ProcessId {
        let peer_port = peer_endpoint.port();
        if peer_port == 0 || !peer_endpoint.address().is_loopback() {
            return NULL_PROCESS_ID;
        }

        let self_pid = os.current_process_id();
        for candidate_pid in os.all_pids() {
            if candidate_pid <= 1 || candidate_pid == self_pid {
                continue;
            }
            for socket in os.established_tcp_sockets(candidate_pid) {
                if socket.local_port != peer_port {
                    continue;
                }
                if socket.local_address == *peer_endpoint.address()
                    && socket.foreign_address.is_loopback()
                {
                    return candidate_pid;
                }
            }
        }
        NULL_PROCESS_ID
    }

    /// `IsValidUserProcessId`: PID 0 is the kernel scheduler and PID 1 is
    /// init or launchd.
    pub fn is_valid_user_process_id(pid: ProcessId) -> bool {
        pid > 1
    }
}

/// `IsValidUserProcessId`, for use in this module.
use internal::is_valid_user_process_id;

/// Replaces every path component that matches the home directory's user name
/// with `<USER>`. Fails closed (empty string) when the home directory cannot
/// be resolved or has no parent.
fn scrub_home_and_user_components(raw_path: &str) -> String {
    let Some(home) = internal::home_dir() else {
        return String::new();
    };
    let home = strip_trailing_separators(&home);
    if home == dir_name(home) {
        return String::new();
    }
    let username = base_name(home);
    if username.is_empty()
        || username.eq_ignore_ascii_case("Shared")
        || username.eq_ignore_ascii_case("Guest")
    {
        return raw_path.to_owned();
    }

    let file_path = strip_trailing_separators(raw_path);
    let mut components = get_components(file_path);
    if components.is_empty() {
        return String::new();
    }
    let mut replaced = false;
    for component in components.iter_mut() {
        if component == username {
            *component = "<USER>".to_owned();
            replaced = true;
        }
    }
    if !replaced {
        return raw_path.to_owned();
    }

    // `base::FilePath::Append` of the remaining components, skipping ".".
    let mut sanitized = String::new();
    for (i, component) in components.iter().enumerate() {
        if i > 0 && component == "." {
            continue;
        }
        if i > 0 && !sanitized.ends_with('/') {
            sanitized.push('/');
        }
        sanitized.push_str(component);
    }
    sanitized
}

/// Keeps the last `max_bytes` bytes of `path`, starting on a UTF-8 character
/// boundary.
fn truncate_path_from_front_utf8(path: String, max_bytes: usize) -> String {
    if path.len() <= max_bytes {
        return path;
    }
    let bytes = path.as_bytes();
    let mut start = bytes.len() - max_bytes;
    // Skip UTF-8 continuation bytes (10xxxxxx) so the suffix starts on a
    // character boundary.
    while bytes.get(start).is_some_and(|&b| (b & 0xC0) == 0x80) {
        start += 1;
    }
    path.get(start..).unwrap_or("").to_owned()
}

/// The lower-case base name of the executable without `.exe` and without a
/// trailing version, such as `python3.12` -> `python`.
fn normalize_interpreter_name(executable_path: &str) -> String {
    let mut base = base_name(strip_trailing_separators(executable_path)).to_owned();
    if final_extension(&base).eq_ignore_ascii_case(".exe") {
        base = remove_final_extension(&base).to_owned();
    }
    let lower = base.to_ascii_lowercase();
    lower
        .trim_end_matches(|c| "0123456789._-".contains(c))
        .to_owned()
}

fn is_allowlisted_interpreter_name(interp_name: &str) -> bool {
    matches!(
        interp_name,
        "bash" | "bun" | "deno" | "node" | "nodejs" | "perl" | "python" | "ruby" | "sh" | "zsh"
    )
}

fn is_inline_execution_flag(arg: &str, interp_name: &str) -> bool {
    if matches!(interp_name, "bash" | "sh" | "zsh") {
        return arg == "-"
            || (arg.starts_with('-') && !arg.starts_with("--") && arg.contains(['c', 's']));
    }
    if matches!(
        arg,
        "-" | "--eval"
            | "--interactive"
            | "--module"
            | "--print"
            | "-i"
            | "-m"
            | "-p"
            | "eval"
            | "repl"
    ) {
        return true;
    }
    ["-c", "-e", "-E", "--eval=", "-p=", "--print="]
        .iter()
        .any(|prefix| arg.starts_with(prefix))
}

fn looks_like_script_target(arg: &str) -> bool {
    if arg.is_empty()
        || arg.starts_with('-')
        || arg.starts_with('~')
        || arg.contains([
            ' ', '\t', '\r', '\n', '(', ')', ';', '{', '}', '?', '#', '=',
        ])
        || arg.contains("://")
    {
        return false;
    }
    if get_components(arg)
        .iter()
        .any(|component| component == "..")
    {
        return false;
    }
    let final_ext = final_extension(base_name(arg)).to_ascii_lowercase();
    matches!(
        final_ext.as_str(),
        ".bash"
            | ".cjs"
            | ".cts"
            | ".js"
            | ".jsx"
            | ".mjs"
            | ".mts"
            | ".pl"
            | ".pm"
            | ".py"
            | ".pyc"
            | ".pyw"
            | ".rb"
            | ".sh"
            | ".ts"
            | ".tsx"
            | ".zsh"
    )
}

/// Reads the process metadata of `pid` through `os`, as the C++ does on macOS.
fn query_os_process_info(pid: ProcessId, os: &dyn ProcessLookup) -> Option<RawProcessInfo> {
    if !is_valid_user_process_id(pid) {
        return None;
    }

    let mut info = RawProcessInfo {
        parent_process_id: os.parent_process_id(pid),
        executable_path: os.executable_path(pid),
        argv: Vec::new(),
    };

    if info.parent_process_id <= 0 {
        if let Some(ppid) = os.bsd_parent_process_id(pid) {
            info.parent_process_id = ppid;
        }
    }
    if info.executable_path.is_empty() {
        if let Some(path) = os.pid_path(pid) {
            if !path.is_empty() {
                info.executable_path = path;
            }
        }
    }

    if let Some(buffer) = os.kern_procargs2(pid) {
        if !buffer.is_empty() && buffer.len() <= MAX_KERN_PROC_ARGS2_BUFFER_SIZE {
            if let Some(parsed) = internal::parse_kern_proc_args2_buffer(&buffer) {
                if info.executable_path.is_empty() && !parsed.executable_path.is_empty() {
                    info.executable_path = parsed.executable_path;
                }
                info.argv = parsed.argv;
            }
        }
    }

    if info.parent_process_id < 0 {
        info.parent_process_id = NULL_PROCESS_ID;
    }
    if !is_valid_user_process_id(info.parent_process_id)
        && info.executable_path.is_empty()
        && info.argv.is_empty()
    {
        return None;
    }
    Some(info)
}

/// `base::FilePath::StripTrailingSeparators`. The root stays `/`.
fn strip_trailing_separators(path: &str) -> &str {
    let stripped = path.trim_end_matches('/');
    if stripped.is_empty() && !path.is_empty() {
        "/"
    } else {
        stripped
    }
}

/// `base::FilePath::DirName`.
fn dir_name(path: &str) -> String {
    let path = strip_trailing_separators(path);
    match path.rfind('/') {
        None => ".".to_owned(),
        Some(0) => "/".to_owned(),
        Some(index) => strip_trailing_separators(path.get(..index).unwrap_or("")).to_owned(),
    }
}

/// `base::FilePath::BaseName`.
fn base_name(path: &str) -> &str {
    let path = strip_trailing_separators(path);
    if path == "/" {
        return "/";
    }
    match path.rfind('/') {
        None => path,
        Some(index) => path.get(index + 1..).unwrap_or(""),
    }
}

/// `base::FilePath::GetComponents`: the non-empty components, with the root
/// as `/` for an absolute path.
fn get_components(path: &str) -> Vec<String> {
    let mut components = Vec::new();
    if path.starts_with('/') {
        components.push("/".to_owned());
    }
    for part in path.split('/') {
        if !part.is_empty() {
            components.push(part.to_owned());
        }
    }
    components
}

/// `base::FilePath::FinalExtension` of a base name, including the dot. A
/// leading dot does count, as in the C++: `.py` has the extension `.py`.
fn final_extension(base: &str) -> &str {
    if base == "." || base == ".." {
        return "";
    }
    match base.rfind('.') {
        Some(index) => base.get(index..).unwrap_or(""),
        None => "",
    }
}

/// `base::FilePath::RemoveFinalExtension` of a base name.
fn remove_final_extension(base: &str) -> &str {
    let extension = final_extension(base);
    base.get(..base.len() - extension.len()).unwrap_or(base)
}

#[cfg(test)]
mod test_home {
    use std::cell::RefCell;

    thread_local! {
        static HOME: RefCell<Option<Option<String>>> = const { RefCell::new(None) };
    }

    /// The overridden home directory: `Some(None)` when it is set to
    /// "cannot be resolved".
    pub(super) fn current() -> Option<Option<String>> {
        HOME.with(|home| home.borrow().clone())
    }

    pub(super) fn replace(value: Option<Option<String>>) -> Option<Option<String>> {
        HOME.with(|home| home.replace(value))
    }
}

/// Sets the home directory of the current thread for a test, as
/// `base::ScopedPathOverride(base::DIR_HOME, ...)` does. It is restored when the
/// value is dropped.
#[cfg(test)]
pub(crate) struct HomeOverride {
    previous: Option<Option<String>>,
}

#[cfg(test)]
impl HomeOverride {
    /// Sets the home directory to `dir`.
    pub(crate) fn set(dir: &str) -> Self {
        Self {
            previous: test_home::replace(Some(Some(dir.to_owned()))),
        }
    }

    /// Makes the home directory unresolvable.
    pub(crate) fn unresolvable() -> Self {
        Self {
            previous: test_home::replace(Some(None)),
        }
    }
}

#[cfg(test)]
impl Drop for HomeOverride {
    fn drop(&mut self) {
        test_home::replace(self.previous.take());
    }
}

#[cfg(test)]
#[path = "process_extractor_tests.rs"]
mod tests;
