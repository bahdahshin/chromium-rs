// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/variations/variations_ids_provider_unittest.cc`, with the
//! helpers that it takes from `variations_test_utils.cc` and
//! `scoped_variations_ids_provider.cc`: `ScopedVariationsIdsProvider`,
//! `CreateTrialAndAssociateId`, `CreateInactiveTrialAndAssociateId` and
//! `ExtractVariationIds`.
//!
//! The C++ `FieldTrialList` is global. Here [`FakeFieldTrialList`] is the trial
//! list of the test: it creates trials with one group each, and when a trial is
//! activated it calls `on_field_trial_group_finalized` on the provider, if the
//! provider has subscribed to it.

use std::cell::{Cell, RefCell};
use std::collections::BTreeSet;
use std::rc::{Rc, Weak};
use std::time::{SystemTime, UNIX_EPOCH};

use chromium_base::feature::FeatureList;
use chromium_base::strings::base64_decode;
use chromium_base::time::{Clock, Time, TimeDelta, TimeTicks};
use chromium_mojom::components::variations::variations::{GoogleWebVisibility, VariationsHeaders};
use chromium_proto::components::variations::proto::client_variations::ClientVariations;
use chromium_proto::wire::Message;
use components_variations_s3::variations_associated_data::{
    associate_google_variation_id_for_testing, test::clear_all_variation_ids, IdCollectionKey,
    IdCollectionKeySet, TimeWindow, VariationID,
};
use crypto_obsolete_s1::primitives::ObsoletePrimitives;
use crypto_s1::primitives::{HashState, HmacState};
use crypto_s1::reference::{digest, Alg};

use crate::process::{histograms_for_current_process, set_feature_list_for_current_process};
use crate::variations_ids_provider::{
    FieldTrialSource, ForceIdsResult, Mode, VariationIdsObserver, VariationsIdsProvider,
    OPTIMIZE_VARIATIONS_IPC,
};

/// The name of the `Variations.Headers.ExperimentCount` histogram.
const EXPERIMENT_COUNT_HISTOGRAM: &str = "Variations.Headers.ExperimentCount";

/// `base::Time::Now()`, from the system clock.
fn time_now() -> Time {
    let micros = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| i64::try_from(elapsed.as_micros()).unwrap_or(i64::MAX))
        .unwrap_or(0);
    Time::UNIX_EPOCH + TimeDelta::from_micros(micros)
}

/// The primitives of the tests. SHA-1 is the reference implementation; the
/// other algorithms are not used by these tests.
struct TestPrimitives;

impl ObsoletePrimitives for TestPrimitives {
    fn sha1_start(&self) -> Box<dyn HashState> {
        Box::new(Sha1Hash { data: Vec::new() })
    }

    fn md5_start(&self) -> Box<dyn HashState> {
        panic!("MD5 is not used by these tests")
    }

    fn hmac_sha1_start(&self, _key: &[u8]) -> Box<dyn HmacState> {
        panic!("HMAC is not used by these tests")
    }
}

/// A SHA-1 state that collects its input and digests it at the end.
struct Sha1Hash {
    data: Vec<u8>,
}

impl HashState for Sha1Hash {
    fn update(&mut self, data: &[u8]) {
        self.data.extend_from_slice(data);
    }

    fn finish(&mut self) -> Vec<u8> {
        digest(Alg::Sha1, &self.data)
    }

    fn digest_size(&self) -> usize {
        20
    }

    fn clone_state(&self) -> Box<dyn HashState> {
        Box::new(Sha1Hash {
            data: self.data.clone(),
        })
    }
}

/// The clock of a [`ScopedVariationsIdsProvider`]: `time_for_testing` when it is
/// set, otherwise the current time.
struct ScopedClock {
    time_for_testing: Rc<Cell<Option<Time>>>,
}

impl Clock for ScopedClock {
    fn now(&self) -> Time {
        self.time_for_testing.get().unwrap_or_else(time_now)
    }

    fn now_ticks(&self) -> TimeTicks {
        TimeTicks::default()
    }
}

/// The field trial list of the test. It is the `FieldTrialSource` of the
/// provider.
#[derive(Default)]
struct FakeFieldTrialList {
    /// The provider that is told when a group is finalized.
    provider: RefCell<Weak<VariationsIdsProvider>>,
    /// Whether the provider has subscribed to the list.
    subscribed: Cell<bool>,
    /// The trial and group names of the active groups, in activation order.
    active_groups: RefCell<Vec<(String, String)>>,
}

impl FieldTrialSource for FakeFieldTrialList {
    fn active_groups(&self) -> Vec<(String, String)> {
        self.active_groups.borrow().clone()
    }

    fn add_observer(&self) -> bool {
        self.subscribed.set(true);
        true
    }

    fn remove_observer(&self) {
        self.subscribed.set(false);
    }
}

/// `base::FieldTrial` with one group. The group is chosen when the trial is
/// created, and it becomes active when the trial is activated.
struct FakeFieldTrial {
    list: Rc<FakeFieldTrialList>,
    name: String,
    group: String,
    active: Cell<bool>,
}

impl FakeFieldTrial {
    /// `FieldTrial::group_name`.
    fn group_name(&self) -> &str {
        &self.group
    }

    /// `FieldTrial::Activate`. The group is finalized, and the provider is told
    /// when it has subscribed to the list.
    fn activate(&self) {
        if self.active.replace(true) {
            return;
        }
        self.list
            .active_groups
            .borrow_mut()
            .push((self.name.clone(), self.group.clone()));
        if !self.list.subscribed.get() {
            return;
        }
        // Take the provider out of the cell before the call, since the provider
        // may look at the list again.
        let provider = self.list.provider.borrow().upgrade();
        if let Some(provider) = provider {
            provider.on_field_trial_group_finalized(&self.name, &self.group);
        }
    }
}

