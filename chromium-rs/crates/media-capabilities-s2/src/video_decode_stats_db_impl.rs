// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/capabilities/video_decode_stats_db_impl.{h,cc}`.
//!
//! The LevelDB database is a [`ProtoDatabase`] of [`DecodeStatsProto`]. Each
//! database callback is stored with a `Weak` reference to the state of this
//! object, so that a callback that arrives after the object is dropped does
//! nothing, as the C++ `WeakPtr`s do.
//!
//! Differences from the C++:
//! - The field trial parameters are read from a [`FeatureList`] that is passed
//!   in, not from the global field trial state.
//! - The wall clock is passed in. The C++ uses `base::DefaultClock`.
//! - `kDefaultWriteTime` is parsed as UTC. The C++ parses it in the local time
//!   zone.
//! - Database callbacks run in a later task of the database, as the C++
//!   callbacks do, so no callback runs inside a call of this object.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::rc::{Rc, Weak};

use chromium_base::feature::{FeatureList, ParamValue};
use chromium_base::metrics::Histograms;
use chromium_base::task::TaskQueue;
use chromium_base::time::{Clock, Time, TimeDelta};
use components_history_s1::proto_database::{
    InitStatus, InitStatusCallback, InternalGetCallback, KeyFilter, UpdateCallback,
};
use components_segmentation_platform_s6::leveldb_proto::public::proto_database_provider::{
    BoxedProtoDatabase, ProtoDatabaseFactory, ProtoDatabaseProvider,
};
use components_trusted_vault_s2::shared_proto_database_client_list::ProtoDbType;
use media_base_s2::media_switches::MEDIA_CAPABILITIES_WITH_PARAMETERS;
use media_cast_s1::pending_operations::{Id as OpId, PendingOperations};
use media_cast_s1::video_decode_stats_db::{
    AppendDecodeStatsCb, DecodeStatsEntry, GetDecodeStatsCb, InitializeCb, VideoDecodeStatsDB,
    VideoDescKey,
};

use crate::video_decode_stats_proto::DecodeStatsProto;

/// `kMaxFramesPerBufferDefault`.
const MAX_FRAMES_PER_BUFFER_DEFAULT: i32 = 2500;
/// `kMaxDaysToKeepStatsDefault`.
const MAX_DAYS_TO_KEEP_STATS_DEFAULT: i32 = 30;
/// `kEnableUnweightedEntriesDefault`.
const ENABLE_UNWEIGHTED_ENTRIES_DEFAULT: bool = false;

/// `VideoDecodeStatsDBImpl::kMaxFramesPerBufferParamName`.
pub const MAX_FRAMES_PER_BUFFER_PARAM_NAME: &str = "db_frames_buffer_size";
/// `VideoDecodeStatsDBImpl::kMaxDaysToKeepStatsParamName`.
pub const MAX_DAYS_TO_KEEP_STATS_PARAM_NAME: &str = "db_days_to_keep_stats";
/// `VideoDecodeStatsDBImpl::kEnableUnweightedEntriesParamName`.
pub const ENABLE_UNWEIGHTED_ENTRIES_PARAM_NAME: &str = "db_enable_unweighted_entries";

/// `VideoDecodeStatsDBImpl::kDefaultWriteTime`: "01-FEB-2019 12:00pm". Parsed
/// as UTC here, as 2019-02-01 12:00, which is 1549022400 seconds after the Unix
/// epoch.
const DEFAULT_WRITE_TIME_SECONDS_SINCE_UNIX_EPOCH: i64 = 1_549_022_400;

/// The parameters of the feature that the C++ `GetFieldTrialParams` returns.
const KNOWN_PARAM_NAMES: [&str; 3] = [
    MAX_FRAMES_PER_BUFFER_PARAM_NAME,
    MAX_DAYS_TO_KEEP_STATS_PARAM_NAME,
    ENABLE_UNWEIGHTED_ENTRIES_PARAM_NAME,
];

