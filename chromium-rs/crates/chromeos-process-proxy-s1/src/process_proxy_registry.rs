// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/process_proxy/process_proxy_registry.h` and `.cc`.
//!
//! The C++ registry is a singleton that lives on a sequence, and it reads
//! output on a watcher thread. Here the registry is owned by one thread. Its
//! [`ProcessProxyRegistry::get_with`] gives the thread-local instance, and
//! [`ProcessProxyRegistry::poll`] does the work of the watcher thread and of the
//! callback sequence: it reads the ready output, then runs the callbacks for it.

use std::cell::RefCell;
use std::collections::{BTreeMap, VecDeque};
use std::rc::Rc;

use chromium_base::command_line::CommandLine;

use crate::process_output_watcher::ProcessOutputType;
use crate::process_proxy::{ChildProcess, ProcessProxy, ProcessSystem};

/// `ProcessProxyRegistry::OutputCallback`: the id, the output type (`stdout`
/// or `exit`), and the output data.
pub type RegistryOutputCallback = Box<dyn FnMut(&str, &str, Vec<u8>)>;

/// Output that is waiting for its callback: (id, type, data).
type PostedOutputs = Rc<RefCell<VecDeque<(String, ProcessOutputType, Vec<u8>)>>>;

const STDOUT_OUTPUT_TYPE: &str = "stdout";
const EXIT_OUTPUT_TYPE: &str = "exit";

thread_local! {
    /// The `g_process_proxy_registry` of C++, one per thread.
    static REGISTRY: RefCell<Option<ProcessProxyRegistry>> = const { RefCell::new(None) };
}

/// `ProcessOutputTypeToString`.
fn process_output_type_to_string(output_type: ProcessOutputType) -> &'static str {
    match output_type {
        ProcessOutputType::Out => STDOUT_OUTPUT_TYPE,
        ProcessOutputType::Exit => EXIT_OUTPUT_TYPE,
    }
}

/// `base::StringToInt` of the text before the first `-`. The value is the
/// digits read so far, as in C++, which keeps the value of a parse that
/// stops early. Leading whitespace and a sign are accepted. The value is
/// limited to the range of `i32`.
fn parse_leading_int(text: &str) -> i32 {
    let bytes = text.as_bytes();
    let mut index = 0;
    while index < bytes.len()
        && matches!(
            bytes[index],
            b' ' | b'\t' | b'\n' | b'\x0b' | b'\x0c' | b'\r'
        )
    {
        index += 1;
    }
    let mut negative = false;
    if index < bytes.len() && (bytes[index] == b'-' || bytes[index] == b'+') {
        negative = bytes[index] == b'-';
        index += 1;
    }
    let mut magnitude: i64 = 0;
    while index < bytes.len() && bytes[index].is_ascii_digit() {
        magnitude = (magnitude * 10 + i64::from(bytes[index] - b'0')).min(i64::from(i32::MAX) + 1);
        index += 1;
    }
    let value = if negative { -magnitude } else { magnitude };
    value.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32
}

/// `ProcessProxyInfo`: the proxy, and the callback of the client.
#[derive(Default)]
struct ProcessProxyInfo {
    proxy: Option<ProcessProxy>,
    callback: Option<RegistryOutputCallback>,
}

/// `chromeos::ProcessProxyRegistry`.
pub struct ProcessProxyRegistry {
    /// Map of all existing ProcessProxies, by id.
    proxy_map: BTreeMap<String, ProcessProxyInfo>,
    system: Box<dyn ProcessSystem>,
    /// Whether the watcher thread is running.
    watcher_thread_started: bool,
    /// The output that the proxies have reported, in order.
    posted_outputs: PostedOutputs,
}

impl ProcessProxyRegistry {
    /// Creates a registry that starts processes with `system`.
    pub fn new(system: Box<dyn ProcessSystem>) -> Self {
        Self {
            proxy_map: BTreeMap::new(),
            system,
            watcher_thread_started: false,
            posted_outputs: Rc::new(RefCell::new(VecDeque::new())),
        }
    }

