// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/regional_capabilities/regional_capabilities_service.h`
//! and `.cc`, for the Linux and ChromeOS builds.
//!
//! The C++ class reads global state: the command line (the country and
//! program overrides), the feature list, and UMA. Here they are given to
//! [`RegionalCapabilitiesService::new`]: the overrides as
//! [`SearchEngineCountryOverride`], the features as a shared
//! [`FeatureList`], and UMA as a [`Histograms`]. The feature list is fixed
//! once the service is made.
//!
//! The async callback of [`Client::fetch_country_id`] holds a weak reference to
//! the profile prefs, so it does nothing once they are gone, as the C++
//! `WeakPtr` does.
//!
//! Not in this port, because its inputs are in files that no crate has yet:
//! the prepopulated engine lists (`TemplateURLPrepopulateData`), the choice
//! screen string IDs, and the `CountryIdHolder` and `InternalsDataHolder`
//! classes. Those functions are listed as `missing` in `PORTED.tsv`.

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::rc::{Rc, Weak};

use chromium_base::feature::FeatureList;
use chromium_base::metrics::Histograms;
use components_feature_engagement_s1::keyed_service::KeyedService;
use components_prefs_s1::country_codes::CountryId;
use components_prefs_s2::pref_service::PrefService;

use crate::metrics::{
    record_loaded_country_source, record_program_and_location_match,
    record_variations_country_matching, ActiveRegionalProgram, LoadedCountrySource,
    ProgramAndLocationMatch,
};
use crate::program_settings::{
    get_settings_for_program, is_client_compatible_with_program, is_in_program_region,
    serialize_program, ChoiceScreenEligibilityConfig, Program, ProgramSettings,
};
use crate::switches::{is_dynamic_profile_country_enabled, STRICT_ASSOCIATED_COUNTRIES_CHECK};

/// `prefs::kCountryIDAtInstall`, from `regional_capabilities_prefs.h`.
pub const PREF_COUNTRY_ID_AT_INSTALL: &str = "countryid_at_install";
/// `prefs::kCountryID`, from `regional_capabilities_prefs.h`.
pub const PREF_COUNTRY_ID: &str = "countryid";

/// The histogram of the stored countries that are not known.
const UNKNOWN_COUNTRY_ID_STORED_HISTOGRAM: &str = "Search.ChoiceDebug.UnknownCountryIdStored";

/// A country override from the command line. It is `SearchEngineCountryOverride`
/// in `regional_capabilities_utils.h`, which is not in any crate.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SearchEngineCountryOverride {
    /// A country, which is the profile country.
    Country(CountryId),
    /// A program.
    RegionalProgram(RegionalProgramOverride),
    /// A list of engines of a region.
    CountryList(SearchEngineCountryListOverride),
}

/// `RegionalProgramOverride`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RegionalProgramOverride {
    Taiyaki,
}

/// `SearchEngineCountryListOverride`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SearchEngineCountryListOverride {
    EeaAll,
    EeaDefault,
    TestOverride,
}

/// Helper that is responsible for providing the service with country data, that
/// could be coming from platform-specific or browser-layer sources.
pub trait Client {
    /// See `VariationsService::GetLatestCountry()`.
    fn get_variations_latest_country_id(&mut self) -> CountryId;

    /// Synchronously returns a country that could be used as the device country
    /// for the current run. It is used when [`Client::fetch_country_id`] does
    /// not complete synchronously.
    fn get_fallback_country_id(&mut self) -> CountryId;

    /// Fetches the country associated with the device via OS-level APIs. When
    /// and if it is obtained, runs `country_id_fetched_callback` with it.
    fn fetch_country_id(&mut self, country_id_fetched_callback: CountryIdCallback);
}

/// `RegionalCapabilitiesService::Client::CountryIdCallback`.
pub type CountryIdCallback = Box<dyn FnOnce(CountryId)>;

/// `RegionalCapabilitiesService::LocationCompatibility`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LocationCompatibility {
    Compatible,
    Incompatible,
    LocationUnknown,
}

/// Where the country that is kept in the prefs came from, read from the prefs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[repr(i32)]
enum CountryIdStoreStatus {
    ValidStaticCountryId = 0,
    InvalidStaticPref = 2,
    ValidDynamicCountryId = 3,
    InvalidDynamicPref = 4,
    NoPersistedValue = 5,
}