/// `base::FieldTrialList::CreateFieldTrial`. The trial is not active yet.
fn create_field_trial(
    list: &Rc<FakeFieldTrialList>,
    name: &str,
    group: &str,
) -> Rc<FakeFieldTrial> {
    Rc::new(FakeFieldTrial {
        list: Rc::clone(list),
        name: name.to_owned(),
        group: group.to_owned(),
        active: Cell::new(false),
    })
}

/// `CreateInactiveTrialAndAssociateId` of `variations_test_utils.cc`.
fn create_inactive_trial_and_associate_id(
    list: &Rc<FakeFieldTrialList>,
    trial_name: &str,
    group_name: &str,
    key: IdCollectionKey,
    id: VariationID,
    time_window: TimeWindow,
) -> Rc<FakeFieldTrial> {
    associate_google_variation_id_for_testing(
        &TestPrimitives,
        key,
        trial_name,
        group_name,
        id,
        time_window,
    );
    create_field_trial(list, trial_name, group_name)
}

/// `CreateTrialAndAssociateId` of `variations_test_utils.cc`: the trial is
/// created, associated and activated.
fn create_trial_and_associate_id(
    list: &Rc<FakeFieldTrialList>,
    trial_name: &str,
    group_name: &str,
    key: IdCollectionKey,
    id: VariationID,
    time_window: TimeWindow,
) -> Rc<FakeFieldTrial> {
    let trial =
        create_inactive_trial_and_associate_id(list, trial_name, group_name, key, id, time_window);
    trial.activate();
    trial
}

/// `ExtractVariationIds` of `variations_test_utils.cc`. The IDs are sorted and
/// unique in the proto, as the C++ test checks.
fn extract_variation_ids(
    variations: &str,
    variation_ids: &mut BTreeSet<VariationID>,
    trigger_ids: &mut BTreeSet<VariationID>,
) -> bool {
    let Some(serialized_proto) = base64_decode(variations) else {
        return false;
    };
    let Ok(proto) = ClientVariations::decode(&serialized_proto) else {
        return false;
    };
    let is_sorted_and_unique = |ids: &[VariationID]| ids.windows(2).all(|pair| pair[0] < pair[1]);
    assert!(is_sorted_and_unique(&proto.variation_id));
    assert!(is_sorted_and_unique(&proto.trigger_variation_id));
    variation_ids.extend(proto.variation_id.iter().copied());
    trigger_ids.extend(proto.trigger_variation_id.iter().copied());
    true
}

/// `variations::test::ScopedVariationsIdsProvider`: makes a provider for the
/// test, and restores the previous one on drop.
struct ScopedVariationsIdsProvider {
    provider: Rc<VariationsIdsProvider>,
    previous_instance: Option<Rc<VariationsIdsProvider>>,
    time_for_testing: Rc<Cell<Option<Time>>>,
}

impl ScopedVariationsIdsProvider {
    fn new(mode: Mode, list: &Rc<FakeFieldTrialList>) -> Self {
        let time_for_testing = Rc::new(Cell::new(None));
        let clock = Rc::new(ScopedClock {
            time_for_testing: Rc::clone(&time_for_testing),
        });
        let previous_instance = VariationsIdsProvider::create_instance_for_testing(
            mode,
            clock,
            Rc::new(TestPrimitives),
            Rc::clone(list) as Rc<dyn FieldTrialSource>,
        );
        let Some(provider) = VariationsIdsProvider::get_instance() else {
            panic!("the test provider was not made");
        };
        *list.provider.borrow_mut() = Rc::downgrade(&provider);
        Self {
            provider,
            previous_instance,
            time_for_testing,
        }
    }

    /// `time_for_testing`: the time the provider uses from now on.
    fn set_time_for_testing(&self, time: Time) {
        self.time_for_testing.set(Some(time));
    }

    /// `*scoped_provider`.
    fn provider(&self) -> &VariationsIdsProvider {
        &self.provider
    }
}

impl Drop for ScopedVariationsIdsProvider {
    fn drop(&mut self) {
        VariationsIdsProvider::reset_instance_for_testing(self.previous_instance.take());
    }
}

/// The fixture: the variation IDs are cleared when the test ends, as the
/// `TearDown` of the C++ fixture does.
struct TearDownGuard;

impl Drop for TearDownGuard {
    fn drop(&mut self) {
        clear_all_variation_ids();
    }
}

/// Makes a list of key values.
fn keys(list: &[IdCollectionKey]) -> IdCollectionKeySet {
    let mut set = IdCollectionKeySet::new();
    for key in list {
        set.put(*key);
    }
    set
}

fn strings(list: &[&str]) -> Vec<String> {
    list.iter().map(|value| (*value).to_owned()).collect()
}

/// `GetClientDataHeaders(...)` with the headers expected to be there.
fn headers_of(provider: &VariationsIdsProvider, is_signed_in: bool) -> VariationsHeaders {
    match provider.get_client_data_headers(is_signed_in) {
        Some(headers) => headers,
        None => panic!("the provider has no headers"),
    }
}

/// `headers->headers_map.at(visibility)`.
fn header_at(headers: &VariationsHeaders, visibility: GoogleWebVisibility) -> String {
    match headers.headers_map.get(&visibility) {
        Some(value) => value.clone(),
        None => panic!("the header of the visibility is missing"),
    }
}

/// Sets the features of the test thread. `None` leaves the feature list out.
fn set_optimize_variations_ipc(enabled: Option<bool>) {
    let feature_list = enabled.map(|enabled| {
        let mut list = FeatureList::default();
        list.set_enabled(&OPTIMIZE_VARIATIONS_IPC, enabled);
        list
    });
    set_feature_list_for_current_process(feature_list);
}

/// Counts the samples of the histogram that the test thread has recorded.
fn histogram_total(name: &str) -> usize {
    histograms_for_current_process().total(name)
}

