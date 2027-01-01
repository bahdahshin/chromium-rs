// Copyright 2022 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/capabilities/webrtc_video_stats_db_impl.h` and `.cc`.
//!
//! [`WebrtcVideoStatsDBImpl`] stores the video stats in a proto database. The
//! database is the `ProtoDatabase` trait of `components-history-s1`, and it is
//! created by the `ProtoDatabaseProvider` of `components-segmentation-platform-s6`.
//!
//! The C++ class is not thread safe and runs on one sequence. Here the state is
//! in an `Rc<RefCell<..>>`, and the callbacks of the database hold a `Weak`
//! reference to it, as the C++ callbacks hold a `WeakPtr`. A callback that
//! arrives after the database is dropped is not run.
//!
//! The C++ `base::Clock` is a `Rc<dyn Clock>`, and the UMA histograms are
//! recorded in the [`Histograms`] of the database.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::rc::{Rc, Weak};
use std::sync::OnceLock;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use chromium_base::feature::FeatureList;
use chromium_base::metrics::Histograms;
use chromium_base::task::TaskQueue;
use chromium_base::time::{Clock, Time, TimeDelta, TimeTicks};
use components_history_s1::proto_database::{
    InitStatus, KeyFilter, KeyIteratorAction, KeyIteratorController,
};
use components_segmentation_platform_s6::leveldb_proto::public::proto_database_provider::{
    BoxedProtoDatabase, ProtoDatabaseFactory, ProtoDatabaseProvider,
};
use components_trusted_vault_s2::shared_proto_database_client_list::ProtoDbType;

use crate::webrtc_video_stats_db::{
    get_max_entries_per_config, get_max_time_to_keep_stats, VideoDescKey, VideoStats,
    VideoStatsCollection, VideoStatsEntry, WebrtcVideoStatsDB, FRAMES_PROCESSED_MAX_VALUE,
    FRAMES_PROCESSED_MIN_VALUE, P99_PROCESSING_TIME_MAX_VALUE_MS, P99_PROCESSING_TIME_MIN_VALUE_MS,
};
use media_cast_s1::pending_operations::{Id as OpId, PendingOperations};

/// `media::WebrtcVideoStatsProto`: one stats sample. The fields are proto2
/// `optional` fields, so each has the value zero until it is set.
///
/// The generated class of `media/capabilities/webrtc_video_stats.proto` is not in
/// `chromium-proto`, so it is written here with the same fields.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct WebrtcVideoStatsProto {
    /// Milliseconds since the Unix epoch of this entry.
    pub timestamp: f64,
    pub frames_processed: u32,
    pub key_frames_processed: u32,
    pub p99_processing_time_ms: f32,
}

/// `media::WebrtcVideoStatsEntryProto`: the samples of one configuration, the
/// latest first.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct WebrtcVideoStatsEntryProto {
    pub stats: Vec<WebrtcVideoStatsProto>,
}

/// `base::DefaultClock`: the system time.
#[derive(Clone, Copy, Debug, Default)]
pub struct DefaultClock;

impl Clock for DefaultClock {
    fn now(&self) -> Time {
        let micros = match SystemTime::now().duration_since(UNIX_EPOCH) {
            Ok(since) => i64::try_from(since.as_micros()).unwrap_or(i64::MAX),
            Err(before) => -i64::try_from(before.duration().as_micros()).unwrap_or(i64::MAX),
        };
        Time::UNIX_EPOCH + TimeDelta::from_micros(micros)
    }

    fn now_ticks(&self) -> TimeTicks {
        static START: OnceLock<Instant> = OnceLock::new();
        let start = START.get_or_init(Instant::now);
        let micros = i64::try_from(start.elapsed().as_micros()).unwrap_or(i64::MAX);
        TimeTicks::from_origin(TimeDelta::from_micros(micros))
    }
}

/// The database of the entries, with the entries as values.
type Db = BoxedProtoDatabase<WebrtcVideoStatsEntryProto, WebrtcVideoStatsEntryProto>;

/// The state of one database. The `WebrtcVideoStatsDBImpl` members of the C++
/// class.
struct State {
    pending_operations: PendingOperations,
    /// Whether initialization has completed. Set even when it failed.
    db_init: bool,
    /// Set to `None` when initialization fails.
    db: Option<Db>,
    wall_clock: Rc<dyn Clock>,
    features: FeatureList,
    histograms: Histograms,
}

impl State {
    /// `IsInitialized()`: the database has completed initialization and has not
    /// failed it.
    fn is_initialized(&self) -> bool {
        self.db_init && self.db.is_some()
    }

    /// `UMA_HISTOGRAM_BOOLEAN`.
    fn record_bool(&self, name: &str, value: bool) {
        self.histograms.record(name, i64::from(value));
    }

    /// `AreStatsValid()`: also records whether the stats were valid.
    fn are_stats_valid(&self, stats_proto: &WebrtcVideoStatsEntryProto) -> bool {
        let valid = stats_are_valid(stats_proto, get_max_entries_per_config(&self.features));
        self.record_bool("Media.WebrtcVideoStatsDB.OpSuccess.Validate", valid);
        valid
    }

    /// `WriteUpdatedEntry()`. Returns the callback that must run now with
    /// `false`, if the database cannot be written. Otherwise the callback runs
    /// when the write completes.
    #[allow(clippy::too_many_arguments)]
    fn write_updated_entry(
        &mut self,
        weak: Weak<RefCell<State>>,
        op_id: OpId,
        key: &VideoDescKey,
        new_video_stats: &VideoStats,
        append_done_cb: Box<dyn FnOnce(bool)>,
        read_success: bool,
        existing_entry_proto: Option<WebrtcVideoStatsEntryProto>,
    ) -> Option<Box<dyn FnOnce(bool)>> {
        self.pending_operations.complete(op_id);

        // Note: outcome of "Write" operation logged in OnEntryUpdated().
        self.record_bool("Media.WebrtcVideoStatsDB.OpSuccess.Read", read_success);

        if !read_success {
            return Some(append_done_cb);
        }
        if self.db.is_none() {
            return Some(append_done_cb);
        }

        let existing_entry_proto = match existing_entry_proto {
            Some(existing) if self.are_stats_valid(&existing) => existing,
            // Default instance will not have any stats entries.
            _ => WebrtcVideoStatsEntryProto::default(),
        };

        // Create a new entry, with new stats in the front and copy any existing
        // stats to the back.
        let new_timestamp = ms_since_unix_epoch(self.wall_clock.now());
        let new_stats = WebrtcVideoStatsProto {
            frames_processed: new_video_stats.frames_processed,
            key_frames_processed: new_video_stats.key_frames_processed,
            p99_processing_time_ms: new_video_stats.p99_processing_time_ms,
            timestamp: new_timestamp,
        };
        let mut new_entry_proto = WebrtcVideoStatsEntryProto {
            stats: vec![new_stats],
        };

        // Append existing entries.
        let max_time_to_keep_stats = get_max_time_to_keep_stats(&self.features);
        let max_entries_per_config = get_max_entries_per_config(&self.features);
        debug_assert!(max_time_to_keep_stats > TimeDelta::ZERO);
        let mut previous_timestamp = new_timestamp;
        for existing_stats in &existing_entry_proto.stats {
            // Discard existing stats that have expired, if the entry is full, or
            // if the timestamps come in the wrong order.
            if self.wall_clock.now() - time_from_ms_since_unix_epoch(existing_stats.timestamp)
                <= max_time_to_keep_stats
                && len_below(new_entry_proto.stats.len(), max_entries_per_config)
                && existing_stats.timestamp < previous_timestamp
            {
                previous_timestamp = existing_stats.timestamp;
                new_entry_proto.stats.push(existing_stats.clone());
            }
        }

        // Make sure we never write bogus stats into the DB! While its possible the
        // DB may experience some corruption (disk), we should have detected that
        // above and discarded any bad data prior to this upcoming save.
        debug_assert!(stats_are_valid(&new_entry_proto, max_entries_per_config));

        // Push the update to the DB.
        let key_bytes = key.serialize().into_bytes();
        let Some(db) = self.db.as_mut() else {
            return Some(append_done_cb);
        };
        let write_op = self.pending_operations.start("Write");
        db.update_entries(
            vec![(key_bytes, new_entry_proto)],
            Vec::new(),
            Box::new(move |success: bool| {
                on_entry_updated(&weak, write_op, append_done_cb, success);
            }),
        );
        None
    }
}