/// Reads the country from the preferences. As the port goes through a migration
/// across prefs, the pref that is used depends on the profile. Returns the
/// country, and the statuses of the prefs that were checked. The statuses say
/// whether a checked pref is invalid, and so may need to be cleared.
fn get_persisted_country_id_and_source(
    profile_prefs: &PrefService,
    features: &FeatureList,
) -> (CountryId, BTreeSet<CountryIdStoreStatus>) {
    // Prefer the dynamic `PREF_COUNTRY_ID` if it is available and valid,
    // otherwise fall back to the static `PREF_COUNTRY_ID_AT_INSTALL`.
    let mut sources = BTreeSet::new();

    if is_dynamic_profile_country_enabled(features) && profile_prefs.has_pref_path(PREF_COUNTRY_ID)
    {
        let persisted_dynamic_country_id =
            CountryId::deserialize(profile_prefs.get_integer(PREF_COUNTRY_ID));
        // An invalid country ID should not be stored in prefs, but it is safer
        // to check again.
        if persisted_dynamic_country_id.is_valid() {
            sources.insert(CountryIdStoreStatus::ValidDynamicCountryId);
            return (persisted_dynamic_country_id, sources);
        }

        // Clear the dynamic pref, as it is invalid.
        sources.insert(CountryIdStoreStatus::InvalidDynamicPref);
    }

    if profile_prefs.has_pref_path(PREF_COUNTRY_ID_AT_INSTALL) {
        let persisted_country_id =
            CountryId::deserialize(profile_prefs.get_integer(PREF_COUNTRY_ID_AT_INSTALL));

        // Check and report on the validity of the initially persisted value.
        if persisted_country_id.is_valid() {
            sources.insert(CountryIdStoreStatus::ValidStaticCountryId);
            return (persisted_country_id, sources);
        }

        // Clear the static pref, as it is invalid.
        sources.insert(CountryIdStoreStatus::InvalidStaticPref);
    }

    if sources.is_empty() {
        sources.insert(CountryIdStoreStatus::NoPersistedValue);
    }

    (CountryId::default(), sources)
}

/// Makes it possible to check whether [`Client::fetch_country_id`] completed
/// synchronously. The capture callback writes to this receiver while it lives.
struct ScopedCountryIdReceiver {
    received_country: Rc<RefCell<Option<CountryId>>>,
}

impl ScopedCountryIdReceiver {
    fn new() -> Self {
        Self {
            received_country: Rc::new(RefCell::new(None)),
        }
    }

    /// Returns a callback that stores the country, if the receiver is alive.
    fn get_capture_callback(&self) -> CountryIdCallback {
        let receiver: Weak<RefCell<Option<CountryId>>> = Rc::downgrade(&self.received_country);
        Box::new(move |country_id| {
            if let Some(received) = receiver.upgrade() {
                *received.borrow_mut() = Some(country_id);
            }
        })
    }

    fn received_country(&self) -> Option<CountryId> {
        *self.received_country.borrow()
    }
}

/// Returns a callback that gives the country to `callback1` and then to
/// `callback2`. Each is run only if it is set.
fn dispatch_country_id(
    callback1: Option<CountryIdCallback>,
    callback2: Option<CountryIdCallback>,
) -> CountryIdCallback {
    Box::new(move |incoming_country_id| {
        if let Some(callback1) = callback1 {
            callback1(incoming_country_id);
        }
        if let Some(callback2) = callback2 {
            callback2(incoming_country_id);
        }
    })
}

/// Selects the country and its source. If `prefer_current_country` is false (the
/// dynamic profile country feature is disabled), the order is persisted, then
/// fetched, then fallback. If it is true, the order is fetched, then persisted,
/// then fallback. Returns an invalid country if none is valid.
fn select_country_id(
    persisted_country: CountryId,
    current_country: CountryId,
    is_current_country_from_fallback: bool,
    prefer_current_country: bool,
) -> (CountryId, LoadedCountrySource) {
    if !persisted_country.is_valid() && !current_country.is_valid() {
        return (CountryId::default(), LoadedCountrySource::NoneAvailable);
    }

    // At this point either `persisted_country` or `current_country` might be
    // invalid.
    if !persisted_country.is_valid() {
        debug_assert!(current_country.is_valid());
        return (current_country, LoadedCountrySource::CurrentOnly);
    }
    if !current_country.is_valid() {
        debug_assert!(persisted_country.is_valid());
        return (persisted_country, LoadedCountrySource::PersistedOnly);
    }

    // Both are valid here.
    if persisted_country == current_country {
        return (persisted_country, LoadedCountrySource::BothMatch);
    }

    // If the dynamic profile country feature is disabled, the persisted country
    // is preferred.
    if !prefer_current_country {
        return (persisted_country, LoadedCountrySource::PersistedPreferred);
    }

    // The fetched country is preferred over the persisted one.
    if !is_current_country_from_fallback {
        return (current_country, LoadedCountrySource::CurrentPreferred);
    }

    // The persisted country is preferred over the fallback one.
    (
        persisted_country,
        LoadedCountrySource::PersistedPreferredOverFallback,
    )
}

