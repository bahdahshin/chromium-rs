// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ash/arc/tracing/arc_system_stat_collector.h` and
//! `.cc`.
//!
//! [`ArcSystemStatCollector`] collects system statistics (swap, memory, GPU
//! memory, CPU temperature, frequency and power) and appends them to an
//! [`ArcSystemModel`]. The samples are kept in a circular buffer.
//!
//! The C++ reads the files on a background sequence and handles the result on
//! the UI thread, from a repeating timer. Here the owner calls
//! [`ArcSystemStatCollector::schedule_system_stat_update`] at the interval
//! [`SYSTEM_STAT_UPDATE_INTERVAL`], and the read runs on the calling thread.
//! The context is handed over the same way as in C++.

use crate::arc_system_model::ArcSystemModel;
use chrome_browser_s1::arc_value_event::{ArcValueEvent, ArcValueEventType, ValueEvents};
use chromium_base::strings::{match_pattern, string_to_int, trim_ascii_whitespace};
use chromium_base::time::{Clock, TimeDelta, TimeTicks};
use chromium_base::value::{Dict, JsonOptions, Value};
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// Interval to update system stats.
pub const SYSTEM_STAT_UPDATE_INTERVAL: TimeDelta = TimeDelta::from_millis(10);

const ZRAM_PATH: &str = "/sys/block/zram0/stat";
const MEMORY_INFO_PATH: &str = "/proc/meminfo";
const GEM_INFO_PATH: &str = if cfg!(any(target_arch = "arm", target_arch = "aarch64")) {
    "/run/debugfs_gpu/exynos_gem_objects"
} else {
    "/run/debugfs_gpu/i915_gem_objects"
};
const CPU_FREQUENCY_PATH: &str = "/sys/devices/system/cpu/cpu0/cpufreq/scaling_cur_freq";

const POWERCAP_PATH: &str = "/sys/class/powercap";
const INTEL_RAPL_QUERY: &str = "intel-rapl:*";
const ENERGY_PATH: &str = "energy_uj";
const LONG_TERM_CONSTRAINT_PATH: &str = "constraint_0_power_limit_uw";
const NAME_PATH: &str = "name";

const PACKAGE_POWER_DOMAIN_NAME: &str = "package-0";
const CPU_POWER_DOMAIN_NAME: &str = "core";
const GPU_POWER_DOMAIN_NAME: &str = "uncore";
const MEMORY_POWER_DOMAIN_NAME: &str = "dram";

const KEY_CPU_FREQUENCY: &str = "cpu_frequency";
const KEY_CPU_POWER: &str = "cpu_power";
const KEY_CPU_TEMPERATURE: &str = "cpu_temperature";
const KEY_GEM_OBJECTS: &str = "gem_objects";
const KEY_GEM_SIZE_KB: &str = "gem_size_kb";
const KEY_GPU_POWER: &str = "gpu_power";
const KEY_MAX_INTERVAL: &str = "max_interval";
const KEY_MEMORY_POWER: &str = "memory_power";
const KEY_MEM_TOTAL_KB: &str = "mem_total_kb";
const KEY_MEM_USED_KB: &str = "mem_used_kb";
const KEY_PACKAGE_POWER_CONSTRAINT: &str = "package_power_constraint";
const KEY_SAMPLES: &str = "samples";
const KEY_SWAP_SECTORS_READ: &str = "swap_sectors_read";
const KEY_SWAP_SECTORS_WRITE: &str = "swap_sectors_write";
const KEY_SWAP_WAITING_TIME_MS: &str = "swap_waiting_time_ms";
const KEY_TIMESTAMP: &str = "timestamp";

/// The readers of the system stat files. The numbers are the indices into the
/// readers of [`SystemReadersContext`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SystemReader {
    Zram = 0,
    MemoryInfo,
    GemInfo,
    CpuTemperature,
    CpuFrequency,
    CpuEnergy,
    GpuEnergy,
    MemoryEnergy,
    PackagePowerConstraint,
}

const SYSTEM_READER_TOTAL: usize = 9;

/// Values read from the system files in one update.
#[derive(Clone, Copy, Debug)]
struct RuntimeFrame {
    timestamp: TimeTicks,
    /// Read sectors, written sectors and total time in milliseconds.
    zram_stat: [i64; 3],
    /// Total and available memory in kilobytes.
    mem_info: [i64; 2],
    /// Objects and used bytes.
    gem_info: [i64; 2],
    /// Temperature of the CPU, either the package or Core 0.
    cpu_temperature: i64,
    /// CPU frequency.
    cpu_frequency: i64,
    /// CPU energy in micro-joules for Intel platforms.
    cpu_energy: i64,
    /// GPU energy in micro-joules for some Intel platforms.
    gpu_energy: i64,
    /// Memory energy in micro-joules for some Intel platforms.
    memory_energy: i64,
    /// Power constraint for the CPU package.
    package_power_constraint: i64,
}

impl Default for RuntimeFrame {
    fn default() -> Self {
        Self {
            timestamp: TimeTicks::default(),
            zram_stat: [0; 3],
            mem_info: [0; 2],
            gem_info: [0; 2],
            cpu_temperature: i64::from(i32::MIN),
            cpu_frequency: 0,
            cpu_energy: 0,
            gpu_energy: 0,
            memory_energy: 0,
            package_power_constraint: 0,
        }
    }
}

/// One sample of the circular buffer.
#[derive(Clone, Copy, Debug)]
struct Sample {
    timestamp: TimeTicks,
    swap_sectors_read: i32,
    swap_sectors_write: i32,
    swap_waiting_time_ms: i32,
    mem_total_kb: i32,
    mem_used_kb: i32,
    gem_objects: i32,
    gem_size_kb: i32,
    cpu_temperature: i32,
    cpu_frequency: i32,
    /// Power in milli-watts.
    cpu_power: i32,
    gpu_power: i32,
    memory_power: i32,
    /// Constraint in milli-watts.
    package_power_constraint: i32,
}

