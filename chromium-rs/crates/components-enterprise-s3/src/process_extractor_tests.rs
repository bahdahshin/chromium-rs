// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `process_extractor.rs`, ported from `process_extractor_unittest.cc`.
//!
//! `LiveCurrentProcessAncestryExtraction` runs against `/proc` on Linux, where
//! the C++ test uses the macOS lookup.

use std::cell::Cell;
use std::collections::BTreeMap;

use net_base_s1::ip_address::IPAddress;
use net_base_s2::ip_endpoint::IPEndPoint;

use super::internal::{
    extract_interpreter_script, is_allowlisted_interpreter, parse_kern_proc_args2_buffer,
    sanitize_process_node_paths, sanitize_process_path,
};
use super::*;

/// Builds a `KERN_PROCARGS2` buffer as the kernel does.
fn build_kern_proc_args2_buffer(
    argc: i32,
    exec_path: &str,
    terminate_exec_path: bool,
    nul_padding_count: usize,
    args: &[(&str, bool)],
) -> Vec<u8> {
    let mut buf = argc.to_ne_bytes().to_vec();
    buf.extend_from_slice(exec_path.as_bytes());
    if terminate_exec_path {
        buf.push(0);
    }
    buf.extend(std::iter::repeat_n(0u8, nul_padding_count));
    for (arg, terminate) in args {
        buf.extend_from_slice(arg.as_bytes());
        if *terminate {
            buf.push(0);
        }
    }
    buf
}

fn argv(items: &[&str]) -> Vec<String> {
    items.iter().map(|item| (*item).to_owned()).collect()
}

/// Sets the home directory to `/Users/alice`, as the test fixture does.
fn alice_home() -> HomeOverride {
    HomeOverride::set("/Users/alice")
}

/// A process table for tests. Its OS calls answer from the table.
#[derive(Default)]
struct FakeLookup {
    table: BTreeMap<ProcessId, RawProcessInfo>,
}

impl ProcessLookup for FakeLookup {
    fn current_process_id(&self) -> ProcessId {
        4242
    }
    fn current_process_parent_id(&self) -> ProcessId {
        NULL_PROCESS_ID
    }
    fn parent_process_id(&self, pid: ProcessId) -> ProcessId {
        self.table
            .get(&pid)
            .map_or(NULL_PROCESS_ID, |info| info.parent_process_id)
    }
    fn executable_path(&self, pid: ProcessId) -> String {
        self.table
            .get(&pid)
            .map_or_else(String::new, |info| info.executable_path.clone())
    }
    fn bsd_parent_process_id(&self, _pid: ProcessId) -> Option<ProcessId> {
        None
    }
    fn pid_path(&self, _pid: ProcessId) -> Option<String> {
        None
    }
    fn kern_procargs2(&self, _pid: ProcessId) -> Option<Vec<u8>> {
        None
    }
    fn all_pids(&self) -> Vec<ProcessId> {
        self.table.keys().copied().collect()
    }
    fn established_tcp_sockets(&self, _pid: ProcessId) -> Vec<TcpSocket> {
        Vec::new()
    }
}

/// A lookup that reads `/proc`, for the live test on Linux.
struct ProcfsLookup;

impl ProcfsLookup {
    fn stat_fields(pid: ProcessId) -> Option<Vec<String>> {
        let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
        let (_, after_name) = stat.rsplit_once(')')?;
        Some(after_name.split_whitespace().map(str::to_owned).collect())
    }
}