#[test]
fn force_variation_ids_valid() {
    let _teardown = TearDownGuard;
    let list = Rc::new(FakeFieldTrialList::default());
    let scoped_provider = ScopedVariationsIdsProvider::new(Mode::UseSignedInState, &list);
    let provider = scoped_provider.provider();

    // Valid experiment ids.
    assert_eq!(
        ForceIdsResult::Success,
        provider.force_variation_ids_for_testing(&strings(&["12", "456", "t789"]), "")
    );
    let headers = headers_of(provider, false);
    assert!(!headers.headers_map.is_empty());
    let variations = header_at(&headers, GoogleWebVisibility::ANY);
    let mut variation_ids = BTreeSet::new();
    let mut trigger_ids = BTreeSet::new();
    assert!(extract_variation_ids(
        &variations,
        &mut variation_ids,
        &mut trigger_ids
    ));
    assert!(variation_ids.contains(&12));
    assert!(variation_ids.contains(&456));
    assert!(trigger_ids.contains(&789));
    assert!(!variation_ids.contains(&789));
}

#[test]
fn force_variation_ids_valid_command_line() {
    let _teardown = TearDownGuard;
    let list = Rc::new(FakeFieldTrialList::default());
    let scoped_provider = ScopedVariationsIdsProvider::new(Mode::UseSignedInState, &list);
    let provider = scoped_provider.provider();

    // Valid experiment ids.
    assert_eq!(
        ForceIdsResult::Success,
        provider.force_variation_ids_for_testing(&strings(&["12"]), "456,t789")
    );
    let headers = headers_of(provider, false);
    assert!(!headers.headers_map.is_empty());
    let variations = header_at(&headers, GoogleWebVisibility::ANY);

    let mut variation_ids = BTreeSet::new();
    let mut trigger_ids = BTreeSet::new();
    assert!(extract_variation_ids(
        &variations,
        &mut variation_ids,
        &mut trigger_ids
    ));
    assert!(variation_ids.contains(&12));
    assert!(variation_ids.contains(&456));
    assert!(trigger_ids.contains(&789));
    assert!(!variation_ids.contains(&789));
}

#[test]
fn force_variation_ids_invalid() {
    let _teardown = TearDownGuard;
    let list = Rc::new(FakeFieldTrialList::default());
    let scoped_provider = ScopedVariationsIdsProvider::new(Mode::UseSignedInState, &list);
    let provider = scoped_provider.provider();

    // Invalid experiment ids.
    assert_eq!(
        ForceIdsResult::InvalidVectorEntry,
        provider.force_variation_ids_for_testing(&strings(&["abcd12", "456"]), "")
    );
    assert!(provider.get_client_data_headers(false).is_none());

    // Invalid trigger experiment id
    assert_eq!(
        ForceIdsResult::InvalidVectorEntry,
        provider.force_variation_ids_for_testing(&strings(&["12", "tabc456"]), "")
    );
    assert!(provider.get_client_data_headers(false).is_none());

    // Invalid command-line ids.
    assert_eq!(
        ForceIdsResult::InvalidSwitchEntry,
        provider.force_variation_ids_for_testing(&strings(&["12", "50"]), "tabc456")
    );
    assert!(provider.get_client_data_headers(false).is_none());

    // Duplicate experiment ids.
    assert_eq!(
        ForceIdsResult::InvalidVectorEntry,
        provider.force_variation_ids_for_testing(&strings(&["1", "2", "t1"]), "")
    );
    assert!(provider.get_client_data_headers(false).is_none());

    // Duplicate command-line ids.
    assert_eq!(
        ForceIdsResult::InvalidSwitchEntry,
        provider.force_variation_ids_for_testing(&[], "t10,11,10")
    );
    assert!(provider.get_client_data_headers(false).is_none());

    // Duplicate experiment and command-line ids.
    assert_eq!(
        ForceIdsResult::InvalidSwitchEntry,
        provider.force_variation_ids_for_testing(&strings(&["20", "t21"]), "21")
    );
    assert!(provider.get_client_data_headers(false).is_none());
}

#[test]
fn force_disable_variation_ids_valid_command_line() {
    let _teardown = TearDownGuard;
    let list = Rc::new(FakeFieldTrialList::default());
    let scoped_provider = ScopedVariationsIdsProvider::new(Mode::UseSignedInState, &list);
    let provider = scoped_provider.provider();

    // Valid experiment ids.
    assert_eq!(
        ForceIdsResult::Success,
        provider.force_variation_ids_for_testing(&strings(&["1", "2", "t3", "t4"]), "5,6,t7,t8")
    );
    assert!(provider.force_disable_variation_ids("2,t4,6,t8"));
    let headers = headers_of(provider, false);
    assert!(!headers.headers_map.is_empty());
    let variations = header_at(&headers, GoogleWebVisibility::ANY);

    let mut variation_ids = BTreeSet::new();
    let mut trigger_ids = BTreeSet::new();
    assert!(extract_variation_ids(
        &variations,
        &mut variation_ids,
        &mut trigger_ids
    ));
    assert!(variation_ids.contains(&1));
    assert!(!variation_ids.contains(&2));
    assert!(trigger_ids.contains(&3));
    assert!(!trigger_ids.contains(&4));
    assert!(variation_ids.contains(&5));
    assert!(!variation_ids.contains(&6));
    assert!(trigger_ids.contains(&7));
    assert!(!trigger_ids.contains(&8));
}

#[test]
fn force_disable_variation_ids_invalid() {
    let _teardown = TearDownGuard;
    let list = Rc::new(FakeFieldTrialList::default());
    let scoped_provider = ScopedVariationsIdsProvider::new(Mode::UseSignedInState, &list);
    let provider = scoped_provider.provider();

    // Invalid command-line ids.
    assert!(!provider.force_disable_variation_ids("abc"));
    assert!(!provider.force_disable_variation_ids("tabc456"));
    assert!(provider.get_client_data_headers(false).is_none());
}