/// The database of the VideoDecodeStatsDB, as `ProtoDatabase<DecodeStatsProto>`.
type StatsDatabase = BoxedProtoDatabase<DecodeStatsProto, DecodeStatsProto>;

/// `base::Time::InMillisecondsFSinceUnixEpoch`.
fn time_to_milliseconds_since_unix_epoch(time: Time) -> f64 {
    (time - Time::UNIX_EPOCH).in_micros() as f64 / 1000.0
}

/// `base::Time::FromMillisecondsSinceUnixEpoch` for a `double`.
fn time_from_milliseconds_since_unix_epoch(milliseconds: f64) -> Time {
    Time::UNIX_EPOCH + TimeDelta::from_micros((milliseconds * 1000.0) as i64)
}

/// `base::GetFieldTrialParamByFeatureAsDouble`: the parameter as a double, or
/// the default when the feature is off or the value does not parse.
fn field_trial_param_as_double(features: &FeatureList, name: &str, default: f64) -> f64 {
    features
        .param(&MEDIA_CAPABILITIES_WITH_PARAMETERS, name)
        .and_then(|value| value.parse::<f64>().ok())
        .unwrap_or(default)
}

/// `base::GetFieldTrialParamByFeatureAsBool`.
fn field_trial_param_as_bool(features: &FeatureList, name: &str, default: bool) -> bool {
    features
        .param(&MEDIA_CAPABILITIES_WITH_PARAMETERS, name)
        .and_then(bool::parse_param)
        .unwrap_or(default)
}

/// `VideoDecodeStatsDBImpl::GetMaxFramesPerBuffer`.
pub fn get_max_frames_per_buffer(features: &FeatureList) -> i32 {
    // The C++ converts the double to an int, which truncates.
    field_trial_param_as_double(
        features,
        MAX_FRAMES_PER_BUFFER_PARAM_NAME,
        f64::from(MAX_FRAMES_PER_BUFFER_DEFAULT),
    ) as i32
}

/// `VideoDecodeStatsDBImpl::GetMaxDaysToKeepStats`.
pub fn get_max_days_to_keep_stats(features: &FeatureList) -> i32 {
    field_trial_param_as_double(
        features,
        MAX_DAYS_TO_KEEP_STATS_PARAM_NAME,
        f64::from(MAX_DAYS_TO_KEEP_STATS_DEFAULT),
    ) as i32
}

/// `VideoDecodeStatsDBImpl::GetEnableUnweightedEntries`.
pub fn get_enable_unweighted_entries(features: &FeatureList) -> bool {
    field_trial_param_as_bool(
        features,
        ENABLE_UNWEIGHTED_ENTRIES_PARAM_NAME,
        ENABLE_UNWEIGHTED_ENTRIES_DEFAULT,
    )
}

/// `VideoDecodeStatsDBImpl::GetFieldTrialParams`: the parameters of the feature
/// that are set. The C++ `DCHECK` that the feature is on is kept. The C++
/// returns every parameter. This port reads the names that the class uses.
pub fn get_field_trial_params(features: &FeatureList) -> BTreeMap<String, String> {
    debug_assert!(features.is_enabled(&MEDIA_CAPABILITIES_WITH_PARAMETERS));
    KNOWN_PARAM_NAMES
        .iter()
        .filter_map(|name| {
            features
                .param(&MEDIA_CAPABILITIES_WITH_PARAMETERS, name)
                .map(|value| ((*name).to_owned(), value.to_owned()))
        })
        .collect()
}