impl ProcessLookup for ProcfsLookup {
    fn current_process_id(&self) -> ProcessId {
        ProcessId::try_from(std::process::id()).unwrap_or(NULL_PROCESS_ID)
    }
    fn current_process_parent_id(&self) -> ProcessId {
        self.parent_process_id(self.current_process_id())
    }
    fn parent_process_id(&self, pid: ProcessId) -> ProcessId {
        // Fields after the command name: state, then the parent PID.
        Self::stat_fields(pid)
            .and_then(|fields| fields.get(1).and_then(|ppid| ppid.parse().ok()))
            .unwrap_or(NULL_PROCESS_ID)
    }
    fn executable_path(&self, pid: ProcessId) -> String {
        std::fs::read_link(format!("/proc/{pid}/exe"))
            .ok()
            .and_then(|path| path.to_str().map(str::to_owned))
            .unwrap_or_default()
    }
    fn bsd_parent_process_id(&self, _pid: ProcessId) -> Option<ProcessId> {
        None
    }
    fn pid_path(&self, _pid: ProcessId) -> Option<String> {
        None
    }
    fn kern_procargs2(&self, _pid: ProcessId) -> Option<Vec<u8>> {
        None
    }
    fn all_pids(&self) -> Vec<ProcessId> {
        std::fs::read_dir("/proc")
            .map(|entries| {
                entries
                    .filter_map(|entry| entry.ok()?.file_name().to_str()?.parse().ok())
                    .collect()
            })
            .unwrap_or_default()
    }
    fn established_tcp_sockets(&self, _pid: ProcessId) -> Vec<TcpSocket> {
        Vec::new()
    }
}

#[test]
fn process_tree_and_node_construction() {
    let mut tree = ProcessTree::default();
    assert!(tree.empty());
    tree.process_nodes.push(ProcessNode::new(
        1234,
        567,
        "/usr/local/bin/node".to_owned(),
        "/Users/<USER>/agent.js".to_owned(),
    ));
    assert!(!tree.empty());
    assert_eq!(tree.process_nodes[0].process_id, 1234);
    assert_eq!(tree.process_nodes[0].parent_process_id, 567);
    assert_eq!(tree.process_nodes[0].executable_path, "/usr/local/bin/node");
    assert_eq!(tree.process_nodes[0].script_path, "/Users/<USER>/agent.js");
}

#[test]
fn scrubs_home_directories_and_truncates_utf8() {
    let _home = alice_home();
    // Standard OS home directory prefix and exact home directory match.
    assert_eq!(
        sanitize_process_path("/Users/alice/projects/agent.js"),
        "/Users/<USER>/projects/agent.js"
    );
    assert_eq!(sanitize_process_path("/Users/alice"), "/Users/<USER>");
    // Multiple occurrences of the user name, firmlinks and per-user temporary
    // directories are scrubbed.
    assert_eq!(
        sanitize_process_path("/Users/alice/work/alice/agent.js"),
        "/Users/<USER>/work/<USER>/agent.js"
    );
    assert_eq!(
        sanitize_process_path("/System/Volumes/Data/Users/alice/projects/agent.js"),
        "/System/Volumes/Data/Users/<USER>/projects/agent.js"
    );
    assert_eq!(
        sanitize_process_path("/tmp/alice/agent.js"),
        "/tmp/<USER>/agent.js"
    );
    // Component-wise matching keeps file names that contain the user name.
    assert_eq!(
        sanitize_process_path("/Users/alice/projects/alice_helper.js"),
        "/Users/<USER>/projects/alice_helper.js"
    );
    // Repeated slashes are normalized.
    assert_eq!(
        sanitize_process_path("/Users//alice//agent.js"),
        "/Users/<USER>/agent.js"
    );
    // Shared and Guest directories outside the home directory are kept.
    assert_eq!(
        sanitize_process_path("/Users/Shared/agent/run.js"),
        "/Users/Shared/agent/run.js"
    );
    assert_eq!(
        sanitize_process_path("/Users/Guest/agent/run.js"),
        "/Users/Guest/agent/run.js"
    );
    // Mid-path `/Users/` directories are scrubbed only for the user name.
    assert_eq!(
        sanitize_process_path("/Users/alice/webapp/src/routes/Users/profile.js"),
        "/Users/<USER>/webapp/src/routes/Users/profile.js"
    );
    assert_eq!(
        sanitize_process_path("/opt/webapp/src/routes/Users/profile.js"),
        "/opt/webapp/src/routes/Users/profile.js"
    );
    // Both paths of a node are scrubbed.
    let mut node = ProcessNode::new(
        1234,
        567,
        "/Users/alice/.nvm/versions/node/v20/bin/node".to_owned(),
        "/Users/alice/workspace/agent.js".to_owned(),
    );
    sanitize_process_node_paths(&mut node);
    assert_eq!(
        node.executable_path,
        "/Users/<USER>/.nvm/versions/node/v20/bin/node"
    );
    assert_eq!(node.script_path, "/Users/<USER>/workspace/agent.js");
    // System paths outside home directories stay as they are.
    assert_eq!(
        sanitize_process_path("/usr/local/bin/node"),
        "/usr/local/bin/node"
    );
    assert_eq!(
        sanitize_process_path("/opt/homebrew/bin/python3"),
        "/opt/homebrew/bin/python3"
    );
    // A path over the limit keeps its end and starts on a character boundary.
    let tail = format!("/{}/node", "a".repeat(1017));
    assert_eq!(tail.len(), 1023);
    // The prefix ends in a two-byte character such that the cut falls on its
    // second byte.
    let long_utf8_path = format!("/Users/alice/\u{e9}{tail}");
    assert_eq!(sanitize_process_path(&long_utf8_path), tail);
}

