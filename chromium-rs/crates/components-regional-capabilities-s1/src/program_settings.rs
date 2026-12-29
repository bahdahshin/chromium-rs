// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/regional_capabilities/program_settings.h`, and of the
//! functions of `program_settings.cc`, which the header declares.
//!
//! The `.cc` file is not listed in this slice, but the functions it defines
//! are needed by the regional service, so they are ported here. The Linux and
//! ChromeOS builds are the target: the Taiyaki program is only for iOS and
//! Android, and the Taiyaki settings are not built.

use std::sync::LazyLock;

use chromium_base::feature::FeatureList;
use components_prefs_s1::country_codes::CountryId;

use crate::switches::WAFFLE_RESTRICT_TO_ASSOCIATED_COUNTRIES;

/// The program. The values are persisted to prefs, so they must not be
/// renumbered and no value may be reused.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum Program {
    Default = 1,
    Taiyaki = 2,
    Waffle = 3,
    Scone = 4,
}

impl Program {
    /// `kMin`.
    pub const MIN: Program = Program::Default;
    /// `kMax`.
    pub const MAX: Program = Program::Scone;

    /// All the programs, in order.
    pub const ALL: [Program; 4] = [
        Program::Default,
        Program::Taiyaki,
        Program::Waffle,
        Program::Scone,
    ];
}

/// `base::EnumSet<Program, kMin, kMax>`: a set of programs, as a bit set.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ProgramSet(u32);

impl ProgramSet {
    /// The empty set.
    pub fn new() -> Self {
        Self(0)
    }

    fn bit(program: Program) -> u32 {
        1 << (program as i32 - Program::MIN as i32)
    }

    /// Adds `program`.
    pub fn insert(&mut self, program: Program) {
        self.0 |= Self::bit(program);
    }

    /// Removes `program`.
    pub fn remove(&mut self, program: Program) {
        self.0 &= !Self::bit(program);
    }

    /// Returns true if `program` is in the set.
    pub fn contains(&self, program: Program) -> bool {
        self.0 & Self::bit(program) != 0
    }

    /// Returns true if the set has no program.
    pub fn is_empty(&self) -> bool {
        self.0 == 0
    }

    /// Returns the number of programs in the set.
    pub fn len(&self) -> usize {
        self.0.count_ones() as usize
    }

    /// Returns the programs in the set, in order.
    pub fn iter(&self) -> impl Iterator<Item = Program> + '_ {
        Program::ALL
            .into_iter()
            .filter(|&program| self.contains(program))
    }
}

/// Describes how search engines should be listed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SearchEngineListType {
    /// The top N (`kTopSearchEnginesThreshold` at most) engines of the current
    /// country's list should be used, in the order specified by the regional
    /// settings.
    TopN,
    /// The list of search engines should be fully shuffled.
    Shuffled,
}

/// Describes how the program affects the search engine choice screen
/// eligibility logic.
///
/// The order of the fields is important, and reflects the priority order in
/// which eligibility checks are performed and their relative precedence.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ChoiceScreenEligibilityConfig {
    /// Whether managed/supervised users can be eligible for the choice screen.
    pub managed_users_can_be_eligible: bool,
    /// Relates to default search engine selections associated with a
    /// non-builtin search engine service, likely entered manually by the user.
    pub should_preserve_non_prepopulated_dse: bool,
    /// Relates to the choices that were made on another device and imported
    /// through Backup & Restore.
    pub should_preserve_imported_choice: bool,
    /// Relates to default search engine selections associated with a non-Google
    /// service.
    pub should_preserve_non_google_dse: bool,
    /// When `true`, the choice screen is only shown if the current country, as
    /// indicated by variations country, is one of the associated countries. When
    /// restriction is requested, the choice screen is not presented if the
    /// current country is not available (unknown country is not considered an
    /// associated country).
    pub restrict_to_associated_countries: bool,
    /// If true, the choice screen is only eligible to be shown in FRE.
    pub restrict_surfaces_to_fre_only: bool,
    /// If true, the current default is highlighted on the choice screen.
    ///
    /// Not technically an eligibility-related attribute, but it does not make
    /// sense for non-choice screen programs.
    pub highlight_current_default: bool,
}

/// Describes how features should adjust themselves based on the program.
#[derive(Clone, Debug, PartialEq)]
pub struct ProgramSettings {
    /// Identifier for the program represented by these settings.
    pub program: Program,
    /// Countries associated with this program. They may be used to check that
    /// the profile country and sometimes the current variations country match
    /// the active program.
    pub associated_countries: &'static [CountryId],
    /// How the list of search engines to be loaded in this profile is put
    /// together.
    pub search_engine_list_type: SearchEngineListType,
    /// Whether user search engine selections made from settings (the only
    /// current non strictly choice screen choice surface) count the same way a
    /// choice from a choice screen with the same provided options would.
    pub selection_from_settings_counts_as_choice_screen_choice: bool,
    /// How the choice screen eligibility is affected by the active program.
    /// `None` means the program does not involve choice screens.
    pub choice_screen_eligibility_config: Option<ChoiceScreenEligibilityConfig>,
}

