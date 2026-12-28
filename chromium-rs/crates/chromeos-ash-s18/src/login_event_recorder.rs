// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/metrics/login_event_recorder.h` and `.cc`.
//!
//! The C++ runs the file writes and the UMA recording on the thread pool, and
//! posts the marker updates back to the UI thread. This port runs them where
//! they are called, because the recorder is used from one thread. The
//! observable order is the same: the callbacks that the C++ runs after the
//! thread pool task run right after the work. See the crate documentation.
//!
//! Tracing (`TRACE_EVENT_*`) is not ported.

use chromium_base::strings::trim_ascii_whitespace;
use std::cell::RefCell;
use std::fs::OpenOptions;
use std::io::Write;
use std::path::Path;
use std::rc::{Rc, Weak};
use std::sync::OnceLock;
use std::time::Instant;

use chromium_base::command_line::CommandLine;
use chromium_base::metrics::Histograms;
use chromium_base::task::TaskQueue;
use chromium_base::time::{TimeDelta, TimeTicks};
use chromium_base::value::{Dict, JsonOptions, Value};

/// `kUmaLoginPrefix`.
pub const UMA_LOGIN_PREFIX: &str = "BootTime.";
/// `kUmaLogoutPrefix`.
pub const UMA_LOGOUT_PREFIX: &str = "ShutdownTime.";

const KEY_UPTIME: &str = "uptime";
const KEY_DISK: &str = "disk";
const LOG_PATH: &str = "/run/bootstat";
/// `kLoginLogPath`. The login times are written here.
const LOGIN_LOG_PATH: &str = "/home/chronos/user";
const UPTIME_PREFIX: &str = "uptime-";
const DISK_PREFIX: &str = "disk-";
const STATS_PREFIX: &str = "stats-";
const WRITTEN_SUFFIX: &str = ".written";
const LOGIN_SUCCESS: &str = "login-success";
const LOGIN_TIME_WRITE_DELAY: TimeDelta = TimeDelta::from_millis(20_000);
const PROC_UPTIME: &str = "/proc/uptime";
const DISK_STAT: &str = "/sys/block/sda/stat";
const LSB_RELEASE_FILE: &str = "/etc/lsb-release";
const LSB_RELEASE_ENV: &str = "LSB_RELEASE";
const LSB_RELEASE_TIME_ENV: &str = "LSB_RELEASE_TIME";
const LSB_RELEASE_NAME_KEY: &str = "CHROMEOS_RELEASE_NAME";
const CHROMEOS_RELEASE_NAMES: [&str; 2] = ["Chrome OS", "Chromium OS"];

thread_local! {
    /// `g_login_event_recorder`. It is kept per thread. See [`LoginEventRecorder::get`].
    static INSTANCE: RefCell<Option<Rc<LoginEventRecorder>>> = const { RefCell::new(None) };
}

/// The monotonic clock of `TimeTicks::Now()`. Its origin is the first call.
/// The tick is one microsecond after the origin, so that no time is the null
/// time, as `TimeTicks::Now()` is never null in C++.
fn now_ticks() -> TimeTicks {
    static ORIGIN: OnceLock<Instant> = OnceLock::new();
    let origin = ORIGIN.get_or_init(Instant::now);
    let micros = i64::try_from(origin.elapsed().as_micros()).unwrap_or(i64::MAX - 1);
    TimeTicks::from_origin(TimeDelta::from_micros(micros.saturating_add(1)))
}

/// `base::SysInfo::IsRunningOnChromeOS`. The C++ takes the release text from
/// the `LSB_RELEASE` environment variable when `LSB_RELEASE_TIME` is set too,
/// and otherwise from `/etc/lsb-release`. A key that is given twice has its
/// last value. The result is false when the text cannot be read.
fn is_running_on_chromeos() -> bool {
    let lsb_release = match (
        std::env::var(LSB_RELEASE_ENV),
        std::env::var(LSB_RELEASE_TIME_ENV),
    ) {
        (Ok(text), Ok(_)) => text,
        _ => std::fs::read_to_string(LSB_RELEASE_FILE).unwrap_or_default(),
    };
    lsb_release_is_chromeos(&lsb_release)
}

