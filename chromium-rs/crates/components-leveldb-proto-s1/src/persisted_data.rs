// Copyright 2016 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/update_client/persisted_data.{h,cc}`.
//!
//! A `PersistedData` is a layer over a `PrefService`. It keeps the update data
//! that lasts across browser restarts.
//!
//! The C++ code reads `base::Time::Now()`, `base::SequencedTaskRunner` and the
//! random number generator as globals. Here the caller passes a [`TaskQueue`],
//! which is also the clock and the sequence that the callbacks run on, and a
//! [`Random`] source.

use std::cell::RefCell;
use std::cmp::Ordering;
use std::collections::BTreeSet;
use std::rc::Rc;

use chromium_base::task::TaskQueue;
use chromium_base::time::{Clock, Time, TimeDelta};
use chromium_base::token::Random;
use chromium_base::value::{Dict, Value};
use components_prefs_s1::pref_registry::{PrefRegistry, RegisteredPrefType};
use components_prefs_s1::pref_registry_simple::PrefRegistrySimple;
use components_prefs_s2::pref_service::PrefService;
use components_prefs_s2::scoped_user_pref_update::ScopedDictPrefUpdate;
use components_prefs_s2::value_conv::{time_to_value, value_to_time};
use components_update_client_s1::activity_data_service::{
    ActiveIdsCallback, ActivityDataService, DATE_FIRST_TIME, DATE_UNKNOWN, DAYS_UNKNOWN,
};
use components_update_client_s1::update_client_errors::CategorizedError;
use components_update_client_s1::version::Version;

/// `kPersistedDataPreference`.
pub const PERSISTED_DATA_PREFERENCE: &str = "updateclientdata";
/// `kLastUpdateCheckErrorPreference`.
pub const LAST_UPDATE_CHECK_ERROR_PREFERENCE: &str = "updateclientlastupdatecheckerror";
/// `kLastUpdateCheckErrorCategoryPreference`.
pub const LAST_UPDATE_CHECK_ERROR_CATEGORY_PREFERENCE: &str =
    "updateclientlastupdatecheckerrorcategory";
/// `kLastUpdateCheckErrorExtraCode1Preference`.
pub const LAST_UPDATE_CHECK_ERROR_EXTRA_CODE1_PREFERENCE: &str =
    "updateclientlastupdatecheckerrorextracode1";

/// `kThrottleUpdatesUntilPreference`.
const THROTTLE_UPDATES_UNTIL_PREFERENCE: &str = "updateclientthrottleuntil";
/// The key of the PingFreshness in an app key.
const PING_FRESHNESS_KEY: &str = "pf";
/// The key of the write time of the PingFreshness in an app key.
const PING_FRESHNESS_WRITE_TIME_KEY: &str = "pf_time";

/// `kPingFreshnessMaxAge`: the recommended `max_age` for
/// [`get_ping_freshness_state`]. A shorter age limits how long one PingFreshness
/// links a client's requests, but inflates active counts more.
pub const PING_FRESHNESS_MAX_AGE: TimeDelta = TimeDelta::from_hours(53);

/// The state of an app's PingFreshness, as [`get_ping_freshness_state`]
/// returns it.
///
/// These values are persisted to logs. Entries should not be renumbered and
/// numeric values should never be reused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PingFreshnessState {
    /// No PingFreshness, for example because no update check has succeeded yet.
    None = 0,
    /// Younger than `max_age`.
    Fresh = 1,
    /// `max_age` old or older.
    Expired = 2,
    /// Written at an unknown time, for example by an older version.
    UnknownWriteTime = 3,
    /// Written in the future, for example because the clock was set back.
    FutureWriteTime = 4,
}

/// `PrefService*()`: the pref service, or none. The callback is called each
/// time a value is needed, as in C++.
pub type PrefServiceProvider = Rc<dyn Fn() -> Option<Rc<PrefService>>>;

/// `update_client::PersistedData`.
///
/// The methods run on the sequence that initializes the object, which is the
/// task queue it was created with.
pub trait PersistedData {
    /// Records the last update check error code (0 for success).
    fn set_last_update_check_error(&mut self, error: &CategorizedError);

    /// The DateLastRollCall of `id`, or -2 when there is none.
    fn get_date_last_roll_call(&self, id: &str) -> i32;

    /// The DateLastActive of `id`. -1 means the first time `id` is active. -2
    /// means the value is unknown.
    fn get_date_last_active(&self, id: &str) -> i32;

    /// The PingFreshness of `id` in braces, or "" when `id` has none.
    fn get_ping_freshness(&self, id: &str) -> String;

    /// When the PingFreshness of `id` was written. The null time when there is
    /// none, or when the write time is unknown.
    fn get_ping_freshness_write_time(&self, id: &str) -> Time;

    /// Replaces the PingFreshness of `id` with a new random value, and sets its
    /// write time to now. Does nothing when `id` has no PingFreshness.
    fn rotate_ping_freshness(&mut self, id: &str);

    /// Records the DateLastRollCall of `ids`. Records DateLastActive for the ids
    /// that have their active bit set, then clears the bit. Writes a new
    /// PingFreshness and its write time. Then calls `callback`.
    ///
    /// A negative `datenum` posts the callback without writing anything.
    fn set_date_last_data(&mut self, ids: &[String], datenum: i32, callback: Box<dyn FnOnce()>);

    /// Sets DateLastActive. Prefer `set_date_last_data`.
    fn set_date_last_active(&mut self, id: &str, dla: i32);

    /// Sets DateLastRollCall. Prefer `set_date_last_data`.
    fn set_date_last_roll_call(&mut self, id: &str, dlrc: i32);

    /// The install date of `id`, or -2 when it is not known.
    fn get_install_date(&self, id: &str) -> i32;

    /// Sets the install date of `id`.
    fn set_install_date(&mut self, id: &str, install_date: i32);

    /// The install ID of `app_id`, or "".
    fn get_install_id(&self, app_id: &str) -> String;

    /// Sets the install ID of `app_id`.
    fn set_install_id(&mut self, app_id: &str, install_id: &str);

    /// The cohort of `id`, or "".
    fn get_cohort(&self, id: &str) -> String;

    /// The cohort hint of `id`, or "".
    fn get_cohort_hint(&self, id: &str) -> String;

    /// The cohort name of `id`, or "".
    fn get_cohort_name(&self, id: &str) -> String;

    /// Sets the cohort of `id`.
    fn set_cohort(&mut self, id: &str, cohort: &str);

    /// Sets the cohort hint of `id`.
    fn set_cohort_hint(&mut self, id: &str, cohort_hint: &str);

    /// Sets the cohort name of `id`.
    fn set_cohort_name(&mut self, id: &str, cohort_name: &str);

    /// Calls `callback` with the subset of `ids` that are active.
    fn get_active_bits(&self, ids: &[String], callback: ActiveIdsCallback);

    /// The days since the last roll call of `id`. -1 means the first one, and
    /// -2 means no information.
    fn get_days_since_last_roll_call(&self, id: &str) -> i32;

    /// The days since the last active ping of `id`. -1 means the first one, and
    /// -2 means no information.
    fn get_days_since_last_active(&self, id: &str) -> i32;

    /// The product version of `id`. An invalid version when there is none.
    fn get_product_version(&self, id: &str) -> Version;

    /// Sets the product version of `id`.
    ///
    /// # Panics
    ///
    /// Panics if `pv` is not valid. The C++ `CHECK` does the same.
    fn set_product_version(&mut self, id: &str, pv: &Version);

    /// The maximum previous product version of `id`. An invalid version when
    /// there is none.
    fn get_max_previous_product_version(&self, id: &str) -> Version;