/// `AreStatsValid()` without the UMA record: the checks of the stats entry.
fn stats_are_valid(stats_proto: &WebrtcVideoStatsEntryProto, max_entries_per_config: i32) -> bool {
    // Check for corruption.
    let mut are_stats_valid = !stats_proto.stats.is_empty()
        && i64::try_from(stats_proto.stats.len())
            .is_ok_and(|len| len <= i64::from(max_entries_per_config));

    // Verify each entry.
    let mut previous_timestamp = f64::MAX;
    for stats_entry in &stats_proto.stats {
        // The stats are ordered with the latest entry first.
        are_stats_valid &= previous_timestamp > stats_entry.timestamp;
        are_stats_valid &= stats_entry.frames_processed >= FRAMES_PROCESSED_MIN_VALUE
            && stats_entry.frames_processed <= FRAMES_PROCESSED_MAX_VALUE;
        are_stats_valid &= stats_entry.frames_processed >= stats_entry.key_frames_processed;
        are_stats_valid &= stats_entry.p99_processing_time_ms >= P99_PROCESSING_TIME_MIN_VALUE_MS
            && stats_entry.p99_processing_time_ms <= P99_PROCESSING_TIME_MAX_VALUE_MS;
        previous_timestamp = stats_entry.timestamp;
    }
    are_stats_valid
}

/// Whether `len` is at most `max` for a count of stats, in the C++ `int`
/// comparison of `stats_size() <= max`.
fn len_below(len: usize, max: i32) -> bool {
    i64::try_from(len).is_ok_and(|len| len < i64::from(max))
}

/// `Time::InMillisecondsFSinceUnixEpochIgnoringNull()`.
fn ms_since_unix_epoch(time: Time) -> f64 {
    (time - Time::UNIX_EPOCH).in_micros() as f64 / 1000.0
}

/// `Time::FromMillisecondsSinceUnixEpoch(double)`. NaN is the null time.
fn time_from_ms_since_unix_epoch(ms: f64) -> Time {
    if ms.is_nan() {
        Time::default()
    } else {
        Time::UNIX_EPOCH + TimeDelta::from_micros((ms * 1000.0) as i64)
    }
}

/// `WebrtcVideoStatsDBImpl`: the stats database in a proto database.
pub struct WebrtcVideoStatsDBImpl {
    state: Rc<RefCell<State>>,
}

impl WebrtcVideoStatsDBImpl {
    /// `Create()`: the database in `db_dir`, from `db_provider`. The C++ reads
    /// the field trial parameters of the process. Here `features` is the feature
    /// state to read them from. The database operations and the timeouts of the
    /// pending operations run on `task_queue`.
    pub fn create<F: ProtoDatabaseFactory + 'static>(
        db_dir: PathBuf,
        db_provider: &ProtoDatabaseProvider<F>,
        task_queue: TaskQueue,
        features: FeatureList,
    ) -> Self {
        let proto_db = db_provider
            .get_db::<WebrtcVideoStatsEntryProto, WebrtcVideoStatsEntryProto>(
                ProtoDbType::WebrtcVideoStatsDb,
                db_dir,
                task_queue.clone(),
            );
        Self::new_with_db(proto_db, task_queue, features)
    }

    /// The private constructor of the C++ class, which the tests use with a fake
    /// database.
    fn new_with_db(db: Db, task_queue: TaskQueue, features: FeatureList) -> Self {
        let histograms = Histograms::default();
        Self {
            state: Rc::new(RefCell::new(State {
                pending_operations: PendingOperations::new(
                    "Media.WebrtcVideoStatsDB.OpTiming.",
                    task_queue,
                    histograms.clone(),
                ),
                db_init: false,
                db: Some(db),
                wall_clock: Rc::new(DefaultClock),
                features,
                histograms,
            })),
        }
    }

    /// `set_wall_clock_for_test()`.
    #[cfg(test)]
    fn set_wall_clock_for_test(&mut self, clock: Rc<dyn Clock>) {
        self.state.borrow_mut().wall_clock = clock;
    }
}

impl WebrtcVideoStatsDB for WebrtcVideoStatsDBImpl {
    fn initialize(&mut self, init_cb: Box<dyn FnOnce(bool)>) {
        let weak = Rc::downgrade(&self.state);
        let unused = {
            let mut guard = self.state.borrow_mut();
            let state = &mut *guard;
            debug_assert!(!state.is_initialized());
            match state.db.as_mut() {
                Some(db) => {
                    let op_id = state.pending_operations.start("Initialize");
                    db.init(Box::new(move |status: InitStatus| {
                        on_init(&weak, op_id, init_cb, status);
                    }));
                    None
                }
                None => Some(init_cb),
            }
        };
        if let Some(init_cb) = unused {
            init_cb(false);
        }
    }

    fn append_video_stats(
        &mut self,
        key: &VideoDescKey,
        video_stats: &VideoStats,
        append_done_cb: Box<dyn FnOnce(bool)>,
    ) {
        let weak = Rc::downgrade(&self.state);
        let key = *key;
        let video_stats = *video_stats;
        let unused = {
            let mut guard = self.state.borrow_mut();
            let state = &mut *guard;
            debug_assert!(state.is_initialized());
            match state.db.as_mut() {
                Some(db) => {
                    let op_id = state.pending_operations.start("Read");
                    db.get_entry(
                        &key.serialize().into_bytes(),
                        Box::new(
                            move |read_success: bool,
                                  existing: Option<WebrtcVideoStatsEntryProto>| {
                                on_read_for_append(
                                    &weak,
                                    op_id,
                                    key,
                                    video_stats,
                                    append_done_cb,
                                    read_success,
                                    existing,
                                );
                            },
                        ),
                    );
                    None
                }
                None => Some(append_done_cb),
            }
        };
        if let Some(append_done_cb) = unused {
            append_done_cb(false);
        }
    }

