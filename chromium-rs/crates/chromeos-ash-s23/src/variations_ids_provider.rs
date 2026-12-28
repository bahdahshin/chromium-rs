// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/variations/variations_ids_provider.{h,cc}`, for Linux
//! and ChromeOS.
//!
//! The C++ provider is a process singleton behind a lock. Here it is one value
//! per thread: the singleton functions keep one `Rc` in a `thread_local`, and
//! the methods take `&self`, with the state in a `RefCell`. The observers are
//! held weakly, and they are called after the state is released, so an observer
//! may call the provider again.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::{Rc, Weak};

use chromium_base::feature::Feature;
use chromium_base::strings::{base64_encode, trim_ascii_whitespace};
use chromium_base::time::TimeDelta;
use chromium_base::time::{Clock, Time};
use chromium_mojom::components::variations::variations::{
    GoogleWebVisibility as MojomGoogleWebVisibility, VariationsHeaders,
};
use chromium_proto::components::variations::proto::client_variations::ClientVariations;
use chromium_proto::components::variations::proto::study::Study_GoogleWebVisibility;
use chromium_proto::wire::Message;
use components_safe_browsing_s4::synthetic_trials::{SyntheticTrialGroup, SyntheticTrialObserver};
use components_segmentation_platform_s5::variations::active_field_trials::make_active_group_id;
use components_variations_s3::variations_associated_data::{
    get_google_variation_id, get_next_time_window_event, has_any_google_variation_id,
    IdCollectionKey, IdCollectionKeySet, VariationID, EMPTY_ID, ID_COLLECTION_COUNT,
};
use crypto_obsolete_s1::primitives::ObsoletePrimitives;

use crate::process::{feature_enabled_for_current_process, histograms_for_current_process};

/// `kOptimizeVariationsIpc`. Disabled by default.
pub const OPTIMIZE_VARIATIONS_IPC: Feature = Feature {
    name: "OptimizeVariationsIpc",
    enabled_by_default: false,
};

/// `base::Time::Min()`: the time before any update.
const TIME_MIN: Time = Time::from_origin(TimeDelta::MIN);

/// The first and last low entropy source variation IDs, inclusive.
pub const LOW_ENTROPY_SOURCE_VARIATION_ID_RANGE_MIN: i32 = 3_320_978;
pub const LOW_ENTROPY_SOURCE_VARIATION_ID_RANGE_MAX: i32 = 3_328_977;

/// The most IDs that the header can hold. More than this gives an empty header.
const MAX_HEADER_ID_COUNT: usize = 100;

/// The `Variations.Headers.ExperimentCount` histogram name.
const EXPERIMENT_COUNT_HISTOGRAM: &str = "Variations.Headers.ExperimentCount";

/// `VariationsHeaderKey`: the key of a cached header.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct VariationsHeaderKey {
    pub is_signed_in: bool,
    pub web_visibility: Study_GoogleWebVisibility,
}

/// `VariationsIdsProvider::Observer`.
pub trait VariationIdsObserver {
    fn variation_ids_header_updated(&self);
}

/// `VariationsIdsProvider::Mode`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    UseSignedInState,
    IgnoreSignedInState,
    DontSendSignedInVariations,
}

/// `VariationsIdsProvider::ForceIdsResult`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ForceIdsResult {
    Success,
    /// Invalid entry in `variation_ids`.
    InvalidVectorEntry,
    /// Invalid entry in `command_line_variation_ids`.
    InvalidSwitchEntry,
}

/// The field trial list, as the provider uses it. `FieldTrialList` is global in
/// C++; the provider takes what it calls.
pub trait FieldTrialSource {
    /// `base::FieldTrialList::GetActiveFieldTrialGroups`: the trial and group
    /// names of the active groups.
    fn active_groups(&self) -> Vec<(String, String)>;
    /// `base::FieldTrialList::AddObserver`. False if there is no field trial
    /// list to observe.
    fn add_observer(&self) -> bool;
    /// `base::FieldTrialList::RemoveObserver`.
    fn remove_observer(&self);
}

/// An entry of an ID set: the ID and the collection that it is in.
type VariationIdEntry = (VariationID, IdCollectionKey);
type VariationIdEntrySet = BTreeSet<VariationIdEntry>;