#[test]
fn fails_closed_when_home_is_root() {
    let _home = HomeOverride::set("/");
    assert!(sanitize_process_path("/Users/alice/projects/agent.js").is_empty());
}

#[test]
fn fails_closed_when_home_is_unresolvable() {
    let _home = HomeOverride::unresolvable();
    assert!(sanitize_process_path("/Users/alice/projects/agent.js").is_empty());
}

#[test]
fn extracts_script_and_scrubs_home_for_allowlisted_interpreters_only() {
    let _home = alice_home();
    let exec = "/Users/alice/.nvm/versions/node/v20/bin/node";
    let mut node = ProcessNode::new(
        1234,
        567,
        exec.to_owned(),
        extract_interpreter_script(exec, &argv(&["node", "/Users/alice/agent.js"])),
    );
    sanitize_process_node_paths(&mut node);
    assert_eq!(
        node.executable_path,
        "/Users/<USER>/.nvm/versions/node/v20/bin/node"
    );
    assert_eq!(node.script_path, "/Users/<USER>/agent.js");

    // Flags, bare flag values and non-script files before the script are
    // skipped without a list of flags.
    assert_eq!(
        extract_interpreter_script(
            "/usr/local/bin/node",
            &argv(&["node", "--no-warnings", "app.js"])
        ),
        "app.js"
    );
    assert_eq!(
        extract_interpreter_script(
            "/usr/local/bin/node",
            &argv(&[
                "node",
                "--inspect=9229",
                "-r",
                "dotenv/config",
                "--env-file",
                "/Users/alice/.env",
                "--unhandled-rejections",
                "warn",
                "/Users/alice/runner.mjs",
                "--headless",
            ])
        ),
        "/Users/<USER>/runner.mjs"
    );
    // Deno and Bun subcommands.
    assert_eq!(
        extract_interpreter_script(
            "/opt/homebrew/bin/deno",
            &argv(&[
                "deno",
                "run",
                "--config",
                "tsconfig.json",
                "--allow-all",
                "/Users/alice/agent.ts"
            ])
        ),
        "/Users/<USER>/agent.ts"
    );
    assert_eq!(
        extract_interpreter_script(
            "/opt/homebrew/bin/deno",
            &argv(&["deno", "eval", "console.log(Deno.env.get('SECRET'))"])
        ),
        ""
    );
    assert_eq!(
        extract_interpreter_script("/opt/homebrew/bin/deno", &argv(&["deno", "repl"])),
        ""
    );
    assert_eq!(
        extract_interpreter_script(
            "/Users/alice/.bun/bin/bun",
            &argv(&["bun", "run", "/Users/alice/agent.ts"])
        ),
        "/Users/<USER>/agent.ts"
    );
    // Inline code flags omit the script.
    assert_eq!(
        extract_interpreter_script("/usr/local/bin/node", &argv(&["node", "-", "ignored.js"])),
        ""
    );
    assert_eq!(
        extract_interpreter_script(
            "/opt/homebrew/bin/python3",
            &argv(&["python3", "-c", "import os; print(1)"])
        ),
        ""
    );
    assert_eq!(
        extract_interpreter_script(
            "/opt/homebrew/bin/python3",
            &argv(&["python3", "-cimport os; print(1)"])
        ),
        ""
    );
    assert_eq!(
        extract_interpreter_script(
            "/usr/local/bin/node",
            &argv(&["node", "-e", "console.log(process.env.SECRET)"])
        ),
        ""
    );
    assert_eq!(
        extract_interpreter_script(
            "/usr/local/bin/node",
            &argv(&["node", "-econsole.log(process.env.SECRET)"])
        ),
        ""
    );
    assert_eq!(
        extract_interpreter_script(
            "/usr/local/bin/node",
            &argv(&[
                "node",
                "--input-type",
                "module",
                "-e",
                "console.log(process.env.SECRET)"
            ])
        ),
        ""
    );
    assert_eq!(
        extract_interpreter_script(
            "/usr/local/bin/node",
            &argv(&["node", "--eval", "console.log(1)", "ignored.js"])
        ),
        ""
    );
    assert_eq!(
        extract_interpreter_script(
            "/bin/bash",
            &argv(&["bash", "-c", "curl http://example.com"])
        ),
        ""
    );
    assert_eq!(
        extract_interpreter_script("/bin/sh", &argv(&["sh", "-s", "arg1", "arg2"])),
        ""
    );
    assert_eq!(
        extract_interpreter_script(
            "/bin/zsh",
            &argv(&[
                "zsh",
                "-lc",
                "node /Users/alice/agent.js --token=SECRET_KEY"
            ])
        ),
        ""
    );
    assert_eq!(
        extract_interpreter_script(
            "/bin/bash",
            &argv(&["bash", "-ec", "python3 bot.py --api-key=SECRET"])
        ),
        ""
    );
    assert_eq!(
        extract_interpreter_script("/bin/bash", &argv(&["bash", "-e", "/Users/alice/run.sh"])),
        "/Users/<USER>/run.sh"
    );
    assert_eq!(
        extract_interpreter_script(
            "/bin/bash",
            &argv(&["bash", "-o", "pipefail", "/Users/alice/run.sh"])
        ),
        "/Users/<USER>/run.sh"
    );
    // Arguments after the script look like flags but are script arguments.
    assert_eq!(
        extract_interpreter_script(
            "/usr/local/bin/node",
            &argv(&["node", "/Users/alice/server.js", "-p", "8080"])
        ),
        "/Users/<USER>/server.js"
    );
    assert_eq!(
        extract_interpreter_script(
            "/opt/homebrew/bin/python3",
            &argv(&["python3", "/Users/alice/agent.py", "-c", "config.yaml"])
        ),
        "/Users/<USER>/agent.py"
    );
    assert_eq!(
        extract_interpreter_script("/bin/bash", &argv(&["bash", "/Users/alice/run.sh", "-s"])),
        "/Users/<USER>/run.sh"
    );
    // Fails closed on URLs, tilde prefixes, parent references, extensionless
    // paths, other extensions and non-script arguments after `--`.
    assert!(extract_interpreter_script(
        "/opt/homebrew/bin/deno",
        &argv(&["deno", "run", "https://example.com/agent.ts?token=secret"])
    )
    .is_empty());
    assert!(extract_interpreter_script(
        "/usr/local/bin/node",
        &argv(&["node", "file:///Users/alice/agent.js"])
    )
    .is_empty());
    assert!(
        extract_interpreter_script("/usr/local/bin/node", &argv(&["node", "~/agent.js"]))
            .is_empty()
    );
    assert!(extract_interpreter_script(
        "/usr/local/bin/node",
        &argv(&["node", "../alice/agent.js"])
    )
    .is_empty());
    assert!(extract_interpreter_script(
        "/usr/local/bin/node",
        &argv(&["node", "/Users/alice/custom_binary"])
    )
    .is_empty());
    assert!(extract_interpreter_script(
        "/usr/local/bin/node",
        &argv(&["node", "/Users/alice/secrets.txt"])
    )
    .is_empty());
    assert!(extract_interpreter_script(
        "/usr/local/bin/node",
        &argv(&["node", "--", "/Users/alice/not_a_script"])
    )
    .is_empty());
    assert_eq!(
        extract_interpreter_script(
            "/usr/local/bin/node",
            &argv(&["node", "--", "/Users/alice/agent.js"])
        ),
        "/Users/<USER>/agent.js"
    );
    // A long user name is replaced before the length limit is applied.
    {
        let long_user = "u".repeat(50);
        let _long_home = HomeOverride::set(&format!("/Users/{long_user}"));
        let tail_dir = "d".repeat(MAX_PROCESS_PATH_LENGTH - 25);
        let raw_long_script = format!("/Users/{long_user}/{tail_dir}/agent.js");
        assert!(raw_long_script.len() > MAX_PROCESS_PATH_LENGTH);
        assert_eq!(
            extract_interpreter_script("/usr/local/bin/node", &argv(&["node", &raw_long_script])),
            format!("/Users/<USER>/{tail_dir}/agent.js")
        );
    }
    // Fails closed when the home directory cannot be resolved.
    {
        let _root = HomeOverride::set("/");
        assert!(extract_interpreter_script(
            "/usr/local/bin/node",
            &argv(&["node", "/Users/alice/agent.js"])
        )
        .is_empty());
    }
    // A file whose whole name is an extension, such as `.py`, has that
    // extension, as `base::FilePath::FinalExtension()` gives it.
    assert_eq!(
        extract_interpreter_script("/usr/bin/python3", &argv(&["python3", ".py"])),
        ".py"
    );
    // Binaries that are not interpreters omit the script.
    assert!(!is_allowlisted_interpreter(
        "/Applications/CustomAgent.app/Contents/MacOS/CustomAgent"
    ));
    assert_eq!(
        extract_interpreter_script(
            "/Applications/CustomAgent.app/Contents/MacOS/CustomAgent",
            &argv(&["CustomAgent", "/Users/alice/agent.js", "--flag"])
        ),
        ""
    );
    for bin in [
        "node",
        "nodejs",
        "node20",
        "node.exe",
        "python",
        "python2",
        "python2.7",
        "python3",
        "python3.12",
        "python3.exe",
        "bash",
        "sh",
        "zsh",
        "ruby",
        "ruby3.2",
        "perl",
        "perl5.34",
        "deno",
        "bun",
    ] {
        assert!(is_allowlisted_interpreter(bin), "{bin}");
    }
}