/// Returns the program for a country, as derived from it. Pass the countries
/// of the programs that a country can derive.
fn country_id_to_program(country_id: &CountryId) -> Program {
    // Only iOS can derive the Taiyaki program directly from the country. Here
    // that is not built.
    const COUNTRY_DERIVED_PROGRAMS: [Program; 2] = [Program::Waffle, Program::Scone];

    for program in COUNTRY_DERIVED_PROGRAMS {
        if is_in_program_region(program, country_id) && is_client_compatible_with_program(program) {
            return program;
        }
    }

    Program::Default
}

/// Returns how the program matches the variations country, or `None` when the
/// check does not apply: for the default program, or with no variations country.
fn get_program_and_location_match(
    program: Program,
    profile_country: CountryId,
    variations_latest_country: CountryId,
) -> Option<ProgramAndLocationMatch> {
    if program == Program::Default || !variations_latest_country.is_valid() {
        // The check is irrelevant for the default program, or when there is no
        // variations country.
        return None;
    }

    if profile_country == variations_latest_country {
        return Some(ProgramAndLocationMatch::SameAsProfileCountry);
    }

    if is_in_program_region(program, &variations_latest_country) {
        return Some(ProgramAndLocationMatch::SameRegionAsProgram);
    }

    Some(ProgramAndLocationMatch::NoMatch)
}

/// Returns the program of an override.
///
/// # Panics
///
/// Panics if the Taiyaki program is overridden on a platform where it is not
/// compatible (`CHECK` in C++).
fn country_override_to_program(country_override: SearchEngineCountryOverride) -> Program {
    match country_override {
        SearchEngineCountryOverride::Country(country_id) => country_id_to_program(&country_id),
        SearchEngineCountryOverride::RegionalProgram(RegionalProgramOverride::Taiyaki) => {
            assert!(is_client_compatible_with_program(Program::Taiyaki));
            Program::Taiyaki
        }
        SearchEngineCountryOverride::CountryList(list_override) => match list_override {
            SearchEngineCountryListOverride::EeaAll
            | SearchEngineCountryListOverride::EeaDefault => Program::Waffle,
            SearchEngineCountryListOverride::TestOverride => Program::Default,
        },
    }
}

/// Returns the country of an override. A country list override has none.
///
/// # Panics
///
/// Panics if the program of the override has no associated country (`CHECK` in
/// C++).
fn country_override_to_country_id(
    country_override: SearchEngineCountryOverride,
    features: &FeatureList,
) -> CountryId {
    match country_override {
        SearchEngineCountryOverride::Country(country_id) => country_id,
        SearchEngineCountryOverride::RegionalProgram(program_override) => {
            let program = country_override_to_program(
                SearchEngineCountryOverride::RegionalProgram(program_override),
            );
            let settings = get_settings_for_program(program, features);
            // Programs that can be overridden this way are configured to resolve
            // to a specific country.
            assert!(!settings.associated_countries.is_empty());
            settings.associated_countries[0]
        }
        SearchEngineCountryOverride::CountryList(_) => CountryId::default(),
    }
}

/// Returns the metrics enum of a program.
fn program_to_active_regional_program(program: Program) -> ActiveRegionalProgram {
    match program {
        Program::Default => ActiveRegionalProgram::Default,
        Program::Taiyaki => ActiveRegionalProgram::Taiyaki,
        Program::Waffle => ActiveRegionalProgram::Waffle,
        Program::Scone => ActiveRegionalProgram::Scone,
    }
}

/// The country, and whether it came from the fallback.
#[derive(Clone, Copy, Debug)]
struct GetCountryIdResult {
    country_id: CountryId,
    is_country_from_fallback: bool,
}

