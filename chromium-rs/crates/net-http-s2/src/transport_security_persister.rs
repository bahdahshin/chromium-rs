// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/http/transport_security_persister.h` and `.cc`: saves the
//! dynamic HSTS state to a JSON file, and loads it back.
//!
//! The JSON has the same keys, checks and base64 forms as the C++ file. The
//! file itself is written by an [`ImportantFileWriter`], which the caller
//! supplies. C++ `base::ImportantFileWriter` and the task runners are not in
//! the tree, and this port runs on the thread that owns the state.
//!
//! Differences from C++:
//! - [`TransportSecurityPersister::state_is_dirty`] serializes the state at the
//!   time of the call. C++ serializes at commit time, from the state it keeps a
//!   pointer to. Every change of the state calls the delegate, so the last
//!   saved snapshot is the state at the commit.
//! - The persister is the state's delegate, so the state owns it. Loading is
//!   done by [`load_state`] and [`complete_load`] on the state.
//! - Doubles are written by [`Value::to_json`], which may format them
//!   differently from `base::JSONWriter`. Both formats are read back the same.

use std::path::Path;
use std::sync::Arc;

use chromium_base::feature::{Feature, FeatureList};
use chromium_base::strings::{base64_decode, base64_encode};
use chromium_base::time::{time_delta_from_string, Time, TimeDelta};
use chromium_base::value::{JsonOptions, Value};

use crate::time_now;
use crate::transport_security_state::{
    Delegate, HashedHost, StsState, StsStateIterator, TransportSecurityState, UpgradeMode,
};

/// `kTransportSecurityFileWriterSchedule`. Its `commit_interval` parameter is
/// the time between writes.
pub const TRANSPORT_SECURITY_FILE_WRITER_SCHEDULE: Feature = Feature {
    name: "TransportSecurityFileWriterSchedule",
    enabled_by_default: true,
};

/// `kTransportSecurityPersisterBackgroundSerialization`.
pub const TRANSPORT_SECURITY_PERSISTER_BACKGROUND_SERIALIZATION: Feature = Feature {
    name: "TransportSecurityPersisterBackgroundSerialization",
    enabled_by_default: false,
};

/// The shortest commit interval.
const MIN_COMMIT_INTERVAL: TimeDelta = TimeDelta::from_secs(10);
/// The longest commit interval, which is the default outside Android.
const MAX_COMMIT_INTERVAL: TimeDelta = TimeDelta::from_minutes(10);

/// The name of the `commit_interval` parameter.
const COMMIT_INTERVAL_PARAM: &str = "commit_interval";

/// The histogram suffix that the writer uses, `kHistogramSuffix`.
pub const HISTOGRAM_SUFFIX: &str = "TransportSecurityPersister";

const VERSION_KEY: &str = "version";
const CURRENT_VERSION_VALUE: i32 = 2;
const STS_KEY: &str = "sts";
const HOSTNAME: &str = "host";
const STS_INCLUDE_SUBDOMAINS: &str = "sts_include_subdomains";
const STS_OBSERVED: &str = "sts_observed";
const EXPIRY: &str = "expiry";
const MODE: &str = "mode";
const FORCE_HTTPS: &str = "force-https";
const DEFAULT: &str = "default";

/// `ImportantFileWriter`: writes the state file. The writer decides when to
/// write a scheduled state, using its commit interval.
pub trait ImportantFileWriter: Send {
    /// The file that is written.
    fn path(&self) -> &Path;

    /// True if a scheduled write has not been done yet.
    fn has_pending_write(&self) -> bool;

    /// Does the scheduled write now, with the data it has.
    fn do_scheduled_write(&mut self);

    /// Schedules `data` to be written at the next commit. `None` means there is
    /// nothing to write.
    fn schedule_write(&mut self, data: Option<String>);

    /// `ScheduleWriteWithBackgroundDataSerializer`. In this port the data is
    /// given in the same way as for [`ImportantFileWriter::schedule_write`].
    fn schedule_write_with_background_data_serializer(&mut self, data: Option<String>);