    fn get_video_stats(
        &mut self,
        key: &VideoDescKey,
        get_stats_cb: Box<dyn FnOnce(bool, Option<VideoStatsEntry>)>,
    ) {
        let weak = Rc::downgrade(&self.state);
        let key = *key;
        let unused = {
            let mut guard = self.state.borrow_mut();
            let state = &mut *guard;
            debug_assert!(state.is_initialized());
            match state.db.as_mut() {
                Some(db) => {
                    let op_id = state.pending_operations.start("Read");
                    db.get_entry(
                        &key.serialize().into_bytes(),
                        Box::new(
                            move |success: bool, stats_proto: Option<WebrtcVideoStatsEntryProto>| {
                                on_got_video_stats(&weak, op_id, get_stats_cb, success, stats_proto);
                            },
                        ),
                    );
                    None
                }
                None => Some(get_stats_cb),
            }
        };
        if let Some(get_stats_cb) = unused {
            get_stats_cb(false, None);
        }
    }

    fn get_video_stats_collection(
        &mut self,
        key: &VideoDescKey,
        get_stats_cb: Box<dyn FnOnce(bool, Option<VideoStatsCollection>)>,
    ) {
        let weak = Rc::downgrade(&self.state);
        // Filter out all entries starting as the serialized key without pixels.
        // This corresponds to all entries with the same codec profile, hardware
        // accelerate, and decode/encode.
        let key_without_pixels = key.serialize_without_pixels().into_bytes();
        let unused = {
            let mut guard = self.state.borrow_mut();
            let state = &mut *guard;
            debug_assert!(state.is_initialized());
            match state.db.as_mut() {
                Some(db) => {
                    let filter = key_without_pixels.clone();
                    let key_iterator_controller: KeyIteratorController =
                        Rc::new(move |key: &[u8]| {
                            if key.starts_with(&filter) {
                                // Include this entry and continue the search if the
                                // key has the same beginning as `key_without_pixels`.
                                KeyIteratorAction::LoadAndContinue
                            } else {
                                // Cancel otherwise.
                                KeyIteratorAction::SkipAndStop
                            }
                        });
                    let op_id = state.pending_operations.start("Read");
                    db.load_keys_and_entries_while(
                        &key_without_pixels,
                        &key_iterator_controller,
                        Box::new(
                            move |success: bool,
                                  stats_proto_collection: Option<
                                BTreeMap<Vec<u8>, WebrtcVideoStatsEntryProto>,
                            >| {
                                on_got_video_stats_collection(
                                    &weak,
                                    op_id,
                                    get_stats_cb,
                                    success,
                                    stats_proto_collection,
                                );
                            },
                        ),
                    );
                    None
                }
                None => Some(get_stats_cb),
            }
        };
        if let Some(get_stats_cb) = unused {
            get_stats_cb(false, None);
        }
    }

    fn clear_stats(&mut self, clear_done_cb: Box<dyn FnOnce()>) {
        let weak = Rc::downgrade(&self.state);
        let unused = {
            let mut guard = self.state.borrow_mut();
            let state = &mut *guard;
            match state.db.as_mut() {
                Some(db) => {
                    let op_id = state.pending_operations.start("Clear");
                    let delete_all: KeyFilter = Rc::new(|_key: &[u8]| true);
                    db.update_entries_with_remove_filter(
                        Vec::new(),
                        &delete_all,
                        Box::new(move |success: bool| {
                            on_stats_cleared(&weak, op_id, clear_done_cb, success);
                        }),
                    );
                    None
                }
                None => Some(clear_done_cb),
            }
        };
        // Clearing is best effort, so the callback runs when there is no
        // database to clear.
        if let Some(clear_done_cb) = unused {
            clear_done_cb();
        }
    }
}

/// `OnInit()`: the database has completed initialization with `status`.
fn on_init(
    weak: &Weak<RefCell<State>>,
    op_id: OpId,
    init_cb: Box<dyn FnOnce(bool)>,
    status: InitStatus,
) {
    let Some(state) = weak.upgrade() else {
        return;
    };
    let (success, failed_db) = {
        let mut guard = state.borrow_mut();
        let state = &mut *guard;
        debug_assert_ne!(status, InitStatus::InvalidOperation);
        let success = status == InitStatus::Ok;
        state.pending_operations.complete(op_id);
        state.record_bool("Media.WebrtcVideoStatsDB.OpSuccess.Initialize", success);

        state.db_init = true;

        // Can't use DB when initialization fails.
        let failed_db = if success { None } else { state.db.take() };
        (success, failed_db)
    };
    // Dropped after the borrow ends.
    drop(failed_db);
    init_cb(success);
}

/// The read of the entry of `AppendVideoStats()` has completed.
fn on_read_for_append(
    weak: &Weak<RefCell<State>>,
    op_id: OpId,
    key: VideoDescKey,
    video_stats: VideoStats,
    append_done_cb: Box<dyn FnOnce(bool)>,
    read_success: bool,
    existing: Option<WebrtcVideoStatsEntryProto>,
) {
    let Some(state) = weak.upgrade() else {
        return;
    };
    let unused = state.borrow_mut().write_updated_entry(
        weak.clone(),
        op_id,
        &key,
        &video_stats,
        append_done_cb,
        read_success,
        existing,
    );
    if let Some(append_done_cb) = unused {
        append_done_cb(false);
    }
}

/// `OnEntryUpdated()`: the write of an entry has completed.
fn on_entry_updated(
    weak: &Weak<RefCell<State>>,
    op_id: OpId,
    append_done_cb: Box<dyn FnOnce(bool)>,
    success: bool,
) {
    let Some(state) = weak.upgrade() else {
        return;
    };
    {
        let guard = state.borrow_mut();
        guard.pending_operations.complete(op_id);
        guard.record_bool("Media.WebrtcVideoStatsDB.OpSuccess.Write", success);
    }
    append_done_cb(success);
}

/// Converts the stats of `stats_proto` that are not expired, with the latest
/// first. `None` if none is left.
fn recent_entry(
    state: &State,
    stats_proto: &WebrtcVideoStatsEntryProto,
) -> Option<VideoStatsEntry> {
    let max_time_to_keep_stats = get_max_time_to_keep_stats(&state.features);
    let mut entry = VideoStatsEntry::new();
    for stats in &stats_proto.stats {
        if state.wall_clock.now() - time_from_ms_since_unix_epoch(stats.timestamp)
            <= max_time_to_keep_stats
        {
            entry.push(VideoStats::new_with_timestamp(
                stats.timestamp,
                stats.frames_processed,
                stats.key_frames_processed,
                stats.p99_processing_time_ms,
            ));
        }
    }
    // Clear the entry if all stats were expired.
    if entry.is_empty() {
        None
    } else {
        Some(entry)
    }
}

/// `OnGotVideoStats()`: the read of the entry of one key has completed.
fn on_got_video_stats(
    weak: &Weak<RefCell<State>>,
    op_id: OpId,
    get_stats_cb: Box<dyn FnOnce(bool, Option<VideoStatsEntry>)>,
    success: bool,
    stats_proto: Option<WebrtcVideoStatsEntryProto>,
) {
    let Some(state) = weak.upgrade() else {
        return;
    };
    let entry = {
        let mut guard = state.borrow_mut();
        let state = &mut *guard;
        state.pending_operations.complete(op_id);
        state.record_bool("Media.WebrtcVideoStatsDB.OpSuccess.Read", success);

        // Convert from WebrtcVideoStatsEntryProto to VideoStatsEntry.
        match stats_proto {
            Some(stats_proto) if state.are_stats_valid(&stats_proto) => {
                debug_assert!(success);
                recent_entry(state, &stats_proto)
            }
            _ => None,
        }
    };
    get_stats_cb(success, entry);
}