impl Default for Sample {
    fn default() -> Self {
        Self {
            timestamp: TimeTicks::default(),
            swap_sectors_read: 0,
            swap_sectors_write: 0,
            swap_waiting_time_ms: 0,
            mem_total_kb: 0,
            mem_used_kb: 0,
            gem_objects: 0,
            gem_size_kb: 0,
            cpu_temperature: i32::MIN,
            cpu_frequency: 0,
            cpu_power: 0,
            gpu_power: 0,
            memory_power: 0,
            package_power_constraint: 0,
        }
    }
}

/// The open files, and the frame that is being read.
struct SystemReadersContext {
    system_readers: [Option<File>; SYSTEM_READER_TOTAL],
    current_frame: RuntimeFrame,
}

impl SystemReadersContext {
    fn new() -> Self {
        Self {
            system_readers: std::array::from_fn(|_| None),
            current_frame: RuntimeFrame::default(),
        }
    }

    fn reader(&self, reader: SystemReader) -> Option<&File> {
        self.system_readers
            .get(reader as usize)
            .and_then(Option::as_ref)
    }

    fn set_reader(&mut self, reader: SystemReader, file: Option<File>) {
        if let Some(slot) = self.system_readers.get_mut(reader as usize) {
            *slot = file;
        }
    }
}

/// Returns the reader that is open, for reading.
fn reader_mut(
    readers: &mut [Option<File>; SYSTEM_READER_TOTAL],
    reader: SystemReader,
) -> Option<&mut File> {
    readers.get_mut(reader as usize).and_then(Option::as_mut)
}

/// Returns true for the whitespace that separates the fields of a stat file.
fn is_whitespace(byte: u8) -> bool {
    matches!(byte, b' ' | b'\t' | b'\n')
}

fn is_digit(byte: u8) -> bool {
    byte.is_ascii_digit()
}

/// Returns true at the end of a field: whitespace or the terminating NUL.
fn is_end(byte: u8) -> bool {
    is_whitespace(byte) || byte == 0
}

/// Detects the path of the stat file that holds the temperature of the CPU.
/// The temperature of the package is preferred. Otherwise, the temperature of
/// CPU core 0 is used. Returns an empty path if none is found.
///
/// The package temperature is the weighted average of the cores, see
/// www.intel.com/content/www/us/en/support/articles/000058845/processors.html.
fn detect_cpu_temperature_path() -> PathBuf {
    let mut path = PathBuf::new();
    let Ok(hwmon_dirs) = std::fs::read_dir("/sys/class/hwmon/") else {
        return path;
    };
    for hwmon in hwmon_dirs.flatten() {
        let hwmon_path = hwmon.path();
        let is_hwmon = hwmon
            .file_name()
            .to_str()
            .is_some_and(|name| match_pattern(name, "hwmon*"));
        if !is_hwmon || !hwmon_path.is_dir() {
            continue;
        }
        let Ok(label_files) = std::fs::read_dir(&hwmon_path) else {
            continue;
        };
        for label in label_files.flatten() {
            let label_path = label.path();
            let is_label = label
                .file_name()
                .to_str()
                .is_some_and(|name| match_pattern(name, "temp*_label"));
            if !is_label || !label_path.is_file() {
                continue;
            }
            let Ok(label_bytes) = std::fs::read(&label_path) else {
                continue;
            };
            // TRIM_TRAILING: only the end is trimmed.
            let mut label_text = label_bytes.as_slice();
            while let Some((last, rest)) = label_text.split_last() {
                if !matches!(*last, b' ' | b'\t' | b'\n' | 0x0b | 0x0c | b'\r') {
                    break;
                }
                label_text = rest;
            }
            let package_temp = label_text == b"Package id 0";
            if label_text != b"Core 0" && label_text != b"Physical id 0" && !package_temp {
                continue;
            }
            // A path that is not UTF-8 is skipped.
            let Some(label_str) = label_path.to_str() else {
                continue;
            };
            let input_path = PathBuf::from(label_str.replace("label", "input"));
            if !input_path.exists() {
                continue;
            }
            path = input_path;

            // The ideal source is found, so there is no need to look further.
            // Core 0 would need all the labels to be read.
            if package_temp {
                return path;
            }
        }
        if !path.as_os_str().is_empty() {
            return path;
        }
    }
    path
}

/// The path of the CPU temperature file. It is detected once, on first use.
fn cpu_temperature_path() -> &'static Path {
    static PATH: OnceLock<PathBuf> = OnceLock::new();
    PATH.get_or_init(detect_cpu_temperature_path).as_path()
}

/// Reads a field that must not be negative. Returns false if it is missing,
/// not an integer, or negative.
fn read_non_negative_int(root: &Dict, key: &str, out: &mut i32) -> bool {
    match root.get(key).and_then(Value::as_int) {
        Some(value) if value >= 0 => {
            *out = value;
            true
        }
        _ => false,
    }
}

/// Opens the Intel power counters. Must be called on the background side.
fn init_intel_power(context: &mut SystemReadersContext) {
    let powercap_path = Path::new(POWERCAP_PATH);
    if !powercap_path.exists() {
        return;
    }
    let Ok(entries) = std::fs::read_dir(powercap_path) else {
        return;
    };
    for entry in entries.flatten() {
        let matches_query = entry
            .file_name()
            .to_str()
            .is_some_and(|name| match_pattern(name, INTEL_RAPL_QUERY));
        let dir = entry.path();
        if !matches_query || !dir.is_dir() {
            continue;
        }

        let domain_file_path = dir.join(NAME_PATH);
        let Ok(domain_bytes) = std::fs::read(&domain_file_path) else {
            continue;
        };
        let Ok(domain_text) = std::str::from_utf8(&domain_bytes) else {
            continue;
        };
        let domain_name = trim_ascii_whitespace(domain_text);

        let (reader, component) = if domain_name == PACKAGE_POWER_DOMAIN_NAME {
            (
                SystemReader::PackagePowerConstraint,
                LONG_TERM_CONSTRAINT_PATH,
            )
        } else if domain_name == CPU_POWER_DOMAIN_NAME {
            (SystemReader::CpuEnergy, ENERGY_PATH)
        } else if domain_name == GPU_POWER_DOMAIN_NAME {
            (SystemReader::GpuEnergy, ENERGY_PATH)
        } else if domain_name == MEMORY_POWER_DOMAIN_NAME {
            (SystemReader::MemoryEnergy, ENERGY_PATH)
        } else {
            // Another power counter, which is ignored.
            continue;
        };

        if context.reader(reader).is_some() {
            // A duplicate counter is ignored.
            continue;
        }

        let counter_file_path = dir.join(component);
        context.set_reader(reader, File::open(counter_file_path).ok());
    }
}