    /// Writes `data` now. `on_write_finished` runs after the write, if given.
    fn write_now(&mut self, data: String, on_write_finished: Option<Box<dyn FnOnce() + Send>>);
}

/// The task runner of the thread that owns the state: runs a task later, there.
pub type ForegroundRunner = Arc<dyn Fn(Box<dyn FnOnce() + Send>) + Send + Sync>;

/// `OnWriteFinishedTask`: posts `callback` to `task_runner`. The writer calls it
/// on its own thread.
fn on_write_finished_task(task_runner: &ForegroundRunner, callback: Box<dyn FnOnce() + Send>) {
    task_runner(callback);
}

/// `TransportSecurityPersister::OnWriteFinished`: runs the callback of a write.
fn on_write_finished(callback: Box<dyn FnOnce() + Send>) {
    callback();
}

/// `TransportSecurityPersister::GetCommitInterval`: the `commit_interval`
/// parameter of the feature, clamped to 10 seconds to 10 minutes. The default
/// is 10 minutes.
pub fn get_commit_interval(features: &FeatureList) -> TimeDelta {
    let value = features
        .param(
            &TRANSPORT_SECURITY_FILE_WRITER_SCHEDULE,
            COMMIT_INTERVAL_PARAM,
        )
        .and_then(time_delta_from_string)
        .unwrap_or(MAX_COMMIT_INTERVAL);
    if value < MIN_COMMIT_INTERVAL {
        MIN_COMMIT_INTERVAL
    } else if value > MAX_COMMIT_INTERVAL {
        MAX_COMMIT_INTERVAL
    } else {
        value
    }
}

/// `HashedDomainToExternalString`: the base64 of the hashed host.
fn hashed_domain_to_external_string(hashed: &HashedHost) -> String {
    base64_encode(hashed)
}

/// `ExternalStringToHashedDomain`: the hashed host of a base64 string. Fails
/// unless the decoded value is exactly 32 bytes.
fn external_string_to_hashed_domain(external: &str) -> Option<HashedHost> {
    let hashed = base64_decode(external)?;
    let mut out: HashedHost = [0; 32];
    if hashed.len() != out.len() {
        return None;
    }
    out.copy_from_slice(&hashed);
    Some(out)
}

/// `LoadState`: the contents of the file at `path`, or the empty string if it
/// cannot be read. Bytes that are not UTF-8 are treated as unreadable, since
/// the JSON parser would reject them too.
pub fn load_state(path: &Path) -> String {
    match std::fs::read(path) {
        Ok(bytes) => String::from_utf8(bytes).unwrap_or_default(),
        Err(_) => String::new(),
    }
}

/// `STSEntryForPersistence`: one dynamic state, as it is saved.
#[derive(Clone, Debug, PartialEq, Eq)]
struct StsEntryForPersistence {
    hostname: HashedHost,
    include_subdomains: bool,
    last_observed: Time,
    expiry: Time,
    upgrade_mode: UpgradeMode,
}

/// `SnapshotSTSEntries`: copies every dynamic state of `state`, in key order.
fn snapshot_sts_entries(state: &TransportSecurityState) -> Vec<StsEntryForPersistence> {
    let mut entries = Vec::with_capacity(state.num_sts_entries());
    let mut sts_iterator = StsStateIterator::new(state);
    while sts_iterator.has_next() {
        if let (Some(hostname), Some(sts_state)) =
            (sts_iterator.hostname(), sts_iterator.domain_state())
        {
            entries.push(StsEntryForPersistence {
                hostname: *hostname,
                include_subdomains: sts_state.include_subdomains,
                last_observed: sts_state.last_observed,
                expiry: sts_state.expiry,
                upgrade_mode: sts_state.upgrade_mode,
            });
        }
        sts_iterator.advance();
    }
    entries
}

/// `InSecondsFSinceUnixEpoch`.
fn in_seconds_f_since_unix_epoch(time: Time) -> f64 {
    (time - Time::UNIX_EPOCH).in_secs_f64()
}