/// Everything that `lock_` guards in C++.
struct State {
    low_entropy_source_value: Option<i32>,
    last_update_time: Time,
    next_update_time: Time,
    active_variation_ids_set: VariationIdEntrySet,
    force_enabled_ids_set: VariationIdEntrySet,
    synthetic_variation_ids_set: VariationIdEntrySet,
    force_disabled_ids_set: VariationIdEntrySet,
    variations_headers_map: BTreeMap<VariationsHeaderKey, String>,
    observer_list: Vec<Weak<dyn VariationIdsObserver>>,
    is_subscribed_to_field_trial_list: bool,
}

impl State {
    fn new() -> Self {
        Self {
            low_entropy_source_value: None,
            last_update_time: TIME_MIN,
            next_update_time: TIME_MIN,
            active_variation_ids_set: BTreeSet::new(),
            force_enabled_ids_set: BTreeSet::new(),
            synthetic_variation_ids_set: BTreeSet::new(),
            force_disabled_ids_set: BTreeSet::new(),
            variations_headers_map: BTreeMap::new(),
            observer_list: Vec::new(),
            is_subscribed_to_field_trial_list: false,
        }
    }
}

/// The provider of the variation IDs of the client, and of the headers that
/// carry them.
pub struct VariationsIdsProvider {
    mode: Mode,
    clock: Rc<dyn Clock>,
    primitives: Rc<dyn ObsoletePrimitives>,
    field_trials: Rc<dyn FieldTrialSource>,
    state: RefCell<State>,
}

thread_local! {
    /// `g_instance`: the provider of this thread.
    static INSTANCE: RefCell<Option<Rc<VariationsIdsProvider>>> = const { RefCell::new(None) };
}

/// `GetInstanceLock`: the lock that guards `g_instance` in C++. The instance is
/// a thread-local here, so the access to it is the only one that can happen,
/// and this function runs `f` with the cell that holds it.
fn with_instance_cell<R>(f: impl FnOnce(&RefCell<Option<Rc<VariationsIdsProvider>>>) -> R) -> R {
    INSTANCE.with(f)
}

fn keys(list: &[IdCollectionKey]) -> IdCollectionKeySet {
    let mut set = IdCollectionKeySet::new();
    for key in list {
        set.put(*key);
    }
    set
}

/// `MakeSortedAndUnique`.
fn make_sorted_and_unique(values: &mut Vec<i32>) {
    values.sort_unstable();
    values.dedup();
}

impl Drop for VariationsIdsProvider {
    /// The destructor stops the observation of the field trial list.
    fn drop(&mut self) {
        self.field_trials.remove_observer();
    }
}

impl VariationsIdsProvider {
    /// `CreateInstance`: makes the provider of this thread. The C++ DCHECKs that
    /// there is none yet.
    pub fn create_instance(
        mode: Mode,
        clock: Rc<dyn Clock>,
        primitives: Rc<dyn ObsoletePrimitives>,
        field_trials: Rc<dyn FieldTrialSource>,
    ) -> Rc<Self> {
        let instance = Rc::new(Self::new(mode, clock, primitives, field_trials));
        with_instance_cell(|cell| {
            let previous = cell.borrow_mut().replace(Rc::clone(&instance));
            debug_assert!(previous.is_none());
        });
        instance
    }

    /// `GetInstance`: the provider of this thread. The C++ DCHECKs that there is
    /// one. Returns `None` when there is none.
    pub fn get_instance() -> Option<Rc<Self>> {
        with_instance_cell(|cell| cell.borrow().clone())
    }

    /// `CreateInstanceForTesting`: replaces the provider of this thread, and
    /// returns the previous one.
    pub fn create_instance_for_testing(
        mode: Mode,
        clock: Rc<dyn Clock>,
        primitives: Rc<dyn ObsoletePrimitives>,
        field_trials: Rc<dyn FieldTrialSource>,
    ) -> Option<Rc<Self>> {
        let instance = Rc::new(Self::new(mode, clock, primitives, field_trials));
        with_instance_cell(|cell| cell.borrow_mut().replace(instance))
    }

    /// `ResetInstanceForTesting`: drops the provider of this thread, and makes
    /// `previous_instance` the provider again.
    pub fn reset_instance_for_testing(previous_instance: Option<Rc<Self>>) {
        // The old provider is dropped after the borrow ends.
        let old = with_instance_cell(|cell| cell.replace(previous_instance));
        drop(old);
    }