/// Creates the context and opens the files. Must be called on the background
/// side.
fn init_on_background_thread() -> Box<SystemReadersContext> {
    let mut context = Box::new(SystemReadersContext::new());

    context.set_reader(SystemReader::Zram, File::open(ZRAM_PATH).ok());
    context.set_reader(SystemReader::MemoryInfo, File::open(MEMORY_INFO_PATH).ok());

    // The GEM file is read on ARM only.
    if cfg!(any(target_arch = "arm", target_arch = "aarch64")) {
        context.set_reader(SystemReader::GemInfo, File::open(GEM_INFO_PATH).ok());
    }

    context.set_reader(
        SystemReader::CpuTemperature,
        File::open(cpu_temperature_path()).ok(),
    );
    context.set_reader(
        SystemReader::CpuFrequency,
        File::open(CPU_FREQUENCY_PATH).ok(),
    );

    init_intel_power(&mut context);

    context
}

/// Reads one value from a reader. Returns `default_value` if the reader is not
/// open or the file cannot be parsed.
fn read_one_value(
    readers: &mut [Option<File>; SYSTEM_READER_TOTAL],
    reader: SystemReader,
    default_value: i64,
) -> i64 {
    let mut out = [0i64; 1];
    let parsed = match reader_mut(readers, reader) {
        Some(file) => parse_stat_file(file, ArcSystemStatCollector::ONE_VALUE_COLUMNS, &mut out),
        None => false,
    };
    if parsed {
        let [value] = out;
        value
    } else {
        default_value
    }
}

/// Reads the system stat files into the frame of the context. The context is
/// returned, so that it can be handed back to the owner.
fn read_system_stat_on_background_thread(
    mut context: Box<SystemReadersContext>,
    now: TimeTicks,
) -> Box<SystemReadersContext> {
    let readers = &mut context.system_readers;
    let frame = &mut context.current_frame;

    frame.timestamp = now;

    let zram_ok = match reader_mut(readers, SystemReader::Zram) {
        Some(file) => parse_stat_file(
            file,
            ArcSystemStatCollector::ZRAM_STAT_COLUMNS,
            &mut frame.zram_stat,
        ),
        None => false,
    };
    if !zram_ok {
        frame.zram_stat = [0; 3];
    }

    let mem_ok = match reader_mut(readers, SystemReader::MemoryInfo) {
        Some(file) => parse_stat_file(
            file,
            ArcSystemStatCollector::MEM_INFO_COLUMNS,
            &mut frame.mem_info,
        ),
        None => false,
    };
    if !mem_ok {
        frame.mem_info = [0; 2];
    }

    let gem_ok = match reader_mut(readers, SystemReader::GemInfo) {
        Some(file) => parse_stat_file(
            file,
            ArcSystemStatCollector::GEM_INFO_COLUMNS,
            &mut frame.gem_info,
        ),
        None => false,
    };
    if !gem_ok {
        frame.gem_info = [0; 2];
    }

    frame.cpu_temperature =
        read_one_value(readers, SystemReader::CpuTemperature, i64::from(i32::MIN));
    frame.cpu_frequency = read_one_value(readers, SystemReader::CpuFrequency, 0);
    frame.package_power_constraint =
        read_one_value(readers, SystemReader::PackagePowerConstraint, 0);
    frame.cpu_energy = read_one_value(readers, SystemReader::CpuEnergy, 0);
    frame.gpu_energy = read_one_value(readers, SystemReader::GpuEnergy, 0);
    frame.memory_energy = read_one_value(readers, SystemReader::MemoryEnergy, 0);

    context
}

/// Parses a stat file that holds decimal numbers separated by whitespace and
/// text fields. No memory is allocated for the parsing.
///
/// `columns` lists the indices of the fields to parse, and it ends with a
/// negative number. The values are written to `output` in that order, so
/// `output` must have one entry per column. Returns false if a column is not a
/// number, or the fields do not end as expected, or `output` is too short.
///
/// The file is read from the start, as one read of at most 127 bytes. The
/// data is read as if it ended with a NUL byte. The digits are added with
/// wrapping arithmetic.
pub fn parse_stat_file<R: Read + Seek>(file: &mut R, columns: &[i32], output: &mut [i64]) -> bool {
    if file.seek(SeekFrom::Start(0)).is_err() {
        return false;
    }
    let mut raw = [0u8; 127];
    let Ok(read_bytes) = file.read(&mut raw) else {
        return false;
    };
    let data = raw.get(..read_bytes).unwrap_or(&[]);
    // The byte at `index`, with NUL after the end of the data.
    let byte = |index: usize| data.get(index).copied().unwrap_or(0);

    let mut scan = 0usize;
    let mut column_index: i32 = 0;
    let mut column_pos = 0usize;
    let mut out_pos = 0usize;
    loop {
        // Skip whitespace.
        while is_whitespace(byte(scan)) {
            scan += 1;
        }
        let wanted = columns.get(column_pos).copied().unwrap_or(-1);
        if wanted != column_index {
            // Skip this field. It may be digits or text.
            while byte(scan) != 0 && !is_whitespace(byte(scan)) {
                scan += 1;
            }
        } else {
            let mut value: i64 = 0;
            while is_digit(byte(scan)) {
                value = value
                    .wrapping_mul(10)
                    .wrapping_add(i64::from(byte(scan) - b'0'));
                scan += 1;
            }
            let Some(slot) = output.get_mut(out_pos) else {
                return false;
            };
            *slot = value;
            out_pos += 1;
            column_pos += 1;
            if columns.get(column_pos).copied().unwrap_or(-1) < 0 {
                // All columns are read.
                return is_end(byte(scan));
            }
        }
        if !is_whitespace(byte(scan)) {
            return false;
        }
        column_index += 1;
    }
}