/// `FromSecondsSinceUnixEpoch`.
fn from_seconds_since_unix_epoch(seconds: f64) -> Time {
    Time::UNIX_EPOCH + TimeDelta::from_secs_f64(seconds)
}

/// `SerializeSTSEntries`: the JSON of the entries. `None` if the JSON cannot be
/// written, which happens when a time is not finite.
fn serialize_sts_entries(entries: &[StsEntryForPersistence]) -> Option<String> {
    let mut sts_list = Vec::with_capacity(entries.len());
    for entry in entries {
        let observed = in_seconds_f_since_unix_epoch(entry.last_observed);
        let expiry = in_seconds_f_since_unix_epoch(entry.expiry);
        if !observed.is_finite() || !expiry.is_finite() {
            return None;
        }
        let mut serialized = chromium_base::value::Dict::new();
        serialized.insert(
            HOSTNAME.to_string(),
            Value::String(hashed_domain_to_external_string(&entry.hostname)),
        );
        serialized.insert(
            STS_INCLUDE_SUBDOMAINS.to_string(),
            Value::Bool(entry.include_subdomains),
        );
        serialized.insert(STS_OBSERVED.to_string(), Value::Double(observed));
        serialized.insert(EXPIRY.to_string(), Value::Double(expiry));
        let mode = match entry.upgrade_mode {
            UpgradeMode::ModeForceHttps => FORCE_HTTPS,
            UpgradeMode::ModeDefault => DEFAULT,
        };
        serialized.insert(MODE.to_string(), Value::String(mode.to_string()));
        sts_list.push(Value::Dict(serialized));
    }

    let mut toplevel = chromium_base::value::Dict::new();
    toplevel.insert(VERSION_KEY.to_string(), Value::Int(CURRENT_VERSION_VALUE));
    toplevel.insert(STS_KEY.to_string(), Value::List(sts_list));
    Some(Value::Dict(toplevel).to_json())
}

/// `DeserializeSTSData`: loads the entries of the `sts` list into `state`.
/// Entries that are malformed, expired, or do not force HTTPS are skipped.
fn deserialize_sts_data(sts_list: &Value, state: &mut TransportSecurityState) {
    let Value::List(entries) = sts_list else {
        return;
    };
    let current_time = time_now();
    for sts_entry in entries {
        let Value::Dict(sts_dict) = sts_entry else {
            continue;
        };
        let hostname = match sts_dict.get(HOSTNAME) {
            Some(Value::String(hostname)) => hostname,
            _ => continue,
        };
        let include_subdomains = match sts_dict.get(STS_INCLUDE_SUBDOMAINS) {
            Some(Value::Bool(include_subdomains)) => *include_subdomains,
            _ => continue,
        };
        let observed = match sts_dict.get(STS_OBSERVED).and_then(get_if_double) {
            Some(observed) => observed,
            None => continue,
        };
        let expiry = match sts_dict.get(EXPIRY).and_then(get_if_double) {
            Some(expiry) => expiry,
            None => continue,
        };
        let mode = match sts_dict.get(MODE) {
            Some(Value::String(mode)) => mode,
            _ => continue,
        };

        let mut sts_state = StsState {
            include_subdomains,
            last_observed: from_seconds_since_unix_epoch(observed),
            expiry: from_seconds_since_unix_epoch(expiry),
            ..StsState::default()
        };
        if mode == FORCE_HTTPS {
            sts_state.upgrade_mode = UpgradeMode::ModeForceHttps;
        } else if mode == DEFAULT {
            sts_state.upgrade_mode = UpgradeMode::ModeDefault;
        } else {
            continue;
        }

        if sts_state.expiry < current_time || !sts_state.should_upgrade_to_ssl() {
            continue;
        }
        let Some(hashed) = external_string_to_hashed_domain(hostname) else {
            continue;
        };
        state.add_or_update_enabled_sts_hosts(&hashed, sts_state);
    }
}

/// `GetIfDouble`: a double, or an int, as a double.
fn get_if_double(value: &Value) -> Option<f64> {
    match value {
        Value::Double(number) => Some(*number),
        Value::Int(number) => Some(f64::from(*number)),
        _ => None,
    }
}