/// The part of `IsRunningOnChromeOS` that reads the text of the release file.
fn lsb_release_is_chromeos(lsb_release: &str) -> bool {
    let mut release_name = None;
    for line in lsb_release.split('\n') {
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let key = trim_ascii_whitespace(key);
        if key.is_empty() {
            continue;
        }
        if key == LSB_RELEASE_NAME_KEY {
            release_name = Some(trim_ascii_whitespace(value));
        }
    }
    release_name.is_some_and(|name| CHROMEOS_RELEASE_NAMES.contains(&name))
}

/// `base::StringToDouble` for the text that `/proc` writes. It accepts an
/// optional sign, digits, a fraction and an exponent, with no leading
/// whitespace, and it refuses values that overflow.
fn string_to_double(text: &str) -> Option<f64> {
    if text.is_empty()
        || !text
            .bytes()
            .all(|b| b.is_ascii_digit() || matches!(b, b'+' | b'-' | b'.' | b'e' | b'E'))
    {
        return None;
    }
    let value: f64 = text.parse().ok()?;
    value.is_finite().then_some(value)
}

/// `base::ReadFileToString`. It gives an empty string when the file cannot be
/// read.
fn read_file_or_empty(path: &str) -> String {
    std::fs::read_to_string(path).unwrap_or_default()
}

/// The `callback_` of the recorder: it writes the markers that it is given.
type ScheduledWrite = Box<dyn FnOnce(Vec<TimeMarker>)>;

/// `LoginEventRecorder::TimeMarker`.
#[derive(Clone, Debug)]
pub struct TimeMarker {
    name: &'static str,
    time: TimeTicks,
    url: Option<String>,
    send_to_uma: bool,
    write_to_file: bool,
}

impl TimeMarker {
    /// The constructor. The time is the current time.
    pub fn new(
        name: &'static str,
        url: Option<String>,
        send_to_uma: bool,
        write_to_file: bool,
    ) -> Self {
        Self {
            name,
            time: now_ticks(),
            url,
            send_to_uma,
            write_to_file,
        }
    }

    pub fn name(&self) -> &'static str {
        self.name
    }

    pub fn time(&self) -> TimeTicks {
        self.time
    }

    pub fn url(&self) -> Option<&str> {
        self.url.as_deref()
    }

    pub fn send_to_uma(&self) -> bool {
        self.send_to_uma
    }

    pub fn write_to_file(&self) -> bool {
        self.write_to_file
    }

    /// `operator<`, the comparator for sorting: `self` is earlier than `other`.
    pub fn is_earlier_than(&self, other: &Self) -> bool {
        self.time < other.time
    }
}

/// `LoginEventRecorder::Stats`: the uptime and the disk statistics as text.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Stats {
    uptime: String,
    disk: String,
}

impl Stats {
    /// `Stats::GetCurrentStats`. It reads `/proc/uptime` and the disk
    /// statistics. A file that cannot be read gives an empty string.
    pub fn get_current_stats() -> Self {
        Self {
            uptime: read_file_or_empty(PROC_UPTIME),
            disk: read_file_or_empty(DISK_STAT),
        }
    }

    /// `Stats::SerializeToString`. It gives the JSON dictionary of the two
    /// values, and an empty string when both are empty.
    pub fn serialize_to_string(&self) -> String {
        if self.uptime.is_empty() && self.disk.is_empty() {
            return String::new();
        }
        let mut dictionary = Dict::new();
        dictionary.insert(KEY_UPTIME.to_string(), Value::from(self.uptime.as_str()));
        dictionary.insert(KEY_DISK.to_string(), Value::from(self.disk.as_str()));
        Value::Dict(dictionary).to_json()
    }

    /// `Stats::DeserializeFromString`. Text that is not a dictionary with two
    /// strings gives empty statistics.
    pub fn deserialize_from_string(source: &str) -> Self {
        if source.is_empty() {
            return Self::default();
        }
        let Some(value) = Value::from_json_with(source, JsonOptions::CHROMIUM_EXTENSIONS) else {
            return Self::default();
        };
        let Some(dict) = value.as_dict() else {
            return Self::default();
        };
        let uptime = dict.get(KEY_UPTIME).and_then(Value::as_str);
        let disk = dict.get(KEY_DISK).and_then(Value::as_str);
        match (uptime, disk) {
            (Some(uptime), Some(disk)) => Self {
                uptime: uptime.to_string(),
                disk: disk.to_string(),
            },
            _ => Self::default(),
        }
    }

    pub fn uptime(&self) -> &str {
        &self.uptime
    }

    pub fn disk(&self) -> &str {
        &self.disk
    }