/// Fetches the device country with [`Client::fetch_country_id`]. When it
/// completes, the country is also given to `callback`. If the fetched country is
/// invalid, the fallback country is used.
fn get_country_id_from_client(
    client: &mut dyn Client,
    callback: Option<CountryIdCallback>,
) -> GetCountryIdResult {
    let country_id_receiver = ScopedCountryIdReceiver::new();

    client.fetch_country_id(dispatch_country_id(
        Some(country_id_receiver.get_capture_callback()),
        callback,
    ));

    let current_country = country_id_receiver.received_country().unwrap_or_default();
    if current_country.is_valid() {
        return GetCountryIdResult {
            country_id: current_country,
            is_country_from_fallback: false,
        };
    }
    // The fetch failed or did not complete synchronously. Use the fallback
    // value. If the fetch completes later, the persisted country is picked up
    // at the next startup.
    GetCountryIdResult {
        country_id: client.get_fallback_country_id(),
        is_country_from_fallback: true,
    }
}

/// Stores `country_id` in the prefs, if it is valid. The dynamic pref is set
/// when the dynamic profile country feature is enabled. The static pref is set
/// only if it is not set yet.
fn try_set_persisted_country_id(
    profile_prefs: &PrefService,
    features: &FeatureList,
    country_id: CountryId,
) {
    if !country_id.is_valid() {
        return;
    }

    if is_dynamic_profile_country_enabled(features) {
        profile_prefs.set_integer(PREF_COUNTRY_ID, country_id.serialize());
    }

    if !profile_prefs.has_pref_path(PREF_COUNTRY_ID_AT_INSTALL) {
        // Deliberately do not override the current value if it has already been
        // set. If it is invalid when it is used as a fallback, it is cleared
        // then, and it is updated the next time the country is persisted.
        profile_prefs.set_integer(PREF_COUNTRY_ID_AT_INSTALL, country_id.serialize());
    }
}

/// Returns true if the country that `client` reports is in a region where a
/// search engine choice screen can be shown. It does not take the cached data
/// into account. This is for clients of system profiles, where the service is
/// not available. Most clients should use
/// [`RegionalCapabilitiesService::is_in_current_search_engine_choice_screen_region`].
pub fn is_in_any_search_engine_choice_screen_region_for_client(
    client: &mut dyn Client,
    features: &FeatureList,
) -> bool {
    let country_id_result = get_country_id_from_client(client, None);
    get_settings_for_program(
        country_id_to_program(&country_id_result.country_id),
        features,
    )
    .choice_screen_eligibility_config
    .is_some()
}

/// Returns true if `tested_country_id` is in a region where a search engine
/// choice screen can be shown, for any program.
pub fn is_in_any_search_engine_choice_screen_region(
    tested_country_id: &CountryId,
    features: &FeatureList,
) -> bool {
    get_settings_for_program(country_id_to_program(tested_country_id), features)
        .choice_screen_eligibility_config
        .is_some()
}

/// Returns the program that would be active for `country_id`, if it were derived
/// from it.
pub fn country_id_to_program_for_testing(country_id: &CountryId) -> Program {
    country_id_to_program(country_id)
}

/// Service for managing the state related to the search engine choice, mostly
/// for the country information.
///
/// The countries are: the variations country (from the variations service, in
/// the "latest" form that changes once per run), the device country (from the OS
/// APIs), and the profile country (persisted to the profile prefs, which the
/// service uses to compute the capabilities).
pub struct RegionalCapabilitiesService {
    profile_prefs: Rc<PrefService>,
    client: Box<dyn Client>,
    features: Rc<FeatureList>,
    histograms: Histograms,
    country_override: Option<SearchEngineCountryOverride>,
    /// The lifetime of the service, as the `WeakPtr` of the C++ service. The
    /// callbacks that the client keeps hold a `Weak` to it, so they do nothing
    /// once the service is dropped.
    lifetime: Rc<()>,

    // -- Regional scope cache --
    // Used to make sure the values of the getters do not change at runtime.
    country_id_cache: Option<CountryId>,
    program_settings_cache: Option<ProgramSettings>,
    // The program that would be active if the current country was preferred
    // over the persisted one. Used for metrics only.
    dynamic_country_program_cache: Option<Program>,
}