/// The state of the database. The callbacks reach it through a `Weak`.
struct State {
    /// `pending_operations_`.
    pending_operations: PendingOperations,
    /// `db_init_`: whether initialization has completed, successfully or not.
    db_init: bool,
    /// `db_`: `None` after a failed initialization. It is shared, so that a
    /// call into it is made after the borrow of the state is released.
    db: Option<Rc<RefCell<StatsDatabase>>>,
    /// `wall_clock_`.
    wall_clock: Rc<dyn Clock>,
    /// `default_write_time_`: the parsed `kDefaultWriteTime`.
    default_write_time: Time,
    /// The feature parameters, read for each use.
    features: FeatureList,
    /// The UMA histograms.
    histograms: Histograms,
}

/// `media::VideoDecodeStatsDBImpl`: stores the decode stats of each key in a
/// LevelDB database.
///
/// This class is not thread safe. All calls must happen on the same thread as
/// the one that created it, and the callbacks run there too.
pub struct VideoDecodeStatsDBImpl {
    state: Rc<RefCell<State>>,
}

impl VideoDecodeStatsDBImpl {
    /// `VideoDecodeStatsDBImpl::Create`. The database lives in `db_dir`, which
    /// should be a directory of its own, as LevelDB creates a few files.
    pub fn create<F: ProtoDatabaseFactory + 'static>(
        db_dir: PathBuf,
        db_provider: &ProtoDatabaseProvider<F>,
        task_queue: TaskQueue,
        features: FeatureList,
        histograms: Histograms,
        wall_clock: Rc<dyn Clock>,
    ) -> Box<Self> {
        let proto_db = db_provider.get_db::<DecodeStatsProto, DecodeStatsProto>(
            ProtoDbType::VideoDecodeStatsDb,
            db_dir,
            task_queue.clone(),
        );
        Self::with_database(proto_db, task_queue, features, histograms, wall_clock)
    }

    /// `VideoDecodeStatsDBImpl::VideoDecodeStatsDBImpl`, which only the tests
    /// and [`VideoDecodeStatsDBImpl::create`] use.
    ///
    /// The C++ `DCHECK(db_)` is kept as a debug assertion.
    pub fn with_database(
        db: StatsDatabase,
        task_queue: TaskQueue,
        features: FeatureList,
        histograms: Histograms,
        wall_clock: Rc<dyn Clock>,
    ) -> Box<Self> {
        let default_write_time =
            Time::UNIX_EPOCH + TimeDelta::from_secs(DEFAULT_WRITE_TIME_SECONDS_SINCE_UNIX_EPOCH);
        let pending_operations = PendingOperations::new(
            "Media.VideoDecodeStatsDB.OpTiming.",
            task_queue,
            histograms.clone(),
        );
        Box::new(Self {
            state: Rc::new(RefCell::new(State {
                pending_operations,
                db_init: false,
                db: Some(Rc::new(RefCell::new(db))),
                wall_clock,
                default_write_time,
                features,
                histograms,
            })),
        })
    }

    /// `VideoDecodeStatsDBImpl::set_wall_clock_for_test`.
    pub fn set_wall_clock_for_test(&mut self, clock: Rc<dyn Clock>) {
        self.state.borrow_mut().wall_clock = clock;
    }

    /// `VideoDecodeStatsDBImpl::IsInitialized`: true once initialization has
    /// succeeded. `db_` is `None` after a failure.
    fn is_initialized(&self) -> bool {
        let state = self.state.borrow();
        state.db_init && state.db.is_some()
    }

    /// `VideoDecodeStatsDBImpl::pending_operations_`, for the tests.
    pub fn pending_operations_for_test(&self) -> Vec<String> {
        self.state
            .borrow()
            .pending_operations
            .get_pending_ops_for_test()
            .values()
            .map(|op| op.uma_str().to_owned())
            .collect()
    }

    /// `VideoDecodeStatsDBImpl::AreStatsUsable`. Returns true if the values are
    /// not corrupt and the stats have not expired.
    pub fn are_stats_usable(&self, stats_proto: &DecodeStatsProto) -> bool {
        let mut state = self.state.borrow_mut();
        are_stats_usable(&mut state, stats_proto)
    }
}