    /// `Stats::UptimeDouble`: the first field of the uptime, which is the
    /// text before the first space. `None` where the C++ gives false.
    pub fn uptime_double(&self) -> Option<f64> {
        let (first_field, _) = self.uptime.split_once(' ')?;
        string_to_double(first_field)
    }

    /// `Stats::RecordStats`. The C++ runs this on the thread pool, and this
    /// port runs it here.
    pub fn record_stats(&self, name: &str, write_flag_file: bool) {
        self.record_stats_async(name, write_flag_file);
    }

    /// `Stats::RecordStatsWithCallback`. The callback runs after the statistics
    /// are written, as the C++ `PostTaskAndReply` does.
    pub fn record_stats_with_callback(
        &self,
        name: &str,
        write_flag_file: bool,
        callback: Box<dyn FnOnce()>,
    ) {
        self.record_stats_async(name, write_flag_file);
        callback();
    }

    /// `Stats::RecordStatsAsync`. It appends the values to the files of
    /// `/run/bootstat`, and writes the flag file when `write_flag_file` is set.
    fn record_stats_async(&self, name: &str, write_flag_file: bool) {
        let log_path = Path::new(LOG_PATH);
        let uptime_output = log_path.join(format!("{UPTIME_PREFIX}{name}"));
        let disk_output = log_path.join(format!("{DISK_PREFIX}{name}"));

        if !is_running_on_chromeos() {
            return;
        }

        // Append the numbers to the files.
        write_or_append(&uptime_output, &self.uptime);
        write_or_append(&disk_output, &self.disk);
        if write_flag_file {
            let flag_path = log_path.join(format!("{STATS_PREFIX}{name}{WRITTEN_SUFFIX}"));
            if !flag_path.exists() {
                let _ = std::fs::write(flag_path, "");
            }
        }
    }
}

/// `base::AppendToFile` if the file exists, else `base::WriteFile`.
fn write_or_append(path: &Path, data: &str) {
    if path.exists() {
        if let Ok(mut file) = OpenOptions::new().append(true).open(path) {
            let _ = file.write_all(data.as_bytes());
        }
    } else {
        let _ = std::fs::write(path, data);
    }
}

/// `LoginEventRecorder`. It keeps the time markers of the login and the logout,
/// and writes them out with a delay.
///
/// The recorder is in an `Rc`, because the delayed write holds a weak pointer
/// to it, as the C++ `WeakPtr` does.
pub struct LoginEventRecorder {
    login_time_markers: RefCell<Vec<TimeMarker>>,
    logout_time_markers: RefCell<Vec<TimeMarker>>,
    /// `callback_`: writes the markers, given to it when it runs.
    callback: RefCell<Option<ScheduledWrite>>,
    /// `task_runner_`: the queue of the thread that owns the recorder.
    task_runner: Rc<TaskQueue>,
    /// `login_time_markers_for_testing_`. It keeps all login events, once
    /// collection is turned on.
    login_time_markers_for_testing: RefCell<Option<Vec<TimeMarker>>>,
    histograms: Histograms,
    weak_self: Weak<LoginEventRecorder>,
}

impl LoginEventRecorder {
    /// The constructor. `task_runner` is the queue of the thread that owns the
    /// recorder. If the command line has `keep-login-events-for-testing`, the
    /// recorder keeps a copy of all login events.
    pub fn new(
        task_runner: Rc<TaskQueue>,
        command_line: &CommandLine,
        histograms: Histograms,
    ) -> Rc<Self> {
        let recorder = Rc::new_cyclic(|weak_self| Self {
            login_time_markers: RefCell::new(Vec::with_capacity(30)),
            logout_time_markers: RefCell::new(Vec::with_capacity(30)),
            callback: RefCell::new(None),
            task_runner,
            login_time_markers_for_testing: RefCell::new(None),
            histograms,
            weak_self: weak_self.clone(),
        });
        // Remember login events for later retrieval by tests.
        if command_line.has_switch("keep-login-events-for-testing") {
            recorder.prepare_event_collection_for_testing();
        }
        recorder
    }

    /// `LoginEventRecorder::Get`. The C++ creates the singleton on first use.
    /// Here the recorder is installed with [`LoginEventRecorder::set_instance`]
    /// on the thread that uses it, and this gives `None` before that.
    pub fn get() -> Option<Rc<LoginEventRecorder>> {
        INSTANCE.with(|instance| instance.borrow().clone())
    }