impl RegionalCapabilitiesService {
    /// Makes the service. `country_override` is the country or program override
    /// from the command line, if any.
    pub fn new(
        profile_prefs: Rc<PrefService>,
        client: Box<dyn Client>,
        features: Rc<FeatureList>,
        histograms: Histograms,
        country_override: Option<SearchEngineCountryOverride>,
    ) -> Self {
        Self {
            profile_prefs,
            client,
            features,
            histograms,
            country_override,
            lifetime: Rc::new(()),
            country_id_cache: None,
            program_settings_cache: None,
            dynamic_country_program_cache: None,
        }
    }

    fn has_search_engine_country_list_override(&self) -> bool {
        matches!(
            self.country_override,
            Some(SearchEngineCountryOverride::CountryList(_))
        )
    }

    /// Returns whether the profile is associated with a region in which a search
    /// engine split migration is active.
    pub fn is_search_engine_split_region(&mut self) -> bool {
        self.get_country_id_internal() == CountryId::new("JP")
    }

    /// Returns whether the profile is associated with a region in which a search
    /// engine choice screen can be shown.
    pub fn is_in_search_engine_choice_screen_region(&mut self) -> bool {
        self.get_choice_screen_eligibility_config().is_some()
    }

    /// Returns true if `tested_country_id` is associated with the region of the
    /// active program, and that is a region in which a choice screen can be
    /// shown.
    pub fn is_in_current_search_engine_choice_screen_region(
        &mut self,
        tested_country_id: &CountryId,
    ) -> bool {
        self.is_in_search_engine_choice_screen_region()
            && self
                .get_active_program_settings()
                .associated_countries
                .contains(tested_country_id)
    }

    /// Returns how the choice screen eligibility is checked against the current
    /// location. `Compatible` when the check against the country association is
    /// not required, or when the current location is compatible with the regional
    /// scope.
    ///
    /// # Panics
    ///
    /// Panics if the active program has no choice screen config (`CHECK` in C++).
    pub fn is_choice_screen_compatible_with_current_location(&mut self) -> LocationCompatibility {
        assert!(
            self.get_choice_screen_eligibility_config().is_some(),
            "No choice screen config is present so it won't be shown. Checking the \
             compatibility with the current location in this context is irrelevant."
        );
        if !self
            .get_choice_screen_eligibility_config()
            .is_some_and(|config| config.restrict_to_associated_countries)
        {
            return LocationCompatibility::Compatible;
        }

        if matches!(
            self.country_override,
            Some(SearchEngineCountryOverride::CountryList(_))
                | Some(SearchEngineCountryOverride::RegionalProgram(_))
        ) {
            // When overriding the list or the program directly, the region checks
            // are skipped. This is a testing situation where the current country is
            // overridden too, so the checks are not relevant.
            return LocationCompatibility::Compatible;
        }

        let variations_latest_country = self.client.get_variations_latest_country_id();
        if !variations_latest_country.is_valid() {
            // Do not decide here whether the location is compatible. The caller
            // decides based on its context.
            return LocationCompatibility::LocationUnknown;
        }

        if !self
            .get_active_program_settings()
            .associated_countries
            .contains(&self.client.get_variations_latest_country_id())
        {
            return LocationCompatibility::Incompatible;
        }

        if self.features.is_enabled(&STRICT_ASSOCIATED_COUNTRIES_CHECK)
            && self.get_country_id_internal() != self.client.get_variations_latest_country_id()
        {
            return LocationCompatibility::Incompatible;
        }

        LocationCompatibility::Compatible
    }

    /// Returns whether display state metrics can be recorded. The display state
    /// country is passed by the caller, as it may be used to check the
    /// compatibility of display states cached from previous sessions.
    pub fn can_record_display_state_for_country(
        &mut self,
        display_state_country_id: &CountryId,
    ) -> bool {
        if !self
            .get_active_program_settings()
            .associated_countries
            .contains(display_state_country_id)
        {
            // Choice screen completions happen in the context of a given regional
            // program. The active program can change across sessions, and the
            // metrics upload is tagged with the active program. So the histograms
            // are not recorded when they would be filed under the wrong program.
            // This only matters when a display state cached from a previous session
            // is uploaded, as the program cannot change during a session.
            return false;
        }

        if *display_state_country_id != self.client.get_variations_latest_country_id() {
            // The display state can be a proxy for a specific profile country. It
            // is only recorded if it would not add location information beyond
            // what the metrics session already has (its country is the variations
            // latest country).
            return false;
        }

        true
    }