    fn new(
        mode: Mode,
        clock: Rc<dyn Clock>,
        primitives: Rc<dyn ObsoletePrimitives>,
        field_trials: Rc<dyn FieldTrialSource>,
    ) -> Self {
        Self {
            mode,
            clock,
            primitives,
            field_trials,
            state: RefCell::new(State::new()),
        }
    }

    /// The mode that the provider was made with.
    pub fn mode(&self) -> Mode {
        self.mode
    }

    /// The headers for the client. None when both are empty.
    pub fn get_client_data_headers(&self, is_signed_in: bool) -> Option<VariationsHeaders> {
        let is_signed_in = match self.mode {
            Mode::IgnoreSignedInState => true,
            Mode::DontSendSignedInVariations => false,
            Mode::UseSignedInState => is_signed_in,
        };
        let optimize_ipc = optimize_variations_ipc_enabled();
        self.maybe_update_variation_ids_and_headers(optimize_ipc);
        let (first_party_header_copy, any_context_header_copy) = {
            let state = self.state.borrow();
            (
                get_client_data_header(
                    &state,
                    is_signed_in,
                    Study_GoogleWebVisibility::FIRST_PARTY,
                ),
                get_client_data_header(&state, is_signed_in, Study_GoogleWebVisibility::ANY),
            )
        };
        if first_party_header_copy.is_empty() && any_context_header_copy.is_empty() {
            return None;
        }
        let mut headers_map = BTreeMap::new();
        headers_map.insert(
            MojomGoogleWebVisibility::FIRST_PARTY,
            first_party_header_copy,
        );
        headers_map.insert(MojomGoogleWebVisibility::ANY, any_context_header_copy);
        Some(VariationsHeaders { headers_map })
    }

    /// The IDs of the Google App collection, as a string with a space before and
    /// after each ID.
    pub fn get_google_app_variations_string(&self) -> String {
        self.get_variations_string_for(keys(&[IdCollectionKey::GoogleApp]))
    }

    /// The IDs of the trigger collections, as a string.
    pub fn get_trigger_variations_string(&self) -> String {
        self.get_variations_string_for(keys(&[
            IdCollectionKey::GoogleWebPropertiesTriggerAnyContext,
            IdCollectionKey::GoogleWebPropertiesTriggerFirstParty,
        ]))
    }

    /// The IDs of the web properties collections, as a string.
    pub fn get_variations_string(&self) -> String {
        self.get_variations_string_for(keys(&[
            IdCollectionKey::GoogleWebPropertiesAnyContext,
            IdCollectionKey::GoogleWebPropertiesFirstParty,
        ]))
    }

    /// The IDs of the given collections, sorted and unique.
    pub fn get_variations_vector(&self, keys: IdCollectionKeySet) -> Vec<VariationID> {
        self.get_variations_vector_impl(keys)
    }

    /// The IDs of the web properties collections, sorted and unique.
    pub fn get_variations_vector_for_web_properties_keys(&self) -> Vec<VariationID> {
        self.get_variations_vector_impl(keys(&[
            IdCollectionKey::GoogleWebPropertiesAnyContext,
            IdCollectionKey::GoogleWebPropertiesFirstParty,
            IdCollectionKey::GoogleWebPropertiesSignedIn,
            IdCollectionKey::GoogleWebPropertiesTriggerAnyContext,
            IdCollectionKey::GoogleWebPropertiesTriggerFirstParty,
        ]))
    }

    /// Sets the low entropy source value, which is between 0 and 7999.
    pub fn set_low_entropy_source_value(&self, low_entropy_source_value: Option<i32>) {
        if let Some(value) = low_entropy_source_value {
            debug_assert!((0..=7999).contains(&value));
        }
        self.state.borrow_mut().low_entropy_source_value = low_entropy_source_value;
    }

    /// Forces IDs on for the client. The C++ has two overloads that differ only
    /// in their `PassKey`, which restricts the callers; they are one here.
    pub fn force_variation_ids(
        &self,
        variation_ids: &[String],
        command_line_variation_ids: &str,
    ) -> ForceIdsResult {
        self.force_variation_ids_impl(variation_ids, command_line_variation_ids)
    }

    /// `ForceVariationIdsForTesting`.
    pub fn force_variation_ids_for_testing(
        &self,
        variation_ids: &[String],
        command_line_variation_ids: &str,
    ) -> ForceIdsResult {
        self.force_variation_ids_impl(variation_ids, command_line_variation_ids)
    }