#[test]
fn low_entropy_source_value_valid() {
    let _teardown = TearDownGuard;
    let list = Rc::new(FakeFieldTrialList::default());
    let scoped_provider = ScopedVariationsIdsProvider::new(Mode::UseSignedInState, &list);
    let provider = scoped_provider.provider();

    let valid_low_entropy_source_value = Some(5);
    provider.set_low_entropy_source_value(valid_low_entropy_source_value);
    let headers = headers_of(provider, false);
    assert!(!headers.headers_map.is_empty());

    let variations_header_first_party = header_at(&headers, GoogleWebVisibility::FIRST_PARTY);
    let variations_header_any_context = header_at(&headers, GoogleWebVisibility::ANY);

    let mut variation_ids_first_party = BTreeSet::new();
    let mut trigger_ids_first_party = BTreeSet::new();
    assert!(extract_variation_ids(
        &variations_header_first_party,
        &mut variation_ids_first_party,
        &mut trigger_ids_first_party
    ));
    let mut variation_ids_any_context = BTreeSet::new();
    let mut trigger_ids_any_context = BTreeSet::new();
    assert!(extract_variation_ids(
        &variations_header_any_context,
        &mut variation_ids_any_context,
        &mut trigger_ids_any_context
    ));

    // 3320983 is the offset value of kLowEntropySourceVariationIdRangeMin + 5.
    assert!(variation_ids_first_party.contains(&3_320_983));
    assert!(variation_ids_any_context.contains(&3_320_983));
}

#[test]
fn low_entropy_source_value_null() {
    let _teardown = TearDownGuard;
    let list = Rc::new(FakeFieldTrialList::default());
    let scoped_provider = ScopedVariationsIdsProvider::new(Mode::UseSignedInState, &list);
    let provider = scoped_provider.provider();

    let null_low_entropy_source_value: Option<i32> = None;
    provider.set_low_entropy_source_value(null_low_entropy_source_value);

    // Valid experiment ids.
    create_trial_and_associate_id(
        &list,
        "t1",
        "g1",
        IdCollectionKey::GoogleWebPropertiesAnyContext,
        12,
        TimeWindow::default(),
    );
    create_trial_and_associate_id(
        &list,
        "t2",
        "g2",
        IdCollectionKey::GoogleWebPropertiesAnyContext,
        456,
        TimeWindow::default(),
    );
    let headers = headers_of(provider, false);
    assert!(!headers.headers_map.is_empty());

    let variations_header_first_party = header_at(&headers, GoogleWebVisibility::FIRST_PARTY);
    let variations_header_any_context = header_at(&headers, GoogleWebVisibility::ANY);

    let mut variation_ids_first_party = BTreeSet::new();
    let mut trigger_ids_first_party = BTreeSet::new();
    assert!(extract_variation_ids(
        &variations_header_first_party,
        &mut variation_ids_first_party,
        &mut trigger_ids_first_party
    ));
    let mut variation_ids_any_context = BTreeSet::new();
    let mut trigger_ids_any_context = BTreeSet::new();
    assert!(extract_variation_ids(
        &variations_header_any_context,
        &mut variation_ids_any_context,
        &mut trigger_ids_any_context
    ));

    // Only the two valid variation IDs are present, and the low entropy source
    // value is not added to the sets.
    assert!(variation_ids_first_party.contains(&12));
    assert!(variation_ids_first_party.contains(&456));
    assert!(!variation_ids_first_party.contains(&3_320_983));
    assert!(variation_ids_any_context.contains(&12));
    assert!(variation_ids_any_context.contains(&456));
    assert!(!variation_ids_any_context.contains(&3_320_983));

    // Check to make sure that no other variation IDs are present.
    assert_eq!(2, variation_ids_first_party.len());
    assert_eq!(2, variation_ids_any_context.len());
}