/// The EEA countries of the choice screen, `kEeaChoiceCountriesIds` in
/// `eea_countries_ids.h`.
const EEA_CHOICE_COUNTRY_CODES: [&str; 47] = [
    "AT", "AX", "BE", "BG", "BL", "CY", "CZ", "DE", "DK", "EA", "EE", "ES", "FI", "FR", "GF", "GP",
    "GR", "HR", "HU", "IC", "IE", "IS", "IT", "LI", "LT", "LU", "LV", "MF", "MQ", "MT", "NC", "NL",
    "NO", "PF", "PL", "PM", "PT", "RE", "RO", "SE", "SI", "SJ", "SK", "TF", "VA", "WF", "YT",
];

static EEA_CHOICE_COUNTRIES: LazyLock<Vec<CountryId>> = LazyLock::new(|| {
    EEA_CHOICE_COUNTRY_CODES
        .iter()
        .map(|code| CountryId::new(code))
        .collect()
});

static WAFFLE_SETTINGS: LazyLock<ProgramSettings> = LazyLock::new(|| ProgramSettings {
    program: Program::Waffle,
    associated_countries: EEA_CHOICE_COUNTRIES.as_slice(),
    search_engine_list_type: SearchEngineListType::Shuffled,
    selection_from_settings_counts_as_choice_screen_choice: true,
    choice_screen_eligibility_config: Some(ChoiceScreenEligibilityConfig {
        managed_users_can_be_eligible: true,
        should_preserve_non_prepopulated_dse: true,
        should_preserve_imported_choice: false,
        should_preserve_non_google_dse: true,
        restrict_to_associated_countries: false,
        restrict_surfaces_to_fre_only: false,
        highlight_current_default: false,
    }),
});

static WAFFLE_WITH_LOCATION_RESTRICTION_SETTINGS: LazyLock<ProgramSettings> = LazyLock::new(|| {
    let mut settings = WAFFLE_SETTINGS.clone();
    if let Some(config) = settings.choice_screen_eligibility_config.as_mut() {
        config.restrict_to_associated_countries = true;
    }
    settings
});

static DEFAULT_SETTINGS: ProgramSettings = ProgramSettings {
    program: Program::Default,
    associated_countries: &[],
    search_engine_list_type: SearchEngineListType::TopN,
    selection_from_settings_counts_as_choice_screen_choice: false,
    choice_screen_eligibility_config: None,
};

static SCONE_COUNTRY: LazyLock<Vec<CountryId>> = LazyLock::new(|| vec![CountryId::new("GB")]);

static SCONE_SETTINGS: LazyLock<ProgramSettings> = LazyLock::new(|| ProgramSettings {
    program: Program::Scone,
    associated_countries: SCONE_COUNTRY.as_slice(),
    ..DEFAULT_SETTINGS.clone()
});

/// Returns the integer representation of `program`.
pub fn serialize_program(program: Program) -> i32 {
    program as i32
}

/// Returns true if `serialized_program` represents a known program.
pub fn is_valid_serialized_program(serialized_program: i32) -> bool {
    Program::ALL
        .iter()
        .any(|&program| program as i32 == serialized_program)
}

/// Returns true if `country_id` is in the region of `program`. The default
/// program covers all countries.
pub fn is_in_program_region(program: Program, country_id: &CountryId) -> bool {
    if program == Program::Default {
        // All countries can be associated with the default program.
        return true;
    }

    get_settings_for_program(program, &FeatureList::default())
        .associated_countries
        .contains(country_id)
}

/// Returns true if this client can use `program`. On Linux and ChromeOS, only
/// the default, Waffle and Scone programs can be used. The Taiyaki check is
/// for iOS and Android form factors, and it is not in this port.
pub fn is_client_compatible_with_program(program: Program) -> bool {
    match program {
        // Taiyaki is only for iOS and Android, which are not ported.
        Program::Taiyaki => false,
        Program::Waffle | Program::Scone | Program::Default => true,
    }
}

/// Returns the settings for `program`. Whether the Waffle program is restricted
/// to its associated countries is read from `features`.
///
/// # Panics
///
/// Panics for [`Program::Taiyaki`], whose settings only exist on iOS and
/// Android (`NOTREACHED()` in C++).
pub fn get_settings_for_program(
    program: Program,
    features: &FeatureList,
) -> &'static ProgramSettings {
    match program {
        Program::Taiyaki => panic!("the Taiyaki program is only built for iOS and Android"),
        Program::Waffle => {
            if features.is_enabled(&WAFFLE_RESTRICT_TO_ASSOCIATED_COUNTRIES) {
                &WAFFLE_WITH_LOCATION_RESTRICTION_SETTINGS
            } else {
                &WAFFLE_SETTINGS
            }
        }
        Program::Scone => &SCONE_SETTINGS,
        Program::Default => &DEFAULT_SETTINGS,
    }
}