    /// Returns whether the search engine choices made from the settings count as
    /// choice screen choices for the active program.
    pub fn should_record_search_engine_choices_made_from_settings(&mut self) -> bool {
        self.get_active_program_settings()
            .selection_from_settings_counts_as_choice_screen_choice
    }

    /// Returns the choice screen eligibility config of the active program, if it
    /// has one. `None` means the program does not involve choice screens.
    pub fn get_choice_screen_eligibility_config(
        &mut self,
    ) -> Option<ChoiceScreenEligibilityConfig> {
        self.get_active_program_settings()
            .choice_screen_eligibility_config
    }

    /// Returns whether the "Linked Google Services" setting may be shown in the
    /// Sync and account personalization settings for the active program. Whether
    /// the setting is shown also depends on the account being signed in and on
    /// platform conditions.
    pub fn may_show_linked_google_services_setting(&mut self) -> bool {
        self.get_active_program_settings().program == Program::Waffle
    }

    /// Returns whether the profile country is an EEA member.
    ///
    /// DEPRECATED: prefer the getters that describe the program.
    pub fn is_in_eea_country(&mut self) -> bool {
        // The feature behaviour was based on the current country. Here the
        // program is checked directly, as command line overrides may set a
        // program with a separate country list override.
        self.get_active_program_settings().program == Program::Waffle
    }

    /// Returns the metrics enum of the active regional program. For logging
    /// only.
    pub fn get_active_program_for_metrics(&mut self) -> ActiveRegionalProgram {
        program_to_active_regional_program(self.get_active_program_settings().program)
    }

    /// Returns the metrics enum of the regional program that would be active if
    /// the current profile country was used, rather than the one persisted at
    /// profile creation. That is what [`Self::get_active_program_for_metrics`]
    /// would return if the dynamic profile country feature was enabled. For
    /// logging only.
    pub fn get_dynamic_country_program_for_metrics(&mut self) -> ActiveRegionalProgram {
        if self.country_override.is_some() {
            // Overrides apply regardless of the profile country.
            return self.get_active_program_for_metrics();
        }

        self.ensure_regional_scope_cache_initialized();
        program_to_active_regional_program(
            self.dynamic_country_program_cache
                .unwrap_or(Program::Default),
        )
    }

    /// Returns an integer that represents the active program. It is stored as a
    /// number, so it is opaque to the caller.
    pub fn get_serialized_active_program(&mut self) -> i32 {
        serialize_program(self.get_active_program_settings().program)
    }

    /// Clears the caches, so that the countries can be changed several times in
    /// tests.
    pub fn clear_cache_for_testing(&mut self) {
        self.country_id_cache = None;
        self.program_settings_cache = None;
        self.dynamic_country_program_cache = None;
    }

    /// Sets the country and the program settings in tests. The program settings
    /// are then not derived from the command line or the variations.
    ///
    /// Overriding the program settings prevents the command line country
    /// override, and the reverse. This is checked with an assert.
    ///
    /// # Panics
    ///
    /// Panics if a country or program override is set on the command line.
    pub fn set_cache_for_testing(
        &mut self,
        country_id: CountryId,
        program_settings: ProgramSettings,
    ) {
        assert!(
            self.country_override.is_none(),
            "Override either country or program settings, not both."
        );
        self.clear_cache_for_testing();
        let program = program_settings.program;
        self.country_id_cache = Some(country_id);
        self.program_settings_cache = Some(program_settings);
        self.dynamic_country_program_cache = Some(program);
    }

    /// Like [`Self::set_cache_for_testing`], with the country derived from the
    /// associated countries of `program_settings`. If there is none, the invalid
    /// country is used.
    pub fn set_cache_for_testing_from_settings(&mut self, program_settings: ProgramSettings) {
        let country_id = program_settings
            .associated_countries
            .first()
            .copied()
            .unwrap_or_default();
        self.set_cache_for_testing(country_id, program_settings);
    }

    /// Returns the program settings of the active program, for testing.
    pub fn get_active_program_settings_for_testing(&mut self) -> ProgramSettings {
        self.get_active_program_settings()
    }

    /// Returns the client.
    pub fn get_client_for_testing(&mut self) -> &mut dyn Client {
        self.client.as_mut()
    }