    /// Turns IDs off for the client. False if the command line has an invalid
    /// entry; the set is then empty.
    pub fn force_disable_variation_ids(&self, command_line_variation_ids: &str) -> bool {
        let mut state = self.state.borrow_mut();
        state.force_disabled_ids_set.clear();
        reset_last_update_time(&mut state);
        if !parse_variation_ids_parameter(
            &mut state,
            command_line_variation_ids,
            /*should_dedupe=*/ false,
            /*target*/ Target::ForceDisabled,
        ) {
            return false;
        }
        // A web properties ID that is disabled turns off its signed-in or
        // trigger counterparts too.
        let mut additional_disabled_ids = VariationIdEntrySet::new();
        for &(id, key) in &state.force_disabled_ids_set {
            if key == IdCollectionKey::GoogleWebPropertiesAnyContext {
                additional_disabled_ids.insert((id, IdCollectionKey::GoogleWebPropertiesSignedIn));
                additional_disabled_ids
                    .insert((id, IdCollectionKey::GoogleWebPropertiesFirstParty));
            } else if key == IdCollectionKey::GoogleWebPropertiesTriggerAnyContext {
                additional_disabled_ids
                    .insert((id, IdCollectionKey::GoogleWebPropertiesTriggerFirstParty));
            }
        }
        state.force_disabled_ids_set.extend(additional_disabled_ids);
        true
    }

    /// Adds an observer. The C++ CHECKs that it is not added twice.
    pub fn add_observer(&self, observer: &Rc<dyn VariationIdsObserver>) {
        let mut state = self.state.borrow_mut();
        let already = state.observer_list.iter().any(|weak| {
            weak.upgrade()
                .is_some_and(|existing| Rc::ptr_eq(&existing, observer))
        });
        assert!(!already, "observer added twice");
        state.observer_list.push(Rc::downgrade(observer));
    }

    /// Removes an observer.
    pub fn remove_observer(&self, observer: &Rc<dyn VariationIdsObserver>) {
        let mut state = self.state.borrow_mut();
        state.observer_list.retain(|weak| match weak.upgrade() {
            Some(existing) => !Rc::ptr_eq(&existing, observer),
            None => false,
        });
    }

    /// Clears the state, for tests. The observers are removed, and the provider
    /// is no longer subscribed to the field trial list.
    pub fn reset_for_testing(&self) {
        self.field_trials.remove_observer();
        let mut state = self.state.borrow_mut();
        state.is_subscribed_to_field_trial_list = false;
        state.low_entropy_source_value = None;
        state.last_update_time = TIME_MIN;
        state.next_update_time = TIME_MIN;
        state.active_variation_ids_set.clear();
        state.force_enabled_ids_set.clear();
        state.synthetic_variation_ids_set.clear();
        state.force_disabled_ids_set.clear();
        state.variations_headers_map.clear();
        state.observer_list.clear();
    }

    /// The current time of the clock of the provider.
    pub fn get_current_time(&self) -> Time {
        self.clock.now()
    }

    /// Called when a field trial group is finalized. The update is kept when the
    /// optimization is on and the group has no IDs.
    pub fn on_field_trial_group_finalized(&self, trial_name: &str, group_name: &str) {
        let optimize_ipc = optimize_variations_ipc_enabled();
        let mut state = self.state.borrow_mut();
        if optimize_ipc
            && (state.last_update_time == TIME_MIN
                || !has_any_google_variation_id(&*self.primitives, trial_name, group_name))
        {
            return;
        }
        reset_last_update_time(&mut state);
    }

    fn get_variations_string_for(&self, keys: IdCollectionKeySet) -> String {
        let mut ids_string = String::from(" ");
        for id in self.get_variations_vector(keys) {
            ids_string.push_str(&id.to_string());
            ids_string.push(' ');
        }
        ids_string
    }

    fn get_variations_vector_impl(&self, keys: IdCollectionKeySet) -> Vec<VariationID> {
        let optimize_ipc = optimize_variations_ipc_enabled();
        self.maybe_update_variation_ids_and_headers(optimize_ipc);
        let mut result: Vec<VariationID> = {
            let state = self.state.borrow();
            state
                .active_variation_ids_set
                .iter()
                .filter(|(_, key)| keys.has(*key))
                .map(|(id, _)| *id)
                .collect()
        };
        result.sort_unstable();
        result.dedup();
        result
    }