    /// Sets the maximum previous product version of `id`, if `max_version` is
    /// greater than the one stored.
    ///
    /// # Panics
    ///
    /// Panics if `max_version` is not valid. The C++ `CHECK` does the same.
    fn set_max_previous_product_version(&mut self, id: &str, max_version: &Version);

    /// The fingerprint of `id`, or "".
    fn get_fingerprint(&self, id: &str) -> String;

    /// Sets the fingerprint of `id`.
    fn set_fingerprint(&mut self, id: &str, fingerprint: &str);

    /// The time after which update checks are allowed. The null time clears
    /// the throttle.
    fn get_throttle_updates_until(&self) -> Time;

    /// Sets the time after which update checks are allowed.
    fn set_throttle_updates_until(&mut self, time: Time);
}

/// The services and state that `PersistedDataImpl` and its helpers use.
#[derive(Clone)]
struct Context {
    pref_service_provider: PrefServiceProvider,
    /// The sequence and the clock: `base::SequencedTaskRunner::GetCurrentDefault()`
    /// and `base::Time::Now()`.
    task_queue: TaskQueue,
    random: Rc<dyn Random>,
}

impl Context {
    fn prefs(&self) -> Option<Rc<PrefService>> {
        (self.pref_service_provider)()
    }

    fn now(&self) -> Time {
        self.task_queue.now()
    }

    /// Runs `callback` on the sequence, after the current task.
    fn post_closure(&self, callback: Box<dyn FnOnce()>) {
        self.task_queue.post(callback);
    }

    /// A copy of the app key for `id`, or None when there is none.
    fn app_key(&self, id: &str) -> Option<Dict> {
        let prefs = self.prefs()?;
        match prefs.get_value(PERSISTED_DATA_PREFERENCE) {
            Value::Dict(root) => find_app_key(&root, id).cloned(),
            _ => None,
        }
    }

    /// The integer `key` of the app `id`, or `fallback`. Only an integer value
    /// counts, as `FindInt` does.
    fn get_int(&self, id: &str, key: &str, fallback: i32) -> i32 {
        self.app_key(id)
            .and_then(|app| app.get(key).and_then(Value::as_int))
            .unwrap_or(fallback)
    }

    /// The string `key` of the app `id`, or "". Only a string value counts.
    fn get_string(&self, id: &str, key: &str) -> String {
        match self.app_key(id).as_ref().and_then(|app| app.get(key)) {
            Some(Value::String(value)) => value.clone(),
            _ => String::new(),
        }
    }

    /// Sets the string `key` of the app `id`. Does nothing without prefs.
    fn set_string(&self, id: &str, key: &str, value: &str) {
        let Some(prefs) = self.prefs() else {
            return;
        };
        let mut update = ScopedDictPrefUpdate::new(&prefs, PERSISTED_DATA_PREFERENCE);
        update.get(|root| {
            if let Some(app) = get_or_create_app_key(id, root) {
                app.insert(key.to_owned(), Value::String(value.to_owned()));
            }
        });
    }

    /// Sets the integer `key` of the app `id`. Does nothing without prefs.
    fn set_int(&self, id: &str, key: &str, value: i32) {
        let Some(prefs) = self.prefs() else {
            return;
        };
        let mut update = ScopedDictPrefUpdate::new(&prefs, PERSISTED_DATA_PREFERENCE);
        update.get(|root| {
            if let Some(app) = get_or_create_app_key(id, root) {
                app.insert(key.to_owned(), Value::Int(value));
            }
        });
    }
}

/// `FindAppKey`: the app key of `id` in the root dictionary.
fn find_app_key<'a>(root: &'a Dict, id: &str) -> Option<&'a Dict> {
    root.get("apps")?
        .as_dict()?
        .get(&id.to_ascii_lowercase())?
        .as_dict()
}

/// `FindAppKey` for a mutable root. It does not create anything.
fn find_app_key_mut<'a>(root: &'a mut Dict, id: &str) -> Option<&'a mut Dict> {
    root.get_mut("apps")?
        .as_dict_mut()?
        .get_mut(&id.to_ascii_lowercase())?
        .as_dict_mut()
}

/// `HasPingFreshness`: whether the app key holds a non-empty PingFreshness.
fn has_ping_freshness(app_key: &Dict) -> bool {
    matches!(app_key.get(PING_FRESHNESS_KEY), Some(Value::String(value)) if !value.is_empty())
}

/// `EnsureDict(key)`: the dictionary at `key` in `root`. A value that is not a
/// dictionary is replaced by an empty one.
fn ensure_dict<'a>(root: &'a mut Dict, key: &str) -> Option<&'a mut Dict> {
    let slot = root.entry(key.to_owned()).or_insert(Value::Null);
    if !matches!(slot, Value::Dict(_)) {
        *slot = Value::Dict(Dict::new());
    }
    slot.as_dict_mut()
}

/// `GetOrCreateAppKey`: the app key of `id` under the `apps` dictionary of
/// `root`. A new app key starts with the first-time install date.
fn get_or_create_app_key<'a>(id: &str, root: &'a mut Dict) -> Option<&'a mut Dict> {
    let apps = ensure_dict(root, "apps")?;
    let slot = apps.entry(id.to_ascii_lowercase()).or_insert(Value::Null);
    if !matches!(slot, Value::Dict(_)) {
        let mut app = Dict::new();
        app.insert("installdate".to_owned(), Value::Int(DATE_FIRST_TIME));
        *slot = Value::Dict(app);
    }
    slot.as_dict_mut()
}

/// A random version 4 UUID in lowercase, as `base::Uuid::GenerateRandomV4` and
/// `AsLowercaseString` give.
fn generate_random_v4_uuid(random: &dyn Random) -> String {
    let high = random.next_u64();
    let low = random.next_u64();
    let bits = (u128::from(high) << 64) | u128::from(low);
    let time_low = (bits >> 96) as u32;
    let time_mid = (bits >> 80) as u16;
    // The version nibble is 4.
    let time_high_and_version = ((bits >> 64) as u16 & 0x0fff) | 0x4000;
    // The variant bits are 10.
    let clock_seq = ((bits >> 48) as u16 & 0x3fff) | 0x8000;
    let node = bits as u64 & 0xffff_ffff_ffff;
    format!("{time_low:08x}-{time_mid:04x}-{time_high_and_version:04x}-{clock_seq:04x}-{node:012x}")
}

/// `WriteNewPingFreshness`: writes a new random PingFreshness and its write
/// time into `app_key`.
fn write_new_ping_freshness(app_key: &mut Dict, write_time: Time, random: &dyn Random) {
    app_key.insert(
        PING_FRESHNESS_KEY.to_owned(),
        Value::String(generate_random_v4_uuid(random)),
    );
    app_key.insert(
        PING_FRESHNESS_WRITE_TIME_KEY.to_owned(),
        time_to_value(write_time),
    );
}

/// The `installdate` of an app key, or `DATE_UNKNOWN`. This is `GetInstallDate`
/// applied to the app key.
fn install_date_of(app_key: &Dict) -> i32 {
    app_key
        .get("installdate")
        .and_then(Value::as_int)
        .unwrap_or(DATE_UNKNOWN)
}

/// `SetDateLastDataHelper`. `active_ids` are the ids whose active bit was set.
fn set_date_last_data_helper(
    context: &Context,
    ids: &[String],
    datenum: i32,
    callback: Box<dyn FnOnce()>,
    active_ids: &BTreeSet<String>,
) {
    let Some(prefs) = context.prefs() else {
        callback();
        return;
    };
    let now = context.now();
    let mut update = ScopedDictPrefUpdate::new(&prefs, PERSISTED_DATA_PREFERENCE);
    update.get(|root| {
        for id in ids {
            let Some(app_key) = get_or_create_app_key(id, root) else {
                continue;
            };
            app_key.insert("dlrc".to_owned(), Value::Int(datenum));
            write_new_ping_freshness(app_key, now, &*context.random);
            if install_date_of(app_key) == DATE_FIRST_TIME {
                app_key.insert("installdate".to_owned(), Value::Int(datenum));
            }
            if active_ids.contains(id) {
                app_key.insert("dla".to_owned(), Value::Int(datenum));
                app_key.remove("iid");
            }
        }
    });
    // The callback runs before the update notifies observers, as the C++
    // scoped update does when it goes out of scope.
    callback();
}