/// `VideoDecodeStatsDBImpl::AreStatsUsable`, on the state.
fn are_stats_usable(state: &mut State, stats_proto: &DecodeStatsProto) -> bool {
    // CHECK FOR CORRUPTION
    // We've observed this in a tiny fraction of reports, but the consequences
    // can lead to crashes due floating point math exceptions. http://crbug.com/982009
    let now = state.wall_clock.now();
    let are_stats_valid =
        // All frame counts should be capped by |frames_decoded|.
        stats_proto.frames_dropped <= stats_proto.frames_decoded
            && stats_proto.frames_power_efficient <= stats_proto.frames_decoded
            // You can't drop or power-efficiently decode more than 100% of frames.
            && stats_proto.unweighted_average_frames_dropped <= 1.0
            && stats_proto.unweighted_average_frames_efficient <= 1.0
            // |last_write_date| represents InMillisecondsFSinceUnixEpoch(), so it
            // should never be negative (zero is valid, as a default for this
            // field, indicating the last write was made before we added time
            // stamping). The converted time should also never be in the future.
            && stats_proto.last_write_date >= 0.0
            && time_from_milliseconds_since_unix_epoch(stats_proto.last_write_date) <= now;

    state.histograms.record(
        "Media.VideoDecodeStatsDB.OpSuccess.Validate",
        i64::from(are_stats_valid),
    );

    if !are_stats_valid {
        return false;
    }

    // CHECK FOR EXPIRATION
    // Avoid keeping old data forever so users aren't stuck with predictions
    // after upgrading their machines (e.g. driver updates or new hardware).
    let mut last_write_date = stats_proto.last_write_date;
    if last_write_date == 0.0 {
        // Set a default time if the write date is zero (no write since proto was
        // updated to include the time stamp).
        last_write_date = time_to_milliseconds_since_unix_epoch(state.default_write_time);
    }

    let max_days_to_keep_stats = get_max_days_to_keep_stats(&state.features);
    debug_assert!(max_days_to_keep_stats > 0);

    now - time_from_milliseconds_since_unix_epoch(last_write_date)
        <= TimeDelta::from_days(i64::from(max_days_to_keep_stats))
}

/// `VideoDecodeStatsDBImpl::OnInit`.
fn on_init(weak: &Weak<RefCell<State>>, op_id: OpId, init_cb: InitializeCb, status: InitStatus) {
    let Some(state) = weak.upgrade() else {
        return;
    };
    let (success, failed_db) = {
        let mut guard = state.borrow_mut();
        debug_assert_ne!(status, InitStatus::InvalidOperation);
        let success = status == InitStatus::Ok;
        guard.pending_operations.complete(op_id);
        guard.histograms.record(
            "Media.VideoDecodeStatsDB.OpSuccess.Initialize",
            i64::from(success),
        );

        guard.db_init = true;

        // Can't use DB when initialization fails. It is dropped after the
        // borrow of the state ends, since its drop may call back.
        let failed_db = if success { None } else { guard.db.take() };
        (success, failed_db)
    };
    drop(failed_db);
    init_cb(success);
}