    fn force_variation_ids_impl(
        &self,
        variation_ids: &[String],
        command_line_variation_ids: &str,
    ) -> ForceIdsResult {
        let mut state = self.state.borrow_mut();
        state.force_enabled_ids_set.clear();
        reset_last_update_time(&mut state);
        if !add_variation_ids_to_set(
            &mut state,
            variation_ids,
            /*should_dedupe=*/ true,
            Target::ForceEnabled,
        ) {
            return ForceIdsResult::InvalidVectorEntry;
        }
        if !parse_variation_ids_parameter(
            &mut state,
            command_line_variation_ids,
            /*should_dedupe=*/ true,
            Target::ForceEnabled,
        ) {
            return ForceIdsResult::InvalidSwitchEntry;
        }
        ForceIdsResult::Success
    }

    /// Whether the active IDs are out of date. The C++ `UpdateIsNeeded`.
    fn update_is_needed(&self, current_time: Time) -> bool {
        let state = self.state.borrow();
        state.last_update_time == TIME_MIN || current_time >= state.next_update_time
    }

    /// `MaybeUpdateVariationIDsAndHeaders`. Observers are called after the
    /// state is released.
    fn maybe_update_variation_ids_and_headers(&self, optimize_ipc: bool) {
        let current_time = self.get_current_time();
        if !self.update_is_needed(current_time) {
            return;
        }
        {
            let mut state = self.state.borrow_mut();
            set_last_update_time(&mut state, current_time);
            set_next_update_time(&mut state, get_next_time_window_event(current_time));
        }
        let subscribed = self.state.borrow().is_subscribed_to_field_trial_list;
        if !subscribed {
            let success = self.field_trials.add_observer();
            assert!(success, "failed to observe the field trial list");
            self.state.borrow_mut().is_subscribed_to_field_trial_list = true;
        }
        let observers = {
            let mut state = self.state.borrow_mut();
            let headers_changed = self.rebuild_headers(&mut state, current_time, optimize_ipc);
            if headers_changed {
                state
                    .observer_list
                    .iter()
                    .filter_map(Weak::upgrade)
                    .collect::<Vec<_>>()
            } else {
                Vec::new()
            }
        };
        for observer in observers {
            observer.variation_ids_header_updated();
        }
    }

    /// The part of the update that runs under the state. Returns whether a
    /// header changed.
    fn rebuild_headers(&self, state: &mut State, current_time: Time, optimize_ipc: bool) -> bool {
        state.active_variation_ids_set.clear();
        self.add_active_variation_ids(state, current_time);
        add_force_enabled_variation_ids(state);
        add_synthetic_variation_ids(state);
        self.add_low_entropy_source_value(state);
        remove_force_disabled_variation_ids(state);

        let mut headers_changed = false;
        for is_signed_in in [false, true] {
            for context in [
                Study_GoogleWebVisibility::ANY,
                Study_GoogleWebVisibility::FIRST_PARTY,
            ] {
                let key = VariationsHeaderKey {
                    is_signed_in,
                    web_visibility: context,
                };
                let new_header = self.generate_base64_encoded_proto(state, is_signed_in, context);
                let cached_header = state.variations_headers_map.entry(key).or_default();
                if optimize_ipc && *cached_header == new_header {
                    continue;
                }
                *cached_header = new_header;
                headers_changed = true;
            }
        }
        headers_changed
    }

    /// `AddActiveVariationIds`: the IDs of every active group.
    fn add_active_variation_ids(&self, state: &mut State, current_time: Time) {
        for (trial_name, group_name) in self.field_trials.active_groups() {
            let active_group_id =
                make_active_group_id(&*self.primitives, &trial_name, &group_name, false);
            for index in 0..ID_COLLECTION_COUNT {
                let Some(key) = collection_key_at(index) else {
                    continue;
                };
                let id = get_google_variation_id(key, active_group_id, Some(current_time));
                if id != EMPTY_ID {
                    state.active_variation_ids_set.insert((id, key));
                }
            }
        }
    }