/// `PersistedDataImpl`.
struct PersistedDataImpl {
    context: Context,
    /// The service is borrowed while it runs. A callback that the service runs
    /// at once, before it returns, must not call back into this object.
    activity_data_service: Option<Rc<RefCell<Box<dyn ActivityDataService>>>>,
}

impl PersistedData for PersistedDataImpl {
    fn set_last_update_check_error(&mut self, error: &CategorizedError) {
        let Some(prefs) = self.context.prefs() else {
            return;
        };
        prefs.set_integer(LAST_UPDATE_CHECK_ERROR_PREFERENCE, error.code);
        prefs.set_integer(
            LAST_UPDATE_CHECK_ERROR_CATEGORY_PREFERENCE,
            error.category as i32,
        );
        prefs.set_integer(LAST_UPDATE_CHECK_ERROR_EXTRA_CODE1_PREFERENCE, error.extra);
    }

    fn get_date_last_roll_call(&self, id: &str) -> i32 {
        self.context.get_int(id, "dlrc", DATE_UNKNOWN)
    }

    fn get_date_last_active(&self, id: &str) -> i32 {
        self.context.get_int(id, "dla", DATE_UNKNOWN)
    }

    fn get_ping_freshness(&self, id: &str) -> String {
        let result = self.context.get_string(id, PING_FRESHNESS_KEY);
        if result.is_empty() {
            result
        } else {
            format!("{{{result}}}")
        }
    }

    fn get_ping_freshness_write_time(&self, id: &str) -> Time {
        let Some(app_key) = self.context.app_key(id) else {
            return Time::default();
        };
        if !has_ping_freshness(&app_key) {
            return Time::default();
        }
        app_key
            .get(PING_FRESHNESS_WRITE_TIME_KEY)
            .and_then(value_to_time)
            .unwrap_or_default()
    }

    fn rotate_ping_freshness(&mut self, id: &str) {
        let context = &self.context;
        let Some(prefs) = context.prefs() else {
            return;
        };
        let has_freshness = context
            .app_key(id)
            .is_some_and(|app_key| has_ping_freshness(&app_key));
        if !has_freshness {
            return;
        }
        let now = context.now();
        let mut update = ScopedDictPrefUpdate::new(&prefs, PERSISTED_DATA_PREFERENCE);
        update.get(|root| {
            if let Some(app_key) = get_or_create_app_key(id, root) {
                write_new_ping_freshness(app_key, now, &*context.random);
            }
        });
    }

    fn set_date_last_data(&mut self, ids: &[String], datenum: i32, callback: Box<dyn FnOnce()>) {
        let context = &self.context;
        if context.prefs().is_none() || datenum < 0 {
            context.post_closure(callback);
            return;
        }
        let Some(service) = self.activity_data_service.clone() else {
            set_date_last_data_helper(context, ids, datenum, callback, &BTreeSet::new());
            return;
        };
        let context = context.clone();
        let ids_for_helper = ids.to_vec();
        service.borrow_mut().get_and_clear_active_bits(
            ids,
            Box::new(move |active_ids: &BTreeSet<String>| {
                set_date_last_data_helper(&context, &ids_for_helper, datenum, callback, active_ids);
            }),
        );
    }

    fn set_date_last_active(&mut self, id: &str, dla: i32) {
        self.context.set_int(id, "dla", dla);
    }

    fn set_date_last_roll_call(&mut self, id: &str, dlrc: i32) {
        self.context.set_int(id, "dlrc", dlrc);
    }

    fn get_install_date(&self, id: &str) -> i32 {
        self.context.get_int(id, "installdate", DATE_UNKNOWN)
    }

    fn set_install_date(&mut self, id: &str, install_date: i32) {
        self.context.set_int(id, "installdate", install_date);
    }

    fn get_install_id(&self, app_id: &str) -> String {
        self.context.get_string(app_id, "iid")
    }

    fn set_install_id(&mut self, app_id: &str, install_id: &str) {
        self.context.set_string(app_id, "iid", install_id);
    }

    fn get_cohort(&self, id: &str) -> String {
        self.context.get_string(id, "cohort")
    }

    fn get_cohort_hint(&self, id: &str) -> String {
        self.context.get_string(id, "cohorthint")
    }

    fn get_cohort_name(&self, id: &str) -> String {
        self.context.get_string(id, "cohortname")
    }

    fn set_cohort(&mut self, id: &str, cohort: &str) {
        self.context.set_string(id, "cohort", cohort);
    }

    fn set_cohort_hint(&mut self, id: &str, cohort_hint: &str) {
        self.context.set_string(id, "cohorthint", cohort_hint);
    }

    fn set_cohort_name(&mut self, id: &str, cohort_name: &str) {
        self.context.set_string(id, "cohortname", cohort_name);
    }

    fn get_active_bits(&self, ids: &[String], callback: ActiveIdsCallback) {
        match &self.activity_data_service {
            None => self
                .context
                .post_closure(Box::new(move || callback(&BTreeSet::new()))),
            Some(service) => service.borrow().get_active_bits(ids, callback),
        }
    }

    fn get_days_since_last_roll_call(&self, id: &str) -> i32 {
        match &self.activity_data_service {
            Some(service) => service.borrow().get_days_since_last_roll_call(id),
            None => DAYS_UNKNOWN,
        }
    }

    fn get_days_since_last_active(&self, id: &str) -> i32 {
        match &self.activity_data_service {
            Some(service) => service.borrow().get_days_since_last_active(id),
            None => DAYS_UNKNOWN,
        }
    }

    fn get_product_version(&self, id: &str) -> Version {
        Version::parse(&self.context.get_string(id, "pv"))
    }

    fn set_product_version(&mut self, id: &str, pv: &Version) {
        assert!(pv.is_valid(), "CHECK(pv.IsValid()) failed");
        self.context.set_string(id, "pv", &pv.get_string());
    }

    fn get_max_previous_product_version(&self, id: &str) -> Version {
        Version::parse(&self.context.get_string(id, "max_pv"))
    }

    fn set_max_previous_product_version(&mut self, id: &str, max_version: &Version) {
        assert!(
            max_version.is_valid(),
            "CHECK(max_version.IsValid()) failed"
        );
        let existing_max = self.get_max_previous_product_version(id);
        if !existing_max.is_valid() || max_version.compare(&existing_max) == Ordering::Greater {
            self.context
                .set_string(id, "max_pv", &max_version.get_string());
        }
    }

    fn get_fingerprint(&self, id: &str) -> String {
        self.context.get_string(id, "fp")
    }

    fn set_fingerprint(&mut self, id: &str, fingerprint: &str) {
        self.context.set_string(id, "fp", fingerprint);
    }

    fn get_throttle_updates_until(&self) -> Time {
        match self.context.prefs() {
            Some(prefs) => prefs.get_time(THROTTLE_UPDATES_UNTIL_PREFERENCE),
            None => Time::default(),
        }
    }

    fn set_throttle_updates_until(&mut self, time: Time) {
        if let Some(prefs) = self.context.prefs() {
            prefs.set_time(THROTTLE_UPDATES_UNTIL_PREFERENCE, time);
        }
    }
}