/// Collects system statistics and appends them to an [`ArcSystemModel`].
pub struct ArcSystemStatCollector {
    /// True between [`Self::start`] and [`Self::stop`]. The C++ timer is the
    /// owner's schedule in this port.
    timer_running: bool,
    /// Limits the number of warnings for a dropped update.
    missed_update_warning_left: i32,
    /// The circular buffer of samples.
    samples: Vec<Sample>,
    write_index: usize,
    /// Used to calculate the deltas.
    previous_frame: RuntimeFrame,
    /// The maximum interval. It gives the size of the circular buffer.
    max_interval: TimeDelta,
    /// The open files. It is `None` while an update is being read.
    context: Option<Box<SystemReadersContext>>,
}

impl ArcSystemStatCollector {
    /// Columns of the zram stat file: sectors read, sectors written, and the
    /// waiting time in milliseconds.
    pub const ZRAM_STAT_COLUMNS: &'static [i32] = &[2, 6, 10, -1];
    /// Columns of `/proc/meminfo`: MemTotal and MemAvailable, in kilobytes.
    pub const MEM_INFO_COLUMNS: &'static [i32] = &[1, 7, -1];
    /// Columns of the GEM objects file: objects and used bytes.
    pub const GEM_INFO_COLUMNS: &'static [i32] = &[0, 2, -1];
    /// Column of a file that holds one value, such as a temperature.
    pub const ONE_VALUE_COLUMNS: &'static [i32] = &[0, -1];

    /// Creates a collector that is not running.
    pub fn new() -> Self {
        Self {
            timer_running: false,
            missed_update_warning_left: 0,
            samples: Vec::new(),
            write_index: 0,
            previous_frame: RuntimeFrame::default(),
            max_interval: TimeDelta::ZERO,
            context: None,
        }
    }

    /// Starts sample collection. `max_interval` is the maximum interval, and it
    /// gives the size of the circular buffer.
    pub fn start(&mut self, max_interval: TimeDelta) {
        self.max_interval = max_interval;
        // A count that is not positive leaves one sample.
        let sample_count = usize::try_from(
            1i64.saturating_add(max_interval.in_micros() / SYSTEM_STAT_UPDATE_INTERVAL.in_micros()),
        )
        .unwrap_or(1)
        .max(1);
        self.samples.resize(sample_count, Sample::default());
        self.write_index = 0;
        // At most 10 warnings per session.
        self.missed_update_warning_left = 10;

        self.on_init_on_ui_thread(init_on_background_thread());
    }

    /// Stops sample collection, and releases the files.
    pub fn stop(&mut self) {
        self.timer_running = false;
        self.free_system_readers_context();
    }

    /// Appends the collected samples to `system_model`. `min_timestamp` and
    /// `max_timestamp` give the range of the samples to add.
    ///
    /// # Panics
    ///
    /// Panics if the collector is still running. Call [`Self::stop`] first.
    pub fn flush(
        &mut self,
        min_timestamp: TimeTicks,
        max_timestamp: TimeTicks,
        system_model: &mut ArcSystemModel,
    ) {
        assert!(!self.timer_running, "flush while the collector is running");
        let events = system_model.memory_events_mut();

        let mut sample_index = if self.write_index >= self.samples.len() {
            self.write_index - self.samples.len()
        } else {
            0
        };

        // The trimmers, in the order of their declaration in C++. They are
        // flushed in the reverse order at the end.
        let mut mem_total = TrimState::new(ArcValueEventType::MemTotal);
        let mut mem_used = TrimState::new(ArcValueEventType::MemUsed);
        let mut gem_objects = TrimState::new(ArcValueEventType::GemObjects);
        let mut gem_size = TrimState::new(ArcValueEventType::GemSize);
        let mut swap_read = TrimState::new(ArcValueEventType::SwapRead);
        let mut swap_write = TrimState::new(ArcValueEventType::SwapWrite);
        let mut swap_wait = TrimState::new(ArcValueEventType::SwapWait);
        let mut cpu_temperature = TrimState::new(ArcValueEventType::CpuTemperature);
        let mut cpu_frequency = TrimState::new(ArcValueEventType::CpuFrequency);
        let mut package_power_constraint =
            TrimState::new(ArcValueEventType::PackagePowerConstraint);
        let mut cpu_power = TrimState::new(ArcValueEventType::CpuPower);
        let mut gpu_power = TrimState::new(ArcValueEventType::GpuPower);
        let mut memory_power = TrimState::new(ArcValueEventType::MemoryPower);

        while !self.samples.is_empty() && sample_index < self.write_index {
            let Some(sample_ref) = self.samples.get(sample_index % self.samples.len()) else {
                break;
            };
            let sample = *sample_ref;
            sample_index += 1;
            if sample.timestamp > max_timestamp {
                break;
            }
            if sample.timestamp < min_timestamp {
                continue;
            }
            let timestamp = (sample.timestamp - TimeTicks::default()).in_micros();
            mem_total.maybe_add(events, timestamp, sample.mem_total_kb);
            mem_used.maybe_add(events, timestamp, sample.mem_used_kb);
            gem_objects.maybe_add(events, timestamp, sample.gem_objects);
            gem_size.maybe_add(events, timestamp, sample.gem_size_kb);
            swap_read.maybe_add(events, timestamp, sample.swap_sectors_read);
            swap_write.maybe_add(events, timestamp, sample.swap_sectors_write);
            swap_wait.maybe_add(events, timestamp, sample.swap_waiting_time_ms);
            if sample.cpu_temperature > i32::MIN {
                cpu_temperature.maybe_add(events, timestamp, sample.cpu_temperature);
            }
            if sample.cpu_frequency > 0 {
                cpu_frequency.maybe_add(events, timestamp, sample.cpu_frequency);
            }
            if sample.package_power_constraint > 0 {
                package_power_constraint.maybe_add(
                    events,
                    timestamp,
                    sample.package_power_constraint,
                );
            }
            if sample.cpu_power > 0 {
                cpu_power.maybe_add(events, timestamp, sample.cpu_power);
            }
            if sample.gpu_power > 0 {
                gpu_power.maybe_add(events, timestamp, sample.gpu_power);
            }
            if sample.memory_power > 0 {
                memory_power.maybe_add(events, timestamp, sample.memory_power);
            }
        }

        // These are optional. A value is kept if a non-zero value is detected.
        package_power_constraint.reset_if_constant(events, 0);
        cpu_power.reset_if_constant(events, 0);
        gpu_power.reset_if_constant(events, 0);
        memory_power.reset_if_constant(events, 0);

        // The trimmers may break the time sequence of events of different
        // types. The time sequence of events of one type is kept.
        events.sort_by_key(|event| event.timestamp);

        // The C++ trimmers are destroyed at the end of the function, after the
        // sort. Each one then appends its last trimmed event.
        memory_power.flush(events);
        gpu_power.flush(events);
        cpu_power.flush(events);
        package_power_constraint.flush(events);
        cpu_frequency.flush(events);
        cpu_temperature.flush(events);
        swap_wait.flush(events);
        swap_write.flush(events);
        swap_read.flush(events);
        gem_size.flush(events);
        gem_objects.flush(events);
        mem_used.flush(events);
        mem_total.flush(events);
    }

