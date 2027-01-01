// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `chrome/browser/ui/webui/ash/sys_internals/sys_internals_message_handler.{h,cc}`:
//! the message handler of the SysInternals page. It answers `getSysInfo` with
//! the CPU, memory, zram, GPU and NPU figures of the system.
//!
//! The system reads run on a background thread, as `PostTaskAndReplyWithResult`
//! does in C++. The reply runs on the thread of the task queue that the handler
//! was given. The system is reached through `SysInfoSource`, so the reads can be
//! faked.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::{Rc, Weak};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};

use chromium_base::task::RemotePoster;
use chromium_base::time::TimeDelta;
use chromium_base::value::{Dict, List, Value};
use content_public_s7::web_ui::WebUI;
use content_public_s7::web_ui_message_handler::{WebUIMessageHandler, WebUIMessageHandlerState};

/// When a counter overflows, it starts again from zero. `base::Value` has no
/// 64-bit integers, and a double may not be exact, so only the last 31 bits of
/// a counter are passed, as a 32-bit signed integer.
const COUNTER_MAX: u32 = 0x7FFF_FFFF;

/// The i915 GPU engine information, for the cumulative runtime.
const I915_ENGINE_INFO_PATH: &str = "/run/debugfs_gpu/i915_engine_info";

/// The busy time of the Intel NPU, in microseconds.
// The path is fixed, as in the C++ code.
const INTEL_NPU_BUSY_TIME_PATH: &str = "/sys/devices/pci0000:00/0000:00:0b.0/npu_busy_time_us";

/// `/proc/stat`.
const PROC_STAT_PATH: &str = "/proc/stat";

/// The system calls that the handler makes. They are in the platform in C++.
///
/// `read_file_to_string` and `read_file_to_string_non_blocking` give the
/// contents of a file that is text, or `None` if it cannot be read. A file that
/// is not UTF-8 counts as not readable.
pub trait SysInfoSource: Send + Sync {
    /// `base::SysInfo::NumberOfProcessors()`.
    fn number_of_processors(&self) -> usize;
    /// `base::ReadFileToString()`.
    fn read_file_to_string(&self, path: &str) -> Option<String>;
    /// `base::ReadFileToStringNonBlocking()`.
    fn read_file_to_string_non_blocking(&self, path: &str) -> Option<String>;
    /// `base::PathIsReadable()`.
    fn path_is_readable(&self, path: &str) -> bool;
    /// `GetSystemMemoryInfo()`.
    fn get_system_memory_info(&self) -> Option<SystemMemoryInfo>;
    /// `GetVmStatInfo()`.
    fn get_vm_stat_info(&self) -> Option<VmStatInfo>;
    /// `GetSwapInfo()`.
    fn get_swap_info(&self) -> Option<SwapInfo>;
}

/// `base::SystemMemoryInfo`, with the fields that this page uses. The sizes are
/// in bytes. C++ `ByteSize` is in `[0, max(int64_t)]`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SystemMemoryInfo {
    pub total: i64,
    pub free: i64,
    pub available: i64,
    pub reclaimable: i64,
    pub swap_total: i64,
    pub swap_free: i64,
}

/// `base::VmStatInfo`, with the fields that this page uses.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct VmStatInfo {
    pub pswpin: u64,
    pub pswpout: u64,
}