/// `VideoDecodeStatsDBImpl::WriteUpdatedEntry`: called with the stats that are
/// read for `key`. Merges `new_entry` into them and writes the result.
#[allow(clippy::too_many_arguments)]
fn write_updated_entry(
    weak: &Weak<RefCell<State>>,
    op_id: OpId,
    key: &VideoDescKey,
    new_entry: &DecodeStatsEntry,
    append_done_cb: AppendDecodeStatsCb,
    read_success: bool,
    stats_proto: Option<DecodeStatsProto>,
) {
    let Some(state) = weak.upgrade() else {
        return;
    };
    let key_bytes = key.serialize().into_bytes();

    let mut guard = state.borrow_mut();
    debug_assert!(guard.db.is_some());
    guard.pending_operations.complete(op_id);

    // Note: outcome of "Write" operation logged in OnEntryUpdated().
    guard.histograms.record(
        "Media.VideoDecodeStatsDB.OpSuccess.Read",
        i64::from(read_success),
    );

    if !read_success {
        drop(guard);
        append_done_cb(false);
        return;
    }

    let mut stats = match stats_proto {
        Some(stats) if are_stats_usable(&mut guard, &stats) => stats,
        // Default instance will have all zeros for numeric types.
        _ => DecodeStatsProto::default(),
    };

    let old_frames_decoded = stats.frames_decoded;
    let old_frames_dropped = stats.frames_dropped;
    let old_frames_power_efficient = stats.frames_power_efficient;
    let new_frames_decoded = new_entry.frames_decoded;

    // The C++ converts the `int` to `uint64_t`, which sign-extends a negative value.
    let max_frames_per_buffer = get_max_frames_per_buffer(&guard.features) as u64;
    debug_assert!(max_frames_per_buffer > 0);

    if new_frames_decoded == 0 {
        // Callers shouldn't ask DB to save empty records. See
        // VideoDecodeStatsRecorder.
        panic!("Saving empty stats record.");
    }
    let new_entry_dropped_ratio = new_entry.frames_dropped as f64 / new_frames_decoded as f64;
    let new_entry_efficient_ratio =
        new_entry.frames_power_efficient as f64 / new_frames_decoded as f64;

    if old_frames_decoded.wrapping_add(new_entry.frames_decoded) > max_frames_per_buffer {
        // The |new_entry| is pushing out some or all of the old data. Achieve this
        // by weighting the dropped and power efficiency stats by the ratio of the
        // the buffer that new entry fills.
        let fill_ratio = (new_frames_decoded as f64 / max_frames_per_buffer as f64).min(1.0);

        let mut old_dropped_ratio = 0.0;
        let mut old_efficient_ratio = 0.0;
        if old_frames_decoded != 0 {
            old_dropped_ratio = old_frames_dropped as f64 / old_frames_decoded as f64;
            old_efficient_ratio = old_frames_power_efficient as f64 / old_frames_decoded as f64;
        }

        let agg_dropped_ratio =
            fill_ratio * new_entry_dropped_ratio + (1.0 - fill_ratio) * old_dropped_ratio;
        let agg_efficient_ratio =
            fill_ratio * new_entry_efficient_ratio + (1.0 - fill_ratio) * old_efficient_ratio;

        stats.frames_decoded = max_frames_per_buffer;
        stats.frames_dropped = (agg_dropped_ratio * max_frames_per_buffer as f64).round() as u64;
        stats.frames_power_efficient =
            (agg_efficient_ratio * max_frames_per_buffer as f64).round() as u64;
    } else {
        // Adding |new_entry| does not exceed |kMaxFramesPerfBuffer|. Simply sum the
        // stats.
        stats.frames_decoded = new_entry.frames_decoded.wrapping_add(old_frames_decoded);
        stats.frames_dropped = new_entry.frames_dropped.wrapping_add(old_frames_dropped);
        stats.frames_power_efficient = new_entry
            .frames_power_efficient
            .wrapping_add(old_frames_power_efficient);
    }

    if get_enable_unweighted_entries(&guard.features) {
        let old_num_unweighted_playbacks = stats.num_unweighted_playbacks;
        let old_unweighted_drop_avg = stats.unweighted_average_frames_dropped;
        let old_unweighted_efficient_avg = stats.unweighted_average_frames_efficient;

        let new_num_unweighted_playbacks = old_num_unweighted_playbacks.wrapping_add(1);
        let new_unweighted_drop_avg = ((old_unweighted_drop_avg
            * old_num_unweighted_playbacks as f64)
            + new_entry_dropped_ratio)
            / new_num_unweighted_playbacks as f64;
        let new_unweighted_efficient_avg = ((old_unweighted_efficient_avg
            * old_num_unweighted_playbacks as f64)
            + new_entry_efficient_ratio)
            / new_num_unweighted_playbacks as f64;

        stats.num_unweighted_playbacks = new_num_unweighted_playbacks;
        stats.unweighted_average_frames_dropped = new_unweighted_drop_avg;
        stats.unweighted_average_frames_efficient = new_unweighted_efficient_avg;
    }

    // Update the time stamp for the current write.
    stats.last_write_date = time_to_milliseconds_since_unix_epoch(guard.wall_clock.now());

    // Make sure we never write bogus stats into the DB! While its possible the DB
    // may experience some corruption (disk), we should have detected that above
    // and discarded any bad data prior to this upcoming save.
    debug_assert!(are_stats_usable(&mut guard, &stats));

    // Push the update to the DB. The borrow of the state ends before the call.
    let op_write = guard.pending_operations.start("Write");
    let weak_done = Rc::downgrade(&state);
    let done: UpdateCallback = Box::new(move |success| {
        on_entry_updated(&weak_done, op_write, append_done_cb, success);
    });
    let db = guard.db.clone();
    drop(guard);
    if let Some(db) = db {
        db.borrow_mut()
            .update_entries(vec![(key_bytes, stats)], Vec::new(), done);
    }
}