    /// Serializes the model to a value, which can be passed to JavaScript.
    pub fn serialize(&self) -> Value {
        let mut root = Dict::new();
        root.insert(
            KEY_MAX_INTERVAL.to_string(),
            Value::String(self.max_interval.in_micros().to_string()),
        );

        let mut sample_list = Vec::new();
        for sample in &self.samples {
            let mut sample_value = Dict::new();
            sample_value.insert(
                KEY_TIMESTAMP.to_string(),
                Value::String(
                    (sample.timestamp - TimeTicks::default())
                        .in_micros()
                        .to_string(),
                ),
            );
            let ints = [
                (KEY_SWAP_SECTORS_READ, sample.swap_sectors_read),
                (KEY_SWAP_SECTORS_WRITE, sample.swap_sectors_write),
                (KEY_SWAP_WAITING_TIME_MS, sample.swap_waiting_time_ms),
                (KEY_MEM_TOTAL_KB, sample.mem_total_kb),
                (KEY_MEM_USED_KB, sample.mem_used_kb),
                (KEY_GEM_OBJECTS, sample.gem_objects),
                (KEY_GEM_SIZE_KB, sample.gem_size_kb),
                (KEY_CPU_TEMPERATURE, sample.cpu_temperature),
                (KEY_CPU_FREQUENCY, sample.cpu_frequency),
                (KEY_CPU_POWER, sample.cpu_power),
                (KEY_GPU_POWER, sample.gpu_power),
                (KEY_MEMORY_POWER, sample.memory_power),
                (
                    KEY_PACKAGE_POWER_CONSTRAINT,
                    sample.package_power_constraint,
                ),
            ];
            for (key, value) in ints {
                sample_value.insert(key.to_string(), Value::Int(value));
            }
            sample_list.push(Value::Dict(sample_value));
        }
        root.insert(KEY_SAMPLES.to_string(), Value::List(sample_list));

        Value::Dict(root)
    }

    /// Serializes the model to JSON, pretty printed with two spaces of
    /// indentation.
    pub fn serialize_to_json(&self) -> String {
        let root = self.serialize();
        let mut output = String::new();
        write_pretty(&root, 0, &mut output);
        output
    }

    /// Loads the model from `root`. Returns false if the data is not valid.
    /// The samples are replaced, and the ones read before an error stay.
    pub fn load_from_value(&mut self, root: &Value) -> bool {
        self.samples.clear();
        let Value::Dict(root_dict) = root else {
            return false;
        };

        let Some(max_interval) = root_dict.get(KEY_MAX_INTERVAL).and_then(Value::as_str) else {
            return false;
        };
        let Some(max_interval_mcs) = string_to_int::<i64>(max_interval) else {
            return false;
        };
        self.max_interval = TimeDelta::from_micros(max_interval_mcs);

        let Some(sample_list) = root_dict.get(KEY_SAMPLES).and_then(Value::as_list) else {
            return false;
        };

        for sample_entry in sample_list {
            let Value::Dict(entry) = sample_entry else {
                return false;
            };

            let Some(timestamp) = entry.get(KEY_TIMESTAMP).and_then(Value::as_str) else {
                return false;
            };
            let Some(timestamp_mcs) = string_to_int::<i64>(timestamp) else {
                return false;
            };

            let mut sample = Sample {
                timestamp: TimeTicks::default() + TimeDelta::from_micros(timestamp_mcs),
                ..Sample::default()
            };

            if !read_non_negative_int(entry, KEY_SWAP_SECTORS_READ, &mut sample.swap_sectors_read)
                || !read_non_negative_int(
                    entry,
                    KEY_SWAP_SECTORS_WRITE,
                    &mut sample.swap_sectors_write,
                )
                || !read_non_negative_int(
                    entry,
                    KEY_SWAP_WAITING_TIME_MS,
                    &mut sample.swap_waiting_time_ms,
                )
                || !read_non_negative_int(entry, KEY_MEM_TOTAL_KB, &mut sample.mem_total_kb)
                || !read_non_negative_int(entry, KEY_MEM_USED_KB, &mut sample.mem_used_kb)
                || !read_non_negative_int(entry, KEY_GEM_OBJECTS, &mut sample.gem_objects)
                || !read_non_negative_int(entry, KEY_GEM_SIZE_KB, &mut sample.gem_size_kb)
                || !read_non_negative_int(entry, KEY_CPU_TEMPERATURE, &mut sample.cpu_temperature)
                || !read_non_negative_int(entry, KEY_CPU_FREQUENCY, &mut sample.cpu_frequency)
                || !read_non_negative_int(entry, KEY_CPU_POWER, &mut sample.cpu_power)
                || !read_non_negative_int(entry, KEY_GPU_POWER, &mut sample.gpu_power)
                || !read_non_negative_int(entry, KEY_MEMORY_POWER, &mut sample.memory_power)
                || !read_non_negative_int(
                    entry,
                    KEY_PACKAGE_POWER_CONSTRAINT,
                    &mut sample.package_power_constraint,
                )
            {
                return false;
            }
            self.samples.push(sample);
        }

        true
    }