    /// `Get()`: the registry of this thread. It is created with `make_system`
    /// the first time. Calls must not be nested.
    ///
    /// # Panics
    ///
    /// Panics if called again from within `f`.
    pub fn get_with<R>(
        make_system: impl FnOnce() -> Box<dyn ProcessSystem>,
        f: impl FnOnce(&mut ProcessProxyRegistry) -> R,
    ) -> R {
        REGISTRY.with(|cell| {
            let mut slot = cell.borrow_mut();
            let registry = slot.get_or_insert_with(|| Self::new(make_system()));
            f(registry)
        })
    }

    /// `ConvertToSystemPID()`. The id is `<pid>-<uuid>`. The pid is the text
    /// before the `-`.
    pub fn convert_to_system_pid(id: &str) -> i32 {
        parse_leading_int(id)
    }

    /// `OpenProcess()`. Starts a new ProcessProxy, which starts a new process.
    /// Returns true if the process is created, and its id is in `id`.
    pub fn open_process(
        &mut self,
        cmdline: &CommandLine,
        user_id_hash: &str,
        output_callback: RegistryOutputCallback,
        id: &mut String,
    ) -> bool {
        if !self.ensure_watcher_thread_started() {
            return false;
        }
        // Create and open the new proxy.
        let mut proxy = ProcessProxy::new();
        if !proxy.open(&mut *self.system, cmdline, user_id_hash, id) {
            return false;
        }
        // Kick off the watcher. The proxy's output is queued for this registry,
        // with the id, and run by `poll`.
        let posted = Rc::clone(&self.posted_outputs);
        let proxy_id = id.clone();
        if !proxy.start_watching_output(Box::new(move |output_type, output| {
            posted
                .borrow_mut()
                .push_back((proxy_id.clone(), output_type, output));
        })) {
            proxy.close();
            return false;
        }
        let info = self.proxy_map.entry(id.clone()).or_default();
        info.proxy = Some(proxy);
        info.callback = Some(output_callback);
        true
    }

    /// `SendInput()`. Sends `data` to the process `id`. `callback` gets false
    /// if there is no such process.
    pub fn send_input(&mut self, id: &str, data: &[u8], callback: Box<dyn FnOnce(bool)>) {
        match self
            .proxy_map
            .get_mut(id)
            .and_then(|info| info.proxy.as_mut())
        {
            Some(proxy) => proxy.write(data, callback),
            None => callback(false),
        }
    }

    /// `CloseProcess()`. Stops the process `id`, and forgets it. Returns false
    /// if there is no such process.
    pub fn close_process(&mut self, id: &str) -> bool {
        let Some(mut info) = self.proxy_map.remove(id) else {
            return false;
        };
        if let Some(proxy) = info.proxy.as_mut() {
            proxy.close();
        }
        true
    }

    /// `OnTerminalResize()`. Returns false if there is no such process.
    pub fn on_terminal_resize(&mut self, id: &str, width: i32, height: i32) -> bool {
        match self
            .proxy_map
            .get_mut(id)
            .and_then(|info| info.proxy.as_mut())
        {
            Some(proxy) => proxy.on_terminal_resize(width, height),
            None => false,
        }
    }

    /// `AckOutput()`: the output of the process `id` has been handled.
    pub fn ack_output(&mut self, id: &str) {
        if let Some(proxy) = self
            .proxy_map
            .get_mut(id)
            .and_then(|info| info.proxy.as_mut())
        {
            proxy.ack_output();
        }
    }

    /// `ShutDown()`. Closes all the processes, and stops the watcher thread.
    pub fn shut_down(&mut self) {
        // Close all proxies we own.
        while let Some(id) = self.proxy_map.keys().next().cloned() {
            self.close_process(&id);
        }
        self.watcher_thread_started = false;
    }

    /// `OnProcessOutput()`. Reports output of the process `id` to its client.
    /// When the terminal has closed, the process is closed.
    fn on_process_output(&mut self, id: &str, output_type: ProcessOutputType, data: Vec<u8>) {
        let type_str = process_output_type_to_string(output_type);
        let Some(info) = self.proxy_map.get_mut(id) else {
            return;
        };
        if let Some(callback) = info.callback.as_mut() {
            callback(id, type_str, data);
        }
        // Contact with the slave end of the terminal has been lost. The
        // process has to be closed.
        if output_type == ProcessOutputType::Exit {
            self.close_process(id);
        }
    }

