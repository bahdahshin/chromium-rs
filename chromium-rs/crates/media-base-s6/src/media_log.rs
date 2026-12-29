// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/media_log.h` and `media_log.cc`.
//!
//! A [`MediaLog`] records messages, properties and events for one player. The
//! C++ class is a base class whose virtual `*Locked` methods are overridden
//! by a subclass. Here the subclass is a [`MediaLogBackend`] trait object,
//! which the log is created with ([`MediaLog::with_backend`]).
//!
//! Clones of a log (`Clone`, `CloneSafely`) share the backend. They forward
//! their records to it while it is alive. The root log invalidates the shared
//! record when it is dropped, so clones then drop records without a crash.
//! The shared record is a mutex, as in C++, and every call into the backend
//! runs under that lock. A backend must not call back into the log.
//!
//! The debug console output of `LogHelper` (`logging::LogMessage` and the
//! `kMediaLogToConsole` feature) is not ported. Messages are still recorded.
//! `TypedStatus` does not expose its data, so `NotifyError` is not ported.

use crate::media_log_events::MediaLogEventTypeSupport;
use crate::media_log_events::WebMediaPlayerDestroyedEvent;
use crate::media_log_properties::{media_log_property_key_to_string, MediaLogPropertyTypeSupport};
use crate::media_serializers::MediaSerialize;
use chromium_base::time::{TimeDelta, TimeTicks};
use chromium_base::value::Dict;
use media_base_s4::media_log_message_levels::{
    media_log_message_level_to_string, MediaLogMessageLevel,
};
use media_base_s4::media_log_record::{MediaLogRecord, MediaLogRecordType};
use media_base_s4::media_player_logging_id::MediaPlayerLoggingId;
use std::fmt;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::time::Instant;

/// `MediaLog::kEventKey`: the key of the event name in a record.
pub const EVENT_KEY: &str = "event";

/// `MediaLog::kLogLimit` on Linux. Android uses 128.
pub const LOG_LIMIT: usize = 512;

/// The overrides of a [`MediaLog`] subclass. These are the C++ virtual
/// `AddLogRecordLocked`, `OnWebMediaPlayerDestroyedLocked`,
/// `GetErrorMessageLocked` and `Stop`. The base class does nothing in each.
pub trait MediaLogBackend: Send {
    /// `AddLogRecordLocked`: receives each record.
    fn add_log_record_locked(&mut self, record: MediaLogRecord) {
        let _ = record;
    }

    /// `OnWebMediaPlayerDestroyedLocked`.
    fn on_web_media_player_destroyed_locked(&mut self) {}

    /// `GetErrorMessageLocked`: the text of a media error. The base class
    /// returns "".
    fn get_error_message_locked(&self) -> String {
        String::new()
    }

    /// `Stop`: stops the backend during a garbage-collected destruction.
    fn stop(&mut self) {}
}

/// The backend of a log that was made with [`MediaLog::new`]. It does nothing.
struct NoopBackend;

impl MediaLogBackend for NoopBackend {}

/// The C++ `MediaLog::ParentLogRecord`. It holds the root log's backend.
struct ParentLogRecord {
    /// The ID of the root log, or 0 once that log is invalidated.
    root_id: u64,
    /// The backend of the root log, or `None` once it is invalidated.
    media_log: Option<Box<dyn MediaLogBackend>>,
}

/// The IDs of logs. The root log of a log family has the ID that is stored in
/// the parent record. Zero is never an ID.
static NEXT_LOG_ID: AtomicU64 = AtomicU64::new(1);

fn next_log_id() -> u64 {
    NEXT_LOG_ID.fetch_add(1, Ordering::Relaxed)
}

/// `base::TimeTicks::Now()`. There is no system clock in `chromium-base`, so
/// the time is counted from the first call in the process.
fn time_ticks_now() -> TimeTicks {
    static START: OnceLock<Instant> = OnceLock::new();
    let start = START.get_or_init(Instant::now);
    let micros = i64::try_from(start.elapsed().as_micros()).unwrap_or(i64::MAX);
    TimeTicks::default() + TimeDelta::from_micros(micros)
}

/// The C++ `media::MediaLog`.
pub struct MediaLog {
    /// The ID of this log. It is the root's ID only for the root log.
    id: u64,
    /// The underlying media log, which is shared with the clones.
    parent_log_record: Arc<Mutex<ParentLogRecord>>,
    /// Whether messages are also written to the debug console.
    should_log_to_debug_console: bool,
}

impl MediaLog {
    /// `MediaLog()`: a root log that does nothing. C++ makes this constructor
    /// protected, so only subclasses (here, [`MediaLog::with_backend`]) and
    /// factories make a log.
    pub fn new() -> Self {
        Self::with_backend(Box::new(NoopBackend))
    }

    /// A root log whose records go to `backend`. This is the C++ subclass
    /// constructor.
    pub fn with_backend(backend: Box<dyn MediaLogBackend>) -> Self {
        let id = next_log_id();
        Self::from_parent(
            Arc::new(Mutex::new(ParentLogRecord {
                root_id: id,
                media_log: Some(backend),
            })),
            true,
            id,
        )
    }

