// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/public/common/profiling.{h,cc}`: starting, stopping and
//! flushing the heap profiler of a process.
//!
//! The C++ calls `base::debug` for the profiler itself. That is the
//! `ProfilerBackend` trait here. The flush thread of the C++ code is a
//! `std::thread`, and it calls the backend every `--profiling-flush` seconds
//! while the process is being profiled.

use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::thread::JoinHandle;
use std::time::Duration;

use chromium_base::command_line::CommandLine;

/// `switches::kProfilingAtStart` (`base/base_switches.h`).
pub const PROFILING_AT_START: &str = "profiling-at-start";
/// `switches::kProfilingFile` (`base/base_switches.h`).
pub const PROFILING_FILE: &str = "profiling-file";
/// `switches::kProfilingFlush` (`base/base_switches.h`).
pub const PROFILING_FLUSH: &str = "profiling-flush";
/// `switches::kProcessType` (`content/public/common/content_switches.cc`).
pub const PROCESS_TYPE: &str = "type";

/// The seconds between two flushes when `--profiling-flush` is given without
/// a value.
const PROFILING_FLUSH_SECONDS: i32 = 10;

/// The calls that the C++ code makes to `base::debug` for the profiler.
pub trait ProfilerBackend: Send + Sync {
    /// `base::debug::StartProfiling(profile_name)`.
    fn start_profiling(&self, profile_name: &str);
    /// `base::debug::StopProfiling()`.
    fn stop_profiling(&self);
    /// `base::debug::BeingProfiled()`.
    fn being_profiled(&self) -> bool;
    /// `base::debug::FlushProfiling()`.
    fn flush_profiling(&self);
}

/// The flush thread of the C++ code (`ProfilingThreadControl`). It is started
/// by `start` and stopped by `stop`. Stopping joins the thread.
#[derive(Default)]
struct ProfilingThreadControl {
    thread: Mutex<Option<FlushThread>>,
}

struct FlushThread {
    /// Set to true when the thread must exit. The condition variable wakes
    /// the thread from its wait.
    stop: Arc<(Mutex<bool>, Condvar)>,
    handle: JoinHandle<()>,
}

impl ProfilingThreadControl {
    /// `ProfilingThreadControl::Start`: does nothing if the thread runs.
    fn start(&self, backend: Arc<dyn ProfilerBackend>, flush_seconds: i32) {
        let Ok(mut thread) = self.thread.lock() else {
            return;
        };
        if thread.is_some() {
            return;
        }
        let stop = Arc::new((Mutex::new(false), Condvar::new()));
        let thread_stop = Arc::clone(&stop);
        let handle = std::thread::spawn(move || {
            flush_profiling_data(backend.as_ref(), flush_seconds, &thread_stop);
        });
        *thread = Some(FlushThread { stop, handle });
    }

    /// `ProfilingThreadControl::Stop`: does nothing if the thread is not
    /// running.
    fn stop(&self) {
        let Ok(mut thread) = self.thread.lock() else {
            return;
        };
        let Some(flush_thread) = thread.take() else {
            return;
        };
        {
            let (stopped, signal) = &*flush_thread.stop;
            if let Ok(mut stopped) = stopped.lock() {
                *stopped = true;
            }
            signal.notify_all();
        }
        // The thread exits once it sees the stop flag.
        let _ = flush_thread.handle.join();
    }
}

/// `FlushProfilingData`: flushes while the process is being profiled, and
/// waits `flush_seconds` between two flushes. When profiling has stopped, the
/// C++ code does not post another flush, so this thread waits for the stop
/// request only.
fn flush_profiling_data(
    backend: &dyn ProfilerBackend,
    flush_seconds: i32,
    stop: &(Mutex<bool>, Condvar),
) {
    let period = Duration::from_secs(u64::try_from(flush_seconds).unwrap_or(0));
    let (stopped, signal) = stop;
    while backend.being_profiled() {
        backend.flush_profiling();
        let Ok(guard) = stopped.lock() else {
            return;
        };
        let Ok((guard, _)) =
            signal.wait_timeout_while(guard, period, |stop_requested| !*stop_requested)
        else {
            return;
        };
        if *guard {
            return;
        }
    }
    // Profiling has stopped: wait until the stop request arrives.
    let Ok(mut guard) = stopped.lock() else {
        return;
    };
    while !*guard {
        match signal.wait(guard) {
            Ok(next) => guard = next,
            Err(_) => return,
        }
    }
}