/// `CreatePersistedData`. Either argument can be absent, which disables the
/// functions that need it.
///
/// # Panics
///
/// Panics if the pref service does not have the persisted data preference
/// registered. The C++ `CHECK` does the same. [`register_persisted_data_prefs`]
/// registers it.
pub fn create_persisted_data(
    pref_service_provider: PrefServiceProvider,
    activity_data_service: Option<Box<dyn ActivityDataService>>,
    task_queue: TaskQueue,
    random: Rc<dyn Random>,
) -> Box<dyn PersistedData> {
    if let Some(prefs) = pref_service_provider() {
        assert!(
            prefs.find_preference(PERSISTED_DATA_PREFERENCE).is_some(),
            "the persisted data preference must be registered"
        );
    }
    Box::new(PersistedDataImpl {
        context: Context {
            pref_service_provider,
            task_queue,
            random,
        },
        activity_data_service: activity_data_service.map(|service| Rc::new(RefCell::new(service))),
    })
}

/// The registration that `RegisterPersistedDataPrefs` makes, on the registry
/// that the pref service reads.
fn register_prefs_on(registry: &PrefRegistry) {
    registry.register_preference(
        PERSISTED_DATA_PREFERENCE,
        Value::Dict(Dict::new()),
        0,
        RegisteredPrefType::Other,
    );
    registry.register_preference(
        THROTTLE_UPDATES_UNTIL_PREFERENCE,
        time_to_value(Time::default()),
        0,
        RegisteredPrefType::Time,
    );
    for name in [
        LAST_UPDATE_CHECK_ERROR_PREFERENCE,
        LAST_UPDATE_CHECK_ERROR_CATEGORY_PREFERENCE,
        LAST_UPDATE_CHECK_ERROR_EXTRA_CODE1_PREFERENCE,
    ] {
        registry.register_preference(name, Value::Int(0), 0, RegisteredPrefType::Other);
    }
}

/// `RegisterPersistedDataPrefs`.
pub fn register_persisted_data_prefs(registry: &PrefRegistrySimple) {
    register_prefs_on(registry.registry());
}

/// `GetPingFreshnessState`: the state of the PingFreshness of `id` at `now`.
/// A PingFreshness expires once it is `max_age` old.
///
/// # Panics
///
/// Panics if `max_age` is not positive. The C++ `CHECK` does the same.
pub fn get_ping_freshness_state(
    persisted_data: &dyn PersistedData,
    id: &str,
    now: Time,
    max_age: TimeDelta,
) -> PingFreshnessState {
    assert!(
        max_age > TimeDelta::ZERO,
        "CHECK(max_age.is_positive()) failed"
    );
    if persisted_data.get_ping_freshness(id).is_empty() {
        return PingFreshnessState::None;
    }
    let write_time = persisted_data.get_ping_freshness_write_time(id);
    if write_time.is_null() {
        return PingFreshnessState::UnknownWriteTime;
    }
    if write_time > now {
        return PingFreshnessState::FutureWriteTime;
    }
    if now - write_time < max_age {
        PingFreshnessState::Fresh
    } else {
        PingFreshnessState::Expired
    }
}