    /// Loads the model from JSON, which may contain comments and trailing
    /// commas. Returns false if the text is not valid.
    pub fn load_from_json(&mut self, json_data: &str) -> bool {
        match Value::from_json_with(json_data, JsonOptions::CHROMIUM_EXTENSIONS) {
            Some(root) => self.load_from_value(&root),
            None => false,
        }
    }

    /// The maximum interval.
    pub fn max_interval(&self) -> TimeDelta {
        self.max_interval
    }

    /// Reads the system stat files and appends the result as a sample. The
    /// owner calls this every [`SYSTEM_STAT_UPDATE_INTERVAL`] while the
    /// collector is running. `clock` gives the time of the read.
    ///
    /// The previous update may still hold the context. Then the update is
    /// dropped, as in C++.
    pub fn schedule_system_stat_update(&mut self, clock: &dyn Clock) {
        let Some(context) = self.context.take() else {
            // The C++ logs a warning while the count is positive, which is not
            // written here. The count is only compared with zero.
            self.missed_update_warning_left = self.missed_update_warning_left.saturating_sub(1);
            return;
        };
        let context = read_system_stat_on_background_thread(context, clock.now_ticks());
        self.update_system_stat_on_ui_thread(context);
    }

    /// Frees the context, which closes the files, if there is one.
    fn free_system_readers_context(&mut self) {
        self.context.take();
    }

    /// Takes the context that is initialized, and starts the updates.
    fn on_init_on_ui_thread(&mut self, context: Box<SystemReadersContext>) {
        assert!(self.context.is_none(), "collector is already initialized");
        self.context = Some(context);
        self.timer_running = true;
    }

    /// Adds the frame of `context` to the samples, and gives the context back.
    fn update_system_stat_on_ui_thread(&mut self, context: Box<SystemReadersContext>) {
        assert!(self.context.is_none(), "collector already holds a context");
        assert!(!self.samples.is_empty(), "collector has no samples");
        let frame = context.current_frame;
        let index = self.write_index % self.samples.len();
        let write_index = self.write_index;
        let previous_frame = self.previous_frame;
        let Some(sample) = self.samples.get_mut(index) else {
            self.context = Some(context);
            return;
        };

        sample.timestamp = frame.timestamp;
        let [mem_total, mem_available] = frame.mem_info;
        sample.mem_total_kb = mem_total as i32;
        // Total minus available.
        sample.mem_used_kb = mem_total.wrapping_sub(mem_available) as i32;
        let [gem_objects, gem_used_bytes] = frame.gem_info;
        sample.gem_objects = gem_objects as i32;
        sample.gem_size_kb = (gem_used_bytes / 1024) as i32;

        // The deltas need a previous frame, so the first update is ignored.
        if write_index != 0 {
            assert!(
                frame.timestamp > previous_frame.timestamp,
                "the time of an update must increase"
            );
            let to_milli_watts_scale =
                0.001 / (frame.timestamp - previous_frame.timestamp).in_secs_f64();
            let [zram_read, zram_write, zram_wait] = frame.zram_stat;
            let [previous_read, previous_write, previous_wait] = previous_frame.zram_stat;
            sample.swap_sectors_read = zram_read.wrapping_sub(previous_read) as i32;
            sample.swap_sectors_write = zram_write.wrapping_sub(previous_write) as i32;
            sample.swap_waiting_time_ms = zram_wait.wrapping_sub(previous_wait) as i32;

            // Energy is in micro-joules, and power is in milli-watts.
            sample.cpu_power = (frame.cpu_energy.wrapping_sub(previous_frame.cpu_energy) as f64
                * to_milli_watts_scale) as i32;
            sample.gpu_power = (frame.gpu_energy.wrapping_sub(previous_frame.gpu_energy) as f64
                * to_milli_watts_scale) as i32;
            sample.memory_power = (frame
                .memory_energy
                .wrapping_sub(previous_frame.memory_energy)
                as f64
                * to_milli_watts_scale) as i32;
            assert!(sample.cpu_power >= 0, "CPU power is negative");
            assert!(sample.gpu_power >= 0, "GPU power is negative");
            assert!(sample.memory_power >= 0, "memory power is negative");
        }
        sample.cpu_temperature = frame.cpu_temperature as i32;
        sample.cpu_frequency = frame.cpu_frequency as i32;
        // Micro-watts to milli-watts.
        sample.package_power_constraint = (frame.package_power_constraint as f64 * 0.001) as i32;
        assert!(
            sample.package_power_constraint >= 0,
            "package constraint is negative"
        );
        assert!(sample.swap_sectors_read >= 0, "swap reads are negative");
        assert!(sample.swap_sectors_write >= 0, "swap writes are negative");
        assert!(
            sample.swap_waiting_time_ms >= 0,
            "swap waiting time is negative"
        );
        assert!(sample.mem_total_kb >= 0, "total memory is negative");
        assert!(sample.mem_used_kb >= 0, "used memory is negative");

        self.previous_frame = frame;
        self.write_index += 1;
        self.context = Some(context);
    }
}