/// `VideoDecodeStatsDBImpl::OnEntryUpdated`.
fn on_entry_updated(
    weak: &Weak<RefCell<State>>,
    op_id: OpId,
    append_done_cb: AppendDecodeStatsCb,
    success: bool,
) {
    let Some(state) = weak.upgrade() else {
        return;
    };
    {
        let guard = state.borrow_mut();
        guard.pending_operations.complete(op_id);
        guard.histograms.record(
            "Media.VideoDecodeStatsDB.OpSuccess.Write",
            i64::from(success),
        );
    }
    append_done_cb(success);
}

/// `VideoDecodeStatsDBImpl::OnGotDecodeStats`.
fn on_got_decode_stats(
    weak: &Weak<RefCell<State>>,
    op_id: OpId,
    get_stats_cb: GetDecodeStatsCb,
    success: bool,
    stats_proto: Option<DecodeStatsProto>,
) {
    let Some(state) = weak.upgrade() else {
        return;
    };
    let entry = {
        let mut guard = state.borrow_mut();
        guard.pending_operations.complete(op_id);
        guard.histograms.record(
            "Media.VideoDecodeStatsDB.OpSuccess.Read",
            i64::from(success),
        );

        match stats_proto {
            Some(stats_proto) if are_stats_usable(&mut guard, &stats_proto) => {
                debug_assert!(success);
                if get_enable_unweighted_entries(&guard.features) {
                    debug_assert!(stats_proto.unweighted_average_frames_dropped >= 0.0);
                    debug_assert!(stats_proto.unweighted_average_frames_dropped <= 1.0);
                    debug_assert!(stats_proto.unweighted_average_frames_efficient >= 0.0);
                    debug_assert!(stats_proto.unweighted_average_frames_efficient <= 1.0);

                    // The meaning of DecodeStatsEntry is a little different for
                    // folks in the unweighted experiment group. The ratios of
                    // dropped / decoded and efficient / decoded are valid. The
                    // "decoded" count is the number of entries scaled by 100,000,
                    // which keeps the ratio to the 5th decimal place. The
                    // "dropped" and "efficient" counts only set the ratio.
                    let frames_decoded_lie =
                        100_000u64.wrapping_mul(stats_proto.num_unweighted_playbacks);
                    Some(DecodeStatsEntry::new(
                        frames_decoded_lie,
                        // Converting a double to an integer truncates, and
                        // saturates in Rust.
                        (frames_decoded_lie as f64 * stats_proto.unweighted_average_frames_dropped)
                            as u64,
                        (frames_decoded_lie as f64
                            * stats_proto.unweighted_average_frames_efficient)
                            as u64,
                    ))
                } else {
                    Some(DecodeStatsEntry::new(
                        stats_proto.frames_decoded,
                        stats_proto.frames_dropped,
                        stats_proto.frames_power_efficient,
                    ))
                }
            }
            _ => None,
        }
    };
    get_stats_cb(success, entry);
}