    /// `AddLowEntropySourceValue`.
    fn add_low_entropy_source_value(&self, state: &mut State) {
        if let Some(value) = state.low_entropy_source_value {
            let source_value = value + LOW_ENTROPY_SOURCE_VARIATION_ID_RANGE_MIN;
            debug_assert!(source_value >= LOW_ENTROPY_SOURCE_VARIATION_ID_RANGE_MIN);
            debug_assert!(source_value <= LOW_ENTROPY_SOURCE_VARIATION_ID_RANGE_MAX);
            state
                .active_variation_ids_set
                .insert((source_value, IdCollectionKey::GoogleWebPropertiesAnyContext));
        }
    }

    /// `GenerateBase64EncodedProto`: the header of a client, base64 encoded, or
    /// the empty string when there is no ID or too many.
    fn generate_base64_encoded_proto(
        &self,
        state: &State,
        is_signed_in: bool,
        context: Study_GoogleWebVisibility,
    ) -> String {
        let is_first_party_context = context == Study_GoogleWebVisibility::FIRST_PARTY;
        let mut proto = ClientVariations::default();
        for &(id, key) in &state.active_variation_ids_set {
            match key {
                IdCollectionKey::GoogleWebPropertiesSignedIn => {
                    if is_signed_in {
                        proto.variation_id.push(id);
                    }
                }
                IdCollectionKey::GoogleWebPropertiesAnyContext => proto.variation_id.push(id),
                IdCollectionKey::GoogleWebPropertiesFirstParty => {
                    if is_first_party_context {
                        proto.variation_id.push(id);
                    }
                }
                IdCollectionKey::GoogleWebPropertiesTriggerAnyContext => {
                    proto.trigger_variation_id.push(id);
                }
                IdCollectionKey::GoogleWebPropertiesTriggerFirstParty => {
                    if is_first_party_context {
                        proto.trigger_variation_id.push(id);
                    }
                }
                IdCollectionKey::GoogleApp => {}
            }
        }
        make_sorted_and_unique(&mut proto.variation_id);
        make_sorted_and_unique(&mut proto.trigger_variation_id);
        let total_id_count = proto.variation_id.len() + proto.trigger_variation_id.len();
        if total_id_count == 0 {
            return String::new();
        }
        debug_assert!(total_id_count <= 75);
        histograms_for_current_process().record(
            EXPERIMENT_COUNT_HISTOGRAM,
            i64::try_from(total_id_count).unwrap_or(i64::MAX),
        );
        if total_id_count > MAX_HEADER_ID_COUNT {
            return String::new();
        }
        base64_encode(&proto.encode())
    }

    /// `IsDuplicateId`: whether the ID is forced on or synthetic in any
    /// collection other than Google App.
    fn is_duplicate_id(state: &State, id: VariationID) -> bool {
        (0..ID_COLLECTION_COUNT)
            .filter_map(collection_key_at)
            .any(|key| {
                key != IdCollectionKey::GoogleApp
                    && (state.force_enabled_ids_set.contains(&(id, key))
                        || state.synthetic_variation_ids_set.contains(&(id, key)))
            })
    }
}

/// `optimize_variations_ipc` feature state. False when there is no feature list.
fn optimize_variations_ipc_enabled() -> bool {
    feature_enabled_for_current_process(&OPTIMIZE_VARIATIONS_IPC)
}

/// The key at an index of the collection keys, in order.
fn collection_key_at(index: usize) -> Option<IdCollectionKey> {
    match index {
        0 => Some(IdCollectionKey::GoogleWebPropertiesAnyContext),
        1 => Some(IdCollectionKey::GoogleWebPropertiesFirstParty),
        2 => Some(IdCollectionKey::GoogleWebPropertiesSignedIn),
        3 => Some(IdCollectionKey::GoogleWebPropertiesTriggerAnyContext),
        4 => Some(IdCollectionKey::GoogleWebPropertiesTriggerFirstParty),
        5 => Some(IdCollectionKey::GoogleApp),
        _ => None,
    }
}

fn get_client_data_header(
    state: &State,
    is_signed_in: bool,
    web_visibility: Study_GoogleWebVisibility,
) -> String {
    state
        .variations_headers_map
        .get(&VariationsHeaderKey {
            is_signed_in,
            web_visibility,
        })
        .cloned()
        .unwrap_or_default()
}

/// `SetLastUpdateTime`.
fn set_last_update_time(state: &mut State, time: Time) {
    state.last_update_time = time;
}