#[test]
fn on_field_trial_group_finalized() {
    let _teardown = TearDownGuard;
    let list = Rc::new(FakeFieldTrialList::default());
    let scoped_provider = ScopedVariationsIdsProvider::new(Mode::UseSignedInState, &list);
    let provider = scoped_provider.provider();

    let default_name = "default";
    let trial_1 = create_trial_and_associate_id(
        &list,
        "t1",
        default_name,
        IdCollectionKey::GoogleWebPropertiesAnyContext,
        11,
        TimeWindow::default(),
    );
    assert_eq!(default_name, trial_1.group_name());

    let trial_2 = create_trial_and_associate_id(
        &list,
        "t2",
        default_name,
        IdCollectionKey::GoogleWebPropertiesFirstParty,
        22,
        TimeWindow::default(),
    );
    assert_eq!(default_name, trial_2.group_name());

    let trial_3 = create_trial_and_associate_id(
        &list,
        "t3",
        default_name,
        IdCollectionKey::GoogleWebPropertiesTriggerAnyContext,
        33,
        TimeWindow::default(),
    );
    assert_eq!(default_name, trial_3.group_name());

    let trial_4 = create_trial_and_associate_id(
        &list,
        "t4",
        default_name,
        IdCollectionKey::GoogleWebPropertiesTriggerFirstParty,
        44,
        TimeWindow::default(),
    );
    assert_eq!(default_name, trial_4.group_name());

    let trial_5 = create_trial_and_associate_id(
        &list,
        "t5",
        default_name,
        IdCollectionKey::GoogleWebPropertiesSignedIn,
        55,
        TimeWindow::default(),
    );
    assert_eq!(default_name, trial_5.group_name());

    // Get non-signed in ids.
    {
        let headers = headers_of(provider, false);
        let variations_header_first_party = header_at(&headers, GoogleWebVisibility::FIRST_PARTY);
        let variations_header_any_context = header_at(&headers, GoogleWebVisibility::ANY);

        let mut ids_first_party = BTreeSet::new();
        let mut trigger_ids_first_party = BTreeSet::new();
        assert!(extract_variation_ids(
            &variations_header_first_party,
            &mut ids_first_party,
            &mut trigger_ids_first_party
        ));
        let mut ids_any_context = BTreeSet::new();
        let mut trigger_ids_any_context = BTreeSet::new();
        assert!(extract_variation_ids(
            &variations_header_any_context,
            &mut ids_any_context,
            &mut trigger_ids_any_context
        ));

        assert_eq!(2, ids_first_party.len());
        assert!(ids_first_party.contains(&11));
        assert!(ids_first_party.contains(&22));
        assert_eq!(2, trigger_ids_first_party.len());
        assert!(trigger_ids_first_party.contains(&33));
        assert!(trigger_ids_first_party.contains(&44));

        // IDs associated with FIRST_PARTY ID CollectionKeys should be excluded
        // from the variations header that may be sent in third-party contexts.
        assert_eq!(1, ids_any_context.len());
        assert!(ids_any_context.contains(&11));
        // Note '22' is omitted.
        assert_eq!(1, trigger_ids_any_context.len());
        assert!(trigger_ids_any_context.contains(&33));
        // Note '44' is omitted.
    }

    // Now, get signed-in ids.
    {
        let headers = headers_of(provider, true);
        let variations_header_first_party = header_at(&headers, GoogleWebVisibility::FIRST_PARTY);
        let variations_header_any_context = header_at(&headers, GoogleWebVisibility::ANY);

        let mut ids_first_party = BTreeSet::new();
        let mut trigger_ids_first_party = BTreeSet::new();
        assert!(extract_variation_ids(
            &variations_header_first_party,
            &mut ids_first_party,
            &mut trigger_ids_first_party
        ));
        let mut ids_any_context = BTreeSet::new();
        let mut trigger_ids_any_context = BTreeSet::new();
        assert!(extract_variation_ids(
            &variations_header_any_context,
            &mut ids_any_context,
            &mut trigger_ids_any_context
        ));

        assert_eq!(3, ids_first_party.len());
        assert!(ids_first_party.contains(&11));
        assert!(ids_first_party.contains(&22));
        assert!(ids_any_context.contains(&55));
        assert_eq!(2, trigger_ids_first_party.len());
        assert!(trigger_ids_first_party.contains(&33));
        assert!(trigger_ids_first_party.contains(&44));

        // IDs associated with FIRST_PARTY ID CollectionKeys should be excluded
        // from the variations header that may be sent in third-party contexts.
        assert_eq!(2, ids_any_context.len());
        assert!(ids_any_context.contains(&11));
        // Note '22' is omitted.
        assert!(ids_any_context.contains(&55));
        assert_eq!(1, trigger_ids_any_context.len());
        assert!(trigger_ids_any_context.contains(&33));
        // Note '44' is omitted.
    }
}

#[test]
fn get_google_app_variations_string() {
    let _teardown = TearDownGuard;
    let list = Rc::new(FakeFieldTrialList::default());

    // No GOOGLE_WEB_PROPERTIES(_X) ids should be included.
    create_trial_and_associate_id(
        &list,
        "t1",
        "g1",
        IdCollectionKey::GoogleWebPropertiesTriggerAnyContext,
        121,
        TimeWindow::default(),
    );
    create_trial_and_associate_id(
        &list,
        "t2",
        "g2",
        IdCollectionKey::GoogleWebPropertiesTriggerFirstParty,
        122,
        TimeWindow::default(),
    );
    create_trial_and_associate_id(
        &list,
        "t3",
        "g3",
        IdCollectionKey::GoogleWebPropertiesAnyContext,
        123,
        TimeWindow::default(),
    );
    create_trial_and_associate_id(
        &list,
        "t4",
        "g4",
        IdCollectionKey::GoogleWebPropertiesFirstParty,
        124,
        TimeWindow::default(),
    );
    create_trial_and_associate_id(
        &list,
        "t5",
        "g5",
        IdCollectionKey::GoogleWebPropertiesSignedIn,
        125,
        TimeWindow::default(),
    );

    // GOOGLE_APP ids should be included.
    create_trial_and_associate_id(
        &list,
        "t6",
        "g6",
        IdCollectionKey::GoogleApp,
        126,
        TimeWindow::default(),
    );

    let scoped_provider = ScopedVariationsIdsProvider::new(Mode::UseSignedInState, &list);
    let provider = scoped_provider.provider();

    provider.force_variation_ids_for_testing(&strings(&["100", "200"]), "");
    assert_eq!(" 126 ", provider.get_google_app_variations_string());
}

#[test]
fn get_variations_string() {
    let _teardown = TearDownGuard;
    let list = Rc::new(FakeFieldTrialList::default());

    // Trigger ids shouldn't be included.
    create_trial_and_associate_id(
        &list,
        "t1",
        "g1",
        IdCollectionKey::GoogleWebPropertiesTriggerAnyContext,
        121,
        TimeWindow::default(),
    );
    create_trial_and_associate_id(
        &list,
        "t2",
        "g2",
        IdCollectionKey::GoogleWebPropertiesTriggerFirstParty,
        122,
        TimeWindow::default(),
    );

    // These ids should be included.
    create_trial_and_associate_id(
        &list,
        "t3",
        "g3",
        IdCollectionKey::GoogleWebPropertiesAnyContext,
        123,
        TimeWindow::default(),
    );
    create_trial_and_associate_id(
        &list,
        "t4",
        "g4",
        IdCollectionKey::GoogleWebPropertiesFirstParty,
        124,
        TimeWindow::default(),
    );

    // Signed-in ids shouldn't be included.
    create_trial_and_associate_id(
        &list,
        "t5",
        "g5",
        IdCollectionKey::GoogleWebPropertiesSignedIn,
        125,
        TimeWindow::default(),
    );

    // GOOGLE_APP ids shouldn't be included.
    create_trial_and_associate_id(
        &list,
        "t6",
        "g6",
        IdCollectionKey::GoogleApp,
        126,
        TimeWindow::default(),
    );

    let scoped_provider = ScopedVariationsIdsProvider::new(Mode::UseSignedInState, &list);
    let provider = scoped_provider.provider();

    provider.force_variation_ids_for_testing(&strings(&["100", "200"]), "");
    assert_eq!(" 100 123 124 200 ", provider.get_variations_string());
}