    /// `MediaLog(parent_log_record, should_log_to_debug_console)`: a log that
    /// writes to an existing parent.
    fn from_parent(
        parent_log_record: Arc<Mutex<ParentLogRecord>>,
        should_log_to_debug_console: bool,
        id: u64,
    ) -> Self {
        MediaLog {
            id,
            parent_log_record,
            should_log_to_debug_console,
        }
    }

    /// Locks the parent record. A poisoned lock still gives its data, as C++
    /// `base::AutoLock` has no poisoning.
    fn lock_parent(&self) -> MutexGuard<'_, ParentLogRecord> {
        self.parent_log_record
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// `AddMessage(level, message)`: records `message` at `level`. A message
    /// that is not UTF-8 is replaced by a warning, as in C++.
    pub fn add_message(&self, level: MediaLogMessageLevel, message: impl AsRef<[u8]>) {
        let mut record = self.create_record(MediaLogRecordType::Message);
        let text = match std::str::from_utf8(message.as_ref()) {
            Ok(text) => text.to_owned(),
            Err(_) => "WARNING: system message could not be rendered!".to_owned(),
        };
        record.params.insert(
            media_log_message_level_to_string(level).to_owned(),
            chromium_base::value::Value::String(text),
        );
        self.add_log_record(record);
    }

    /// `SetProperty<P>(value)`: records the property `P` with `value`. The
    /// value type is checked by the marker type.
    pub fn set_property<P: MediaLogPropertyTypeSupport>(&self, value: &P::Value) {
        self.add_log_record(self.create_property_record::<P>(value));
    }

    /// `AddEvent<E>(data)`: records the event `E`. Events with no data take
    /// `&()`.
    pub fn add_event<E: MediaLogEventTypeSupport>(&self, data: &E::Data) {
        let mut record = self.create_event_record::<E>();
        E::add_extra_data(&mut record.params, data);
        self.add_log_record(record);
    }

    /// `OnWebMediaPlayerDestroyed()`: records the event, and tells the root
    /// log that the player is gone.
    pub fn on_web_media_player_destroyed(&self) {
        self.add_event::<WebMediaPlayerDestroyedEvent>(&());
        let mut parent = self.lock_parent();
        if let Some(media_log) = parent.media_log.as_mut() {
            media_log.on_web_media_player_destroyed_locked();
        }
    }

    /// `GetErrorMessage()`: the error text of the root log, or "" if there is
    /// none.
    pub fn get_error_message(&self) -> String {
        let parent = self.lock_parent();
        match parent.media_log.as_ref() {
            Some(media_log) => media_log.get_error_message_locked(),
            None => String::new(),
        }
    }

    /// `AddLogRecord(event)`: sends `record` to the root log, if it is alive.
    pub fn add_log_record(&self, record: MediaLogRecord) {
        let mut parent = self.lock_parent();
        if let Some(media_log) = parent.media_log.as_mut() {
            media_log.add_log_record_locked(record);
        }
    }

    /// `Clone()`: a log that writes to the same root. It is not invalidated
    /// by the death of this log, but it stops working when the root does.
    pub fn clone_log(&self) -> MediaLog {
        MediaLog::from_parent(
            Arc::clone(&self.parent_log_record),
            self.should_log_to_debug_console,
            next_log_id(),
        )
    }

    /// `CloneSafely(media_log)`: clones `media_log` if it is there.
    pub fn clone_safely(media_log: Option<&MediaLog>) -> Option<MediaLog> {
        media_log.map(MediaLog::clone_log)
    }

    /// `Stop()`. Only the root log's backend is stopped, since the clones are
    /// plain logs in C++.
    pub fn stop(&mut self) {
        let mut parent = self.lock_parent();
        if parent.root_id == self.id {
            if let Some(media_log) = parent.media_log.as_mut() {
                media_log.stop();
            }
        }
    }

    /// `ShouldLogToDebugConsole()`.
    pub fn should_log_to_debug_console(&self) -> bool {
        self.should_log_to_debug_console
    }

    /// `set_should_log_to_debug_console(bool)`.
    pub fn set_should_log_to_debug_console(&mut self, should_log: bool) {
        self.should_log_to_debug_console = should_log;
    }

    /// `InvalidateLog()`: if this is the root, the backend is dropped and
    /// later records are discarded. A clone does nothing here.
    fn invalidate_log(&self) {
        let mut parent = self.lock_parent();
        // Only the root log invalidates the shared record. The record itself
        // is kept, so the lock keeps working for the clones.
        if parent.root_id == self.id {
            parent.root_id = 0;
            parent.media_log = None;
        }
    }

    /// `CreateRecord(type)`: an empty record of `type`, with the current time.
    fn create_record(&self, record_type: MediaLogRecordType) -> MediaLogRecord {
        // Record IDs are filled in by the event handlers, so this is 0.
        MediaLogRecord {
            id: MediaPlayerLoggingId::new(0),
            record_type,
            params: Dict::new(),
            time: time_ticks_now(),
        }
    }