    /// Returns how the features should adjust themselves, based on the active
    /// country or program.
    fn get_active_program_settings(&mut self) -> ProgramSettings {
        if let Some(country_override) = self.country_override {
            return get_settings_for_program(
                country_override_to_program(country_override),
                &self.features,
            )
            .clone();
        }

        self.ensure_regional_scope_cache_initialized();
        // The cache is set by the call above, so the fallback is not used.
        self.program_settings_cache
            .clone()
            .unwrap_or_else(|| get_settings_for_program(Program::Default, &self.features).clone())
    }

    /// Returns the country ID used in the regional checks. It is overridden by the
    /// command line country override.
    fn get_country_id_internal(&mut self) -> CountryId {
        if let Some(country_override) = self.country_override {
            return country_override_to_country_id(country_override, &self.features);
        }

        self.ensure_regional_scope_cache_initialized();
        self.country_id_cache.unwrap_or_default()
    }

    fn ensure_regional_scope_cache_initialized(&mut self) {
        // The cache initialization and the logging of it must not run when the
        // override flags are set.
        assert!(!self.has_search_engine_country_list_override());

        // The regional scope cache is made of these three values, which must be
        // present together.
        assert_eq!(
            self.country_id_cache.is_some(),
            self.program_settings_cache.is_some()
        );
        assert_eq!(
            self.country_id_cache.is_some(),
            self.dynamic_country_program_cache.is_some()
        );
        if self.country_id_cache.is_some() && self.program_settings_cache.is_some() {
            return;
        }

        let (persisted_country_id, sources) =
            get_persisted_country_id_and_source(&self.profile_prefs, &self.features);
        for source in &sources {
            self.histograms.record(
                UNKNOWN_COUNTRY_ID_STORED_HISTOGRAM,
                i64::from(*source as i32),
            );
            if *source == CountryIdStoreStatus::InvalidStaticPref {
                self.profile_prefs.clear_pref(PREF_COUNTRY_ID_AT_INSTALL);
            } else if *source == CountryIdStoreStatus::InvalidDynamicPref {
                self.profile_prefs.clear_pref(PREF_COUNTRY_ID);
            }
        }

        // As the C++ `WeakPtr<RegionalCapabilitiesService>`: once the service is
        // dropped, the country that arrives late is not stored.
        let service_alive = Rc::downgrade(&self.lifetime);
        let prefs = Rc::downgrade(&self.profile_prefs);
        let features = Rc::clone(&self.features);
        let try_set_callback: CountryIdCallback = Box::new(move |country_id| {
            if service_alive.upgrade().is_none() {
                return;
            }
            if let Some(prefs) = prefs.upgrade() {
                try_set_persisted_country_id(&prefs, &features, country_id);
            }
        });
        let country_id_result =
            get_country_id_from_client(self.client.as_mut(), Some(try_set_callback));

        record_variations_country_matching(
            &self.histograms,
            &self.client.get_variations_latest_country_id(),
            &persisted_country_id,
            &country_id_result.country_id,
            country_id_result.is_country_from_fallback,
        );

        let (selected_country, selected_source) = select_country_id(
            persisted_country_id,
            country_id_result.country_id,
            country_id_result.is_country_from_fallback,
            is_dynamic_profile_country_enabled(&self.features),
        );

        self.country_id_cache = Some(selected_country);

        let program = country_id_to_program(&selected_country);

        if is_dynamic_profile_country_enabled(&self.features) {
            self.dynamic_country_program_cache = Some(program);
        } else {
            // For metrics only: the program that would be selected if the dynamic
            // profile country was enabled, that is if the current country was
            // preferred over the persisted one.
            let (dynamic_country, _) = select_country_id(
                persisted_country_id,
                country_id_result.country_id,
                country_id_result.is_country_from_fallback,
                true,
            );
            self.dynamic_country_program_cache = Some(country_id_to_program(&dynamic_country));
        }

        self.program_settings_cache =
            Some(get_settings_for_program(program, &self.features).clone());

        record_loaded_country_source(&self.histograms, selected_source);
        if let Some(program_and_location_match) = get_program_and_location_match(
            program,
            selected_country,
            self.client.get_variations_latest_country_id(),
        ) {
            record_program_and_location_match(&self.histograms, program_and_location_match);
        }
    }

    /// Returns the country that is persisted in the prefs. C++ keeps this
    /// private; it is public here so that it is used in tests.
    pub fn get_persisted_country_id(&self) -> CountryId {
        get_persisted_country_id_and_source(&self.profile_prefs, &self.features).0
    }
}

impl KeyedService for RegionalCapabilitiesService {}