#[test]
fn get_variations_vector() {
    let _teardown = TearDownGuard;
    let list = Rc::new(FakeFieldTrialList::default());
    create_trial_and_associate_id(
        &list,
        "t1",
        "g1",
        IdCollectionKey::GoogleWebPropertiesAnyContext,
        121,
        TimeWindow::default(),
    );
    create_trial_and_associate_id(
        &list,
        "t3",
        "g3",
        IdCollectionKey::GoogleWebPropertiesFirstParty,
        122,
        TimeWindow::default(),
    );
    create_trial_and_associate_id(
        &list,
        "t4",
        "g4",
        IdCollectionKey::GoogleWebPropertiesTriggerAnyContext,
        123,
        TimeWindow::default(),
    );
    create_trial_and_associate_id(
        &list,
        "t5",
        "g5",
        IdCollectionKey::GoogleWebPropertiesTriggerFirstParty,
        124,
        TimeWindow::default(),
    );
    create_trial_and_associate_id(
        &list,
        "t6",
        "g6",
        IdCollectionKey::GoogleWebPropertiesSignedIn,
        125,
        TimeWindow::default(),
    );
    create_trial_and_associate_id(
        &list,
        "t7",
        "g7",
        IdCollectionKey::GoogleApp,
        126,
        TimeWindow::default(),
    );

    // Note that the order of the IDs is deterministic, so we can assert on the
    // exact contents of the vector.
    let scoped_provider = ScopedVariationsIdsProvider::new(Mode::UseSignedInState, &list);
    let provider = scoped_provider.provider();

    provider.force_variation_ids_for_testing(&strings(&["100", "200", "t101"]), "");

    // Test Non-Trigger IDS, separately and together.
    assert_eq!(
        vec![100, 121, 200],
        provider.get_variations_vector(keys(&[IdCollectionKey::GoogleWebPropertiesAnyContext]))
    );
    assert_eq!(
        vec![122],
        provider.get_variations_vector(keys(&[IdCollectionKey::GoogleWebPropertiesFirstParty]))
    );
    assert_eq!(
        vec![100, 121, 122, 200],
        provider.get_variations_vector(keys(&[
            IdCollectionKey::GoogleWebPropertiesAnyContext,
            IdCollectionKey::GoogleWebPropertiesFirstParty,
        ]))
    );

    // Test Trigger IDS, separately and together.
    assert_eq!(
        vec![101, 123],
        provider.get_variations_vector(keys(&[
            IdCollectionKey::GoogleWebPropertiesTriggerAnyContext
        ]))
    );
    assert_eq!(
        vec![124],
        provider.get_variations_vector(keys(&[
            IdCollectionKey::GoogleWebPropertiesTriggerFirstParty
        ]))
    );
    assert_eq!(
        vec![101, 123, 124],
        provider.get_variations_vector(keys(&[
            IdCollectionKey::GoogleWebPropertiesTriggerAnyContext,
            IdCollectionKey::GoogleWebPropertiesTriggerFirstParty,
        ]))
    );

    // Test Signed-in IDS, GOOGLE_APP IDs, separately.
    assert_eq!(
        vec![125],
        provider.get_variations_vector(keys(&[IdCollectionKey::GoogleWebPropertiesSignedIn]))
    );
    assert_eq!(
        vec![126],
        provider.get_variations_vector(keys(&[IdCollectionKey::GoogleApp]))
    );

    // Test getting everything all at once.
    assert_eq!(
        vec![100, 101, 121, 122, 123, 124, 125, 126, 200],
        provider.get_variations_vector(keys(&[
            IdCollectionKey::GoogleWebPropertiesAnyContext,
            IdCollectionKey::GoogleWebPropertiesFirstParty,
            IdCollectionKey::GoogleWebPropertiesTriggerAnyContext,
            IdCollectionKey::GoogleWebPropertiesTriggerFirstParty,
            IdCollectionKey::GoogleWebPropertiesSignedIn,
            IdCollectionKey::GoogleApp,
        ]))
    );
}