/// `TransportSecurityPersister::Deserialize`: reads the JSON in `serialized`,
/// and loads the entries into `state` if the version is the current one.
fn deserialize(serialized: &str, state: &mut TransportSecurityState) {
    let Some(Value::Dict(value)) =
        Value::from_json_with(serialized, JsonOptions::CHROMIUM_EXTENSIONS)
    else {
        return;
    };
    let version = match value.get(VERSION_KEY) {
        Some(Value::Int(version)) => *version,
        _ => return,
    };
    if version != CURRENT_VERSION_VALUE {
        return;
    }
    if let Some(sts_value) = value.get(STS_KEY) {
        deserialize_sts_data(sts_value, state);
    }
}

/// `TransportSecurityPersister::LoadEntries`: replaces the dynamic state of
/// `state` with the entries in `serialized`.
pub fn load_entries(state: &mut TransportSecurityState, serialized: &str) {
    state.clear_dynamic_data();
    deserialize(serialized, state);
}

/// `TransportSecurityPersister::CompleteLoad`: loads the file contents, unless
/// they are empty.
pub fn complete_load(state: &mut TransportSecurityState, serialized: &str) {
    if serialized.is_empty() {
        return;
    }
    load_entries(state, serialized);
}

/// `TransportSecurityPersister`: the delegate of a state that saves its dynamic
/// data through an [`ImportantFileWriter`].
pub struct TransportSecurityPersister<W: ImportantFileWriter> {
    writer: W,
    foreground_runner: ForegroundRunner,
    background_serialization: bool,
}

impl<W: ImportantFileWriter> TransportSecurityPersister<W> {
    /// Creates a persister that writes with `writer`, and runs the callbacks of
    /// writes with `foreground_runner`. `features` decides the
    /// `kTransportSecurityPersisterBackgroundSerialization` path.
    pub fn new(writer: W, foreground_runner: ForegroundRunner, features: &FeatureList) -> Self {
        Self {
            writer,
            foreground_runner,
            background_serialization: features
                .is_enabled(&TRANSPORT_SECURITY_PERSISTER_BACKGROUND_SERIALIZATION),
        }
    }

    /// The writer.
    pub fn writer(&self) -> &W {
        &self.writer
    }

    /// `SerializeData`: the JSON of the dynamic state of `state`.
    pub fn serialize_data(&self, state: &TransportSecurityState) -> Option<String> {
        serialize_sts_entries(&snapshot_sts_entries(state))
    }

    /// `GetSerializedDataProducerForBackgroundSequence`: a producer of the JSON
    /// of a snapshot of `state`, to run on another thread.
    pub fn serialized_data_producer_for_background_sequence(
        &self,
        state: &TransportSecurityState,
    ) -> Box<dyn FnOnce() -> Option<String> + Send> {
        let entries = snapshot_sts_entries(state);
        Box::new(move || serialize_sts_entries(&entries))
    }
}

impl<W: ImportantFileWriter> Delegate for TransportSecurityPersister<W> {
    fn state_is_dirty(&mut self, state: &TransportSecurityState) {
        let data = self.serialize_data(state);
        if self.background_serialization {
            self.writer
                .schedule_write_with_background_data_serializer(data);
        } else {
            self.writer.schedule_write(data);
        }
    }

    fn write_now(&mut self, state: &TransportSecurityState, callback: Box<dyn FnOnce() + Send>) {
        let data = self.serialize_data(state).unwrap_or_default();
        let foreground_runner = Arc::clone(&self.foreground_runner);
        let finished = Box::new(move || {
            on_write_finished_task(
                &foreground_runner,
                Box::new(move || on_write_finished(callback)),
            );
        });
        self.writer.write_now(data, Some(finished));
    }
}

impl<W: ImportantFileWriter> Drop for TransportSecurityPersister<W> {
    fn drop(&mut self) {
        if self.writer.has_pending_write() {
            self.writer.do_scheduled_write();
        }
    }
}