/// `SetPingFreshnessWriteTimeForTesting`: sets the write time of the
/// PingFreshness of `id`, or removes it when `write_time` is None. Does nothing
/// when `id` has no PingFreshness.
pub fn set_ping_freshness_write_time_for_testing(
    pref_service: &PrefService,
    id: &str,
    write_time: Option<Time>,
) {
    let mut update = ScopedDictPrefUpdate::new(pref_service, PERSISTED_DATA_PREFERENCE);
    update.get(|root| {
        let Some(app_key) = find_app_key_mut(root, id) else {
            return;
        };
        if !has_ping_freshness(app_key) {
            return;
        }
        match write_time {
            Some(time) => {
                app_key.insert(
                    PING_FRESHNESS_WRITE_TIME_KEY.to_owned(),
                    time_to_value(time),
                );
            }
            None => {
                app_key.remove(PING_FRESHNESS_WRITE_TIME_KEY);
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    use std::collections::BTreeMap;

    use chromium_base::observers::ObserverList;
    use chromium_base::token::TestRandom;
    use components_prefs_s1::dotted_path::{
        find_by_dotted_path, find_by_dotted_path_mut, remove_by_dotted_path, set_by_dotted_path,
    };
    use components_prefs_s1::persistent_pref_store::{
        PersistentPrefStore, PrefReadError, ReadErrorDelegate,
    };
    use components_prefs_s1::pref_store::{PrefStore, PrefStoreObserver};
    use components_prefs_s1::writeable_pref_store::WriteablePrefStore;
    use components_prefs_s2::pref_service_factory::PrefServiceFactory;
    use components_update_client_s1::update_client_errors::ErrorCategory;

    /// An in-memory user pref store, as `TestingPrefServiceSimple` uses. The
    /// store in `components-prefs-s2` is private to that crate, so this copy
    /// is used.
    #[derive(Default)]
    struct TestPrefStore {
        values: RefCell<Dict>,
        observers: ObserverList<dyn PrefStoreObserver>,
    }

    impl PrefStore for TestPrefStore {
        fn add_observer(&self, observer: &Rc<dyn PrefStoreObserver>) {
            self.observers.add(observer);
        }

        fn remove_observer(&self, observer: &Rc<dyn PrefStoreObserver>) {
            self.observers.remove(observer);
        }

        fn has_observers(&self) -> bool {
            !self.observers.is_empty()
        }

        fn get_value(&self, key: &str) -> Option<Value> {
            find_by_dotted_path(&self.values.borrow(), key).cloned()
        }

        fn get_values(&self) -> Dict {
            self.values.borrow().clone()
        }
    }

    impl WriteablePrefStore for TestPrefStore {
        fn set_value(&self, key: &str, value: Value, flags: u32) {
            self.set_value_silently(key, value, flags);
            self.report_value_changed(key, flags);
        }

        fn remove_value(&self, key: &str, flags: u32) {
            if remove_by_dotted_path(&mut self.values.borrow_mut(), key) {
                self.report_value_changed(key, flags);
            }
        }

        fn get_mutable_value(&self, key: &str, visit: &mut dyn FnMut(&mut Value)) -> bool {
            match find_by_dotted_path_mut(&mut self.values.borrow_mut(), key) {
                Some(value) => {
                    visit(value);
                    true
                }
                None => false,
            }
        }

        fn report_value_changed(&self, key: &str, _flags: u32) {
            self.observers
                .notify(|observer| observer.on_pref_value_changed(key));
        }

        fn set_value_silently(&self, key: &str, value: Value, _flags: u32) {
            set_by_dotted_path(&mut self.values.borrow_mut(), key, value);
        }

        fn remove_values_by_prefix_silently(&self, prefix: &str) {
            let dotted = format!("{prefix}.");
            self.values
                .borrow_mut()
                .retain(|key, _| key != prefix && !key.starts_with(&dotted));
        }
    }

    impl PersistentPrefStore for TestPrefStore {
        fn read_only(&self) -> bool {
            false
        }

        fn get_read_error(&self) -> PrefReadError {
            PrefReadError::None
        }

        fn read_prefs(&self) -> PrefReadError {
            PrefReadError::None
        }

        fn read_prefs_async(&self, _error_delegate: Option<Box<dyn ReadErrorDelegate>>) {}

        fn schedule_pending_lossy_writes(&self) {}

        fn on_store_deletion_from_disk(&self) {}

        fn has_read_error_delegate(&self) -> bool {
            false
        }
    }

    /// `TestingPrefServiceSimple` with the persisted data prefs registered.
    fn pref_service() -> Rc<PrefService> {
        let registry = Rc::new(PrefRegistry::new());
        register_prefs_on(&registry);
        let mut factory = PrefServiceFactory::default();
        let store: Rc<dyn PersistentPrefStore> = Rc::new(TestPrefStore::default());
        factory.set_user_prefs(Some(store));
        factory.create(registry)
    }

    /// `base::BindRepeating([](PrefService* pref) { return pref; }, pref)`.
    fn provider_for(prefs: &Rc<PrefService>) -> PrefServiceProvider {
        let prefs = prefs.clone();
        Rc::new(move || Some(prefs.clone()))
    }

    /// `TestActivityDataService`. The callbacks are posted, as in C++. The
    /// state is shared, so that a test can change it after the service is moved
    /// into the persisted data.
    #[derive(Default)]
    struct ActivityState {
        actives: BTreeMap<String, bool>,
        days_since_last_actives: BTreeMap<String, i32>,
        days_since_last_rollcalls: BTreeMap<String, i32>,
    }

    struct TestActivityDataService {
        queue: TaskQueue,
        state: Rc<RefCell<ActivityState>>,
    }

    impl ActivityDataService for TestActivityDataService {
        fn get_active_bits(&self, ids: &[String], callback: ActiveIdsCallback) {
            let state = self.state.borrow();
            let actives: BTreeSet<String> = ids
                .iter()
                .filter(|id| state.actives.get(*id).copied().unwrap_or(false))
                .cloned()
                .collect();
            self.queue.post(move || callback(&actives));
        }

        fn get_and_clear_active_bits(&mut self, ids: &[String], callback: ActiveIdsCallback) {
            let mut state = self.state.borrow_mut();
            let mut actives = BTreeSet::new();
            for id in ids {
                let active = state.actives.entry(id.clone()).or_insert(false);
                if *active {
                    actives.insert(id.clone());
                }
                *active = false;
            }
            drop(state);
            self.queue.post(move || callback(&actives));
        }

        fn get_days_since_last_active(&self, id: &str) -> i32 {
            self.state
                .borrow()
                .days_since_last_actives
                .get(id)
                .copied()
                .unwrap_or(DAYS_UNKNOWN)
        }

        fn get_days_since_last_roll_call(&self, id: &str) -> i32 {
            self.state
                .borrow()
                .days_since_last_rollcalls
                .get(id)
                .copied()
                .unwrap_or(DAYS_UNKNOWN)
        }
    }

    /// A test activity service on `queue`, and the handle that sets its state.
    fn activity_service(
        queue: &TaskQueue,
    ) -> (Box<dyn ActivityDataService>, Rc<RefCell<ActivityState>>) {
        let state = Rc::new(RefCell::new(ActivityState::default()));
        let service = TestActivityDataService {
            queue: queue.clone(),
            state: state.clone(),
        };
        (Box::new(service), state)
    }

    /// `test::SetDateLastData`: runs the update and returns once it is done.
    fn set_date_last_data(
        data: &mut dyn PersistedData,
        queue: &TaskQueue,
        ids: &[&str],
        daynum: i32,
    ) {
        let done = Rc::new(Cell::new(false));
        let done_in = done.clone();
        let ids: Vec<String> = ids.iter().map(|id| (*id).to_owned()).collect();
        data.set_date_last_data(&ids, daynum, Box::new(move || done_in.set(true)));
        queue.run_until_idle();
        assert!(done.get(), "SetDateLastData did not finish");
    }

    /// `test::GetActiveBit`: whether `id` has its active bit set.
    fn get_active_bit(data: &dyn PersistedData, queue: &TaskQueue, id: &str) -> bool {
        let result = Rc::new(Cell::new(false));
        let result_in = result.clone();
        let wanted = id.to_owned();
        data.get_active_bits(
            &[id.to_owned()],
            Box::new(move |actives: &BTreeSet<String>| result_in.set(actives.contains(&wanted))),
        );
        queue.run_until_idle();
        result.get()
    }

    fn new_data(prefs: &Rc<PrefService>, queue: &TaskQueue) -> Box<dyn PersistedData> {
        create_persisted_data(
            provider_for(prefs),
            None,
            queue.clone(),
            Rc::new(TestRandom::default()),
        )
    }

    #[test]
    fn simple() {
        let queue = TaskQueue::default();
        let prefs = pref_service();
        let mut metadata = new_data(&prefs, &queue);
        assert_eq!(-2, metadata.get_date_last_roll_call("someappid"));
        assert_eq!(-2, metadata.get_date_last_active("someappid"));
        assert_eq!(-2, metadata.get_days_since_last_roll_call("someappid"));
        assert_eq!(-2, metadata.get_days_since_last_active("someappid"));
        assert_eq!(-2, metadata.get_days_since_last_active("someappid.withdot"));
        assert_eq!(-2, metadata.get_install_date("someappid"));
        assert_eq!(-2, metadata.get_install_date("someappid.withdot"));
        assert_eq!("", metadata.get_install_id("someappid"));

        metadata.set_install_id("someappid", "installation 1");
        assert_eq!("installation 1", metadata.get_install_id("someappid"));

        let items = ["someappid", "someappid.withdot"];
        set_date_last_data(metadata.as_mut(), &queue, &items, 3383);
        assert_eq!("installation 1", metadata.get_install_id("someappid"));
        assert_eq!(3383, metadata.get_date_last_roll_call("someappid"));
        assert_eq!(3383, metadata.get_date_last_roll_call("someappid.withdot"));
        assert_eq!(3383, metadata.get_install_date("someappid"));
        assert_eq!(3383, metadata.get_install_date("someappid.withdot"));
        assert_eq!(-2, metadata.get_date_last_active("someappid"));
        assert_eq!(-2, metadata.get_date_last_active("someappid.withdot"));
        assert_eq!(-2, metadata.get_days_since_last_roll_call("someappid"));
        assert_eq!(-2, metadata.get_days_since_last_active("someappid"));
        assert_eq!(-2, metadata.get_date_last_roll_call("someotherappid"));
        assert_eq!(-2, metadata.get_date_last_active("someotherappid"));
        assert_eq!(-2, metadata.get_days_since_last_roll_call("someotherappid"));
        assert_eq!(-2, metadata.get_days_since_last_active("someotherappid"));

        let pf1 = metadata.get_ping_freshness("someappid");
        assert!(!pf1.is_empty());

        set_date_last_data(metadata.as_mut(), &queue, &items, 3386);
        assert_eq!(3386, metadata.get_date_last_roll_call("someappid"));
        assert_eq!(3383, metadata.get_install_date("someappid"));
        assert_eq!(-2, metadata.get_date_last_active("someappid"));
        assert_eq!(-2, metadata.get_days_since_last_roll_call("someappid"));
        assert_eq!(-2, metadata.get_days_since_last_active("someappid"));
        assert_eq!(-2, metadata.get_date_last_roll_call("someotherappid"));
        assert_eq!(-2, metadata.get_date_last_active("someotherappid"));
        assert_eq!(-2, metadata.get_days_since_last_roll_call("someotherappid"));
        assert_eq!(-2, metadata.get_days_since_last_active("someotherappid"));
        assert_eq!(-2, metadata.get_install_date("someotherappid"));

        metadata.set_install_date("someotherappid", 3386);
        assert_eq!(3386, metadata.get_install_date("someotherappid"));

        let pf2 = metadata.get_ping_freshness("someappid");
        assert!(!pf2.is_empty());
        assert_ne!(pf1, pf2);

        assert!(!metadata.get_product_version("someappid").is_valid());
        metadata.set_product_version("someappid", &Version::parse("1.0"));
        assert_eq!(
            Version::parse("1.0"),
            metadata.get_product_version("someappid")
        );

        assert!(!metadata
            .get_max_previous_product_version("someappid")
            .is_valid());
        metadata.set_max_previous_product_version("someappid", &Version::parse("1.0"));
        assert_eq!(
            Version::parse("1.0"),
            metadata.get_max_previous_product_version("someappid")
        );
        metadata.set_max_previous_product_version("someappid", &Version::parse("2.0"));
        assert_eq!(
            Version::parse("2.0"),
            metadata.get_max_previous_product_version("someappid")
        );
        metadata.set_max_previous_product_version("someappid", &Version::parse("1.5"));
        assert_eq!(
            Version::parse("2.0"),
            metadata.get_max_previous_product_version("someappid")
        );

        assert!(metadata.get_fingerprint("someappid").is_empty());
        metadata.set_fingerprint("someappid", "somefingerprint");
        assert_eq!("somefingerprint", metadata.get_fingerprint("someappid"));
    }

    #[test]
    fn mixed_case() {
        let queue = TaskQueue::default();
        let prefs = pref_service();
        let mut metadata = new_data(&prefs, &queue);
        let items = ["someappid", "someAPPid.withdot"];
        set_date_last_data(metadata.as_mut(), &queue, &items, 3383);
        assert_eq!(3383, metadata.get_date_last_roll_call("someappid"));
        assert_eq!(3383, metadata.get_date_last_roll_call("someappid.withdot"));
        assert_eq!(3383, metadata.get_date_last_roll_call("SOMEappid"));
        assert_eq!(3383, metadata.get_date_last_roll_call("someappID.withDOT"));
    }

    #[test]
    fn null_ptr_pref_service() {
        let queue = TaskQueue::default();
        let mut metadata = create_persisted_data(
            Rc::new(|| None),
            None,
            queue.clone(),
            Rc::new(TestRandom::default()),
        );
        assert_eq!(-2, metadata.get_date_last_roll_call("someappid"));
        assert_eq!(-2, metadata.get_date_last_active("someappid"));
        assert_eq!(-2, metadata.get_days_since_last_roll_call("someappid"));
        assert_eq!(-2, metadata.get_days_since_last_active("someappid"));
        assert_eq!(-2, metadata.get_days_since_last_active("someappid.withdot"));
        assert_eq!(-2, metadata.get_install_date("someappid"));
        assert_eq!(-2, metadata.get_install_date("someappid.withdot"));

        let items = ["someappid", "someappid.withdot"];
        set_date_last_data(metadata.as_mut(), &queue, &items, 3383);
        assert_eq!(-2, metadata.get_date_last_roll_call("someappid"));
        assert_eq!(-2, metadata.get_date_last_roll_call("someappid.withdot"));
        assert_eq!(-2, metadata.get_install_date("someappid"));
        assert_eq!(-2, metadata.get_install_date("someappid.withdot"));
        assert_eq!(-2, metadata.get_date_last_active("someappid"));
        assert_eq!(-2, metadata.get_date_last_active("someappid.withdot"));
        assert_eq!(-2, metadata.get_days_since_last_roll_call("someappid"));
        assert_eq!(-2, metadata.get_days_since_last_active("someappid"));
        assert_eq!(-2, metadata.get_date_last_roll_call("someotherappid"));
        assert_eq!(-2, metadata.get_date_last_active("someotherappid"));
        assert_eq!(-2, metadata.get_days_since_last_roll_call("someotherappid"));
        assert_eq!(-2, metadata.get_days_since_last_active("someotherappid"));

        assert!(metadata.get_ping_freshness("someappid").is_empty());

        set_date_last_data(metadata.as_mut(), &queue, &items, 3386);
        metadata.set_install_date("someappid", 3386);
        assert_eq!(-2, metadata.get_date_last_roll_call("someappid"));
        assert_eq!(-2, metadata.get_install_date("someappid"));
        assert_eq!(-2, metadata.get_date_last_active("someappid"));
        assert_eq!(-2, metadata.get_days_since_last_roll_call("someappid"));
        assert_eq!(-2, metadata.get_days_since_last_active("someappid"));
        assert_eq!(-2, metadata.get_date_last_roll_call("someotherappid"));
        assert_eq!(-2, metadata.get_date_last_active("someotherappid"));
        assert_eq!(-2, metadata.get_days_since_last_roll_call("someotherappid"));
        assert_eq!(-2, metadata.get_days_since_last_active("someotherappid"));
        assert_eq!(-2, metadata.get_install_date("someotherappid"));

        assert!(metadata.get_ping_freshness("someappid").is_empty());
        assert!(metadata
            .get_ping_freshness_write_time("someappid")
            .is_null());
        metadata.rotate_ping_freshness("someappid");
        assert!(metadata.get_ping_freshness("someappid").is_empty());

        assert!(!metadata.get_product_version("someappid").is_valid());
        metadata.set_product_version("someappid", &Version::parse("1.0"));
        assert!(!metadata.get_product_version("someappid").is_valid());

        assert!(!metadata
            .get_max_previous_product_version("someappid")
            .is_valid());
        metadata.set_max_previous_product_version("someappid", &Version::parse("1.0"));
        assert!(!metadata
            .get_max_previous_product_version("someappid")
            .is_valid());

        assert!(metadata.get_fingerprint("someappid").is_empty());
        metadata.set_fingerprint("someappid", "somefingerprint");
        assert!(metadata.get_fingerprint("someappid").is_empty());
    }

    #[test]
    fn shared_pref() {
        let queue = TaskQueue::default();
        let prefs = pref_service();
        let mut metadata = new_data(&prefs, &queue);
        assert_eq!(-2, metadata.get_date_last_roll_call("someappid"));
        assert_eq!(-2, metadata.get_date_last_active("someappid"));
        assert_eq!(-2, metadata.get_days_since_last_roll_call("someappid"));
        assert_eq!(-2, metadata.get_days_since_last_active("someappid"));
        assert_eq!(-2, metadata.get_install_date("someappid"));

        set_date_last_data(metadata.as_mut(), &queue, &["someappid"], 3383);

        // A new PersistedData on the same prefs loads the value.
        metadata = new_data(&prefs, &queue);
        assert_eq!(3383, metadata.get_date_last_roll_call("someappid"));
        assert_eq!(-2, metadata.get_date_last_active("someappid"));
        assert_eq!(-2, metadata.get_days_since_last_roll_call("someappid"));
        assert_eq!(-2, metadata.get_days_since_last_active("someappid"));
        assert_eq!(3383, metadata.get_install_date("someappid"));
        assert_eq!(-2, metadata.get_date_last_roll_call("someotherappid"));
        assert_eq!(-2, metadata.get_date_last_active("someotherappid"));
        assert_eq!(-2, metadata.get_days_since_last_roll_call("someotherappid"));
        assert_eq!(-2, metadata.get_days_since_last_active("someotherappid"));
        assert_eq!(-2, metadata.get_install_date("someotherappid"));
    }

    #[test]
    fn simple_cohort() {
        let queue = TaskQueue::default();
        let prefs = pref_service();
        let mut metadata = new_data(&prefs, &queue);
        assert_eq!("", metadata.get_cohort("someappid"));
        assert_eq!("", metadata.get_cohort("someotherappid"));
        assert_eq!("", metadata.get_cohort_hint("someappid"));
        assert_eq!("", metadata.get_cohort_hint("someotherappid"));
        assert_eq!("", metadata.get_cohort_name("someappid"));
        assert_eq!("", metadata.get_cohort_name("someotherappid"));

        metadata.set_cohort("someappid", "c1");
        metadata.set_cohort("someotherappid", "c2");
        metadata.set_cohort_hint("someappid", "ch1");
        metadata.set_cohort_hint("someotherappid", "ch2");
        metadata.set_cohort_name("someappid", "cn1");
        metadata.set_cohort_name("someotherappid", "cn2");
        assert_eq!("c1", metadata.get_cohort("someappid"));
        assert_eq!("c2", metadata.get_cohort("someotherappid"));
        assert_eq!("ch1", metadata.get_cohort_hint("someappid"));
        assert_eq!("ch2", metadata.get_cohort_hint("someotherappid"));
        assert_eq!("cn1", metadata.get_cohort_name("someappid"));
        assert_eq!("cn2", metadata.get_cohort_name("someotherappid"));

        metadata.set_cohort("someappid", "oc1");
        metadata.set_cohort("someotherappid", "oc2");
        metadata.set_cohort_hint("someappid", "och1");
        metadata.set_cohort_hint("someotherappid", "och2");
        metadata.set_cohort_name("someappid", "ocn1");
        metadata.set_cohort_name("someotherappid", "ocn2");
        assert_eq!("oc1", metadata.get_cohort("someappid"));
        assert_eq!("oc2", metadata.get_cohort("someotherappid"));
        assert_eq!("och1", metadata.get_cohort_hint("someappid"));
        assert_eq!("och2", metadata.get_cohort_hint("someotherappid"));
        assert_eq!("ocn1", metadata.get_cohort_name("someappid"));
        assert_eq!("ocn2", metadata.get_cohort_name("someotherappid"));
    }

    #[test]
    fn activity_data() {
        let queue = TaskQueue::default();
        let prefs = pref_service();
        let (service, activity) = activity_service(&queue);
        let mut metadata = create_persisted_data(
            provider_for(&prefs),
            Some(service),
            queue.clone(),
            Rc::new(TestRandom::default()),
        );
        let items = ["id1", "id2", "id3"];
        for item in items {
            assert_eq!(-2, metadata.get_date_last_active(item));
            assert_eq!(-2, metadata.get_date_last_roll_call(item));
            assert_eq!(-2, metadata.get_days_since_last_active(item));
            assert_eq!(-2, metadata.get_days_since_last_roll_call(item));
            assert_eq!(-2, metadata.get_install_date(item));
            assert!(!get_active_bit(metadata.as_ref(), &queue, item));
        }

        set_date_last_data(metadata.as_mut(), &queue, &items, 1234);
        for item in items {
            assert!(!get_active_bit(metadata.as_ref(), &queue, item));
            assert_eq!(-2, metadata.get_date_last_active(item));
            assert_eq!(1234, metadata.get_date_last_roll_call(item));
            assert_eq!(1234, metadata.get_install_date(item));
            assert_eq!(-2, metadata.get_days_since_last_active(item));
            assert_eq!(-2, metadata.get_days_since_last_roll_call(item));
        }

        {
            let mut state = activity.borrow_mut();
            state.actives.insert("id1".to_owned(), true);
            state.days_since_last_actives.insert("id1".to_owned(), 3);
            state.days_since_last_rollcalls.insert("id1".to_owned(), 2);
            state.days_since_last_rollcalls.insert("id2".to_owned(), 3);
            state.days_since_last_rollcalls.insert("id3".to_owned(), 4);
        }
        assert!(get_active_bit(metadata.as_ref(), &queue, "id1"));
        assert!(!get_active_bit(metadata.as_ref(), &queue, "id2"));
        assert!(!get_active_bit(metadata.as_ref(), &queue, "id2"));
        assert_eq!(3, metadata.get_days_since_last_active("id1"));
        assert_eq!(-2, metadata.get_days_since_last_active("id2"));
        assert_eq!(-2, metadata.get_days_since_last_active("id3"));
        assert_eq!(2, metadata.get_days_since_last_roll_call("id1"));
        assert_eq!(3, metadata.get_days_since_last_roll_call("id2"));
        assert_eq!(4, metadata.get_days_since_last_roll_call("id3"));

        metadata.set_install_id("id2", "iid2");
        set_date_last_data(metadata.as_mut(), &queue, &items, 5678);
        assert_eq!("iid2", metadata.get_install_id("id2"));

        activity.borrow_mut().actives.insert("id2".to_owned(), true);
        set_date_last_data(metadata.as_mut(), &queue, &items, 6789);
        assert_eq!("", metadata.get_install_id("id2"));
        assert!(!get_active_bit(metadata.as_ref(), &queue, "id1"));
        assert!(!get_active_bit(metadata.as_ref(), &queue, "id2"));
        assert!(!get_active_bit(metadata.as_ref(), &queue, "id3"));
        assert_eq!(3, metadata.get_days_since_last_active("id1"));
        assert_eq!(-2, metadata.get_days_since_last_active("id2"));
        assert_eq!(-2, metadata.get_days_since_last_active("id3"));
        assert_eq!(2, metadata.get_days_since_last_roll_call("id1"));
        assert_eq!(3, metadata.get_days_since_last_roll_call("id2"));
        assert_eq!(4, metadata.get_days_since_last_roll_call("id3"));
        assert_eq!(5678, metadata.get_date_last_active("id1"));
        assert_eq!(6789, metadata.get_date_last_active("id2"));
        assert_eq!(-2, metadata.get_date_last_active("id3"));
        assert_eq!(6789, metadata.get_date_last_roll_call("id1"));
        assert_eq!(6789, metadata.get_date_last_roll_call("id2"));
        assert_eq!(6789, metadata.get_date_last_roll_call("id3"));
        assert_eq!(1234, metadata.get_install_date("id1"));
        assert_eq!(1234, metadata.get_install_date("id2"));
        assert_eq!(1234, metadata.get_install_date("id3"));

        set_date_last_data(metadata.as_mut(), &queue, &items, 6790);
    }

    #[test]
    fn last_update_check_error() {
        let queue = TaskQueue::default();
        let prefs = pref_service();
        let (service, _) = activity_service(&queue);
        let metadata = create_persisted_data(
            provider_for(&prefs),
            Some(service),
            queue.clone(),
            Rc::new(TestRandom::default()),
        );
        let mut metadata = metadata;
        metadata.set_last_update_check_error(&CategorizedError {
            category: ErrorCategory::Download,
            code: 5,
            extra: 10,
        });
        assert_eq!(
            prefs.get_integer(LAST_UPDATE_CHECK_ERROR_CATEGORY_PREFERENCE),
            1
        );
        assert_eq!(prefs.get_integer(LAST_UPDATE_CHECK_ERROR_PREFERENCE), 5);
        assert_eq!(
            prefs.get_integer(LAST_UPDATE_CHECK_ERROR_EXTRA_CODE1_PREFERENCE),
            10
        );

        metadata.set_last_update_check_error(&CategorizedError {
            category: ErrorCategory::None,
            code: 0,
            extra: 0,
        });
        assert_eq!(
            prefs.get_integer(LAST_UPDATE_CHECK_ERROR_CATEGORY_PREFERENCE),
            0
        );
        assert_eq!(prefs.get_integer(LAST_UPDATE_CHECK_ERROR_PREFERENCE), 0);
        assert_eq!(
            prefs.get_integer(LAST_UPDATE_CHECK_ERROR_EXTRA_CODE1_PREFERENCE),
            0
        );
    }

    /// `PersistedDataPingFreshnessTest`: the clock is the task queue's, which
    /// moves only when the test fast-forwards it.
    struct PingFreshnessFixture {
        queue: TaskQueue,
        prefs: Rc<PrefService>,
        metadata: Box<dyn PersistedData>,
    }

    impl PingFreshnessFixture {
        fn new() -> Self {
            let queue = TaskQueue::default();
            let prefs = pref_service();
            let metadata = new_data(&prefs, &queue);
            Self {
                queue,
                prefs,
                metadata,
            }
        }

        fn set_date_last_data(&mut self, ids: &[&str], daynum: i32) {
            set_date_last_data(self.metadata.as_mut(), &self.queue, ids, daynum);
        }

        fn fast_forward_hour(&self) {
            self.queue.fast_forward_by(TimeDelta::from_hours(1));
        }
    }

    #[test]
    fn ping_freshness_write_time() {
        let mut f = PingFreshnessFixture::new();
        assert!(f
            .metadata
            .get_ping_freshness_write_time("someappid")
            .is_null());

        // Setting the date data writes a PingFreshness and its write time for
        // each app.
        let first_write_time = f.queue.now();
        f.set_date_last_data(&["someappid", "someotherappid"], 3383);
        assert_eq!(
            f.metadata.get_ping_freshness_write_time("someappid"),
            first_write_time
        );
        assert_eq!(
            f.metadata.get_ping_freshness_write_time("someotherappid"),
            first_write_time
        );

        f.fast_forward_hour();
        f.set_date_last_data(&["someappid"], 3384);
        assert_eq!(
            f.metadata.get_ping_freshness_write_time("someappid"),
            f.queue.now()
        );
        assert_eq!(
            f.metadata.get_ping_freshness_write_time("someotherappid"),
            first_write_time
        );
    }

    #[test]
    fn corrupted_write_time() {
        let mut f = PingFreshnessFixture::new();
        f.set_date_last_data(&["someappid"], 3383);
        assert!(!f
            .metadata
            .get_ping_freshness_write_time("someappid")
            .is_null());

        ScopedDictPrefUpdate::new(&f.prefs, PERSISTED_DATA_PREFERENCE).get(|root| {
            let app = find_app_key_mut(root, "someappid").expect("the app key exists");
            app.insert(
                PING_FRESHNESS_WRITE_TIME_KEY.to_owned(),
                Value::String("not a time".to_owned()),
            );
        });
        assert!(f
            .metadata
            .get_ping_freshness_write_time("someappid")
            .is_null());
        assert!(!f.metadata.get_ping_freshness("someappid").is_empty());
    }

    #[test]
    fn rotate() {
        let mut f = PingFreshnessFixture::new();
        // There is nothing to rotate until a PingFreshness is written. Rotation
        // does not create an entry for the app either.
        f.metadata.rotate_ping_freshness("someappid");
        assert!(f.metadata.get_ping_freshness("someappid").is_empty());
        assert!(f
            .metadata
            .get_ping_freshness_write_time("someappid")
            .is_null());
        assert_eq!(f.metadata.get_install_date("someappid"), -2);

        f.set_date_last_data(&["someappid", "someotherappid"], 3383);
        let pf1 = f.metadata.get_ping_freshness("someappid");
        assert!(!pf1.is_empty());
        let other_pf = f.metadata.get_ping_freshness("someotherappid");
        assert!(!other_pf.is_empty());
        let other_write_time = f.metadata.get_ping_freshness_write_time("someotherappid");

        // Rotation replaces even a fresh PingFreshness.
        f.fast_forward_hour();
        f.metadata.rotate_ping_freshness("someappid");
        let pf2 = f.metadata.get_ping_freshness("someappid");
        assert!(!pf2.is_empty());
        assert_ne!(pf2, pf1);
        assert_eq!(
            f.metadata.get_ping_freshness_write_time("someappid"),
            f.queue.now()
        );

        // Rotation leaves the dates and the other apps unchanged.
        assert_eq!(f.metadata.get_date_last_roll_call("someappid"), 3383);
        assert_eq!(f.metadata.get_install_date("someappid"), 3383);
        assert_eq!(f.metadata.get_ping_freshness("someotherappid"), other_pf);
        assert_eq!(
            f.metadata.get_ping_freshness_write_time("someotherappid"),
            other_write_time
        );

        // Rotating a PingFreshness without a write time gives it one.
        set_ping_freshness_write_time_for_testing(&f.prefs, "someappid", None);
        f.fast_forward_hour();
        f.metadata.rotate_ping_freshness("someappid");
        assert_ne!(f.metadata.get_ping_freshness("someappid"), pf2);
        assert_eq!(
            f.metadata.get_ping_freshness_write_time("someappid"),
            f.queue.now()
        );
    }

    #[test]
    fn app_data_without_ping_freshness() {
        let mut f = PingFreshnessFixture::new();
        // The app has data, but no update check has succeeded yet.
        f.metadata.set_cohort("someappid", "c1");
        assert!(f
            .metadata
            .get_ping_freshness_write_time("someappid")
            .is_null());
        assert_eq!(
            get_ping_freshness_state(
                f.metadata.as_ref(),
                "someappid",
                f.queue.now(),
                PING_FRESHNESS_MAX_AGE
            ),
            PingFreshnessState::None
        );
        f.metadata.rotate_ping_freshness("someappid");
        assert!(f.metadata.get_ping_freshness("someappid").is_empty());
        assert!(f
            .metadata
            .get_ping_freshness_write_time("someappid")
            .is_null());
    }

    #[test]
    fn state() {
        let mut f = PingFreshnessFixture::new();
        assert_eq!(
            get_ping_freshness_state(
                f.metadata.as_ref(),
                "someappid",
                f.queue.now(),
                PING_FRESHNESS_MAX_AGE
            ),
            PingFreshnessState::None
        );

        f.set_date_last_data(&["someappid"], 3383);
        let write_time = f.metadata.get_ping_freshness_write_time("someappid");
        assert!(!write_time.is_null());
        assert_eq!(
            get_ping_freshness_state(
                f.metadata.as_ref(),
                "someappid",
                write_time,
                PING_FRESHNESS_MAX_AGE
            ),
            PingFreshnessState::Fresh
        );
        assert_eq!(
            get_ping_freshness_state(
                f.metadata.as_ref(),
                "someappid",
                write_time + PING_FRESHNESS_MAX_AGE - TimeDelta::from_secs(1),
                PING_FRESHNESS_MAX_AGE
            ),
            PingFreshnessState::Fresh
        );
        assert_eq!(
            get_ping_freshness_state(
                f.metadata.as_ref(),
                "someappid",
                write_time + PING_FRESHNESS_MAX_AGE,
                PING_FRESHNESS_MAX_AGE
            ),
            PingFreshnessState::Expired
        );
    }

    #[test]
    fn state_with_max_age() {
        let mut f = PingFreshnessFixture::new();
        f.set_date_last_data(&["someappid"], 3383);
        let write_time = f.metadata.get_ping_freshness_write_time("someappid");
        assert!(!write_time.is_null());

        let max_age = TimeDelta::from_hours(24);
        assert_eq!(
            get_ping_freshness_state(
                f.metadata.as_ref(),
                "someappid",
                write_time + max_age - TimeDelta::from_secs(1),
                max_age
            ),
            PingFreshnessState::Fresh
        );
        assert_eq!(
            get_ping_freshness_state(
                f.metadata.as_ref(),
                "someappid",
                write_time + max_age,
                max_age
            ),
            PingFreshnessState::Expired
        );
    }

    #[test]
    fn state_of_unknown_or_future_write_time() {
        let mut f = PingFreshnessFixture::new();
        f.set_date_last_data(&["someappid"], 3383);
        let now = f.queue.now();

        // Older versions do not record the write time.
        set_ping_freshness_write_time_for_testing(&f.prefs, "someappid", None);
        assert_eq!(
            get_ping_freshness_state(
                f.metadata.as_ref(),
                "someappid",
                now,
                PING_FRESHNESS_MAX_AGE
            ),
            PingFreshnessState::UnknownWriteTime
        );

        // The clock was set back after the PingFreshness was written.
        set_ping_freshness_write_time_for_testing(
            &f.prefs,
            "someappid",
            Some(now + TimeDelta::from_secs(60)),
        );
        assert_eq!(
            f.metadata.get_ping_freshness_write_time("someappid"),
            now + TimeDelta::from_secs(60)
        );
        assert_eq!(
            get_ping_freshness_state(
                f.metadata.as_ref(),
                "someappid",
                now,
                PING_FRESHNESS_MAX_AGE
            ),
            PingFreshnessState::FutureWriteTime
        );
    }
}