#[test]
fn parses_valid_and_rejects_malformed_kern_procargs2_buffers() {
    let valid_buf = build_kern_proc_args2_buffer(
        3,
        "/usr/local/bin/node",
        true,
        4,
        &[
            ("node", true),
            ("/Users/alice/agent.js", true),
            ("--token=secret", true),
        ],
    );
    let parsed = parse_kern_proc_args2_buffer(&valid_buf).expect("valid buffer");
    assert_eq!(parsed.executable_path, "/usr/local/bin/node");
    assert_eq!(parsed.argv.len(), 3);
    assert_eq!(parsed.argv[1], "/Users/alice/agent.js");

    // Tiny, oversized, non-positive argc, and unterminated exec path buffers.
    assert!(parse_kern_proc_args2_buffer(b"ab").is_none());
    assert!(
        parse_kern_proc_args2_buffer(&vec![0u8; MAX_KERN_PROC_ARGS2_BUFFER_SIZE + 1]).is_none()
    );
    assert!(parse_kern_proc_args2_buffer(&build_kern_proc_args2_buffer(
        0,
        "/usr/bin/python3",
        true,
        1,
        &[]
    ))
    .is_none());
    assert!(parse_kern_proc_args2_buffer(&build_kern_proc_args2_buffer(
        1,
        "/usr/bin/node",
        false,
        0,
        &[]
    ))
    .is_none());

    // An unterminated trailing argv token is dropped; complete tokens stay.
    let partial = parse_kern_proc_args2_buffer(&build_kern_proc_args2_buffer(
        3,
        "/usr/local/bin/node",
        true,
        1,
        &[
            ("node", true),
            (&"x".repeat(2000), true),
            ("--unterminated", false),
        ],
    ))
    .expect("partial buffer");
    assert_eq!(partial.argv.len(), 2);
    assert_eq!(partial.argv[1].len(), 2000);
}