/// `OnGotVideoStatsCollection()`: the read of the entries of all the keys with
/// the same key without pixels has completed.
fn on_got_video_stats_collection(
    weak: &Weak<RefCell<State>>,
    op_id: OpId,
    get_stats_cb: Box<dyn FnOnce(bool, Option<VideoStatsCollection>)>,
    success: bool,
    stats_proto_collection: Option<BTreeMap<Vec<u8>, WebrtcVideoStatsEntryProto>>,
) {
    let Some(state) = weak.upgrade() else {
        return;
    };
    let collection = {
        let mut guard = state.borrow_mut();
        let state = &mut *guard;
        state.pending_operations.complete(op_id);
        state.record_bool("Media.WebrtcVideoStatsDB.OpSuccess.Read", success);

        // Convert from a map of WebrtcVideoStatsEntryProto to VideoStatsCollection.
        match stats_proto_collection {
            Some(stats_proto_collection) => {
                debug_assert!(success);
                let mut collection = VideoStatsCollection::new();
                for (pixel_key, video_stats_entry) in &stats_proto_collection {
                    if state.are_stats_valid(video_stats_entry) {
                        if let Some(entry) = recent_entry(state, video_stats_entry) {
                            if let Some(pixels) = VideoDescKey::parse_pixels_from_key(pixel_key) {
                                // Like `std::map::insert`, keeps an entry that is
                                // already there.
                                collection.entry(pixels).or_insert(entry);
                            }
                        }
                    }
                }
                if collection.is_empty() {
                    None
                } else {
                    Some(collection)
                }
            }
            None => None,
        }
    };
    get_stats_cb(success, collection);
}

/// `OnStatsCleared()`. The callback runs whether or not clearing succeeded.
fn on_stats_cleared(
    weak: &Weak<RefCell<State>>,
    op_id: OpId,
    clear_done_cb: Box<dyn FnOnce()>,
    success: bool,
) {
    let Some(state) = weak.upgrade() else {
        return;
    };
    {
        let guard = state.borrow_mut();
        guard.pending_operations.complete(op_id);
        guard.record_bool("Media.WebrtcVideoStatsDB.OpSuccess.Clear", success);
    }
    // We don't pass success to `clear_done_cb`. Clearing is best effort and there
    // is no additional action for callers to take in case of failure.
    clear_done_cb();
}

#[cfg(test)]
mod tests {
    use super::*;
    use components_history_s1::proto_database::{
        InternalGetCallback, InternalLoadCallback, InternalLoadKeysAndEntriesCallback,
        ProtoDatabase, SimpleOptions, UpdateCallback,
    };
    use std::cell::Cell;

    use chromium_base::time::TestClock;

    use media_base_s2::media_switches::WEBRTC_MEDIA_CAPABILITIES_PARAMETERS;
    use media_base_s3::video_codecs::VideoCodecProfile;

    /// `FakeDB` of `components/leveldb_proto/testing/fake_db.h`, with the calls
    /// that these tests make. The database is a map from key to entry, and the
    /// callbacks are kept until the test runs them.
    #[derive(Default)]
    struct FakeState {
        entries: BTreeMap<Vec<u8>, WebrtcVideoStatsEntryProto>,
        init_callback: Option<Box<dyn FnOnce(InitStatus)>>,
        get_callback: Option<Box<dyn FnOnce(bool)>>,
        update_callback: Option<Box<dyn FnOnce(bool)>>,
        load_callback: Option<Box<dyn FnOnce(bool)>>,
        load_keys_callback: Option<Box<dyn FnOnce(bool)>>,
        destroy_callback: Option<Box<dyn FnOnce(bool)>>,
    }

    /// The test's handle on the fake. The database it gives to the stats
    /// database shares the state.
    #[derive(Clone, Default)]
    struct FakeDbHandle(Rc<RefCell<FakeState>>);

    /// The database that the stats database uses.
    struct FakeDb(FakeDbHandle);

    /// Runs a pending callback of the fake, with `success`. Panics if the callback
    /// is not there, as `InvokingInvalidCallback()` does.
    fn run_pending(pending: Option<Box<dyn FnOnce(bool)>>, name: &str, success: bool) {
        match pending {
            Some(callback) => callback(success),
            None => panic!("Test tried to invoke FakeDB {name}, but this callback is not present"),
        }
    }

    impl FakeDbHandle {
        fn init_status_callback(&self, status: InitStatus) {
            let pending = self.0.borrow_mut().init_callback.take();
            match pending {
                Some(callback) => callback(status),
                None => {
                    panic!("Test tried to invoke FakeDB InitStatusCallback, but it is not present")
                }
            }
        }
        fn get_callback(&self, success: bool) {
            let pending = self.0.borrow_mut().get_callback.take();
            run_pending(pending, "GetCallback", success);
        }
        fn update_callback(&self, success: bool) {
            let pending = self.0.borrow_mut().update_callback.take();
            run_pending(pending, "UpdateCallback", success);
        }
        fn load_callback(&self, success: bool) {
            let pending = self.0.borrow_mut().load_callback.take();
            run_pending(pending, "LoadCallback", success);
        }
        /// The entries that pass `keep` and start with `prefix`, in key order.
        fn entries_where(
            &self,
            keep: &dyn Fn(&[u8]) -> bool,
            prefix: &[u8],
        ) -> BTreeMap<Vec<u8>, WebrtcVideoStatsEntryProto> {
            self.0
                .borrow()
                .entries
                .iter()
                .filter(|(key, _)| keep(key) && key.starts_with(prefix))
                .map(|(key, entry)| (key.clone(), entry.clone()))
                .collect()
        }
    }

    impl ProtoDatabase<WebrtcVideoStatsEntryProto> for FakeDb {
        type ReadOptions = ();
        type DbOptions = SimpleOptions;

        fn init(&mut self, callback: Box<dyn FnOnce(InitStatus)>) {
            self.0 .0.borrow_mut().init_callback = Some(callback);
        }

        fn init_with_options(
            &mut self,
            _unique_db_options: &SimpleOptions,
            callback: Box<dyn FnOnce(InitStatus)>,
        ) {
            self.init(callback);
        }

        fn update_entries(
            &mut self,
            entries_to_save: Vec<(Vec<u8>, WebrtcVideoStatsEntryProto)>,
            keys_to_remove: Vec<Vec<u8>>,
            callback: UpdateCallback,
        ) {
            let mut state = self.0 .0.borrow_mut();
            for (key, entry) in entries_to_save {
                state.entries.insert(key, entry);
            }
            for key in keys_to_remove {
                state.entries.remove(&key);
            }
            state.update_callback = Some(callback);
        }

        fn update_entries_with_remove_filter(
            &mut self,
            entries_to_save: Vec<(Vec<u8>, WebrtcVideoStatsEntryProto)>,
            delete_key_filter: &KeyFilter,
            callback: UpdateCallback,
        ) {
            let mut state = self.0 .0.borrow_mut();
            state.entries.retain(|key, _| !delete_key_filter(key));
            for (key, entry) in entries_to_save {
                state.entries.insert(key, entry);
            }
            state.update_callback = Some(callback);
        }

        fn load_entries(&mut self, callback: InternalLoadCallback<WebrtcVideoStatsEntryProto>) {
            let keep_all: KeyFilter = Rc::new(|_key: &[u8]| true);
            self.load_entries_with_filter_and_options(&keep_all, &(), b"", callback);
        }