#[test]
fn get_timeboxed_variations_vector() {
    let _teardown = TearDownGuard;
    let list = Rc::new(FakeFieldTrialList::default());
    let day_0 = time_now();
    let day_1 = day_0 + TimeDelta::from_days(1);
    let day_2 = day_0 + TimeDelta::from_days(2);
    let day_3 = day_0 + TimeDelta::from_days(3);
    let day_4 = day_0 + TimeDelta::from_days(4);
    let day_5 = day_0 + TimeDelta::from_days(5);
    let day_6 = day_0 + TimeDelta::from_days(6);

    create_trial_and_associate_id(
        &list,
        "Day_0_to_4",
        "g1",
        IdCollectionKey::GoogleWebPropertiesAnyContext,
        333,
        TimeWindow::new(day_0, day_4),
    );
    create_trial_and_associate_id(
        &list,
        "Day_2_to_5",
        "g2",
        IdCollectionKey::GoogleWebPropertiesFirstParty,
        444,
        TimeWindow::new(day_2, day_5),
    );
    let trial = create_inactive_trial_and_associate_id(
        &list,
        "Day_3_to_6",
        "g3",
        IdCollectionKey::GoogleWebPropertiesTriggerAnyContext,
        555,
        TimeWindow::new(day_3, day_6),
    );

    let scoped_provider = ScopedVariationsIdsProvider::new(Mode::UseSignedInState, &list);
    let provider = scoped_provider.provider();

    provider.force_variation_ids_for_testing(&strings(&["100", "200", "t101"]), "");

    // Day 1: The Day 0 and forced variations ids are active.
    // Note that the order of the IDs is deterministic, so we can assert on the
    // exact contents of the vector.
    scoped_provider.set_time_for_testing(day_1);
    assert_eq!(
        vec![100, 200, 333],
        provider.get_variations_vector(keys(&[IdCollectionKey::GoogleWebPropertiesAnyContext]))
    );
    assert_eq!(
        Vec::<VariationID>::new(),
        provider.get_variations_vector(keys(&[IdCollectionKey::GoogleWebPropertiesFirstParty]))
    );
    assert_eq!(
        vec![101],
        provider.get_variations_vector(keys(&[
            IdCollectionKey::GoogleWebPropertiesTriggerAnyContext
        ]))
    );
    assert_eq!(
        Vec::<VariationID>::new(),
        provider.get_variations_vector(keys(&[
            IdCollectionKey::GoogleWebPropertiesTriggerFirstParty
        ]))
    );

    // Day 2: The Day 2 study enters its time box, 444 is added to the
    // first-party context. The Day 0 study is still active, so it's not removed.
    scoped_provider.set_time_for_testing(day_2 + TimeDelta::from_hours(1));
    assert_eq!(
        vec![100, 200, 333],
        provider.get_variations_vector(keys(&[IdCollectionKey::GoogleWebPropertiesAnyContext]))
    );
    assert_eq!(
        vec![444],
        provider.get_variations_vector(keys(&[IdCollectionKey::GoogleWebPropertiesFirstParty]))
    );
    assert_eq!(
        vec![101],
        provider.get_variations_vector(keys(&[
            IdCollectionKey::GoogleWebPropertiesTriggerAnyContext
        ]))
    );
    assert_eq!(
        Vec::<VariationID>::new(),
        provider.get_variations_vector(keys(&[
            IdCollectionKey::GoogleWebPropertiesTriggerFirstParty
        ]))
    );

    // Day 3: We still haven't activated the Day 3 study, so nothing changes even
    // though the time is inside the time box.
    scoped_provider.set_time_for_testing(day_3 + TimeDelta::from_hours(1));
    assert_eq!(
        vec![100, 200, 333],
        provider.get_variations_vector(keys(&[IdCollectionKey::GoogleWebPropertiesAnyContext]))
    );
    assert_eq!(
        vec![444],
        provider.get_variations_vector(keys(&[IdCollectionKey::GoogleWebPropertiesFirstParty]))
    );
    assert_eq!(
        vec![101],
        provider.get_variations_vector(keys(&[
            IdCollectionKey::GoogleWebPropertiesTriggerAnyContext
        ]))
    );
    assert_eq!(
        Vec::<VariationID>::new(),
        provider.get_variations_vector(keys(&[
            IdCollectionKey::GoogleWebPropertiesTriggerFirstParty
        ]))
    );

    // If we activate the Day 3 study, 555 should be added to the trigger-any
    // context. The rest remains the same.
    trial.activate();
    assert_eq!(
        vec![100, 200, 333],
        provider.get_variations_vector(keys(&[IdCollectionKey::GoogleWebPropertiesAnyContext]))
    );
    assert_eq!(
        vec![444],
        provider.get_variations_vector(keys(&[IdCollectionKey::GoogleWebPropertiesFirstParty]))
    );
    assert_eq!(
        vec![101, 555],
        provider.get_variations_vector(keys(&[
            IdCollectionKey::GoogleWebPropertiesTriggerAnyContext
        ]))
    );
    assert_eq!(
        Vec::<VariationID>::new(),
        provider.get_variations_vector(keys(&[
            IdCollectionKey::GoogleWebPropertiesTriggerFirstParty
        ]))
    );

    // Day 4: The Day 0 study exits its time box, so it's removed from the any
    // context. The rest remains the same.
    scoped_provider.set_time_for_testing(day_4 + TimeDelta::from_hours(1));
    assert_eq!(
        vec![100, 200],
        provider.get_variations_vector(keys(&[IdCollectionKey::GoogleWebPropertiesAnyContext]))
    );
    assert_eq!(
        vec![444],
        provider.get_variations_vector(keys(&[IdCollectionKey::GoogleWebPropertiesFirstParty]))
    );
    assert_eq!(
        vec![101, 555],
        provider.get_variations_vector(keys(&[
            IdCollectionKey::GoogleWebPropertiesTriggerAnyContext
        ]))
    );
    assert_eq!(
        Vec::<VariationID>::new(),
        provider.get_variations_vector(keys(&[
            IdCollectionKey::GoogleWebPropertiesTriggerFirstParty
        ]))
    );
}

#[test]
fn get_variations_vector_for_web_properties_keys() {
    let _teardown = TearDownGuard;
    let list = Rc::new(FakeFieldTrialList::default());
    create_trial_and_associate_id(
        &list,
        "t1",
        "g1",
        IdCollectionKey::GoogleWebPropertiesAnyContext,
        121,
        TimeWindow::default(),
    );
    create_trial_and_associate_id(
        &list,
        "t2",
        "g2",
        IdCollectionKey::GoogleWebPropertiesFirstParty,
        122,
        TimeWindow::default(),
    );
    create_trial_and_associate_id(
        &list,
        "t3",
        "g3",
        IdCollectionKey::GoogleWebPropertiesTriggerAnyContext,
        123,
        TimeWindow::default(),
    );
    create_trial_and_associate_id(
        &list,
        "t4",
        "g4",
        IdCollectionKey::GoogleWebPropertiesTriggerFirstParty,
        124,
        TimeWindow::default(),
    );
    create_trial_and_associate_id(
        &list,
        "t5",
        "g5",
        IdCollectionKey::GoogleWebPropertiesSignedIn,
        125,
        TimeWindow::default(),
    );

    // GOOGLE_APP ids shouldn't be included.
    create_trial_and_associate_id(
        &list,
        "t6",
        "g6",
        IdCollectionKey::GoogleApp,
        126,
        TimeWindow::default(),
    );

    let scoped_provider = ScopedVariationsIdsProvider::new(Mode::UseSignedInState, &list);
    let provider = scoped_provider.provider();

    provider.force_variation_ids_for_testing(&strings(&["100", "t101"]), "");
    assert_eq!(
        vec![100, 101, 121, 122, 123, 124, 125],
        provider.get_variations_vector_for_web_properties_keys()
    );
}