    /// Runs the watcher and the callbacks once. Each proxy reads what is ready,
    /// then the queued output is reported in order. Returns true if anything
    /// was read or reported.
    pub fn poll(&mut self) -> bool {
        let mut progressed = false;
        for info in self.proxy_map.values_mut() {
            if let Some(proxy) = info.proxy.as_mut() {
                progressed |= proxy.poll_output();
            }
        }
        loop {
            // The borrow ends before the callback runs, so the callback may
            // queue more output.
            let next = self.posted_outputs.borrow_mut().pop_front();
            let Some((id, output_type, data)) = next else {
                break;
            };
            progressed = true;
            self.on_process_output(&id, output_type, data);
        }
        progressed
    }

    /// `GetTaskRunner()` is not ported: the registry is owned by one thread,
    /// and no task runner is created for it.
    ///
    /// `EnsureWatcherThreadStarted()`. There is no thread here, so the watcher
    /// is always ready. Returns true.
    fn ensure_watcher_thread_started(&mut self) -> bool {
        self.watcher_thread_started = true;
        true
    }

    /// `GetProcessForTesting()`. `None` if there is no such process.
    pub fn get_process_for_testing(&self, id: &str) -> Option<&dyn ChildProcess> {
        self.proxy_map
            .get(id)
            .and_then(|info| info.proxy.as_ref())
            .and_then(|proxy| proxy.get_process_for_testing())
    }
}

impl Drop for ProcessProxyRegistry {
    /// `~ProcessProxyRegistry()` shuts down.
    fn drop(&mut self) {
        self.shut_down();
    }
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::io;
    use std::rc::Rc;

    use super::*;
    use crate::process_output_watcher::OutputSource;
    use crate::process_proxy::{ChildProcess, LaunchOptions, PtyMaster, PtySlave};

    /// The output side of a fake pseudo terminal. The master and its readers
    /// share it.
    #[derive(Default)]
    struct Terminal {
        output: VecDeque<u8>,
        /// Set when the process has gone: reads then report the end of file.
        closed: bool,
        window_size: Option<(u16, u16)>,
    }

    struct FakeReader {
        terminal: Rc<RefCell<Terminal>>,
    }

    impl OutputSource for FakeReader {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            let mut terminal = self.terminal.borrow_mut();
            let count = buf.len().min(terminal.output.len());
            for slot in buf.iter_mut().take(count) {
                *slot = terminal.output.pop_front().unwrap_or(0);
            }
            Ok(count)
        }