/// `ResetLastUpdateTime`.
fn reset_last_update_time(state: &mut State) {
    set_last_update_time(state, TIME_MIN);
}

/// `SetNextUpdateTime`.
fn set_next_update_time(state: &mut State, time: Time) {
    state.next_update_time = time;
}

/// `AddForceEnabledVariationIds`.
fn add_force_enabled_variation_ids(state: &mut State) {
    let force_enabled = state.force_enabled_ids_set.clone();
    state.active_variation_ids_set.extend(force_enabled);
}

/// `AddSyntheticVariationIds`.
fn add_synthetic_variation_ids(state: &mut State) {
    let synthetic = state.synthetic_variation_ids_set.clone();
    state.active_variation_ids_set.extend(synthetic);
}

/// `RemoveForceDisabledVariationIds`.
fn remove_force_disabled_variation_ids(state: &mut State) {
    for entry in &state.force_disabled_ids_set {
        state.active_variation_ids_set.remove(entry);
    }
}

/// Which set `AddVariationIdsToSet` fills.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Target {
    ForceEnabled,
    ForceDisabled,
}

fn target_set(state: &mut State, target: Target) -> &mut VariationIdEntrySet {
    match target {
        Target::ForceEnabled => &mut state.force_enabled_ids_set,
        Target::ForceDisabled => &mut state.force_disabled_ids_set,
    }
}

/// `AddVariationIdsToSet`. A `t` prefix makes a trigger ID. On an invalid entry
/// the target is cleared, and false is returned.
fn add_variation_ids_to_set(
    state: &mut State,
    variation_id_strings: &[String],
    should_dedupe: bool,
    target: Target,
) -> bool {
    for entry_string in variation_id_strings {
        let entry = entry_string.as_str();
        if entry.is_empty() {
            target_set(state, target).clear();
            return false;
        }
        let (is_trigger_id, trimmed_entry) = match entry.strip_prefix('t') {
            Some(rest) => (true, rest),
            None => (false, entry),
        };
        let Some(variation_id) = chromium_base::strings::string_to_int::<i32>(trimmed_entry) else {
            target_set(state, target).clear();
            return false;
        };
        if should_dedupe && VariationsIdsProvider::is_duplicate_id(state, variation_id) {
            target_set(state, target).clear();
            return false;
        }
        let key = if is_trigger_id {
            IdCollectionKey::GoogleWebPropertiesTriggerAnyContext
        } else {
            IdCollectionKey::GoogleWebPropertiesAnyContext
        };
        target_set(state, target).insert((variation_id, key));
    }
    true
}

/// `ParseVariationIdsParameter`: the comma-separated IDs of a switch. Each
/// piece is trimmed, and an empty piece is an invalid entry.
fn parse_variation_ids_parameter(
    state: &mut State,
    command_line_variation_ids: &str,
    should_dedupe: bool,
    target: Target,
) -> bool {
    if command_line_variation_ids.is_empty() {
        return true;
    }
    let pieces: Vec<String> = command_line_variation_ids
        .split(',')
        .map(|piece| trim_ascii_whitespace(piece).to_owned())
        .collect();
    add_variation_ids_to_set(state, &pieces, should_dedupe, target)
}

impl SyntheticTrialObserver for VariationsIdsProvider {
    /// `OnSyntheticTrialsChanged`: the synthetic IDs are those of the groups.
    fn on_synthetic_trials_changed(
        &self,
        _trials_updated: &[SyntheticTrialGroup],
        _trials_removed: &[SyntheticTrialGroup],
        groups: &[SyntheticTrialGroup],
    ) {
        let mut state = self.state.borrow_mut();
        state.synthetic_variation_ids_set.clear();
        reset_last_update_time(&mut state);
        for group in groups {
            let id = get_google_variation_id(
                IdCollectionKey::GoogleWebPropertiesAnyContext,
                group.id(),
                None,
            );
            if id != EMPTY_ID {
                state
                    .synthetic_variation_ids_set
                    .insert((id, IdCollectionKey::GoogleWebPropertiesAnyContext));
            }
            let id = get_google_variation_id(
                IdCollectionKey::GoogleWebPropertiesSignedIn,
                group.id(),
                None,
            );
            if id != EMPTY_ID {
                state
                    .synthetic_variation_ids_set
                    .insert((id, IdCollectionKey::GoogleWebPropertiesSignedIn));
            }
        }
    }
}