        fn load_entries_with_filter(
            &mut self,
            filter: &KeyFilter,
            callback: InternalLoadCallback<WebrtcVideoStatsEntryProto>,
        ) {
            self.load_entries_with_filter_and_options(filter, &(), b"", callback);
        }

        fn load_entries_with_filter_and_options(
            &mut self,
            key_filter: &KeyFilter,
            _options: &(),
            target_prefix: &[u8],
            callback: InternalLoadCallback<WebrtcVideoStatsEntryProto>,
        ) {
            let entries: Vec<WebrtcVideoStatsEntryProto> = self
                .0
                .entries_where(&**key_filter, target_prefix)
                .into_values()
                .collect();
            self.0 .0.borrow_mut().load_callback =
                Some(Box::new(move |success| callback(success, Some(entries))));
        }

        fn load_keys_and_entries(
            &mut self,
            callback: InternalLoadKeysAndEntriesCallback<WebrtcVideoStatsEntryProto>,
        ) {
            let keep_all: KeyFilter = Rc::new(|_key: &[u8]| true);
            self.load_keys_and_entries_with_filter(&keep_all, callback);
        }

        fn load_keys_and_entries_with_filter(
            &mut self,
            filter: &KeyFilter,
            callback: InternalLoadKeysAndEntriesCallback<WebrtcVideoStatsEntryProto>,
        ) {
            self.load_keys_and_entries_with_filter_and_options(filter, &(), b"", callback);
        }

        fn load_keys_and_entries_with_filter_and_options(
            &mut self,
            filter: &KeyFilter,
            _options: &(),
            target_prefix: &[u8],
            callback: InternalLoadKeysAndEntriesCallback<WebrtcVideoStatsEntryProto>,
        ) {
            let entries = self.0.entries_where(&**filter, target_prefix);
            self.0 .0.borrow_mut().load_callback =
                Some(Box::new(move |success| callback(success, Some(entries))));
        }

        fn load_keys_and_entries_in_range(
            &mut self,
            start: &[u8],
            end: &[u8],
            callback: InternalLoadKeysAndEntriesCallback<WebrtcVideoStatsEntryProto>,
        ) {
            let entries = self
                .0
                .entries_where(&|key: &[u8]| key >= start && key <= end, b"");
            self.0 .0.borrow_mut().load_callback =
                Some(Box::new(move |success| callback(success, Some(entries))));
        }

        fn load_keys_and_entries_while(
            &mut self,
            start: &[u8],
            controller: &KeyIteratorController,
            callback: InternalLoadKeysAndEntriesCallback<WebrtcVideoStatsEntryProto>,
        ) {
            let mut entries = BTreeMap::new();
            {
                let state = self.0 .0.borrow();
                for (key, entry) in &state.entries {
                    if key.as_slice() < start {
                        continue;
                    }
                    let action = controller(key);
                    if action == KeyIteratorAction::LoadAndContinue
                        || action == KeyIteratorAction::LoadAndStop
                    {
                        entries.insert(key.clone(), entry.clone());
                    }
                    if action == KeyIteratorAction::SkipAndStop
                        || action == KeyIteratorAction::LoadAndStop
                    {
                        break;
                    }
                }
            }
            self.0 .0.borrow_mut().load_callback =
                Some(Box::new(move |success| callback(success, Some(entries))));
        }

        fn load_keys(&mut self, callback: components_history_s1::proto_database::LoadKeysCallback) {
            let keys: Vec<Vec<u8>> = self.0 .0.borrow().entries.keys().cloned().collect();
            self.0 .0.borrow_mut().load_keys_callback =
                Some(Box::new(move |success| callback(success, Some(keys))));
        }

        fn get_entry(
            &mut self,
            key: &[u8],
            callback: InternalGetCallback<WebrtcVideoStatsEntryProto>,
        ) {
            let entry = self.0 .0.borrow().entries.get(key).cloned();
            self.0 .0.borrow_mut().get_callback =
                Some(Box::new(move |success| callback(success, entry)));
        }

        fn destroy(&mut self, callback: components_history_s1::proto_database::DestroyCallback) {
            self.0 .0.borrow_mut().entries.clear();
            self.0 .0.borrow_mut().destroy_callback = Some(callback);
        }
    }

    /// The outcome of a call of the stats database, as the mock callbacks
    /// record it.
    #[derive(Debug, PartialEq)]
    enum Call {
        Initialized(bool),
        Appended(bool),
        Got(bool, Option<VideoStatsEntry>),
        GotCollection(bool, Option<VideoStatsCollection>),
        Cleared,
    }

    /// The time of the test clock: 2026-01-01 00:00 UTC.
    const TEST_NOW_SECS: i64 = 1_767_225_600;

    /// One fixture per test, as `WebrtcVideoStatsDBImplTest`.
    struct Fixture {
        queue: TaskQueue,
        fake: FakeDbHandle,
        stats_db: WebrtcVideoStatsDBImpl,
        calls: Rc<RefCell<Vec<Call>>>,
        k_decode_stats_key_vp9: VideoDescKey,
        k_decode_stats_key_vp9_hw: VideoDescKey,
        k_decode_stats_key_vp9_full_hd: VideoDescKey,
        k_decode_stats_key_vp9_4k: VideoDescKey,
        k_decode_stats_key_h264: VideoDescKey,
        k_encode_stats_key_vp9: VideoDescKey,
    }

    /// The milliseconds since the epoch of `time`, as the C++ stores them.
    fn ms_of(time: Time) -> f64 {
        ms_since_unix_epoch(time)
    }

    impl Fixture {
        fn new() -> Self {
            Self::with_features(FeatureList::default())
        }

        fn with_features(features: FeatureList) -> Self {
            let queue = TaskQueue::default();
            let fake = FakeDbHandle::default();
            let stats_db = WebrtcVideoStatsDBImpl::new_with_db(
                Box::new(FakeDb(fake.clone())),
                queue.clone(),
                features.clone(),
            );
            let key = |is_decode_stats, codec_profile, hardware_accelerated, pixels| {
                VideoDescKey::make_bucketed_key(
                    is_decode_stats,
                    codec_profile,
                    hardware_accelerated,
                    pixels,
                )
            };
            Self {
                queue,
                fake,
                stats_db,
                calls: Rc::new(RefCell::new(Vec::new())),
                k_decode_stats_key_vp9: key(
                    true,
                    VideoCodecProfile::Vp9Profile3,
                    false,
                    1280 * 720,
                ),
                k_decode_stats_key_vp9_hw: key(
                    true,
                    VideoCodecProfile::Vp9Profile3,
                    true,
                    1280 * 720,
                ),
                k_decode_stats_key_vp9_full_hd: key(
                    true,
                    VideoCodecProfile::Vp9Profile3,
                    false,
                    1920 * 1080,
                ),
                k_decode_stats_key_vp9_4k: key(
                    true,
                    VideoCodecProfile::Vp9Profile3,
                    false,
                    3840 * 2160,
                ),
                k_decode_stats_key_h264: key(
                    true,
                    VideoCodecProfile::H264Baseline,
                    false,
                    1920 * 1080,
                ),
                k_encode_stats_key_vp9: key(
                    false,
                    VideoCodecProfile::Vp9Profile3,
                    false,
                    1280 * 720,
                ),
            }
        }