    /// Installs the singleton of the current thread, as the first `Get()` of the
    /// C++ does. The previous one is replaced.
    pub fn set_instance(recorder: Rc<LoginEventRecorder>) {
        INSTANCE.with(|instance| *instance.borrow_mut() = Some(recorder));
    }

    /// `AddLoginTimeMarker`.
    pub fn add_login_time_marker(
        &self,
        marker_name: &'static str,
        send_to_uma: bool,
        write_to_file: bool,
    ) {
        self.add_login_time_marker_with_url(marker_name, None, send_to_uma, write_to_file);
    }

    /// `AddLoginTimeMarkerWithURL`.
    pub fn add_login_time_marker_with_url(
        &self,
        marker_name: &'static str,
        url: Option<String>,
        send_to_uma: bool,
        write_to_file: bool,
    ) {
        self.add_marker(
            &self.login_time_markers,
            TimeMarker::new(marker_name, url, send_to_uma, write_to_file),
        );
        // Store a copy for testing.
        let last = self.login_time_markers.borrow().last().cloned();
        if let Some(last) = last {
            if let Some(testing) = self.login_time_markers_for_testing.borrow_mut().as_mut() {
                testing.push(last);
            }
        }
    }

    /// `AddLogoutTimeMarker`. Its marker is always written to the file.
    pub fn add_logout_time_marker(&self, marker_name: &'static str, send_to_uma: bool) {
        self.add_marker(
            &self.logout_time_markers,
            TimeMarker::new(marker_name, None, send_to_uma, true),
        );
    }

    /// `RecordAuthenticationSuccess`.
    pub fn record_authentication_success(&self) {
        self.add_login_time_marker("Authenticate", true, true);
        self.record_current_stats(LOGIN_SUCCESS);
    }

    /// `RecordAuthenticationFailure`. It does nothing, as in C++.
    pub fn record_authentication_failure(&self) {}

    /// `ClearLoginTimeMarkers`.
    pub fn clear_login_time_markers(&self) {
        self.login_time_markers.borrow_mut().clear();
    }

    /// `RecordCurrentStats`. The statistics are written with `name` in their
    /// file names. Existing files are appended to.
    pub fn record_current_stats(&self, name: &str) {
        Stats::get_current_stats().record_stats(name, false);
    }

    /// `ScheduleWriteLoginTimes`. The login times are written 20 seconds later.
    pub fn schedule_write_login_times(
        &self,
        base_name: String,
        uma_name: String,
        uma_prefix: String,
    ) {
        let histograms = self.histograms.clone();
        *self.callback.borrow_mut() = Some(Box::new(move |times| {
            write_times(&base_name, &uma_name, &uma_prefix, times, &histograms);
        }));
        let weak = self.weak_self.clone();
        let _ = self
            .task_runner
            .post_delayed(LOGIN_TIME_WRITE_DELAY, move || {
                if let Some(recorder) = weak.upgrade() {
                    recorder.write_login_times_delayed();
                }
            });
    }

    /// `RunScheduledWriteLoginTimes`. It runs the scheduled write now, if there is
    /// one.
    pub fn run_scheduled_write_login_times(&self) {
        self.run_write_callback();
    }

    /// `GetDuration`: the time between the last markers with the two names.
    /// `None` when one of them is missing.
    pub fn get_duration(
        &self,
        begin_marker_name: &str,
        end_marker_name: &str,
    ) -> Option<TimeDelta> {
        let mut begin = None;
        let mut end = None;
        for marker in self.login_time_markers.borrow().iter() {
            if marker.name() == begin_marker_name {
                begin = Some(marker.time());
            } else if marker.name() == end_marker_name {
                end = Some(marker.time());
            }
        }
        match (begin, end) {
            (Some(begin), Some(end)) => Some(end - begin),
            _ => None,
        }
    }

    /// `WriteLogoutTimes`. It writes the logout markers, and takes them.
    pub fn write_logout_times(&self, base_name: &str, uma_name: &str, uma_prefix: &str) {
        let times = std::mem::take(&mut *self.logout_time_markers.borrow_mut());
        write_times(base_name, uma_name, uma_prefix, times, &self.histograms);
    }

    /// `PrepareEventCollectionForTesting`. It copies the current login markers,
    /// and then keeps all new ones too.
    pub fn prepare_event_collection_for_testing(&self) {
        let mut testing = self.login_time_markers_for_testing.borrow_mut();
        if testing.is_some() {
            return;
        }
        *testing = Some(self.login_time_markers.borrow().clone());
    }