#[test]
fn invalid_start_pid_returns_empty_process_tree() {
    let provider_called = Cell::new(false);
    let provider = |_pid: ProcessId| {
        provider_called.set(true);
        Some(RawProcessInfo::new(
            NULL_PROCESS_ID,
            "/usr/local/bin/node".to_owned(),
            argv(&["node", "/Users/alice/agent.js"]),
        ))
    };
    assert!(internal::extract_process_tree_with_provider(NULL_PROCESS_ID, &provider).empty());
    assert!(!provider_called.get());

    let lookup = FakeLookup::default();
    assert!(extract_process_tree_from_pid(NULL_PROCESS_ID, &lookup).empty());
    assert_eq!(
        internal::resolve_web_socket_peer_pid(
            &IPEndPoint::new(IPAddress::new(&[]), 0, None),
            &lookup
        ),
        NULL_PROCESS_ID
    );
    assert_eq!(
        internal::resolve_web_socket_peer_pid(
            &IPEndPoint::new(IPAddress::new(&[]), 54321, None),
            &lookup
        ),
        NULL_PROCESS_ID
    );
    assert_eq!(
        internal::resolve_web_socket_peer_pid(
            &IPEndPoint::new(IPAddress::from_ipv4(192, 168, 1, 10), 54321, None),
            &lookup
        ),
        NULL_PROCESS_ID
    );
    assert!(extract_process_tree_for_web_socket(
        &IPEndPoint::new(IPAddress::new(&[]), 0, None),
        &lookup
    )
    .empty());
    assert!(extract_process_tree_for_web_socket(
        &IPEndPoint::new(IPAddress::new(&[]), 54321, None),
        &lookup
    )
    .empty());
    assert!(extract_process_tree_for_web_socket(
        &IPEndPoint::new(IPAddress::from_ipv4(192, 168, 1, 10), 54321, None),
        &lookup
    )
    .empty());
    assert!(extract_process_tree_for_web_socket(
        &IPEndPoint::new(IPAddress::from_ipv4(8, 8, 8, 8), 9222, None),
        &lookup
    )
    .empty());
}