        fn is_readable(&self) -> bool {
            let terminal = self.terminal.borrow();
            !terminal.output.is_empty() || terminal.closed
        }
    }

    struct FakeMaster {
        terminal: Rc<RefCell<Terminal>>,
    }

    impl PtyMaster for FakeMaster {
        /// The terminal echoes the input, and `cat` writes it again. Both turn
        /// each newline into a carriage return and a newline, so each line
        /// arrives twice.
        fn write_all(&mut self, data: &[u8]) -> io::Result<()> {
            let mut translated = Vec::new();
            for &byte in data {
                if byte == b'\n' {
                    translated.push(b'\r');
                }
                translated.push(byte);
            }
            let mut terminal = self.terminal.borrow_mut();
            terminal.output.extend(translated.iter().copied());
            terminal.output.extend(translated.iter().copied());
            Ok(())
        }

        fn set_window_size(&mut self, rows: u16, columns: u16) -> io::Result<()> {
            self.terminal.borrow_mut().window_size = Some((rows, columns));
            Ok(())
        }

        fn duplicate_for_reading(&self) -> io::Result<Box<dyn OutputSource>> {
            Ok(Box::new(FakeReader {
                terminal: Rc::clone(&self.terminal),
            }))
        }
    }

    struct FakeSlave;

    impl PtySlave for FakeSlave {}

    struct FakeChild {
        terminal: Rc<RefCell<Terminal>>,
        terminated: Rc<Cell<bool>>,
    }

    impl ChildProcess for FakeChild {
        fn pid(&self) -> i32 {
            4242
        }

        fn terminate(&mut self) {
            self.terminated.set(true);
            self.terminal.borrow_mut().closed = true;
        }

        fn ensure_terminated(&mut self) {}
    }

    /// A system that starts `cat` on a fake terminal.
    struct FakeSystem {
        terminated: Rc<Cell<bool>>,
        last_options: Rc<RefCell<Option<LaunchOptions>>>,
        fail_pty: bool,
    }

    impl ProcessSystem for FakeSystem {
        fn create_pseudo_terminal(&mut self) -> Option<(Box<dyn PtyMaster>, Box<dyn PtySlave>)> {
            if self.fail_pty {
                return None;
            }
            let terminal = Rc::new(RefCell::new(Terminal::default()));
            Some((
                Box::new(FakeMaster {
                    terminal: Rc::clone(&terminal),
                }),
                Box::new(FakeSlave),
            ))
        }

        fn launch_process(
            &mut self,
            cmdline: &CommandLine,
            _slave: &dyn PtySlave,
            options: &LaunchOptions,
        ) -> Option<Box<dyn ChildProcess>> {
            let _ = cmdline;
            *self.last_options.borrow_mut() = Some(options.clone());
            Some(Box::new(FakeChild {
                terminal: Rc::new(RefCell::new(Terminal::default())),
                terminated: Rc::clone(&self.terminated),
            }))
        }

        fn system_in_dev_mode(&self) -> bool {
            false
        }

        fn random_uuid(&mut self) -> String {
            "00000000-0000-4000-8000-000000000000".to_string()
        }
    }

    /// Checks the output of two streams that carry the same lines, which may
    /// be interleaved. This is `ProcessProxyTest::RegistryTestRunner`.
    struct TwoStreamChecker {
        left_to_check: [usize; 2],
        lines_left: usize,
        expected_line: &'static [u8],
    }

    impl TwoStreamChecker {
        fn new(line_count: usize, expected_line: &'static [u8]) -> Self {
            Self {
                left_to_check: [0, 0],
                // A line is being checked in each stream, so two fewer are left.
                lines_left: 2 * line_count - 2,
                expected_line,
            }
        }

        fn process_received_character(&mut self, received: u8, stream: usize) -> bool {
            if stream >= self.left_to_check.len() {
                return false;
            }
            let index = self.left_to_check[stream];
            let success = index < self.expected_line.len() && self.expected_line[index] == received;
            if success {
                self.left_to_check[stream] += 1;
            }
            if self.left_to_check[stream] == self.expected_line.len() && self.lines_left > 0 {
                // Take another line to test for this stream, if there are any
                // lines left.
                self.left_to_check[stream] = 0;
                self.lines_left -= 1;
            }
            success
        }

        fn check(&mut self, output: &[u8]) {
            for &byte in output {
                let valid = self.process_received_character(byte, 0)
                    || self.process_received_character(byte, 1);
                assert!(valid, "received: {output:?}");
            }
        }

        fn succeeded(&self) -> bool {
            self.left_to_check[0] == self.expected_line.len()
                && self.left_to_check[1] == self.expected_line.len()
                && self.lines_left == 0
        }
    }

    type Reports = Rc<RefCell<Vec<(String, String, Vec<u8>)>>>;

    /// The registry, whether the process was terminated, and the options that
    /// the process was launched with.
    type Fixture = (
        ProcessProxyRegistry,
        Rc<Cell<bool>>,
        Rc<RefCell<Option<LaunchOptions>>>,
    );

    fn new_registry(fail_pty: bool) -> Fixture {
        let terminated = Rc::new(Cell::new(false));
        let last_options = Rc::new(RefCell::new(None));
        let system = FakeSystem {
            terminated: Rc::clone(&terminated),
            last_options: Rc::clone(&last_options),
            fail_pty,
        };
        (
            ProcessProxyRegistry::new(Box::new(system)),
            terminated,
            last_options,
        )
    }

    fn open_cat(registry: &mut ProcessProxyRegistry, reports: &Reports) -> Option<String> {
        let sink = Rc::clone(reports);
        let cmdline = CommandLine::from_argv(["cat"]);
        let mut id = String::new();
        let opened = registry.open_process(
            &cmdline,
            "0123456789abcdef",
            Box::new(move |id, output_type, data| {
                sink.borrow_mut()
                    .push((id.to_string(), output_type.to_string(), data));
            }),
            &mut id,
        );
        opened.then_some(id)
    }

    #[test]
    fn registry_test() {
        let (mut registry, terminated, last_options) = new_registry(false);
        let reports: Reports = Rc::new(RefCell::new(Vec::new()));
        let id = open_cat(&mut registry, &reports).expect("the process opens");
        assert_eq!(id, "4242-00000000-0000-4000-8000-000000000000");
        assert_eq!(
            registry.get_process_for_testing(&id).map(|p| p.pid()),
            Some(4242)
        );
        let options = last_options
            .borrow()
            .clone()
            .expect("the process is launched");
        assert!(!options.allow_new_privs);
        assert!(options
            .environment
            .contains(&("TERM".to_string(), "xterm-256color".to_string())));
        assert!(options.environment.contains(&(
            "CROS_USER_ID_HASH".to_string(),
            "0123456789abcdef".to_string()
        )));

        let written = Rc::new(Cell::new(0));
        for _ in 0..TEST_LINE_NUM {
            let written = Rc::clone(&written);
            registry.send_input(
                &id,
                b"abcdefgh\n",
                Box::new(move |result| {
                    assert!(result);
                    written.set(written.get() + 1);
                }),
            );
        }
        assert_eq!(written.get(), TEST_LINE_NUM);

        let mut checker = TwoStreamChecker::new(TEST_LINE_NUM, b"abcdefgh\r\n");
        for _ in 0..10_000 {
            registry.poll();
            let batch: Vec<_> = reports.borrow_mut().drain(..).collect();
            for (report_id, output_type, data) in batch {
                assert_eq!(report_id, id);
                assert_eq!(output_type, "stdout");
                checker.check(&data);
                registry.ack_output(&report_id);
            }
            if checker.succeeded() {
                break;
            }
        }
        assert!(checker.succeeded());

        assert!(registry.close_process(&id));
        assert!(terminated.get());
        assert!(registry.get_process_for_testing(&id).is_none());
        registry.shut_down();
    }

    const TEST_LINE_NUM: usize = 100;

    #[test]
    fn open_fails_without_pseudo_terminal() {
        let (mut registry, _, _) = new_registry(true);
        let reports: Reports = Rc::new(RefCell::new(Vec::new()));
        assert!(open_cat(&mut registry, &reports).is_none());
    }

    #[test]
    fn unknown_id_is_refused() {
        let (mut registry, _, _) = new_registry(false);
        let result = Rc::new(Cell::new(true));
        let seen = Rc::clone(&result);
        registry.send_input("nope", b"x", Box::new(move |ok| seen.set(ok)));
        assert!(!result.get());
        assert!(!registry.close_process("nope"));
        assert!(!registry.on_terminal_resize("nope", 80, 24));
        assert!(registry.get_process_for_testing("nope").is_none());
    }

    #[test]
    fn terminal_resize_refuses_negative_sizes() {
        let (mut registry, _, _) = new_registry(false);
        let reports: Reports = Rc::new(RefCell::new(Vec::new()));
        let id = open_cat(&mut registry, &reports).expect("the process opens");
        assert!(!registry.on_terminal_resize(&id, -1, 24));
        assert!(!registry.on_terminal_resize(&id, 80, -1));
        assert!(registry.on_terminal_resize(&id, 80, 24));
    }

    #[test]
    fn convert_to_system_pid_reads_the_leading_number() {
        assert_eq!(
            ProcessProxyRegistry::convert_to_system_pid("1234-abc"),
            1234
        );
        assert_eq!(ProcessProxyRegistry::convert_to_system_pid("-5-x"), -5);
        assert_eq!(ProcessProxyRegistry::convert_to_system_pid("  +7"), 7);
        assert_eq!(ProcessProxyRegistry::convert_to_system_pid(""), 0);
        assert_eq!(ProcessProxyRegistry::convert_to_system_pid("abc"), 0);
        assert_eq!(
            ProcessProxyRegistry::convert_to_system_pid("99999999999-x"),
            i32::MAX
        );
        assert_eq!(
            ProcessProxyRegistry::convert_to_system_pid("-99999999999"),
            i32::MIN
        );
    }

    #[test]
    fn output_type_strings() {
        assert_eq!(
            process_output_type_to_string(ProcessOutputType::Out),
            "stdout"
        );
        assert_eq!(
            process_output_type_to_string(ProcessOutputType::Exit),
            "exit"
        );
    }
}