impl Default for ArcSystemStatCollector {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for ArcSystemStatCollector {
    fn drop(&mut self) {
        self.free_system_readers_context();
    }
}

/// The trimmer of `ArcValueEventTrimmer`, with the list passed to each call.
///
/// The trimmer in `chrome-browser-s1` holds the list for as long as it lives.
/// The thirteen trimmers of a flush all work on the one list, so their state is
/// kept here and the list is passed in. The steps are the same.
struct TrimState {
    r#type: ArcValueEventType,
    /// Indicates that this is the first event, which is never trimmed.
    first_event: bool,
    /// Set when the last event was trimmed.
    was_trimmed: bool,
    /// Timestamp of the last trimmed event.
    last_trimmed_timestamp: i64,
    /// Value of the last event.
    last_value: i32,
}

impl TrimState {
    fn new(r#type: ArcValueEventType) -> Self {
        Self {
            r#type,
            first_event: true,
            was_trimmed: false,
            last_trimmed_timestamp: 0,
            last_value: 0,
        }
    }

    /// Adds the event, unless it has the same value as the last one.
    fn maybe_add(&mut self, events: &mut ValueEvents, timestamp: i64, value: i32) {
        if !self.first_event && self.last_value == value {
            self.last_trimmed_timestamp = timestamp;
            self.was_trimmed = true;
            return;
        }

        self.flush(events);
        events.push(ArcValueEvent::new(timestamp, self.r#type, value));
        self.last_value = value;
        self.first_event = false;
        self.was_trimmed = false;
    }

    /// Empties the list if it holds exactly one event with `value`.
    fn reset_if_constant(&mut self, events: &mut ValueEvents, value: i32) {
        let is_constant = matches!(events.as_slice(), [only] if only.value == value);
        if !is_constant {
            return;
        }
        self.was_trimmed = false;
        events.clear();
    }

    /// If the value changed, adds the last trimmed event.
    fn flush(&mut self, events: &mut ValueEvents) {
        if self.was_trimmed {
            events.push(ArcValueEvent::new(
                self.last_trimmed_timestamp,
                self.r#type,
                self.last_value,
            ));
        }
        self.was_trimmed = false;
    }
}

/// Writes `value` as JSON, indented by two spaces per level. Scalars are
/// written as `Value::to_json` writes them.
fn write_pretty(value: &Value, depth: usize, out: &mut String) {
    let indent = |out: &mut String, level: usize| {
        for _ in 0..level {
            out.push_str("  ");
        }
    };
    match value {
        Value::Dict(dict) if !dict.is_empty() => {
            out.push_str("{\n");
            for (index, (key, item)) in dict.iter().enumerate() {
                if index > 0 {
                    out.push_str(",\n");
                }
                indent(out, depth + 1);
                out.push_str(&Value::String(key.clone()).to_json());
                out.push_str(": ");
                write_pretty(item, depth + 1, out);
            }
            out.push('\n');
            indent(out, depth);
            out.push('}');
        }
        Value::List(list) if !list.is_empty() => {
            out.push_str("[\n");
            for (index, item) in list.iter().enumerate() {
                if index > 0 {
                    out.push_str(",\n");
                }
                indent(out, depth + 1);
                write_pretty(item, depth + 1, out);
            }
            out.push('\n');
            indent(out, depth);
            out.push(']');
        }
        Value::Dict(_) => out.push_str("{}"),
        Value::List(_) => out.push_str("[]"),
        other => out.push_str(&other.to_json()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::time::TestClock;
    use std::io::Cursor;

    /// Stat file of zram: the fields of columns 2, 6 and 10 are 2384, 56696
    /// and 79.
    const ZRAM_STAT: &[u8] =
        b"    1     2  2384     3     4     5  56696     7     8     9    79\n";

    /// The first lines of /proc/meminfo, with MemTotal and MemAvailable.
    const PROC_MEMINFO: &[u8] = b"MemTotal:        8058940 kB\n\
MemFree:          314184 kB\n\
MemAvailable:    2714260 kB\n";

    /// The first lines of the GEM objects file.
    const GEM_OBJECTS: &[u8] = b"853 objects, 458256384 bytes\n\
113 unbound objects, 17240064 bytes\n";

    #[test]
    fn parse() {
        let mut zram_values = [0i64; 3];
        assert!(parse_stat_file(
            &mut Cursor::new(ZRAM_STAT),
            ArcSystemStatCollector::ZRAM_STAT_COLUMNS,
            &mut zram_values,
        ));
        assert_eq!(zram_values, [2384, 56696, 79]);

        let mut mem_values = [0i64; 2];
        assert!(parse_stat_file(
            &mut Cursor::new(PROC_MEMINFO),
            ArcSystemStatCollector::MEM_INFO_COLUMNS,
            &mut mem_values,
        ));
        assert_eq!(mem_values, [8058940, 2714260]);

        let mut gem_values = [0i64; 2];
        assert!(parse_stat_file(
            &mut Cursor::new(GEM_OBJECTS),
            ArcSystemStatCollector::GEM_INFO_COLUMNS,
            &mut gem_values,
        ));
        assert_eq!(gem_values, [853, 458256384]);

        let mut cpu_temp = [0i64; 1];
        assert!(parse_stat_file(
            &mut Cursor::new(b"52000\n".as_slice()),
            ArcSystemStatCollector::ONE_VALUE_COLUMNS,
            &mut cpu_temp,
        ));
        assert_eq!(cpu_temp, [52000]);
    }

    #[test]
    fn parse_rejects_text_in_a_column() {
        // A number followed by text is not a valid field.
        let mut value = [0i64; 1];
        assert!(!parse_stat_file(
            &mut Cursor::new(b"12abc\n".as_slice()),
            ArcSystemStatCollector::ONE_VALUE_COLUMNS,
            &mut value,
        ));
        // A short output is refused.
        let mut none: [i64; 0] = [];
        assert!(!parse_stat_file(
            &mut Cursor::new(b"7\n".as_slice()),
            ArcSystemStatCollector::ONE_VALUE_COLUMNS,
            &mut none,
        ));
    }

    #[test]
    fn parse_empty_file_gives_zero() {
        // An empty file reads as a NUL byte, so the first column is zero.
        let mut value = [7i64; 1];
        assert!(parse_stat_file(
            &mut Cursor::new(b"".as_slice()),
            ArcSystemStatCollector::ONE_VALUE_COLUMNS,
            &mut value,
        ));
        assert_eq!(value, [0]);
    }

    /// A model, as JSON, with one sample. Each value is written without a
    /// negative number.
    const SYSTEM_STAT_COLLECTOR_JSON: &str = r#"{
  // Comments are allowed.
  "max_interval": "1000000",
  "samples": [
    {
      "timestamp": "5000",
      "swap_sectors_read": 1,
      "swap_sectors_write": 2,
      "swap_waiting_time_ms": 3,
      "mem_total_kb": 8058940,
      "mem_used_kb": 5344680,
      "gem_objects": 853,
      "gem_size_kb": 447516,
      "cpu_temperature": 52000,
      "cpu_frequency": 1800000,
      "cpu_power": 4000,
      "gpu_power": 500,
      "memory_power": 300,
      "package_power_constraint": 15000
    },
    {
      "timestamp": "15000",
      "swap_sectors_read": 0,
      "swap_sectors_write": 0,
      "swap_waiting_time_ms": 0,
      "mem_total_kb": 8058940,
      "mem_used_kb": 5000000,
      "gem_objects": 850,
      "gem_size_kb": 400000,
      "cpu_temperature": 51000,
      "cpu_frequency": 1700000,
      "cpu_power": 3900,
      "gpu_power": 400,
      "memory_power": 200,
      "package_power_constraint": 15000
    }
  ]
}"#;

    #[test]
    fn serialize() {
        let mut collector = ArcSystemStatCollector::new();
        assert!(collector.load_from_json(SYSTEM_STAT_COLLECTOR_JSON));
        let json_content_restored = collector.serialize_to_json();
        assert!(!json_content_restored.is_empty());
        let root =
            Value::from_json_with(SYSTEM_STAT_COLLECTOR_JSON, JsonOptions::CHROMIUM_EXTENSIONS);
        let root_restored =
            Value::from_json_with(&json_content_restored, JsonOptions::CHROMIUM_EXTENSIONS);
        assert!(root.is_some());
        assert_eq!(root, root_restored);
    }

    #[test]
    fn load_rejects_negative_and_missing_fields() {
        let mut collector = ArcSystemStatCollector::new();
        let negative =
            SYSTEM_STAT_COLLECTOR_JSON.replace("\"cpu_power\": 4000", "\"cpu_power\": -1");
        assert!(!collector.load_from_json(&negative));
        let missing = SYSTEM_STAT_COLLECTOR_JSON.replace("\"samples\"", "\"other\"");
        assert!(!collector.load_from_json(&missing));
        assert!(!collector.load_from_json("[1]"));
        assert!(!collector.load_from_json("not json"));
    }

    #[test]
    fn schedule_and_flush_collect_samples() {
        let clock = TestClock::default();
        let mut collector = ArcSystemStatCollector::new();
        collector.start(TimeDelta::from_millis(100));
        assert_eq!(collector.max_interval(), TimeDelta::from_millis(100));

        // The first update is ignored for the deltas. The clock moves between
        // the updates, so that the deltas have a positive time.
        clock.advance(TimeDelta::from_millis(10));
        collector.schedule_system_stat_update(&clock);
        clock.advance(TimeDelta::from_millis(10));
        collector.schedule_system_stat_update(&clock);
        collector.stop();

        let mut model = ArcSystemModel::new();
        collector.flush(TimeTicks::default(), TimeTicks::MAX, &mut model);
        // Both samples hold the same memory total, so the second one is trimmed.
        // The last trimmed event is added at the end when the trimmer is flushed.
        let mem_total: Vec<&ArcValueEvent> = model
            .memory_events()
            .iter()
            .filter(|event| event.r#type == ArcValueEventType::MemTotal)
            .collect();
        // The value depends on the machine, so only the count is checked.
        assert_eq!(mem_total.len(), 2);
    }

    #[test]
    fn stop_drops_the_update() {
        let clock = TestClock::default();
        let mut collector = ArcSystemStatCollector::new();
        collector.start(TimeDelta::from_millis(100));
        collector.stop();
        // A stopped collector has no context, so the update is dropped.
        collector.schedule_system_stat_update(&clock);
        let mut model = ArcSystemModel::new();
        collector.flush(TimeTicks::default(), TimeTicks::default(), &mut model);
        assert!(model.memory_events().is_empty());
    }

    #[test]
    fn trim_state_flush_keeps_last_trimmed_event() {
        let mut events = ValueEvents::new();
        let mut state = TrimState::new(ArcValueEventType::MemUsed);
        state.maybe_add(&mut events, 100, 1);
        state.maybe_add(&mut events, 101, 1);
        state.maybe_add(&mut events, 102, 1);
        assert_eq!(events.len(), 1);
        state.flush(&mut events);
        assert_eq!(
            events,
            vec![
                ArcValueEvent::new(100, ArcValueEventType::MemUsed, 1),
                ArcValueEvent::new(102, ArcValueEventType::MemUsed, 1),
            ]
        );
    }

    #[test]
    fn reset_if_constant_empties_single_zero() {
        let mut events = ValueEvents::new();
        let mut state = TrimState::new(ArcValueEventType::CpuPower);
        state.maybe_add(&mut events, 1, 0);
        state.reset_if_constant(&mut events, 0);
        assert!(events.is_empty());
    }

    #[test]
    fn write_pretty_matches_compact_contents() {
        let mut dict = Dict::new();
        dict.insert("a".to_string(), Value::List(vec![Value::Int(1)]));
        dict.insert("b".to_string(), Value::Dict(Dict::new()));
        let mut out = String::new();
        write_pretty(&Value::Dict(dict), 0, &mut out);
        assert_eq!(out, "{\n  \"a\": [\n    1\n  ],\n  \"b\": {}\n}");
    }
}