        /// A callback that records `call` with its argument.
        fn recorder(&self, call: fn(bool) -> Call) -> Box<dyn FnOnce(bool)> {
            let calls = self.calls.clone();
            Box::new(move |success| calls.borrow_mut().push(call(success)))
        }

        fn take_calls(&self) -> Vec<Call> {
            std::mem::take(&mut *self.calls.borrow_mut())
        }

        fn set_db_clock(&mut self, clock: &TestClock) {
            self.stats_db
                .set_wall_clock_for_test(Rc::new(clock.clone()));
        }

        fn verify_one_pending_op(&self, op_name: &str) {
            let state = self.stats_db.state.borrow();
            let ops = state.pending_operations.get_pending_ops_for_test();
            assert_eq!(ops.len(), 1);
            let Some(pending_op) = ops.values().next() else {
                panic!("no pending operation");
            };
            assert!(pending_op.uma_str().ends_with(op_name));
        }

        fn verify_no_pending_ops(&self) {
            let state = self.stats_db.state.borrow();
            assert!(state
                .pending_operations
                .get_pending_ops_for_test()
                .is_empty());
        }

        fn initialize_db(&mut self) {
            self.stats_db.initialize(self.recorder(Call::Initialized));
            self.fake.init_status_callback(InitStatus::Ok);
            assert_eq!(self.take_calls(), vec![Call::Initialized(true)]);
        }

        fn append_stats(&mut self, key: &VideoDescKey, entry: &VideoStats) {
            self.stats_db
                .append_video_stats(key, entry, self.recorder(Call::Appended));
            self.verify_one_pending_op("Read");
            self.fake.get_callback(true);
            self.verify_one_pending_op("Write");
            self.fake.update_callback(true);
            assert_eq!(self.take_calls(), vec![Call::Appended(true)]);
        }

        fn verify_read_stats(&mut self, key: &VideoDescKey, expected: &VideoStatsEntry) {
            let calls = self.calls.clone();
            self.stats_db.get_video_stats(
                key,
                Box::new(move |success: bool, entry: Option<VideoStatsEntry>| {
                    calls.borrow_mut().push(Call::Got(success, entry));
                }),
            );
            self.verify_one_pending_op("Read");
            self.fake.get_callback(true);
            assert_eq!(
                self.take_calls(),
                vec![Call::Got(true, Some(expected.clone()))]
            );
        }

        fn verify_read_stats_collection(
            &mut self,
            key: &VideoDescKey,
            expected: &VideoStatsCollection,
        ) {
            let calls = self.calls.clone();
            self.stats_db.get_video_stats_collection(
                key,
                Box::new(
                    move |success: bool, collection: Option<VideoStatsCollection>| {
                        calls
                            .borrow_mut()
                            .push(Call::GotCollection(success, collection));
                    },
                ),
            );
            self.verify_one_pending_op("Read");
            self.fake.load_callback(true);
            assert_eq!(
                self.take_calls(),
                vec![Call::GotCollection(true, Some(expected.clone()))]
            );
        }

        fn verify_empty_stats(&mut self, key: &VideoDescKey) {
            let calls = self.calls.clone();
            self.stats_db.get_video_stats(
                key,
                Box::new(move |success: bool, entry: Option<VideoStatsEntry>| {
                    calls.borrow_mut().push(Call::Got(success, entry));
                }),
            );
            self.verify_one_pending_op("Read");
            self.fake.get_callback(true);
            assert_eq!(self.take_calls(), vec![Call::Got(true, None)]);
        }

        /// Writes `proto` under `key` directly into the fake database, as the C++
        /// test does, and checks that the write succeeded.
        fn append_to_proto_db(&mut self, key: &VideoDescKey, proto: &WebrtcVideoStatsEntryProto) {
            let mut db = FakeDb(self.fake.clone());
            let succeeded = Rc::new(Cell::new(false));
            let succeeded_in_cb = succeeded.clone();
            db.update_entries(
                vec![(key.serialize().into_bytes(), proto.clone())],
                Vec::new(),
                Box::new(move |success: bool| succeeded_in_cb.set(success)),
            );
            self.fake.update_callback(true);
            assert!(succeeded.get());
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            // Tests should always complete any pending operations.
            if !std::thread::panicking() {
                self.verify_no_pending_ops();
            }
        }
    }

    /// The test clock, at `TEST_NOW_SECS`.
    fn test_clock() -> TestClock {
        let clock = TestClock::default();
        clock.set_now(Time::from_time_t(TEST_NOW_SECS));
        clock
    }

    #[test]
    fn initialize_failed() {
        let mut fixture = Fixture::new();
        fixture
            .stats_db
            .initialize(fixture.recorder(Call::Initialized));
        fixture.fake.init_status_callback(InitStatus::Error);
        assert_eq!(fixture.take_calls(), vec![Call::Initialized(false)]);
    }

    #[test]
    fn initialize_timed_out() {
        let mut fixture = Fixture::new();
        // Queue up an Initialize.
        fixture
            .stats_db
            .initialize(fixture.recorder(Call::Initialized));
        fixture.verify_one_pending_op("Initialize");

        // Move time forward enough to trigger timeout.
        fixture.queue.fast_forward_by(TimeDelta::from_secs(100));
        fixture.queue.run_until_idle();

        // Verify we didn't get an init callback and task is no longer considered
        // pending (because it timed out).
        assert!(fixture.take_calls().is_empty());
        fixture.verify_no_pending_ops();

        // Verify callback still works if init completes very late.
        fixture.fake.init_status_callback(InitStatus::Error);
        assert_eq!(fixture.take_calls(), vec![Call::Initialized(false)]);
    }

    #[test]
    fn read_expecting_nothing() {
        let mut fixture = Fixture::new();
        fixture.initialize_db();
        let key = fixture.k_decode_stats_key_vp9;
        fixture.verify_empty_stats(&key);
    }

    #[test]
    fn write_read_and_clear() {
        let mut fixture = Fixture::new();
        fixture.initialize_db();

        // Set test clock.
        let clock = test_clock();
        fixture.set_db_clock(&clock);

        // Append and read back some VP9 stats.
        let stats1 = VideoStats::new_with_timestamp(ms_of(clock.now()), 240, 6, 7.2);
        let entry = vec![stats1];
        let key = fixture.k_decode_stats_key_vp9;
        fixture.append_stats(&key, &stats1);
        fixture.verify_read_stats(&key, &entry);

        // Reading with the wrong key (different codec) should still return nothing.
        let h264_key = fixture.k_decode_stats_key_h264;
        let encode_key = fixture.k_encode_stats_key_vp9;
        fixture.verify_empty_stats(&h264_key);
        fixture.verify_empty_stats(&encode_key);

        // Appending new VP9 stats.
        clock.advance(TimeDelta::from_hours(1));
        let stats2 = VideoStats::new_with_timestamp(ms_of(clock.now()), 1000, 14, 6.8);

        fixture.append_stats(&key, &stats2);
        let aggregate_entry = vec![stats2, stats1];
        fixture.verify_read_stats(&key, &aggregate_entry);

        // Clear all stats from the DB.
        fixture.stats_db.clear_stats(Box::new({
            let calls = fixture.calls.clone();
            move || calls.borrow_mut().push(Call::Cleared)
        }));
        fixture.verify_one_pending_op("Clear");
        fixture.fake.update_callback(true);
        assert_eq!(fixture.take_calls(), vec![Call::Cleared]);

        // Database is now empty. Expect null entry.
        fixture.verify_empty_stats(&key);
    }