/// `base::SwapInfo`: the zram statistics.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SwapInfo {
    pub num_reads: u64,
    pub num_writes: u64,
    pub orig_data_size: u64,
    pub compr_data_size: u64,
    pub mem_used_total: u64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct CpuInfo {
    kernel: i32,
    user: i32,
    idle: i32,
    total: i32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct GpuInfo {
    busy_time: TimeDelta,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct NpuInfo {
    busy_time: TimeDelta,
}

/// `ToCounter()` of an unsigned value.
fn to_counter_u64(value: u64) -> i32 {
    (value & u64::from(COUNTER_MAX)) as i32
}

/// `ToCounter()` of a signed value.
///
/// # Panics
///
/// Panics if `value` is negative, as the C++ `CHECK_GE` does.
fn to_counter_i64(value: i64) -> i32 {
    assert!(value >= 0, "ToCounter: {value} is negative");
    (value & i64::from(COUNTER_MAX)) as i32
}

/// Reads numbers in the way that `sscanf` reads `%u`, `%lu` and `%lld`: leading
/// whitespace is skipped, and the number must have at least one digit.
struct Scanner<'a> {
    rest: &'a str,
}

fn is_c_space(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\n' | '\x0B' | '\x0C' | '\r')
}

impl<'a> Scanner<'a> {
    fn new(text: &'a str) -> Self {
        Self { rest: text }
    }

    fn skip_spaces(&mut self) {
        self.rest = self.rest.trim_start_matches(is_c_space);
    }

    /// An unsigned decimal number. A `+` sign is allowed. Returns `None` if there
    /// is no digit or the value does not fit.
    fn unsigned(&mut self) -> Option<u64> {
        self.skip_spaces();
        let digits = self.rest.strip_prefix('+').unwrap_or(self.rest);
        let len = digits.bytes().take_while(u8::is_ascii_digit).count();
        if len == 0 {
            return None;
        }
        let (number, rest) = digits.split_at(len);
        self.rest = rest;
        number.parse().ok()
    }

    /// A signed decimal number. A number that does not fit is the largest or
    /// smallest value, as `strtoll` gives it.
    fn signed(&mut self) -> Option<i64> {
        self.skip_spaces();
        let (negative, digits) = match self.rest.as_bytes().first() {
            Some(b'-') => (true, &self.rest[1..]),
            Some(b'+') => (false, &self.rest[1..]),
            _ => (false, self.rest),
        };
        let len = digits.bytes().take_while(u8::is_ascii_digit).count();
        if len == 0 {
            return None;
        }
        let (number, rest) = digits.split_at(len);
        self.rest = rest;
        let text = if negative {
            format!("-{number}")
        } else {
            number.to_string()
        };
        Some(
            text.parse()
                .unwrap_or(if negative { i64::MIN } else { i64::MAX }),
        )
    }
}

/// `StringToInt64()` of `base::`: parses a decimal number, and gives the value
/// it reached even if the parse fails. The flag is true only if the whole text
/// is a valid number. Leading whitespace is allowed only where there is no sign.
fn string_to_int64(text: &str) -> (i64, bool) {
    let bytes = text.as_bytes();
    let mut begin = 0;
    while bytes.get(begin).is_some_and(|b| is_c_space(char::from(*b))) {
        begin += 1;
    }
    let has_leading_whitespace = begin > 0;
    let mut negative = false;
    match bytes.get(begin) {
        Some(b'-') => {
            negative = true;
            begin += 1;
        }
        Some(b'+') => begin += 1,
        _ => {}
    }
    let digits = &bytes[begin..];
    if digits.is_empty() {
        return (0, false);
    }
    let mut value: i64 = 0;
    for (index, &byte) in digits.iter().enumerate() {
        if !byte.is_ascii_digit() {
            return (value, false);
        }
        let digit = i64::from(byte - b'0');
        if index > 0 {
            let overflow = if negative {
                value < i64::MIN / 10 || (value == i64::MIN / 10 && digit > -(i64::MIN % 10))
            } else {
                value > i64::MAX / 10 || (value == i64::MAX / 10 && digit > i64::MAX % 10)
            };
            if overflow {
                return (if negative { i64::MIN } else { i64::MAX }, false);
            }
            value *= 10;
        }
        value = if negative {
            value - digit
        } else {
            value + digit
        };
    }
    (value, !has_leading_whitespace)
}

/// `ParseProcStatLine()`. Returns false where the C++ reaches `NOTREACHED()`:
/// the line does not have the five numbers, or its CPU is not in `infos`.
fn parse_proc_stat_line(line: &str, infos: &mut [CpuInfo]) -> bool {
    let Some(rest) = line.strip_prefix("cpu") else {
        return false;
    };
    let mut scanner = Scanner::new(rest);
    let Some(cpu_index) = scanner.unsigned().and_then(|v| u32::try_from(v).ok()) else {
        return false;
    };
    let (Some(user), Some(nice), Some(sys), Some(idle)) = (
        scanner.unsigned(),
        scanner.unsigned(),
        scanner.unsigned(),
        scanner.unsigned(),
    ) else {
        return false;
    };
    let Some(cpu_info) = usize::try_from(cpu_index)
        .ok()
        .and_then(|index| infos.get_mut(index))
    else {
        return false;
    };

    cpu_info.kernel = to_counter_u64(sys);
    cpu_info.user = to_counter_u64(user.wrapping_add(nice));
    cpu_info.idle = to_counter_u64(idle);
    cpu_info.total = to_counter_u64(sys.wrapping_add(user).wrapping_add(nice).wrapping_add(idle));
    true
}

/// `GetCpuInfo()`: reads `/proc/stat`. The CPUs that are offline are not in the
/// file, so their usage stays zero.
fn get_cpu_info(source: &dyn SysInfoSource, infos: &mut [CpuInfo]) -> bool {
    let Some(contents) = source.read_file_to_string(PROC_STAT_PATH) else {
        return false;
    };
    // The first line is the sum of all the cpuN lines, so it is skipped.
    for line in contents.split('\n').skip(1) {
        if !line.starts_with("cpu") {
            continue;
        }
        if !parse_proc_stat_line(line, infos) {
            return false;
        }
    }
    true
}

fn set_const_value(result: &mut Dict) {
    let mut constants = Dict::new();
    constants.insert(
        "counterMax".to_string(),
        Value::Int(i32::try_from(COUNTER_MAX).unwrap_or(i32::MAX)),
    );
    result.insert("const".to_string(), Value::Dict(constants));
}

fn set_cpus_value(infos: &[CpuInfo], result: &mut Dict) {
    let cpu_results: List = infos
        .iter()
        .map(|cpu| {
            let mut cpu_result = Dict::new();
            cpu_result.insert("user".to_string(), Value::Int(cpu.user));
            cpu_result.insert("kernel".to_string(), Value::Int(cpu.kernel));
            cpu_result.insert("idle".to_string(), Value::Int(cpu.idle));
            cpu_result.insert("total".to_string(), Value::Int(cpu.total));
            Value::Dict(cpu_result)
        })
        .collect();
    result.insert("cpus".to_string(), Value::List(cpu_results));
}

/// `GetAvailablePhysicalMemory()`, in bytes.
fn get_available_physical_memory(info: &SystemMemoryInfo) -> f64 {
    let available = if info.available == 0 {
        info.free
            .checked_add(info.reclaimable)
            .unwrap_or_else(|| panic!("ByteSize overflow"))
    } else {
        info.available
    };
    available as f64
}

fn set_mem_value(info: &SystemMemoryInfo, vmstat: &VmStatInfo, result: &mut Dict) {
    let mut mem_result = Dict::new();
    // For values that may exceed the range of a 32-bit signed integer, use a
    // double.
    mem_result.insert("total".to_string(), Value::Double(info.total as f64));
    mem_result.insert(
        "available".to_string(),
        Value::Double(get_available_physical_memory(info)),
    );
    mem_result.insert(
        "swapTotal".to_string(),
        Value::Double(info.swap_total as f64),
    );
    mem_result.insert("swapFree".to_string(), Value::Double(info.swap_free as f64));
    mem_result.insert(
        "pswpin".to_string(),
        Value::Int(to_counter_u64(vmstat.pswpin)),
    );
    mem_result.insert(
        "pswpout".to_string(),
        Value::Int(to_counter_u64(vmstat.pswpout)),
    );
    result.insert("memory".to_string(), Value::Dict(mem_result));
}

fn set_zram_value(info: &SwapInfo, result: &mut Dict) {
    let mut zram_result = Dict::new();
    zram_result.insert(
        "numReads".to_string(),
        Value::Int(to_counter_u64(info.num_reads)),
    );
    zram_result.insert(
        "numWrites".to_string(),
        Value::Int(to_counter_u64(info.num_writes)),
    );
    // For values that may exceed the range of a 32-bit signed integer, use a
    // double.
    zram_result.insert(
        "comprDataSize".to_string(),
        Value::Double(info.compr_data_size as f64),
    );
    zram_result.insert(
        "origDataSize".to_string(),
        Value::Double(info.orig_data_size as f64),
    );
    zram_result.insert(
        "memUsedTotal".to_string(),
        Value::Double(info.mem_used_total as f64),
    );
    result.insert("zram".to_string(), Value::Dict(zram_result));
}

/// Reads the runtime of an i915 engine line, which is `\tRuntime: <ms>ms`.
/// Returns `None` if the number cannot be read.
fn scan_runtime_ms(line: &str) -> Option<i64> {
    let rest = line.strip_prefix("\tRuntime: ")?;
    Scanner::new(rest).signed()
}

/// The per-process state of the sys info reads: the source, and the results
/// of the checks that C++ keeps in function-local statics.
pub struct SysInfoReader {
    source: Arc<dyn SysInfoSource>,
    gpu_info_available: OnceLock<bool>,
    npu_info_available: OnceLock<bool>,
}

impl SysInfoReader {
    pub fn new(source: Arc<dyn SysInfoSource>) -> Self {
        Self {
            source,
            gpu_info_available: OnceLock::new(),
            npu_info_available: OnceLock::new(),
        }
    }

    /// `GetGpuInfoFromI915EngineInfo()`: the sum of the runtimes of all the
    /// engines, in milliseconds.
    fn get_gpu_info_from_i915_engine_info(&self) -> Option<GpuInfo> {
        // Cumulative runtime is available since Linux 5.10. In older kernels the
        // file may exist without the "Runtime:" line.
        let content = self
            .source
            .read_file_to_string_non_blocking(I915_ENGINE_INFO_PATH)?;

        let mut busy_time = TimeDelta::default();
        let mut found_runtime = false;
        // Multiple engines can run at once, so the busy time may grow faster
        // than the wall clock. The engines are added up, and the frontend clamps
        // the percentage to 100%.
        for line in content.split('\n').filter(|line| !line.is_empty()) {
            if !line.starts_with("\tRuntime: ") {
                continue;
            }
            let Some(engine_runtime_ms) = scan_runtime_ms(line) else {
                continue;
            };
            busy_time += TimeDelta::from_millis(engine_runtime_ms);
            found_runtime = true;
        }

        if !found_runtime {
            return None;
        }
        Some(GpuInfo { busy_time })
    }

    /// `IsGpuInfoAvailable()`. The result is kept for later calls.
    fn is_gpu_info_available(&self) -> bool {
        *self.gpu_info_available.get_or_init(|| {
            // A zero busy time means that the info is unavailable: the GPU is
            // unlikely never to have been used.
            matches!(self.get_gpu_info_from_i915_engine_info(), Some(info) if info.busy_time.in_micros() != 0)
        })
    }

    /// `GetGpuInfo()`.
    fn get_gpu_info(&self) -> Option<GpuInfo> {
        if !self.is_gpu_info_available() {
            return None;
        }
        // Only the i915 driver is read, as in the C++ code.
        self.get_gpu_info_from_i915_engine_info()
    }

    /// `IsNpuInfoAvailable()`. The result is kept for later calls.
    fn is_npu_info_available(&self) -> bool {
        *self
            .npu_info_available
            .get_or_init(|| self.source.path_is_readable(INTEL_NPU_BUSY_TIME_PATH))
    }

    /// `GetNpuInfo()`.
    ///
    /// The C++ code returns no NPU info when the busy time parses, and the
    /// value it has read when it does not. The port does the same, so it keeps
    /// that behaviour.
    // Only the Intel NPU is read, as in the C++ code.
    fn get_npu_info(&self) -> Option<NpuInfo> {
        if !self.is_npu_info_available() {
            // The quick check is for metrics that some devices do not support.
            return None;
        }

        let content = self
            .source
            .read_file_to_string_non_blocking(INTEL_NPU_BUSY_TIME_PATH)?;

        let (busy_time_us, parsed) = string_to_int64(&content);
        if parsed {
            return None;
        }

        Some(NpuInfo {
            busy_time: TimeDelta::from_micros(busy_time_us),
        })
    }
}

fn set_gpu_value(info: Option<GpuInfo>, result: &mut Dict) {
    let value = match info {
        None => Value::Null,
        Some(info) => {
            let mut busy = Dict::new();
            busy.insert(
                "busy".to_string(),
                Value::Int(to_counter_i64(info.busy_time.in_millis())),
            );
            Value::Dict(busy)
        }
    };
    result.insert("gpu".to_string(), value);
}

fn set_npu_value(info: Option<NpuInfo>, result: &mut Dict) {
    let value = match info {
        None => Value::Null,
        Some(info) => {
            let mut busy = Dict::new();
            busy.insert(
                "busy".to_string(),
                Value::Int(to_counter_i64(info.busy_time.in_millis())),
            );
            Value::Dict(busy)
        }
    };
    result.insert("npu".to_string(), value);
}

/// `GetSysInfo()`: reads the system and returns the figures of the page.
/// Reads that fail leave their figures at zero, as in C++.
pub fn get_sys_info(reader: &SysInfoReader) -> Dict {
    let source = reader.source.as_ref();
    let mut cpu_infos = vec![CpuInfo::default(); source.number_of_processors()];
    if !get_cpu_info(source, &mut cpu_infos) {
        cpu_infos.clear();
    }
    let mem_info = source.get_system_memory_info().unwrap_or_default();
    let vmstat_info = source.get_vm_stat_info().unwrap_or_default();
    let swap_info = source.get_swap_info().unwrap_or_default();
    let gpu_info = reader.get_gpu_info();
    let npu_info = reader.get_npu_info();

    let mut result = Dict::new();
    set_const_value(&mut result);
    set_cpus_value(&cpu_infos, &mut result);
    set_mem_value(&mem_info, &vmstat_info, &mut result);
    set_zram_value(&swap_info, &mut result);
    set_gpu_value(gpu_info, &mut result);
    set_npu_value(npu_info, &mut result);
    result
}

/// Runs a task on a background thread.
type BackgroundRunner = Arc<dyn Fn(Box<dyn FnOnce() + Send>) + Send + Sync>;

/// What the handler and its replies share. Replies keep a `Weak` to it, as the
/// C++ replies keep a `WeakPtr` to the handler.
struct HandlerCore {
    /// `javascript_allowed_` of the handler.
    javascript_allowed: Cell<bool>,
    /// `web_ui_` of the handler: the WebUI, if it is set and still alive.
    web_ui: RefCell<Option<Weak<RefCell<dyn WebUI>>>>,
    reader: Arc<SysInfoReader>,
    /// Runs a task on a thread of the pool, as `base::ThreadPool` does.
    background: BackgroundRunner,
    /// Posts the reply to the task queue of the handler.
    poster: RemotePoster,
}

impl HandlerCore {
    fn web_ui(&self) -> Option<Rc<RefCell<dyn WebUI>>> {
        self.web_ui.borrow().as_ref().and_then(Weak::upgrade)
    }

    /// `IsJavascriptAllowed()`.
    fn is_javascript_allowed(&self) -> bool {
        self.javascript_allowed.get()
            && self
                .web_ui()
                .is_some_and(|web_ui| web_ui.borrow().can_call_javascript())
    }

    /// `AllowJavascript()`.
    ///
    /// # Panics
    ///
    /// Panics if JavaScript cannot be called after the change, as the C++
    /// `CHECK` does.
    fn allow_javascript(&self) {
        if self.javascript_allowed.get() {
            return;
        }
        self.javascript_allowed.set(true);
        assert!(
            self.is_javascript_allowed(),
            "AllowJavascript: the WebUI cannot call JavaScript"
        );
    }

    /// `CallJavascriptFunction()`.
    ///
    /// # Panics
    ///
    /// Panics if JavaScript is not allowed, or if there is no live WebUI.
    fn call_javascript_function(&self, function_name: &str, values: &[Value]) {
        assert!(
            self.is_javascript_allowed(),
            "Cannot CallJavascriptFunction before explicitly allowing JavaScript."
        );
        let web_ui = self
            .web_ui()
            .unwrap_or_else(|| panic!("WebUIMessageHandler has no WebUI"));
        web_ui
            .borrow_mut()
            .call_javascript_function_unsafe(function_name, values);
    }

    /// `ResolveJavascriptCallback()`.
    fn resolve_javascript_callback(&self, callback_id: &Value, response: &Value) {
        // cr.webUIResponse is a global JS function exposed from cr.js.
        self.call_javascript_function(
            "cr.webUIResponse",
            &[callback_id.clone(), Value::from(true), response.clone()],
        );
    }
}

/// A reply that waits for its background task. It stays on the thread that
/// made it: the task only carries the number.
struct PendingReply {
    core: Weak<HandlerCore>,
    callback_id: Value,
}

thread_local! {
    /// The replies of this thread that wait for their result.
    static PENDING_REPLIES: RefCell<HashMap<u64, PendingReply>> =
        RefCell::new(HashMap::new());
}

/// The number of the next reply.
static NEXT_REPLY: AtomicU64 = AtomicU64::new(0);

/// Sends the result of a background task to the thread of the handler. If the
/// task is dropped without running, the reply is removed there.
struct ReplyGuard {
    poster: RemotePoster,
    id: u64,
    result: Option<Dict>,
}

impl ReplyGuard {
    /// Sends `result` to the thread of the handler.
    fn send(mut self, result: Dict) {
        self.result = Some(result);
    }
}

impl Drop for ReplyGuard {
    fn drop(&mut self) {
        let id = self.id;
        let result = self.result.take();
        self.poster.post(move || {
            let pending = PENDING_REPLIES.with(|replies| replies.borrow_mut().remove(&id));
            if let (Some(pending), Some(result)) = (pending, result) {
                // If the handler is gone, nothing is sent.
                if let Some(core) = pending.core.upgrade() {
                    reply_sys_info(&core, &pending.callback_id, &result);
                }
            }
        });
    }
}

/// `ReplySysInfo()`: sends the figures of the page to JavaScript.
fn reply_sys_info(core: &HandlerCore, callback_id: &Value, result: &Dict) {
    core.resolve_javascript_callback(callback_id, &Value::Dict(result.clone()));
}

/// `HandleGetSysInfo()`.
///
/// # Panics
///
/// Panics if the message does not have exactly one string argument, which the
/// C++ `NOTREACHED()` also treats as a fault.
fn handle_get_sys_info(core: &Rc<HandlerCore>, list: &List) {
    core.allow_javascript();
    let callback_id = match list.as_slice() {
        [callback_id @ Value::String(_)] => callback_id.clone(),
        _ => panic!("getSysInfo takes one string argument"),
    };

    let id = NEXT_REPLY.fetch_add(1, Ordering::Relaxed);
    PENDING_REPLIES.with(|replies| {
        replies.borrow_mut().insert(
            id,
            PendingReply {
                core: Rc::downgrade(core),
                callback_id,
            },
        );
    });
    let guard = ReplyGuard {
        poster: core.poster.clone(),
        id,
        result: None,
    };
    let reader = Arc::clone(&core.reader);
    (core.background)(Box::new(move || {
        let result = get_sys_info(&reader);
        guard.send(result);
    }));
}

/// `SysInternalsMessageHandler`.
///
/// The JavaScript state of the handler is kept in a core that the replies can
/// reach, so the trait methods that use the state are overridden. The
/// `WebUIMessageHandlerState` is still the state of the trait, and it is not
/// read here.
pub struct SysInternalsMessageHandler {
    state: WebUIMessageHandlerState,
    core: Rc<HandlerCore>,
}

impl SysInternalsMessageHandler {
    /// `SysInternalsMessageHandler()`. Replies are posted to `poster`, and the
    /// system is read with `source`. `background` runs a task on a background
    /// thread.
    pub fn new(
        poster: RemotePoster,
        source: Arc<dyn SysInfoSource>,
        background: BackgroundRunner,
    ) -> Self {
        Self {
            state: WebUIMessageHandlerState::default(),
            core: Rc::new(HandlerCore {
                javascript_allowed: Cell::new(false),
                web_ui: RefCell::new(None),
                reader: Arc::new(SysInfoReader::new(source)),
                background,
                poster,
            }),
        }
    }
}

impl WebUIMessageHandler for SysInternalsMessageHandler {
    fn state(&self) -> &WebUIMessageHandlerState {
        &self.state
    }

    fn state_mut(&mut self) -> &mut WebUIMessageHandlerState {
        &mut self.state
    }

    /// `RegisterMessages()`.
    ///
    /// # Panics
    ///
    /// Panics if the handler has no WebUI, as the C++ `web_ui()->` does.
    fn register_messages(&mut self) {
        let web_ui = self
            .web_ui()
            .unwrap_or_else(|| panic!("RegisterMessages without a WebUI"));
        let core = Rc::clone(&self.core);
        web_ui.borrow_mut().register_message_callback(
            "getSysInfo",
            Rc::new(move |list: &List| handle_get_sys_info(&core, list)),
        );
    }

    fn web_ui(&self) -> Option<Rc<RefCell<dyn WebUI>>> {
        self.core.web_ui()
    }

    fn set_web_ui(&mut self, web_ui: Option<Weak<RefCell<dyn WebUI>>>) {
        *self.core.web_ui.borrow_mut() = web_ui;
    }

    fn is_javascript_allowed(&self) -> bool {
        self.core.is_javascript_allowed()
    }

    fn allow_javascript(&mut self) {
        self.core.allow_javascript();
    }

    fn disallow_javascript(&mut self) {
        self.core.javascript_allowed.set(false);
    }

    fn call_javascript_function(&self, function_name: &str, values: &[Value]) {
        self.core.call_javascript_function(function_name, values);
    }
}