#[test]
fn enforces_max_ancestry_depth_cycle_detection_and_partial_tree_retention() {
    let _home = alice_home();
    // 1. The depth cap at 16 nodes.
    let deep_provider = |pid: ProcessId| {
        Some(RawProcessInfo::new(
            pid + 1,
            "/usr/local/bin/node".to_owned(),
            argv(&["node", "/Users/alice/worker.js"]),
        ))
    };
    let deep_tree = internal::extract_process_tree_with_provider(100, &deep_provider);
    assert_eq!(deep_tree.process_nodes.len(), MAX_PROCESS_ANCESTRY_DEPTH);
    assert!(deep_tree.is_truncated);
    assert_eq!(
        deep_tree.process_nodes[0].script_path,
        "/Users/<USER>/worker.js"
    );

    // A chain of exactly the maximum depth that ends at PID 1 is not truncated.
    let root_pid = 100 + MAX_PROCESS_ANCESTRY_DEPTH as ProcessId - 1;
    let exact_depth_provider = |pid: ProcessId| {
        let ppid = if pid == root_pid { 1 } else { pid + 1 };
        Some(RawProcessInfo::new(
            ppid,
            "/usr/local/bin/node".to_owned(),
            argv(&["node"]),
        ))
    };
    let exact_tree = internal::extract_process_tree_with_provider(100, &exact_depth_provider);
    assert_eq!(exact_tree.process_nodes.len(), MAX_PROCESS_ANCESTRY_DEPTH);
    assert!(!exact_tree.is_truncated);

    // A cycle at the maximum depth stops cleanly and is not truncated.
    let exact_depth_cycle_provider = |pid: ProcessId| {
        let ppid = if pid == root_pid { 100 } else { pid + 1 };
        Some(RawProcessInfo::new(
            ppid,
            "/usr/local/bin/node".to_owned(),
            argv(&["node"]),
        ))
    };
    let exact_cycle_tree =
        internal::extract_process_tree_with_provider(100, &exact_depth_cycle_provider);
    assert_eq!(
        exact_cycle_tree.process_nodes.len(),
        MAX_PROCESS_ANCESTRY_DEPTH
    );
    assert!(!exact_cycle_tree.is_truncated);

    // 2. Cycles: 100 -> 200 -> 100, and the self cycle 500 -> 500.
    let cycle_map: BTreeMap<ProcessId, RawProcessInfo> = BTreeMap::from([
        (
            100,
            RawProcessInfo::new(
                200,
                "/usr/local/bin/node".to_owned(),
                argv(&["node", "a.js"]),
            ),
        ),
        (
            200,
            RawProcessInfo::new(100, "/bin/zsh".to_owned(), argv(&["zsh", "b.sh"])),
        ),
        (
            500,
            RawProcessInfo::new(500, "/usr/bin/python3".to_owned(), argv(&["python3"])),
        ),
    ]);
    let cycle_provider = |pid: ProcessId| cycle_map.get(&pid).cloned();
    let mutual_cycle_tree = internal::extract_process_tree_with_provider(100, &cycle_provider);
    assert_eq!(mutual_cycle_tree.process_nodes.len(), 2);
    assert!(!mutual_cycle_tree.is_truncated);
    let self_cycle_tree = internal::extract_process_tree_with_provider(500, &cycle_provider);
    assert_eq!(self_cycle_tree.process_nodes.len(), 1);
    assert!(!self_cycle_tree.is_truncated);

    // 3. Partial tree when parent PID 400 has exited mid-walk.
    let partial_map: BTreeMap<ProcessId, RawProcessInfo> = BTreeMap::from([(
        300,
        RawProcessInfo::new(
            400,
            "/Users/alice/bin/node".to_owned(),
            argv(&["node", "/Users/alice/agent.js"]),
        ),
    )]);
    let partial_tree =
        internal::extract_process_tree_with_provider(300, &|pid| partial_map.get(&pid).cloned());
    assert_eq!(partial_tree.process_nodes.len(), 1);
    assert!(!partial_tree.is_truncated);
    assert_eq!(
        partial_tree.process_nodes[0].executable_path,
        "/Users/<USER>/bin/node"
    );
    assert_eq!(
        partial_tree.process_nodes[0].script_path,
        "/Users/<USER>/agent.js"
    );

    // 4. Long paths scrub the home directory, and the flags are checked before
    // the front of the path is cut at the limit.
    let _long_home = HomeOverride::set("/Users/longusername");
    let long_user_script = format!("/Users/longusername/{}/agent.js", "a".repeat(1001));
    let long_eval_flag = format!("--eval={}.js", "a".repeat(1030));
    let long_map: BTreeMap<ProcessId, RawProcessInfo> = BTreeMap::from([
        (
            600,
            RawProcessInfo::new(
                NULL_PROCESS_ID,
                "/usr/local/bin/node".to_owned(),
                argv(&["node", &long_user_script]),
            ),
        ),
        (
            601,
            RawProcessInfo::new(
                NULL_PROCESS_ID,
                "/usr/local/bin/node".to_owned(),
                argv(&["node", &long_eval_flag, "real.js"]),
            ),
        ),
    ]);
    let long_user_tree =
        internal::extract_process_tree_with_provider(600, &|pid| long_map.get(&pid).cloned());
    assert_eq!(long_user_tree.process_nodes.len(), 1);
    assert_eq!(
        long_user_tree.process_nodes[0].script_path,
        format!("/Users/<USER>/{}/agent.js", "a".repeat(1001))
    );
    assert!(!long_user_tree.process_nodes[0]
        .script_path
        .contains("longusername"));
    let long_eval_tree =
        internal::extract_process_tree_with_provider(601, &|pid| long_map.get(&pid).cloned());
    assert_eq!(long_eval_tree.process_nodes.len(), 1);
    assert!(long_eval_tree.process_nodes[0].script_path.is_empty());
}

#[test]
fn live_current_process_ancestry_extraction() {
    let os = ProcfsLookup;
    let self_pid = os.current_process_id();
    assert!(self_pid > 1);
    let tree = extract_process_tree_from_pid(self_pid, &os);
    assert!(!tree.empty());
    assert!(tree.process_nodes.len() <= MAX_PROCESS_ANCESTRY_DEPTH);
    assert_eq!(tree.process_nodes[0].process_id, self_pid);
    assert!(!tree.process_nodes[0].executable_path.is_empty());
    assert!(tree.process_nodes[0].script_path.is_empty());
    if tree.process_nodes[0].parent_process_id > 1 {
        let pipe_tree = extract_process_tree_for_pipe(&os);
        assert!(!pipe_tree.empty());
        assert_eq!(
            pipe_tree.process_nodes[0].process_id,
            tree.process_nodes[0].parent_process_id
        );
    }
    assert!(extract_process_tree_for_web_socket(
        &IPEndPoint::new(IPAddress::new(&[]), 0, None),
        &os
    )
    .empty());
}