/// `atoi`: the leading decimal number of `text`, after white space and an
/// optional sign. Zero if there is none. Values that do not fit in `i32` are
/// clamped.
fn atoi(text: &str) -> i32 {
    let bytes = text.as_bytes();
    let mut index = 0;
    while let Some(byte) = bytes.get(index) {
        if matches!(byte, b' ' | b'\t' | b'\n' | b'\r' | 0x0b | 0x0c) {
            index += 1;
        } else {
            break;
        }
    }
    let mut negative = false;
    if let Some(sign) = bytes.get(index) {
        if *sign == b'-' || *sign == b'+' {
            negative = *sign == b'-';
            index += 1;
        }
    }
    let mut value: i64 = 0;
    while let Some(digit) = bytes.get(index).copied().filter(u8::is_ascii_digit) {
        value = value
            .saturating_mul(10)
            .saturating_add(i64::from(digit - b'0'));
        index += 1;
    }
    let value = if negative { -value } else { value };
    i32::try_from(value).unwrap_or(if negative { i32::MIN } else { i32::MAX })
}

/// `content::Profiling`: the heap profiler of this process. Every function is
/// a member of the C++ class, which has only static functions.
pub struct Profiling {
    backend: Arc<dyn ProfilerBackend>,
}

/// `GetProfilingThreadControl`: the flush thread of the process, made on first
/// use.
fn get_profiling_thread_control() -> &'static ProfilingThreadControl {
    static FLUSH_THREAD_CONTROL: OnceLock<ProfilingThreadControl> = OnceLock::new();
    FLUSH_THREAD_CONTROL.get_or_init(ProfilingThreadControl::default)
}

impl Profiling {
    pub fn new(backend: Arc<dyn ProfilerBackend>) -> Self {
        Self { backend }
    }

    /// `Profiling::ProcessStarted`: starts the profiler if `--profiling-at-start`
    /// names the type of this process.
    pub fn process_started(&self, command_line: &CommandLine) {
        let process_type = command_line.switch_value(PROCESS_TYPE);
        if command_line.has_switch(PROFILING_AT_START) {
            let process_type_to_start = command_line.switch_value(PROFILING_AT_START);
            if process_type == process_type_to_start {
                self.start(command_line);
            }
        }
    }

    /// `Profiling::Start`: starts the profiler, and the flush thread if
    /// `--profiling-flush` is given.
    pub fn start(&self, command_line: &CommandLine) {
        let flush = command_line.has_switch(PROFILING_FLUSH);
        self.backend
            .start_profiling(&get_profile_name(command_line));
        if flush {
            let flush_value = command_line.switch_value(PROFILING_FLUSH);
            let flush_seconds = if flush_value.is_empty() {
                PROFILING_FLUSH_SECONDS
            } else {
                atoi(flush_value)
            };
            debug_assert!(flush_seconds > 0);
            get_profiling_thread_control().start(Arc::clone(&self.backend), flush_seconds);
        }
    }

    /// `Profiling::Stop`: stops the flush thread, then the profiler.
    pub fn stop(&self) {
        get_profiling_thread_control().stop();
        self.backend.stop_profiling();
    }

    /// `Profiling::BeingProfiled`.
    pub fn being_profiled(&self) -> bool {
        self.backend.being_profiled()
    }

    /// `Profiling::Toggle`.
    pub fn toggle(&self, command_line: &CommandLine) {
        if self.being_profiled() {
            self.stop();
        } else {
            self.start(command_line);
        }
    }
}

/// `GetProfileName`: the `--profiling-file` value, or `chrome-profile-{type}-{pid}`.
/// Only `{type}` is replaced, as in the C++ code.
fn get_profile_name(command_line: &CommandLine) -> String {
    let profile_name = if command_line.has_switch(PROFILING_FILE) {
        command_line.switch_value(PROFILING_FILE).to_owned()
    } else {
        "chrome-profile-{type}-{pid}".to_owned()
    };
    let process_type = command_line.switch_value(PROCESS_TYPE);
    let process_type = if process_type.is_empty() {
        "browser"
    } else {
        process_type
    };
    profile_name.replace("{type}", process_type)
}