/// `VideoDecodeStatsDBImpl::OnStatsCleared`. Clearing is best effort, so the
/// success flag is not passed on.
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
        guard.histograms.record(
            "Media.VideoDecodeStatsDB.OpSuccess.Clear",
            i64::from(success),
        );
    }
    clear_done_cb();
}

impl VideoDecodeStatsDB for VideoDecodeStatsDBImpl {
    /// `VideoDecodeStatsDBImpl::Initialize`.
    fn initialize(&mut self, init_cb: InitializeCb) {
        debug_assert!(!self.is_initialized());
        let weak = Rc::downgrade(&self.state);
        let (op_id, db) = {
            let state = self.state.borrow_mut();
            (
                state.pending_operations.start("Initialize"),
                state.db.clone(),
            )
        };
        let done: InitStatusCallback = Box::new(move |status| {
            on_init(&weak, op_id, init_cb, status);
        });
        debug_assert!(db.is_some());
        if let Some(db) = db {
            db.borrow_mut().init(done);
        }
    }

    /// `VideoDecodeStatsDBImpl::AppendDecodeStats`: reads the entry first, and
    /// writes the merged value in the read callback.
    fn append_decode_stats(
        &mut self,
        key: &VideoDescKey,
        entry: &DecodeStatsEntry,
        append_done_cb: AppendDecodeStatsCb,
    ) {
        debug_assert!(self.is_initialized());
        let weak = Rc::downgrade(&self.state);
        let key = key.clone();
        let entry = *entry;
        let serialized = key.serialize().into_bytes();
        let (op_id, db) = {
            let state = self.state.borrow_mut();
            (state.pending_operations.start("Read"), state.db.clone())
        };
        let done: InternalGetCallback<DecodeStatsProto> = Box::new(move |success, stats| {
            write_updated_entry(&weak, op_id, &key, &entry, append_done_cb, success, stats);
        });
        if let Some(db) = db {
            db.borrow_mut().get_entry(&serialized, done);
        }
    }

    /// `VideoDecodeStatsDBImpl::GetDecodeStats`.
    fn get_decode_stats(&mut self, key: &VideoDescKey, get_stats_cb: GetDecodeStatsCb) {
        debug_assert!(self.is_initialized());
        let weak = Rc::downgrade(&self.state);
        let serialized = key.serialize().into_bytes();
        let (op_id, db) = {
            let state = self.state.borrow_mut();
            (state.pending_operations.start("Read"), state.db.clone())
        };
        let done: InternalGetCallback<DecodeStatsProto> = Box::new(move |success, stats| {
            on_got_decode_stats(&weak, op_id, get_stats_cb, success, stats);
        });
        if let Some(db) = db {
            db.borrow_mut().get_entry(&serialized, done);
        }
    }

    /// `VideoDecodeStatsDBImpl::ClearStats`: removes every entry.
    fn clear_stats(&mut self, clear_done_cb: Box<dyn FnOnce()>) {
        let weak = Rc::downgrade(&self.state);
        let (op_id, db) = {
            let state = self.state.borrow_mut();
            (state.pending_operations.start("Clear"), state.db.clone())
        };
        let keep_nothing: KeyFilter = Rc::new(|_: &[u8]| true);
        let done: UpdateCallback = Box::new(move |success| {
            on_stats_cleared(&weak, op_id, clear_done_cb, success);
        });
        if let Some(db) = db {
            db.borrow_mut()
                .update_entries_with_remove_filter(Vec::new(), &keep_nothing, done);
        }
    }
}

#[cfg(test)]
mod tests;