    /// `GetCollectedLoginEventsForTesting`. The C++ returns a reference, and this
    /// returns a copy. It turns collection on first.
    pub fn get_collected_login_events_for_testing(&self) -> Vec<TimeMarker> {
        self.prepare_event_collection_for_testing();
        self.login_time_markers_for_testing
            .borrow()
            .clone()
            .unwrap_or_default()
    }

    /// `AddMarker`. The C++ posts the marker to the UI thread when it is called
    /// from another thread. A recorder in this port is used from one thread,
    /// so the marker is always added here.
    fn add_marker(&self, vector: &RefCell<Vec<TimeMarker>>, marker: TimeMarker) {
        vector.borrow_mut().push(marker);
    }

    /// `WriteLoginTimesDelayed`. It runs the scheduled write, if there is one.
    fn write_login_times_delayed(&self) {
        self.run_write_callback();
    }

    /// Runs the scheduled write with the login markers, which are then cleared,
    /// as the C++ moves them into the callback. The `RefCell` borrows end before
    /// the callback runs.
    fn run_write_callback(&self) {
        let callback = self.callback.borrow_mut().take();
        let Some(callback) = callback else {
            return;
        };
        let times = std::mem::take(&mut *self.login_time_markers.borrow_mut());
        callback(times);
    }
}

/// `WriteTimes`. It writes the times to `/home/chronos/user/<base_name>`, and
/// sends the durations to UMA.
fn write_times(
    base_name: &str,
    uma_name: &str,
    uma_prefix: &str,
    times: Vec<TimeMarker>,
    histograms: &Histograms,
) {
    let Some(output) = render_times(uma_name, uma_prefix, times, histograms) else {
        return;
    };
    let _ = std::fs::write(Path::new(LOGIN_LOG_PATH).join(base_name), output);
}