    #[test]
    fn expired_stats_are_not_returned() {
        let mut fixture = Fixture::new();
        fixture.initialize_db();

        // Set test clock.
        let clock = test_clock();
        fixture.set_db_clock(&clock);

        // Append and read back some VP9 stats.
        let stats1 = VideoStats::new_with_timestamp(ms_of(clock.now()), 240, 6, 7.2);
        let entry = vec![stats1];
        let key = fixture.k_decode_stats_key_vp9;
        fixture.append_stats(&key, &stats1);
        fixture.verify_read_stats(&key, &entry);

        // Appending new VP9 stats.
        clock.advance(TimeDelta::from_days(2));
        let stats2 = VideoStats::new_with_timestamp(ms_of(clock.now()), 1000, 14, 6.8);
        clock.set_now(time_from_ms_since_unix_epoch(stats2.timestamp));

        fixture.append_stats(&key, &stats2);
        let aggregate_entry = vec![stats2, stats1];
        fixture.verify_read_stats(&key, &aggregate_entry);

        // Set the clock to a date so that the first entry is expired.
        let max_time = get_max_time_to_keep_stats(&FeatureList::default());
        clock.set_now(
            time_from_ms_since_unix_epoch(stats1.timestamp) + TimeDelta::from_days(1) + max_time,
        );
        let nonexpired_entry = vec![stats2];
        fixture.verify_read_stats(&key, &nonexpired_entry);

        // Set the clock so that all data have expired.
        clock.set_now(
            time_from_ms_since_unix_epoch(stats2.timestamp) + TimeDelta::from_days(1) + max_time,
        );

        // All stats are expired. Expect null entry.
        fixture.verify_empty_stats(&key);
    }

    #[test]
    fn configure_expire_days() {
        let mut features = FeatureList::default();
        features.set_enabled(&WEBRTC_MEDIA_CAPABILITIES_PARAMETERS, true);

        let previous_max_days_to_keep_stats = get_max_time_to_keep_stats(&FeatureList::default());
        const NEW_MAX_DAYS_TO_KEEP_STATS: i64 = 4;
        assert!(TimeDelta::from_days(NEW_MAX_DAYS_TO_KEEP_STATS) < previous_max_days_to_keep_stats);

        // Override field trial.
        features.set_param(
            &WEBRTC_MEDIA_CAPABILITIES_PARAMETERS,
            "db_days_to_keep_stats",
            &NEW_MAX_DAYS_TO_KEEP_STATS.to_string(),
        );
        assert_eq!(
            TimeDelta::from_days(NEW_MAX_DAYS_TO_KEEP_STATS),
            get_max_time_to_keep_stats(&features)
        );

        let mut fixture = Fixture::with_features(features.clone());
        fixture.initialize_db();

        // Inject a test clock and initialize with the current time.
        let clock = test_clock();
        fixture.set_db_clock(&clock);

        // Append and verify read-back.
        let stats1 = VideoStats::new_with_timestamp(ms_of(clock.now()), 240, 6, 7.2);
        let entry = vec![stats1];
        let key = fixture.k_decode_stats_key_vp9;
        fixture.append_stats(&key, &stats1);
        fixture.verify_read_stats(&key, &entry);

        // Some simple math to avoid troubles of integer division.
        let half_days_to_keep_stats = NEW_MAX_DAYS_TO_KEEP_STATS / 2;
        let remaining_days_to_keep_stats = NEW_MAX_DAYS_TO_KEEP_STATS - half_days_to_keep_stats;

        // Advance time half way through grace period. Verify stats not expired.
        clock.advance(TimeDelta::from_days(half_days_to_keep_stats));
        fixture.verify_read_stats(&key, &entry);

        // Advance time 1 day beyond grace period, verify stats are expired.
        clock.advance(TimeDelta::from_days(remaining_days_to_keep_stats + 1));
        fixture.verify_empty_stats(&key);

        // Advance the clock 100 extra days. Verify stats still expired.
        clock.advance(TimeDelta::from_days(100));
        fixture.verify_empty_stats(&key);
    }

    #[test]
    fn new_stats_replace_old_stats() {
        let mut fixture = Fixture::new();
        fixture.initialize_db();

        // Inject a test clock and initialize with the current time.
        let clock = test_clock();
        fixture.set_db_clock(&clock);

        // Append and verify read-back.
        const NUMBER_OF_STATS_TO_ADD: i32 = 30;
        let max_entries_per_config = get_max_entries_per_config(&FeatureList::default());
        assert!(NUMBER_OF_STATS_TO_ADD > max_entries_per_config);
        let key = fixture.k_decode_stats_key_vp9;
        let mut entry: VideoStatsEntry = Vec::new();
        for i in 0..NUMBER_OF_STATS_TO_ADD {
            let stats = VideoStats::new_with_timestamp(
                ms_of(clock.now()),
                240 + i as u32,
                6,
                (7.2 + f64::from(i % 3)) as f32,
            );
            fixture.append_stats(&key, &stats);
            // Start popping the last stats entry if the number of entries has
            // reached the limit.
            if i >= max_entries_per_config {
                entry.pop();
            }
            entry.insert(0, stats);
            fixture.verify_read_stats(&key, &entry);
            clock.advance(TimeDelta::from_days(1));
        }
    }

    #[test]
    fn configure_max_entries_per_config() {
        let mut features = FeatureList::default();
        features.set_enabled(&WEBRTC_MEDIA_CAPABILITIES_PARAMETERS, true);

        let previous_max_entries_per_config = get_max_entries_per_config(&features);
        const NEW_MAX_ENTRIES_PER_CONFIG: i32 = 3;
        assert!(NEW_MAX_ENTRIES_PER_CONFIG < previous_max_entries_per_config);

        // Override field trial.
        features.set_param(
            &WEBRTC_MEDIA_CAPABILITIES_PARAMETERS,
            "db_max_entries_per_cpnfig",
            &NEW_MAX_ENTRIES_PER_CONFIG.to_string(),
        );
        assert_eq!(
            NEW_MAX_ENTRIES_PER_CONFIG,
            get_max_entries_per_config(&features)
        );

        let mut fixture = Fixture::with_features(features.clone());
        fixture.initialize_db();

        // Inject a test clock and initialize with the current time.
        let clock = test_clock();
        fixture.set_db_clock(&clock);

        // Append and verify read-back.
        const NUMBER_OF_STATS_TO_ADD: i32 = 30;
        assert!(NUMBER_OF_STATS_TO_ADD > get_max_entries_per_config(&features));
        let key = fixture.k_decode_stats_key_vp9;
        let mut entry: VideoStatsEntry = Vec::new();
        for i in 0..NUMBER_OF_STATS_TO_ADD {
            let stats = VideoStats::new_with_timestamp(
                ms_of(clock.now()),
                240 + i as u32,
                6,
                (7.2 + f64::from(i % 3)) as f32,
            );
            fixture.append_stats(&key, &stats);
            // Start popping the last stats entry if the number of entries has
            // reached the limit.
            if i >= get_max_entries_per_config(&features) {
                entry.pop();
            }
            entry.insert(0, stats);
            fixture.verify_read_stats(&key, &entry);
            clock.advance(TimeDelta::from_days(1));
        }
    }