    /// `CreatePropertyRecord<P>(value)`: a property record, which holds
    /// `value` under the property's key.
    pub fn create_property_record<P: MediaLogPropertyTypeSupport>(
        &self,
        value: &P::Value,
    ) -> MediaLogRecord {
        let mut record = self.create_record(MediaLogRecordType::MediaPropertyChange);
        record.params.insert(
            media_log_property_key_to_string(P::PROPERTY).to_owned(),
            value.media_serialize(),
        );
        record
    }

    /// `CreateEventRecord<E>()`: an event record with the event's name under
    /// [`EVENT_KEY`].
    pub fn create_event_record<E: MediaLogEventTypeSupport>(&self) -> MediaLogRecord {
        let mut record = self.create_record(MediaLogRecordType::MediaEventTriggered);
        record.params.insert(
            EVENT_KEY.to_owned(),
            chromium_base::value::Value::String(E::type_name().to_owned()),
        );
        record
    }
}

impl Default for MediaLog {
    fn default() -> Self {
        Self::new()
    }
}

impl fmt::Debug for MediaLog {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("MediaLog")
            .field("id", &self.id)
            .field(
                "should_log_to_debug_console",
                &self.should_log_to_debug_console,
            )
            .finish()
    }
}

impl Drop for MediaLog {
    /// The C++ destructor calls `InvalidateLog()`, so that no call into the
    /// log can come after it.
    fn drop(&mut self) {
        self.invalidate_log();
    }
}

/// `logging::SystemErrorCodeToString` on POSIX: the text of the code and the code
/// in brackets. The standard library adds its own ` (os error N)`, which is
/// removed.
pub(crate) fn system_error_code_to_string(error_code: i32) -> String {
    let error = std::io::Error::from_raw_os_error(error_code).to_string();
    let suffix = format!(" (os error {error_code})");
    let message = error.strip_suffix(&suffix).unwrap_or(&error);
    format!("{message} ({error_code})")
}

/// The C++ `media::LogHelper`: collects a message with `write!`, and adds it to
/// the log when it is dropped.
pub struct LogHelper<'a> {
    level: MediaLogMessageLevel,
    media_log: &'a MediaLog,
    file: &'static str,
    line: u32,
    code: Option<i32>,
    stream: String,
}

impl<'a> LogHelper<'a> {
    /// Starts a message at `level` for `media_log`. `code` is a system error
    /// code, whose text is appended to the message.
    pub fn new(
        level: MediaLogMessageLevel,
        media_log: &'a MediaLog,
        file: &'static str,
        line: u32,
        code: Option<i32>,
    ) -> Self {
        LogHelper {
            level,
            media_log,
            file,
            line,
            code,
            stream: String::new(),
        }
    }

    /// The source file the message came from. Kept for the console output.
    pub fn file(&self) -> &'static str {
        self.file
    }

    /// The source line the message came from.
    pub fn line(&self) -> u32 {
        self.line
    }
}

impl fmt::Write for LogHelper<'_> {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        self.stream.push_str(s);
        Ok(())
    }
}

impl Drop for LogHelper<'_> {
    fn drop(&mut self) {
        if let Some(code) = self.code {
            self.stream
                .push_str(&format!(": {}", system_error_code_to_string(code)));
        }
        let log = std::mem::take(&mut self.stream);
        self.media_log.add_message(self.level, log.as_bytes());
    }
}

/// `MEDIA_LOG(level, media_log)`: a message at `level` for `media_log`, written
/// with `format_args!`. The level is a `MediaLogMessageLevel` variant.
#[macro_export]
macro_rules! media_log {
    ($level:ident, $media_log:expr, $($arg:tt)*) => {{
        use ::std::fmt::Write as _;
        let mut helper = $crate::media_log::LogHelper::new(
            ::media_base_s4::media_log_message_levels::MediaLogMessageLevel::$level,
            $media_log,
            file!(),
            line!(),
            None,
        );
        let _ = write!(helper, $($arg)*);
    }};
}

/// `MEDIA_PLOG(level, code, media_log)`: as [`media_log!`], with a system error
/// code appended.
#[macro_export]
macro_rules! media_plog {
    ($level:ident, $code:expr, $media_log:expr, $($arg:tt)*) => {{
        use ::std::fmt::Write as _;
        let mut helper = $crate::media_log::LogHelper::new(
            ::media_base_s4::media_log_message_levels::MediaLogMessageLevel::$level,
            $media_log,
            file!(),
            line!(),
            Some($code),
        );
        let _ = write!(helper, $($arg)*);
    }};
}

/// `LIMITED_MEDIA_LOG(level, media_log, count, max)`: logs while `count` is
/// below `max`, and the message that reaches the limit says so. `count` is a
/// counter that the caller keeps, and it is only incremented while it is below
/// `max`.
#[macro_export]
macro_rules! limited_media_log {
    ($level:ident, $media_log:expr, $count:expr, $max:expr, $($arg:tt)*) => {{
        if $count < $max {
            $count += 1;
            let __note = if $count == $max {
                "(Log limit reached. Further similar entries may be suppressed): "
            } else {
                ""
            };
            $crate::media_log!($level, $media_log, "{}{}", __note, format_args!($($arg)*));
        }
    }};
}