/// The part of `WriteTimes` that does not write the file. It gives the text of
/// the file, or `None` when there are no times. The C++ `DCHECK`s that there are
/// times, and this port returns without writing.
fn render_times(
    uma_name: &str,
    uma_prefix: &str,
    mut times: Vec<TimeMarker>,
    histograms: &Histograms,
) -> Option<String> {
    debug_assert!(!times.is_empty());
    if times.is_empty() {
        return None;
    }
    // Sort by time. The C++ uses `std::sort`, which is not stable, so the order of
    // markers with the same time may differ.
    times.sort_by_key(|marker| marker.time());

    let first = times.first()?.time();
    let last = times.last()?.time();
    let total = last - first;
    histograms.record(uma_name, total.in_millis());
    let mut output = format!("{}: {:.2}", uma_name, total.in_secs_f64());
    if uma_name == "BootTime.Login2" || uma_name == "BootTime.LoginNewUser" {
        // The C++ gives this histogram a longer maximum (300 seconds), to
        // survive a test with heavy load. `Histograms` keeps only the samples.
        histograms.record("Ash.Tast.BootTime.Login2", total.in_millis());
    }
    let is_login = uma_prefix == UMA_LOGIN_PREFIX;

    let mut prev = first;
    let mut ts_login_started = TimeTicks::default();
    let mut ts_on_auth_success = TimeTicks::default();
    let mut ts_user_profile_gotten = TimeTicks::default();
    let mut ts_tpmown_start = TimeTicks::default();
    let mut ts_browser_launched = TimeTicks::default();

    for marker in &times {
        if is_login {
            let store_ts = |event_name: &str, out: &mut TimeTicks| {
                if marker.name() == event_name {
                    *out = marker.time();
                }
            };
            store_ts("LoginStarted", &mut ts_login_started);
            store_ts("OnAuthSuccess", &mut ts_on_auth_success);
            store_ts("UserProfileGotten", &mut ts_user_profile_gotten);
            store_ts("TPMOwn-Start", &mut ts_tpmown_start);
            store_ts("BrowserLaunched", &mut ts_browser_launched);
        }

        let since_first = marker.time() - first;
        let since_prev = marker.time() - prev;
        let name = if marker.send_to_uma() {
            let name = format!("{}{}", uma_prefix, marker.name());
            histograms.record(&name, since_prev.in_millis());
            name
        } else {
            marker.name().to_string()
        };
        if marker.write_to_file() {
            output.push_str(&format!(
                "\n{:.2} +{:.4} {}",
                since_first.in_secs_f64(),
                since_prev.in_secs_f64(),
                name
            ));
            if let Some(url) = marker.url() {
                output.push_str(": ");
                output.push_str(url);
            }
        }
        prev = marker.time();
    }
    output.push('\n');

    // Do not record the login state times if one of the stage timestamps is
    // missing. This happens in tests and in the crash-and-restore case.
    if is_login
        && !ts_login_started.is_null()
        && !ts_on_auth_success.is_null()
        && !ts_user_profile_gotten.is_null()
        && !ts_tpmown_start.is_null()
        && !ts_browser_launched.is_null()
    {
        let pairs = [
            (
                "OnAuthSuccessAfterLoginStarted",
                ts_on_auth_success - ts_login_started,
            ),
            (
                "UserProfileGottenAfterAuthSuccess",
                ts_user_profile_gotten - ts_on_auth_success,
            ),
            (
                "TPMOwn-StartAfterUserProfileGotten",
                ts_tpmown_start - ts_user_profile_gotten,
            ),
            (
                "BrowserLaunchedAfterTPMOwn-Start",
                ts_browser_launched - ts_tpmown_start,
            ),
        ];
        for (suffix, duration) in pairs {
            histograms.record(&format!("{UMA_LOGIN_PREFIX}{suffix}"), duration.in_millis());
        }
    }
    Some(output)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn marker(
        name: &'static str,
        seconds: i64,
        send_to_uma: bool,
        write_to_file: bool,
        url: Option<&str>,
    ) -> TimeMarker {
        TimeMarker {
            name,
            time: TimeTicks::from_origin(TimeDelta::from_secs(10 + seconds)),
            url: url.map(str::to_string),
            send_to_uma,
            write_to_file,
        }
    }

    #[test]
    fn stats_round_trip_through_json() {
        let stats = Stats {
            uptime: "1.5 2.5".to_string(),
            disk: "a b \"c\"".to_string(),
        };
        let text = stats.serialize_to_string();
        assert!(!text.is_empty());
        assert_eq!(Stats::deserialize_from_string(&text), stats);
    }

    #[test]
    fn stats_serialize_empty_as_empty() {
        assert_eq!(Stats::default().serialize_to_string(), "");
        assert_eq!(Stats::deserialize_from_string(""), Stats::default());
    }

    #[test]
    fn stats_deserialize_rejects_other_shapes() {
        assert_eq!(Stats::deserialize_from_string("[1]"), Stats::default());
        assert_eq!(Stats::deserialize_from_string("not json"), Stats::default());
        assert_eq!(
            Stats::deserialize_from_string("{\"uptime\":\"1\"}"),
            Stats::default()
        );
        assert_eq!(
            Stats::deserialize_from_string("{\"uptime\":1,\"disk\":\"d\"}"),
            Stats::default()
        );
    }

    #[test]
    fn uptime_double_reads_the_first_field() {
        let stats = Stats {
            uptime: "12345.67 99.0".to_string(),
            disk: String::new(),
        };
        assert_eq!(stats.uptime_double(), Some(12345.67));
        let no_space = Stats {
            uptime: "12".to_string(),
            disk: String::new(),
        };
        assert_eq!(no_space.uptime_double(), None);
        let leading_space = Stats {
            uptime: " 1 2".to_string(),
            disk: String::new(),
        };
        assert_eq!(leading_space.uptime_double(), None);
    }

    #[test]
    fn string_to_double_matches_chromium_rules() {
        assert_eq!(string_to_double("1e3"), Some(1000.0));
        assert_eq!(string_to_double("+2.5"), Some(2.5));
        assert_eq!(string_to_double("inf"), None);
        assert_eq!(string_to_double("nan"), None);
        assert_eq!(string_to_double("1e400"), None);
        assert_eq!(string_to_double(""), None);
        assert_eq!(string_to_double(" 1"), None);
        assert_eq!(string_to_double("1x"), None);
    }

    #[test]
    fn render_times_writes_lines_and_sends_durations() {
        let histograms = Histograms::default();
        let times = vec![
            marker("B", 2, true, true, Some("https://x")),
            marker("A", 0, false, true, None),
        ];
        let text = render_times("Test.Name", "", times, &histograms);
        assert_eq!(
            text.as_deref(),
            Some("Test.Name: 2.00\n0.00 +0.0000 A\n2.00 +2.0000 B: https://x\n")
        );
        assert_eq!(histograms.samples("Test.Name"), vec![2000]);
        assert_eq!(histograms.samples("B"), vec![2000]);
        assert!(histograms.samples("A").is_empty());
    }

    #[test]
    fn render_times_records_login_stage_durations() {
        let histograms = Histograms::default();
        let times = vec![
            marker("LoginStarted", 0, false, false, None),
            marker("OnAuthSuccess", 1, false, false, None),
            marker("UserProfileGotten", 2, false, false, None),
            marker("TPMOwn-Start", 3, false, false, None),
            marker("BrowserLaunched", 4, false, false, None),
        ];
        let text = render_times("BootTime.Login", UMA_LOGIN_PREFIX, times, &histograms);
        assert_eq!(text.as_deref(), Some("BootTime.Login: 4.00\n"));
        assert_eq!(histograms.samples("BootTime.Login"), vec![4000]);
        assert_eq!(
            histograms.samples("BootTime.OnAuthSuccessAfterLoginStarted"),
            vec![1000]
        );
        assert_eq!(
            histograms.samples("BootTime.UserProfileGottenAfterAuthSuccess"),
            vec![1000]
        );
        assert_eq!(
            histograms.samples("BootTime.TPMOwn-StartAfterUserProfileGotten"),
            vec![1000]
        );
        assert_eq!(
            histograms.samples("BootTime.BrowserLaunchedAfterTPMOwn-Start"),
            vec![1000]
        );
    }

    #[test]
    fn render_times_skips_stage_durations_when_a_stage_is_missing() {
        let histograms = Histograms::default();
        let times = vec![marker("LoginStarted", 0, false, false, None)];
        render_times("BootTime.Login", UMA_LOGIN_PREFIX, times, &histograms);
        assert!(histograms
            .samples("BootTime.OnAuthSuccessAfterLoginStarted")
            .is_empty());
    }

    /// The C++ `DCHECK` stops here in a debug build.
    #[test]
    #[should_panic(expected = "assertion failed: !times.is_empty()")]
    fn render_times_panics_for_no_times_in_debug_builds() {
        let histograms = Histograms::default();
        let _ = render_times("x", "", Vec::new(), &histograms);
    }

    #[test]
    fn markers_keep_the_test_copy_and_durations() {
        let task_runner = Rc::new(TaskQueue::default());
        let command_line = CommandLine::from_argv(["chrome", "--keep-login-events-for-testing"]);
        let recorder = LoginEventRecorder::new(task_runner, &command_line, Histograms::default());
        recorder.add_login_time_marker("A", false, true);
        recorder.add_login_time_marker_with_url("B", Some("u".to_string()), false, true);
        assert!(recorder.get_duration("A", "B").is_some());
        assert_eq!(recorder.get_duration("A", "C"), None);

        let collected = recorder.get_collected_login_events_for_testing();
        let names: Vec<&str> = collected.iter().map(TimeMarker::name).collect();
        assert_eq!(names, vec!["A", "B"]);
        assert_eq!(collected.get(1).and_then(TimeMarker::url), Some("u"));

        recorder.clear_login_time_markers();
        assert_eq!(recorder.get_duration("A", "B"), None);
        assert_eq!(recorder.get_collected_login_events_for_testing().len(), 2);
    }

    #[test]
    fn chromeos_release_name_takes_the_last_value() {
        assert!(lsb_release_is_chromeos(
            "CHROMEOS_RELEASE_NAME=Chromium OS\n"
        ));
        assert!(lsb_release_is_chromeos(
            "  CHROMEOS_RELEASE_NAME = Chrome OS \nX=1\n"
        ));
        assert!(!lsb_release_is_chromeos(
            "CHROMEOS_RELEASE_NAME=Chrome OS\nCHROMEOS_RELEASE_NAME=Other\n"
        ));
        assert!(!lsb_release_is_chromeos(
            "CHROMEOS_RELEASE_NAME=Non Chrome OS\n"
        ));
        assert!(!lsb_release_is_chromeos(
            "=Chrome OS\nCHROMEOS_RELEASE_NAME\n"
        ));
        assert!(!lsb_release_is_chromeos(""));
    }

    #[test]
    fn marker_order_is_by_time() {
        let early = marker("early", 0, false, false, None);
        let late = marker("late", 1, false, false, None);
        assert!(early.is_earlier_than(&late));
        assert!(!late.is_earlier_than(&early));
    }
}