    #[test]
    fn out_of_order_timestamp_clears_old_stats() {
        let mut fixture = Fixture::new();
        fixture.initialize_db();

        // Inject a test clock and initialize with the current time.
        let clock = test_clock();
        fixture.set_db_clock(&clock);

        // Append and verify read-back.
        const NUMBER_OF_STATS_TO_ADD: i32 = 5;
        let key = fixture.k_decode_stats_key_vp9;
        let mut entry: VideoStatsEntry = Vec::new();
        for i in 0..NUMBER_OF_STATS_TO_ADD {
            let stats = VideoStats::new_with_timestamp(
                ms_of(clock.now()),
                240 + i as u32,
                6,
                (7.2 + f64::from(i % 3)) as f32,
            );
            fixture.append_stats(&key, &stats);
            entry.insert(0, stats);
            fixture.verify_read_stats(&key, &entry);
            clock.advance(TimeDelta::from_days(1));
        }

        // Go back in time and add a new stats entry.
        clock.advance(-TimeDelta::from_days(20));
        let stats = VideoStats::new_with_timestamp(ms_of(clock.now()), 123, 5, 11.2);
        fixture.append_stats(&key, &stats);
        // Only the last appended stats should be in the database now.
        let entry = vec![stats];
        fixture.verify_read_stats(&key, &entry);
    }

    #[test]
    fn failed_write() {
        let mut fixture = Fixture::new();
        fixture.initialize_db();

        // Append stats, but fail the internal DB update.
        let key = fixture.k_decode_stats_key_vp9;
        fixture.stats_db.append_video_stats(
            &key,
            &VideoStats::new_with_timestamp(1234.0, 240, 6, 7.2),
            fixture.recorder(Call::Appended),
        );
        fixture.fake.get_callback(true);
        fixture.fake.update_callback(false);

        // Expect the callback to indicate success = false when the write fails.
        assert_eq!(fixture.take_calls(), vec![Call::Appended(false)]);
    }

    #[test]
    fn discard_corrupted_db_data() {
        let mut fixture = Fixture::new();
        fixture.initialize_db();

        // Inject a test clock and initialize with the current time.
        let clock = test_clock();
        fixture.set_db_clock(&clock);

        // Start with a proto that represents a valid uncorrupted and unexpired
        // entry.
        let valid_entry = WebrtcVideoStatsProto {
            timestamp: ms_of(clock.now()),
            frames_processed: 300,
            key_frames_processed: 8,
            p99_processing_time_ms: 11.3,
        };
        let valid_proto = WebrtcVideoStatsEntryProto {
            stats: vec![valid_entry.clone()],
        };

        // Append it and read it back without issue.
        let encode_key = fixture.k_encode_stats_key_vp9;
        fixture.append_to_proto_db(&encode_key, &valid_proto);
        fixture.verify_read_stats(
            &encode_key,
            &vec![VideoStats::new_with_timestamp(
                valid_entry.timestamp,
                valid_entry.frames_processed,
                valid_entry.key_frames_processed,
                valid_entry.p99_processing_time_ms,
            )],
        );

        let key = fixture.k_decode_stats_key_vp9;

        // Invalid because number of frames processed is too low. Verify you can't
        // read it back (filtered for corruption).
        let mut invalid_entry = valid_entry.clone();
        invalid_entry.frames_processed = 30;
        let invalid_proto = WebrtcVideoStatsEntryProto {
            stats: vec![invalid_entry],
        };
        fixture.append_to_proto_db(&key, &invalid_proto);
        fixture.verify_empty_stats(&key);

        // Invalid because number of frames processed is too high. Verify you can't
        // read it back (filtered for corruption).
        let mut invalid_entry = valid_entry.clone();
        invalid_entry.frames_processed = 1_000_000;
        let invalid_proto = WebrtcVideoStatsEntryProto {
            stats: vec![invalid_entry],
        };
        fixture.append_to_proto_db(&key, &invalid_proto);
        fixture.verify_empty_stats(&key);

        // Invalid because number of key frames is higher than number of frames
        // processed. Verify you can't read it back (filtered for corruption).
        let mut invalid_entry = valid_entry.clone();
        invalid_entry.key_frames_processed = valid_entry.frames_processed + 1;
        let invalid_proto = WebrtcVideoStatsEntryProto {
            stats: vec![invalid_entry],
        };
        fixture.append_to_proto_db(&key, &invalid_proto);
        fixture.verify_empty_stats(&key);

        // Invalid processing time. Verify you can't read it back (filtered for
        // corruption).
        let mut invalid_entry = valid_entry.clone();
        invalid_entry.p99_processing_time_ms = -1.0;
        let invalid_proto = WebrtcVideoStatsEntryProto {
            stats: vec![invalid_entry],
        };
        fixture.append_to_proto_db(&key, &invalid_proto);
        fixture.verify_empty_stats(&key);

        let mut invalid_entry = valid_entry;
        invalid_entry.p99_processing_time_ms = 20000.0;
        let invalid_proto = WebrtcVideoStatsEntryProto {
            stats: vec![invalid_entry],
        };
        fixture.append_to_proto_db(&key, &invalid_proto);
        fixture.verify_empty_stats(&key);
    }

    #[test]
    fn write_and_read_collection() {
        let mut fixture = Fixture::new();
        fixture.initialize_db();

        // Set test clock.
        let clock = test_clock();
        fixture.set_db_clock(&clock);

        // Append stats for multiple resolutions.
        let stats1 = VideoStats::new_with_timestamp(ms_of(clock.now()), 240, 6, 7.2);
        let entry1 = vec![stats1];
        let key_vp9 = fixture.k_decode_stats_key_vp9;
        fixture.append_stats(&key_vp9, &stats1);

        let stats2 = VideoStats::new_with_timestamp(ms_of(clock.now()), 360, 7, 9.2);
        let entry2 = vec![stats2];
        let key_full_hd = fixture.k_decode_stats_key_vp9_full_hd;
        fixture.append_stats(&key_full_hd, &stats2);

        let stats3 = VideoStats::new_with_timestamp(ms_of(clock.now()), 480, 11, 13.3);
        let entry3 = vec![stats3];
        let key_4k = fixture.k_decode_stats_key_vp9_4k;
        fixture.append_stats(&key_4k, &stats3);

        // Add elements that should not be returned.
        let stats4 = VideoStats::new_with_timestamp(ms_of(clock.now()), 490, 13, 15.3);
        let encode_key = fixture.k_encode_stats_key_vp9;
        let hw_key = fixture.k_decode_stats_key_vp9_hw;
        fixture.append_stats(&encode_key, &stats4);
        fixture.append_stats(&hw_key, &stats4);

        // Created the expected collection that should be returned.
        let mut expected = VideoStatsCollection::new();
        expected.insert(fixture.k_decode_stats_key_vp9.pixels, entry1);
        expected.insert(fixture.k_decode_stats_key_vp9_full_hd.pixels, entry2);
        expected.insert(fixture.k_decode_stats_key_vp9_4k.pixels, entry3);

        // The same collection is returned for all keys that are associated to the
        // collection.
        fixture.verify_read_stats_collection(&key_vp9, &expected);
        fixture.verify_read_stats_collection(&key_full_hd, &expected);
        fixture.verify_read_stats_collection(&key_4k, &expected);
    }
}