#[derive(Default)]
struct TestVariationsIdsObserver {
    update_count: Cell<i32>,
}

impl VariationIdsObserver for TestVariationsIdsObserver {
    fn variation_ids_header_updated(&self) {
        self.update_count.set(self.update_count.get() + 1);
    }
}

#[test]
fn variation_ids_header_updated_only_notifies_when_headers_change() {
    let _teardown = TearDownGuard;
    set_optimize_variations_ipc(Some(true));
    let list = Rc::new(FakeFieldTrialList::default());
    let initial_total = histogram_total(EXPERIMENT_COUNT_HISTOGRAM);

    let scoped_provider = ScopedVariationsIdsProvider::new(Mode::UseSignedInState, &list);
    let provider = scoped_provider.provider();

    let observer = Rc::new(TestVariationsIdsObserver::default());
    let observer_dyn: Rc<dyn VariationIdsObserver> = observer.clone();
    provider.add_observer(&observer_dyn);

    let trial_with_id = create_inactive_trial_and_associate_id(
        &list,
        "TrialWithId",
        "g1",
        IdCollectionKey::GoogleWebPropertiesAnyContext,
        121,
        TimeWindow::default(),
    );
    let trial_without_id = create_field_trial(&list, "TrialWithoutId", "g1");

    // Initial empty lookup subscribes to `FieldTrialList` without firing an
    // update when all headers remain empty.
    assert!(provider.get_client_data_headers(false).is_none());
    assert_eq!(0, observer.update_count.get());
    assert_eq!(initial_total, histogram_total(EXPERIMENT_COUNT_HISTOGRAM));

    // Finalizing a field trial with an associated `VariationID` updates the
    // header (generating 4 header keys) and notifies observers once.
    trial_with_id.activate();
    assert!(provider.get_client_data_headers(false).is_some());
    assert_eq!(1, observer.update_count.get());
    assert_eq!(
        initial_total + 4,
        histogram_total(EXPERIMENT_COUNT_HISTOGRAM)
    );

    // Finalizing a field trial without an associated `VariationID` should not
    // invalidate cached headers (no new `GenerateBase64EncodedProto()` calls) or
    // notify observers.
    trial_without_id.activate();
    assert!(provider.get_client_data_headers(false).is_some());
    assert_eq!(1, observer.update_count.get());
    assert_eq!(
        initial_total + 4,
        histogram_total(EXPERIMENT_COUNT_HISTOGRAM)
    );

    // Recomputing headers when the resulting header strings are unchanged does
    // not re-notify observers.
    assert!(provider.force_disable_variation_ids("999"));
    assert!(provider.get_client_data_headers(false).is_some());
    assert_eq!(1, observer.update_count.get());
    assert_eq!(
        initial_total + 8,
        histogram_total(EXPERIMENT_COUNT_HISTOGRAM)
    );

    provider.remove_observer(&observer_dyn);
    set_optimize_variations_ipc(None);
}

#[test]
fn variation_ids_header_updated_feature_disabled() {
    let _teardown = TearDownGuard;
    set_optimize_variations_ipc(Some(false));
    let list = Rc::new(FakeFieldTrialList::default());

    let scoped_provider = ScopedVariationsIdsProvider::new(Mode::UseSignedInState, &list);
    let provider = scoped_provider.provider();

    let observer = Rc::new(TestVariationsIdsObserver::default());
    let observer_dyn: Rc<dyn VariationIdsObserver> = observer.clone();
    provider.add_observer(&observer_dyn);

    let trial_without_id = create_field_trial(&list, "TrialWithoutId", "g1");

    assert!(provider.get_client_data_headers(false).is_none());
    assert_eq!(1, observer.update_count.get());

    trial_without_id.activate();
    assert!(provider.get_client_data_headers(false).is_none());
    assert_eq!(2, observer.update_count.get());

    provider.remove_observer(&observer_dyn);
    set_optimize_variations_ipc(None);
}

#[test]
fn get_client_data_headers_feature_trial_activated_without_deadlock() {
    let _teardown = TearDownGuard;
    // The C++ test enables the feature with a field trial override. Checking
    // `IsEnabled` of the feature activates that trial, so the trial is active
    // before the headers are asked for. The feature list here enables the
    // feature directly, and the trial is activated by the test. The lock order
    // that the C++ test checks cannot deadlock on one thread.
    set_optimize_variations_ipc(Some(true));
    let list = Rc::new(FakeFieldTrialList::default());
    let trial = create_inactive_trial_and_associate_id(
        &list,
        "OptimizeVariationsIpcStudy",
        "Enabled",
        IdCollectionKey::GoogleWebPropertiesAnyContext,
        121,
        TimeWindow::default(),
    );
    trial.activate();

    let scoped_provider = ScopedVariationsIdsProvider::new(Mode::UseSignedInState, &list);
    let provider = scoped_provider.provider();

    assert!(provider.get_client_data_headers(false).is_some());
    set_optimize_variations_ipc(None);
}
