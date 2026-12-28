// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/omnibox/common/omnibox_feature_configs.{h,cc}`.
//!
//! Feature parameters are not cached by Finch, and reading them hundreds of
//! times per omnibox input costs too much. A config reads its feature and
//! parameters once per thread, and [`Config::get`] returns the cached value.
//!
//! The C++ `DECLARE_FEATURE(kX)` members of a config are `const` items of this
//! module, under the same name without the `k`, in SCREAMING_SNAKE_CASE. The
//! C++ global `FeatureList` is the list of the thread, see [`crate::features`].
//!
//! The C++ `ScopedConfigForTesting<T>::Get()` returns a mutable reference. Here
//! [`ScopedConfigForTesting::update`] changes the cached value instead.

use chromium_base::strings::trim_ascii_whitespace;
use std::any::{Any, TypeId};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use chromium_base::feature::{EnumFeatureParam, Feature, FeatureList, FeatureParam, ParamValue};
use chromium_base::time::{Clock, TimeDelta};
use chromium_base::value::{Dict, Value};
use components_omnibox_s1::omnibox_features as omnibox;

use crate::clock::SystemClock;
use crate::features;

/// `enable_if(IS_DESKTOP)`: the default of a feature that is only on desktop.
const IS_DESKTOP: bool = !omnibox::IS_ANDROID && !omnibox::IS_IOS;

/// `Config<T>`: the feature parameters of `T`, read once per thread.
pub trait Config: Sized + Clone + 'static {
    /// The C++ constructor of the config: reads the feature and its parameters
    /// from `features`.
    fn from_features(features: &FeatureList) -> Self;

    /// `Get()`: the config of this thread. It is read on the first call, and
    /// kept.
    fn get() -> Rc<Self> {
        let cached = CONFIGS.with(|configs| configs.borrow().get(&TypeId::of::<Self>()).cloned());
        if let Some(config) = cached {
            if let Ok(config) = config.downcast::<Self>() {
                return config;
            }
        }
        let config = Rc::new(Self::from_features(&features::current()));
        let erased: Rc<dyn Any> = config.clone();
        CONFIGS.with(|configs| configs.borrow_mut().insert(TypeId::of::<Self>(), erased));
        config
    }
}

thread_local! {
    /// The configs of this thread, by type.
    static CONFIGS: RefCell<HashMap<TypeId, Rc<dyn Any>>> = RefCell::new(HashMap::new());
}

/// Sets the cached config of `T` on this thread.
fn store<T: Config>(config: T) {
    let erased: Rc<dyn Any> = Rc::new(config);
    CONFIGS.with(|configs| configs.borrow_mut().insert(TypeId::of::<T>(), erased));
}

/// `ScopedConfigForTesting<T>`: changes the config of `T` for a test. The
/// config that was cached before is restored when the value is dropped.
pub struct ScopedConfigForTesting<T: Config> {
    original: T,
}

impl<T: Config> ScopedConfigForTesting<T> {
    /// Saves the config of `T` as it is now.
    pub fn new() -> Self {
        Self {
            original: (*T::get()).clone(),
        }
    }

    /// `Get()`: the cached config.
    pub fn get(&self) -> Rc<T> {
        T::get()
    }

    /// Changes the cached config. This is the `Get().field = value` of the C++
    /// test.
    pub fn update(&mut self, change: impl FnOnce(&mut T)) {
        let mut config = (*T::get()).clone();
        change(&mut config);
        store(config);
    }

    /// `Reset()`: reads the config again from the features of this thread.
    pub fn reset(&mut self) {
        store(T::from_features(&features::current()));
    }
}

impl<T: Config> Default for ScopedConfigForTesting<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T: Config> Drop for ScopedConfigForTesting<T> {
    fn drop(&mut self) {
        store(self.original.clone());
    }
}

/// `param<T>`: `base::FeatureParam<T>(feature, name, default).Get()`.
fn param<T: ParamValue + Copy>(
    features: &FeatureList,
    feature: &'static Feature,
    name: &'static str,
    default: T,
) -> T {
    FeatureParam {
        feature,
        name,
        default,
    }
    .get(features)
}

/// `base::FeatureParam<std::string>(feature, name, default).Get()`.
fn string_param(
    features: &FeatureList,
    feature: &'static Feature,
    name: &'static str,
    default: &'static str,
) -> String {
    FeatureParam {
        feature,
        name,
        default,
    }
    .get_string(features)
}

/// `base::FeatureParam<bool>` with a default that the caller computes.
fn bool_param(
    features: &FeatureList,
    feature: &'static Feature,
    name: &'static str,
    default: bool,
) -> bool {
    param(features, feature, name, default)
}

/// `base::FeatureParam<int>` for a `size_t` field: the int is converted as C++
/// converts it, which is modular for a negative value.
fn size_param(
    features: &FeatureList,
    feature: &'static Feature,
    name: &'static str,
    default: i32,
) -> usize {
    param::<i32>(features, feature, name, default) as usize
}

/// `base::saturated_cast<size_t>(int)`: a negative value gives zero.
fn saturated_size(value: i32) -> usize {
    usize::try_from(value).unwrap_or(0)
}

/// `kCalcProvider`.
pub const CALC_PROVIDER: Feature = Feature {
    name: "OmniboxCalcProvider",
    enabled_by_default: IS_DESKTOP,
};

/// `kAllowAiModeMatches`.
pub const ALLOW_AI_MODE_MATCHES: Feature = Feature {
    name: "AllowAiModeMatches",
    enabled_by_default: true,
};

/// `kAiModeEligibility`.
pub const AI_MODE_ELIGIBILITY: Feature = Feature {
    name: "kAiModeEligibility",
    enabled_by_default: false,
};

/// `kContextualSuggestionsAblateOthersWhenPresent`.
pub const CONTEXTUAL_SUGGESTIONS_ABLATE_OTHERS_WHEN_PRESENT: Feature = Feature {
    name: "ContextualSuggestionsAblateOthersWhenPresent",
    enabled_by_default: true,
};

/// `kOmniboxContextualSuggestions`: the meta feature.
pub const OMNIBOX_CONTEXTUAL_SUGGESTIONS: Feature = Feature {
    name: "OmniboxContextualSuggestions",
    enabled_by_default: false,
};

/// `kStarterPackPage`.
pub const STARTER_PACK_PAGE: Feature = Feature {
    name: "StarterPackPage",
    enabled_by_default: false,
};

/// `kContextualZeroSuggestLensFulfillment`.
pub const CONTEXTUAL_ZERO_SUGGEST_LENS_FULFILLMENT: Feature = Feature {
    name: "ContextualZeroSuggestLensFulfillment",
    enabled_by_default: true,
};

/// `kContextualSearchProviderAsyncSuggestInputs`.
pub const CONTEXTUAL_SEARCH_PROVIDER_ASYNC_SUGGEST_INPUTS: Feature = Feature {
    name: "ContextualSearchProviderAsyncSuggestInputs",
    enabled_by_default: true,
};

/// `kSendContextualUrlSuggestParam`.
pub const SEND_CONTEXTUAL_URL_SUGGEST_PARAM: Feature = Feature {
    name: "SendContextualUrlSuggestParam",
    enabled_by_default: true,
};

/// `kOmniboxContextualSearchOnFocusSuggestions`.
pub const OMNIBOX_CONTEXTUAL_SEARCH_ON_FOCUS_SUGGESTIONS: Feature = Feature {
    name: "OmniboxContextualSearchOnFocusSuggestions",
    enabled_by_default: true,
};

/// `kContextualSearchBoxUsesContextualSearchProvider`.
pub const CONTEXTUAL_SEARCH_BOX_USES_CONTEXTUAL_SEARCH_PROVIDER: Feature = Feature {
    name: "ContextualSearchBoxUsesContextualSearchProvider",
    enabled_by_default: true,
};

/// `kOmniboxZeroSuggestSynchronousMatchesOnly`.
pub const OMNIBOX_ZERO_SUGGEST_SYNCHRONOUS_MATCHES_ONLY: Feature = Feature {
    name: "OmniboxZeroSuggestSynchronousMatchesOnly",
    enabled_by_default: false,
};

/// `kContextualSearchOpenLensActionUsesThumbnail`.
pub const CONTEXTUAL_SEARCH_OPEN_LENS_ACTION_USES_THUMBNAIL: Feature = Feature {
    name: "ContextualSearchOpenLensActionUsesThumbnail",
    enabled_by_default: false,
};

/// `kSendPageTitleSuggestParam`.
pub const SEND_PAGE_TITLE_SUGGEST_PARAM: Feature = Feature {
    name: "SendPageTitleSuggestParam",
    enabled_by_default: true,
};

/// `kContextualSearchAlternativeActionLabel`.
pub const CONTEXTUAL_SEARCH_ALTERNATIVE_ACTION_LABEL: Feature = Feature {
    name: "ContextualSearchAlternativeActionLabel",
    enabled_by_default: false,
};

/// `kUseApcPaywallSignal`.
pub const USE_APC_PAYWALL_SIGNAL: Feature = Feature {
    name: "UseApcPaywallSignal",
    enabled_by_default: true,
};

/// `kShowSuggestionsOnNoApc`.
pub const SHOW_SUGGESTIONS_ON_NO_APC: Feature = Feature {
    name: "ShowSuggestionsOnNoApc",
    enabled_by_default: true,
};

/// `kOpenLensActionUITweaks`.
pub const OPEN_LENS_ACTION_UI_TWEAKS: Feature = Feature {
    name: "OpenLensActionUITweaks",
    enabled_by_default: false,
};

/// `kSuggestionsFulfilledByLensSupported`.
pub const SUGGESTIONS_FULFILLED_BY_LENS_SUPPORTED: Feature = Feature {
    name: "SuggestionsFulfilledByLensSupported",
    enabled_by_default: true,
};

/// `kLoadingSuggestionsAnimation`.
pub const LOADING_SUGGESTIONS_ANIMATION: Feature = Feature {
    name: "LoadingSuggestionsAnimation",
    enabled_by_default: false,
};

/// `kEmbeddedPermissionEnabled`. A two-argument `BASE_FEATURE` takes its name
/// from the constant without the leading `k`.
pub const EMBEDDED_PERMISSION_ENABLED: Feature = Feature {
    name: "EmbeddedPermissionEnabled",
    enabled_by_default: true,
};

/// `kOmniboxToolbelt`.
pub const OMNIBOX_TOOLBELT: Feature = Feature {
    name: "OmniboxToolbelt",
    enabled_by_default: false,
};

/// `kOmniboxDedupeBySuggestTemplateBehavior`. A two-argument `BASE_FEATURE`
/// takes its name from the constant without the leading `k`.
pub const OMNIBOX_DEDUPE_BY_SUGGEST_TEMPLATE_BEHAVIOR: Feature = Feature {
    name: "OmniboxDedupeBySuggestTemplateBehavior",
    enabled_by_default: true,
};

/// `kForceAllowedToBeDefault`.
pub const FORCE_ALLOWED_TO_BE_DEFAULT: Feature = Feature {
    name: "OmniboxForceAllowedToBeDefault",
    enabled_by_default: false,
};

/// `kSearchAggregatorProvider`.
pub const SEARCH_AGGREGATOR_PROVIDER: Feature = Feature {
    name: "SearchAggregatorProvider",
    enabled_by_default: true,
};

/// `kOmniboxZpsSuggestionLimit`.
pub const OMNIBOX_ZPS_SUGGESTION_LIMIT: Feature = Feature {
    name: "OmniboxZpsSuggestionLimit",
    enabled_by_default: true,
};

/// `kOmniboxUrlSuggestionsOnFocus`.
pub const OMNIBOX_URL_SUGGESTIONS_ON_FOCUS: Feature = Feature {
    name: "OmniboxUrlSuggestionsOnFocus",
    enabled_by_default: false,
};

/// `kHappinessTrackingSurveyForOmniboxOnFocusZps`.
pub const HAPPINESS_TRACKING_SURVEY_FOR_OMNIBOX_ON_FOCUS_ZPS: Feature = Feature {
    name: "HappinessTrackingSurveyForOmniboxOnFocusZps",
    enabled_by_default: false,
};

/// `kComposeboxSuggestionLimit`.
pub const COMPOSEBOX_SUGGESTION_LIMIT: Feature = Feature {
    name: "ComposeboxSuggestionLimit",
    enabled_by_default: true,
};

/// `kUseShortSuggestPathV1`.
pub const USE_SHORT_SUGGEST_PATH_V1: Feature = Feature {
    name: "OmniboxUseShortSuggestPathV1",
    enabled_by_default: true,
};

/// `kSuggestPathClient`: the clients that use the short path.
pub const SUGGEST_PATH_CLIENT: FeatureParam<&'static str> = FeatureParam {
    feature: &USE_SHORT_SUGGEST_PATH_V1,
    name: "OmniboxSuggestPathClient",
    default: "",
};

/// `CalcProvider`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CalcProvider {
    pub enabled: bool,
    /// The base score of calc suggestions.
    pub score: i32,
    /// Number of calc suggestions to show.
    pub max_matches: usize,
    /// Number of inputs that aren't a clear calculator-y input to continue
    /// showing calc suggestions for.
    pub num_non_calc_inputs: usize,
}

impl Config for CalcProvider {
    fn from_features(features: &FeatureList) -> Self {
        Self {
            enabled: features.is_enabled(&CALC_PROVIDER),
            score: param(features, &CALC_PROVIDER, "CalcProviderScore", 900),
            max_matches: size_param(features, &CALC_PROVIDER, "CalcProviderMaxMatches", 5),
            num_non_calc_inputs: size_param(
                features,
                &CALC_PROVIDER,
                "CalcProviderNumNonCalcInputs",
                3,
            ),
        }
    }
}

/// `AiMode`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AiMode {
    /// Chromium-side guard for AI matches from the search server. Enabling
    /// this won't guarantee AI mode matches are shown; disabling it hides the
    /// server echo matches.
    pub allow_ai_mode_matches: bool,
    /// Whether navigations that match a site search count towards the site
    /// search history. See the C++ header for the rules.
    pub do_not_show_historic_aim_suggestions: bool,
    /// Whether to check for AI mode eligibility on the client side based on the
    /// user's locale.
    pub check_ai_locale_client_side: bool,
    /// If true, use the GWS side eligibility values. Otherwise, ignore the GWS
    /// side response and use the client side values.
    pub check_ai_eligibility_gws_side: bool,
}

impl Config for AiMode {
    fn from_features(features: &FeatureList) -> Self {
        Self {
            allow_ai_mode_matches: features.is_enabled(&ALLOW_AI_MODE_MATCHES),
            do_not_show_historic_aim_suggestions: bool_param(
                features,
                &ALLOW_AI_MODE_MATCHES,
                "DoNotShowHistoricAimSuggestions",
                true,
            ),
            check_ai_locale_client_side: bool_param(
                features,
                &AI_MODE_ELIGIBILITY,
                "CheckAiLocaleClientSide",
                true,
            ),
            check_ai_eligibility_gws_side: bool_param(
                features,
                &AI_MODE_ELIGIBILITY,
                "CheckAiEligibilityGWSSide",
                false,
            ),
        }
    }
}

/// `ContextualSearch`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ContextualSearch {
    /// Whether to make contextual suggestions exclusive: other kinds of zero
    /// suggest matches are removed when there are contextual search matches.
    pub contextual_suggestions_ablate_others_when_present: bool,
    /// Restricts the ablation to search suggestions only.
    pub contextual_suggestions_ablate_search_only: bool,
    /// Restricts the ablation to URL suggestions only.
    pub contextual_suggestions_ablate_url_only: bool,
    /// Whether the starter pack page scope is enabled.
    pub starter_pack_page: bool,
    /// Enables fulfilment of contextual zero-prefix suggestions by Lens.
    pub contextual_zero_suggest_lens_fulfillment: bool,
    /// Controls async request handling in `ContextualSearchProvider`.
    pub csp_async_suggest_inputs: bool,
    /// The value of the "ctxus" param on zero suggest requests. Empty when the
    /// parameter is not to be included.
    pub contextual_url_suggest_param: String,
    /// Maximum number of contextual search suggestions for zero prefix suggest.
    pub contextual_zps_limit: usize,
    /// Whether `ContextualSearchProvider` instead of `ZeroSuggestProvider`
    /// sources the contextual search box matches.
    pub csb_uses_csp: bool,
    /// Whether to omit asynchronous matches in `ZeroSuggestProvider`.
    pub zero_suggest_synchronous_matches_only: bool,
    /// Whether the Lens entrypoint action uses a thumbnail of the web contents
    /// view instead of its vector icon.
    pub open_lens_action_uses_thumbnail: bool,
    /// Whether to send the current page title in the "pageTitle" CGI param.
    pub send_page_title_suggest_param: bool,
    /// Which alternative action label to use for the Lens entrypoint action.
    pub alternative_action_label: i32,
    /// Whether the Lens entrypoint action is shown in the omnibox popup.
    pub show_open_lens_action: bool,
    /// Whether to use the APC paywall signal to show contextual suggestions.
    pub use_apc_paywall_signal: bool,
    /// Whether to show contextual suggestions when APC is not yet available.
    pub show_suggestions_on_no_apc: bool,
    /// Whether to show the Lens entrypoint action with the new UI tweaks.
    pub open_lens_action_ui_tweaks: bool,
    /// Whether contextual suggestions can be fulfilled by Lens, opening the
    /// Lens overlay in the selection state.
    pub suggestions_fulfilled_by_lens_supported: bool,
    /// Whether to enable the loading suggestions animation.
    pub enable_loading_suggestions_animation: bool,
    /// The duration of the position animation when loading suggestions.
    pub loading_suggestions_position_animation_duration: i32,
    /// The delay after the position animation begins that the opacity
    /// animation starts after.
    pub loading_suggestions_opacity_animation_delay: i32,
    /// The duration of the opacity animation when loading suggestions.
    pub loading_suggestions_opacity_animation_duration: i32,
}

impl ContextualSearch {
    /// `IsContextualSearchEnabled()`: whether the contextual search features,
    /// for example the Lens action, are enabled.
    pub fn is_contextual_search_enabled(&self) -> bool {
        self.show_open_lens_action
    }

    /// `IsEnabledWithPrefetch()`: whether prefetching supports the synchronous
    /// match production that this feature needs.
    pub fn is_enabled_with_prefetch(&self) -> bool {
        self.is_contextual_search_enabled() && self.zero_suggest_synchronous_matches_only
    }
}

impl Config for ContextualSearch {
    fn from_features(features: &FeatureList) -> Self {
        // The meta feature turns the others on or off, but only when the user
        // overrides it. Otherwise each feature is controlled separately.
        let meta_state = features
            .is_overridden(&OMNIBOX_CONTEXTUAL_SUGGESTIONS)
            .then(|| features.is_enabled(&OMNIBOX_CONTEXTUAL_SUGGESTIONS));
        let feature_enabled =
            |feature: &Feature| meta_state.unwrap_or_else(|| features.is_enabled(feature));

        let contextual_url_suggest_param = if feature_enabled(&SEND_CONTEXTUAL_URL_SUGGEST_PARAM) {
            "1".to_owned()
        } else {
            String::new()
        };
        let contextual_zps_limit =
            if feature_enabled(&OMNIBOX_CONTEXTUAL_SEARCH_ON_FOCUS_SUGGESTIONS) {
                size_param(
                    features,
                    &OMNIBOX_CONTEXTUAL_SEARCH_ON_FOCUS_SUGGESTIONS,
                    "Limit",
                    3,
                )
            } else {
                0
            };

        Self {
            contextual_suggestions_ablate_others_when_present: features
                .is_enabled(&CONTEXTUAL_SUGGESTIONS_ABLATE_OTHERS_WHEN_PRESENT),
            contextual_suggestions_ablate_search_only: bool_param(
                features,
                &CONTEXTUAL_SUGGESTIONS_ABLATE_OTHERS_WHEN_PRESENT,
                "AblateSearchOnly",
                false,
            ),
            contextual_suggestions_ablate_url_only: bool_param(
                features,
                &CONTEXTUAL_SUGGESTIONS_ABLATE_OTHERS_WHEN_PRESENT,
                "AblateUrlOnly",
                false,
            ),
            starter_pack_page: feature_enabled(&STARTER_PACK_PAGE),
            contextual_zero_suggest_lens_fulfillment: feature_enabled(
                &CONTEXTUAL_ZERO_SUGGEST_LENS_FULFILLMENT,
            ),
            csp_async_suggest_inputs: feature_enabled(
                &CONTEXTUAL_SEARCH_PROVIDER_ASYNC_SUGGEST_INPUTS,
            ),
            contextual_url_suggest_param,
            contextual_zps_limit,
            csb_uses_csp: features
                .is_enabled(&CONTEXTUAL_SEARCH_BOX_USES_CONTEXTUAL_SEARCH_PROVIDER),
            zero_suggest_synchronous_matches_only: features
                .is_enabled(&OMNIBOX_ZERO_SUGGEST_SYNCHRONOUS_MATCHES_ONLY),
            open_lens_action_uses_thumbnail: features
                .is_enabled(&CONTEXTUAL_SEARCH_OPEN_LENS_ACTION_USES_THUMBNAIL),
            send_page_title_suggest_param: feature_enabled(&SEND_PAGE_TITLE_SUGGEST_PARAM),
            alternative_action_label: param(
                features,
                &CONTEXTUAL_SEARCH_ALTERNATIVE_ACTION_LABEL,
                "LabelIndex",
                0,
            ),
            show_open_lens_action: feature_enabled(&OMNIBOX_CONTEXTUAL_SEARCH_ON_FOCUS_SUGGESTIONS),
            use_apc_paywall_signal: feature_enabled(&USE_APC_PAYWALL_SIGNAL),
            show_suggestions_on_no_apc: features.is_enabled(&SHOW_SUGGESTIONS_ON_NO_APC),
            open_lens_action_ui_tweaks: features.is_enabled(&OPEN_LENS_ACTION_UI_TWEAKS),
            suggestions_fulfilled_by_lens_supported: features
                .is_enabled(&SUGGESTIONS_FULFILLED_BY_LENS_SUPPORTED),
            enable_loading_suggestions_animation: features
                .is_enabled(&LOADING_SUGGESTIONS_ANIMATION),
            loading_suggestions_position_animation_duration: param(
                features,
                &LOADING_SUGGESTIONS_ANIMATION,
                "PositionAnimationDuration",
                250,
            ),
            loading_suggestions_opacity_animation_delay: param(
                features,
                &LOADING_SUGGESTIONS_ANIMATION,
                "OpacityAnimationDelay",
                100,
            ),
            loading_suggestions_opacity_animation_duration: param(
                features,
                &LOADING_SUGGESTIONS_ANIMATION,
                "OpacityAnimationDuration",
                150,
            ),
        }
    }
}

/// `Toolbelt`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Toolbelt {
    /// Whether the toolbelt is included in the omnibox.
    pub enabled: bool,
    /// Whether the toolbelt is kept after the user types, after the input
    /// clears the zero suggest.
    pub keep_toolbelt_after_input: bool,
    /// Whether the toolbelt is kept after entering keyword mode.
    pub keep_toolbelt_in_keyword_mode: bool,
    /// Whether the Lens entrypoint action stays on the toolbelt.
    pub always_include_lens_action: bool,
    /// Disabling `show_lens_action` takes precedence over
    /// `always_include_lens_action`.
    pub show_lens_action_on_non_ntp: bool,
    pub show_lens_action_on_ntp: bool,
    pub show_ai_mode_action_on_non_ntp: bool,
    pub show_ai_mode_action_on_ntp: bool,
    pub show_history_action_on_non_ntp: bool,
    pub show_history_action_on_ntp: bool,
    pub show_bookmarks_action_on_non_ntp: bool,
    pub show_bookmarks_action_on_ntp: bool,
    pub show_tabs_action_on_non_ntp: bool,
    pub show_tabs_action_on_ntp: bool,
    /// Whether to rebuild the button row views without checking the row's
    /// action count. A kill switch for a performance regression.
    pub rebuild_button_row_views: bool,
    /// Whether the location bar icon is the selected toolbelt action's icon.
    pub use_action_icons_in_location_bar: bool,
    /// Whether the toolbelt match is selected before one of its actions opens.
    pub select_toolbelt_before_opening: bool,
}

impl Config for Toolbelt {
    fn from_features(features: &FeatureList) -> Self {
        let enabled = features.is_enabled(&OMNIBOX_TOOLBELT);
        let flag = |name: &'static str, default: bool| {
            bool_param(features, &OMNIBOX_TOOLBELT, name, default)
        };
        Self {
            enabled,
            keep_toolbelt_after_input: flag("KeepToolbeltAfterInput", false),
            keep_toolbelt_in_keyword_mode: flag("KeepToolbeltInKeywordMode", false),
            always_include_lens_action: flag("AlwaysIncludeLensAction", false),
            show_lens_action_on_non_ntp: flag("ShowLensActionOnNonNtp", enabled),
            show_lens_action_on_ntp: flag("ShowLensActionOnNtp", false),
            show_ai_mode_action_on_non_ntp: flag("ShowAiModeActionOnNonNtp", false),
            show_ai_mode_action_on_ntp: flag("ShowAiModeActionOnNtp", false),
            show_history_action_on_non_ntp: flag("ShowHistoryActionOnNonNtp", enabled),
            show_history_action_on_ntp: flag("ShowHistoryActionOnNtp", enabled),
            show_bookmarks_action_on_non_ntp: flag("ShowBookmarksActionOnNonNtp", enabled),
            show_bookmarks_action_on_ntp: flag("ShowBookmarksActionOnNtp", enabled),
            show_tabs_action_on_non_ntp: flag("ShowTabsActionOnNonNtp", enabled),
            show_tabs_action_on_ntp: flag("ShowTabsActionOnNtp", enabled),
            rebuild_button_row_views: flag("RebuildButtonRowViews", enabled),
            use_action_icons_in_location_bar: flag("UseActionIconsInLocationBar", enabled),
            select_toolbelt_before_opening: flag("SelectToolbeltBeforeOpening", enabled),
        }
    }
}

/// `DedupeBySuggestTemplateBehavior`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DedupeBySuggestTemplateBehavior {
    /// Whether `OMNIBOX_DEDUPE_BY_SUGGEST_TEMPLATE_BEHAVIOR` is enabled.
    pub enabled: bool,
}

impl Config for DedupeBySuggestTemplateBehavior {
    fn from_features(features: &FeatureList) -> Self {
        Self {
            enabled: features.is_enabled(&OMNIBOX_DEDUPE_BY_SUGGEST_TEMPLATE_BEHAVIOR),
        }
    }
}

/// `DocumentProvider`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DocumentProvider {
    pub enabled: bool,
    /// The minimum input length required before requesting document
    /// suggestions.
    pub min_query_length: usize,
    /// The delay in milliseconds to debounce requests by.
    pub debounce_delay_ms: i32,
    /// Whether to scope backoff state to the profile instead of the window.
    pub scope_backoff_to_profile: bool,
    /// How long to keep backing off after a backoff signal, when the state is
    /// scoped to the profile. Zero or less means the state never resets.
    pub backoff_duration: TimeDelta,
    /// Whether to trigger backoff on an HTTP 429 response.
    pub backoff_on_429: bool,
}

impl Config for DocumentProvider {
    fn from_features(features: &FeatureList) -> Self {
        let feature = &omnibox::DOCUMENT_PROVIDER;
        Self {
            enabled: features.is_enabled(feature),
            min_query_length: size_param(features, feature, "DocumentProviderMinQueryLength", 4),
            debounce_delay_ms: param(features, feature, "DocumentProviderDebounceDelayMs", 600),
            scope_backoff_to_profile: bool_param(
                features,
                feature,
                "DocumentProviderScopeBackoffToProfile",
                false,
            ),
            backoff_duration: param(
                features,
                feature,
                "DocumentProviderBackoffDuration",
                TimeDelta::ZERO,
            ),
            backoff_on_429: bool_param(features, feature, "DocumentProviderBackoffOn429", false),
        }
    }
}

/// `ForceAllowedToBeDefault`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ForceAllowedToBeDefault {
    pub enabled: bool,
}

impl Config for ForceAllowedToBeDefault {
    fn from_features(features: &FeatureList) -> Self {
        Self {
            enabled: features.is_enabled(&FORCE_ALLOWED_TO_BE_DEFAULT),
        }
    }
}

/// `MobileContextualSuggestions`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MobileContextualSuggestions {
    pub enabled: bool,
    pub arm: MobileContextualSuggestionsArm,
    pub contextual_suggestions_limit: usize,
}

/// `MobileContextualSuggestions::Arm`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MobileContextualSuggestionsArm {
    /// Arm 1: suppresses the MVT tiles on web ZPS, and keeps Polaris
    /// ("Related to this page") suggestions.
    MvtAblation,
    /// Arm 2: suppresses the MVT tiles, shows the section title, and places
    /// the Ask shortcut at the bottom.
    TitleAskBottom,
    /// Arm 3: suppresses the MVT tiles, shows the section title, and places the
    /// Ask shortcut at the top.
    TitleAskTop,
    /// Arm 4: suppresses the MVT tiles, omits the section title, and places the
    /// Ask shortcut at the top.
    NoTitleAskTop,
}

/// The arm names of the `arm` parameter.
const ARM_OPTIONS: &[(&str, MobileContextualSuggestionsArm)] = &[
    ("mvt_ablation", MobileContextualSuggestionsArm::MvtAblation),
    (
        "title_ask_bottom",
        MobileContextualSuggestionsArm::TitleAskBottom,
    ),
    ("title_ask_top", MobileContextualSuggestionsArm::TitleAskTop),
    (
        "no_title_ask_top",
        MobileContextualSuggestionsArm::NoTitleAskTop,
    ),
];

impl MobileContextualSuggestions {
    /// Whether the contextual suggestions section header is shown.
    pub fn show_section_title(&self) -> bool {
        self.enabled
            && matches!(
                self.arm,
                MobileContextualSuggestionsArm::TitleAskBottom
                    | MobileContextualSuggestionsArm::TitleAskTop
            )
    }

    /// Whether the Ask shortcut appears above the contextual suggestions.
    pub fn ask_shortcut_first(&self) -> bool {
        self.enabled
            && matches!(
                self.arm,
                MobileContextualSuggestionsArm::TitleAskTop
                    | MobileContextualSuggestionsArm::NoTitleAskTop
            )
    }

    /// The maximum number of contextual suggestions to show: zero when the
    /// feature is off or in `MvtAblation`.
    pub fn effective_contextual_suggestions_limit(&self) -> usize {
        if self.enabled && self.arm != MobileContextualSuggestionsArm::MvtAblation {
            self.contextual_suggestions_limit
        } else {
            0
        }
    }

    /// The maximum number of Ask shortcut rows to show: zero when the feature
    /// is off or in `MvtAblation`.
    pub fn ask_shortcut_limit(&self) -> usize {
        if self.enabled && self.arm != MobileContextualSuggestionsArm::MvtAblation {
            1
        } else {
            0
        }
    }
}

impl Config for MobileContextualSuggestions {
    fn from_features(features: &FeatureList) -> Self {
        let enabled = features.is_enabled(&omnibox::MOBILE_CONTEXTUAL_SUGGESTIONS);
        if !enabled {
            return Self {
                enabled,
                arm: MobileContextualSuggestionsArm::TitleAskBottom,
                contextual_suggestions_limit: 2,
            };
        }
        let arm = EnumFeatureParam {
            feature: &omnibox::MOBILE_CONTEXTUAL_SUGGESTIONS,
            name: "arm",
            default: MobileContextualSuggestionsArm::TitleAskBottom,
            options: ARM_OPTIONS,
        }
        .get(features);
        let limit = param(
            features,
            &omnibox::MOBILE_CONTEXTUAL_SUGGESTIONS,
            "contextual_suggestions_limit",
            2,
        );
        Self {
            enabled,
            arm,
            contextual_suggestions_limit: saturated_size(limit),
        }
    }
}

/// `SearchAggregatorProvider`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SearchAggregatorProvider {
    pub enabled: bool,
    /// Minimum length the input must be to run the enterprise search
    /// aggregator provider.
    pub min_query_length: i32,
    /// Whether the newer Discovery Engine OAuth scope is used in suggest
    /// requests.
    pub use_discovery_engine_oauth_scope: bool,
    /// Whether the doc provider stays out of the Drive scope.
    pub disable_drive: bool,
    /// Whether the aggregator suggestions service makes one request per type of
    /// suggestion.
    pub multiple_requests: bool,
    /// How the provider scores suggestions: "mixed", "server" or "client".
    pub relevance_scoring_mode: String,
    /// Whether unscoped suggestions are shown in the NTP realbox.
    pub realbox_unscoped_suggestions: bool,
    pub scoring_max_matches_created_per_type: usize,
    pub scoring_max_scoped_matches_shown_per_type: usize,
    pub scoring_max_unscoped_matches_shown_per_type: usize,
    pub scoring_min_char_for_strong_text_match: usize,
    pub scoring_min_words_for_full_text_match_boost: usize,
    pub scoring_full_text_match_score: i32,
    pub scoring_score_per_strong_text_match: i32,
    pub scoring_score_per_weak_text_match: i32,
    pub scoring_max_text_score: i32,
    pub scoring_people_score_boost: i32,
    pub scoring_people_email_match_score_boost: i32,
    pub scoring_prefer_contents_over_queries: bool,
    pub scoring_scoped_max_low_quality_matches: usize,
    pub scoring_unscoped_max_low_quality_matches: usize,
    pub scoring_low_quality_threshold: i32,
    /// The search engine name, shown in the omnibox.
    name: String,
    /// The shortcut the user enters to trigger the search.
    shortcut: String,
    /// The URL on which to perform a search.
    search_url: String,
    /// The URL that provides search suggestions.
    suggest_url: String,
    /// The URL of the icon that is used on search suggestions.
    icon_url: String,
    /// If enabled, suggestions blend with the other omnibox suggestions without
    /// keyword mode.
    require_shortcut: bool,
}

impl SearchAggregatorProvider {
    /// `AreMockEnginesValid`. Used by `EnterpriseSearchManager` and its tests.
    pub fn are_mock_engines_valid(&self) -> bool {
        self.enabled
            && !self.shortcut.is_empty()
            && !self.shortcut.starts_with('@')
            && !self.name.is_empty()
            && !self.search_url.is_empty()
            && self.search_url.contains("{searchTerms}")
            && !self.suggest_url.is_empty()
    }

    /// `CreateMockSearchEngines`: the two engines, one featured by policy and
    /// one not. Used by `EnterpriseSearchManager` and its tests.
    pub fn create_mock_search_engines(&self) -> Vec<Value> {
        vec![
            Value::Dict(self.create_mock_search_aggregator(true)),
            Value::Dict(self.create_mock_search_aggregator(false)),
        ]
    }

    /// `CreateMockSearchAggregator`.
    ///
    /// # Panics
    ///
    /// Panics if the mock engines are not valid (the `CHECK`).
    pub fn create_mock_search_aggregator(&self, featured_by_policy: bool) -> Dict {
        assert!(
            self.are_mock_engines_valid(),
            "the mock search engines are not valid"
        );

        let mut result = Dict::new();
        result.insert("short_name".to_owned(), Value::String(self.name.clone()));
        let keyword = if featured_by_policy {
            format!("@{}", self.shortcut)
        } else {
            self.shortcut.clone()
        };
        result.insert("keyword".to_owned(), Value::String(keyword));
        result.insert("url".to_owned(), Value::String(self.search_url.clone()));
        result.insert(
            "suggestions_url".to_owned(),
            Value::String(self.suggest_url.clone()),
        );
        if !self.icon_url.is_empty() {
            result.insert(
                "favicon_url".to_owned(),
                Value::String(self.icon_url.clone()),
            );
        }

        // TemplateURLData::PolicyOrigin::kSearchAggregator, and
        // TemplateURLData::ActiveStatus::kTrue.
        result.insert("policy_origin".to_owned(), Value::Int(3));
        result.insert("enforced_by_policy".to_owned(), Value::Bool(true));
        result.insert(
            "featured_by_policy".to_owned(),
            Value::Bool(featured_by_policy),
        );
        result.insert("is_active".to_owned(), Value::Int(1));
        result.insert("safe_for_autoreplace".to_owned(), Value::Bool(false));

        let timestamp = SystemClock.now().since_origin().in_micros() as f64;
        result.insert("date_created".to_owned(), Value::Double(timestamp));
        result.insert("last_modified".to_owned(), Value::Double(timestamp));
        result
    }
}

impl Config for SearchAggregatorProvider {
    fn from_features(features: &FeatureList) -> Self {
        let feature = &SEARCH_AGGREGATOR_PROVIDER;
        let enabled = features.is_enabled(feature);
        let min_query_length = param(features, feature, "min_query_length", 4);
        let use_discovery_engine_oauth_scope =
            bool_param(features, feature, "use_discovery_engine_oauth_scope", true);
        let disable_drive = bool_param(features, feature, "disable_drive", true);
        let multiple_requests = bool_param(features, feature, "multiple_requests", true);
        let relevance_scoring_mode =
            string_param(features, feature, "relevance_scoring_mode", "mixed");
        let realbox_unscoped_suggestions =
            bool_param(features, feature, "realbox_unscoped_suggestions", true);
        Self {
            enabled,
            min_query_length,
            use_discovery_engine_oauth_scope,
            disable_drive,
            multiple_requests,
            relevance_scoring_mode,
            realbox_unscoped_suggestions,
            scoring_max_matches_created_per_type: param(
                features,
                feature,
                "scoring_max_matches_created_per_type",
                40,
            ),
            scoring_max_scoped_matches_shown_per_type: param(
                features,
                feature,
                "scoring_max_scoped_matches_shown_per_type",
                4,
            ),
            scoring_max_unscoped_matches_shown_per_type: param(
                features,
                feature,
                "scoring_max_unscoped_matches_shown_per_type",
                2,
            ),
            scoring_min_char_for_strong_text_match: param(
                features,
                feature,
                "scoring_min_char_for_strong_text_match",
                3,
            ),
            scoring_min_words_for_full_text_match_boost: param(
                features,
                feature,
                "scoring_min_words_for_full_text_match_boost",
                2,
            ),
            scoring_full_text_match_score: param(
                features,
                feature,
                "scoring_full_text_match_score",
                1000,
            ),
            scoring_score_per_strong_text_match: param(
                features,
                feature,
                "scoring_score_per_strong_text_match",
                400,
            ),
            scoring_score_per_weak_text_match: param(
                features,
                feature,
                "scoring_score_per_weak_text_match",
                100,
            ),
            scoring_max_text_score: param(features, feature, "scoring_max_text_score", 800),
            scoring_people_score_boost: param(features, feature, "scoring_people_score_boost", 100),
            scoring_people_email_match_score_boost: param(
                features,
                feature,
                "scoring_people_email_match_score_boost",
                400,
            ),
            scoring_prefer_contents_over_queries: bool_param(
                features,
                feature,
                "scoring_prefer_contents_over_queries",
                true,
            ),
            scoring_scoped_max_low_quality_matches: param(
                features,
                feature,
                "scoring_scoped_max_low_quality_matches",
                8,
            ),
            scoring_unscoped_max_low_quality_matches: param(
                features,
                feature,
                "scoring_unscoped_max_low_quality_matches",
                2,
            ),
            // 400 + 100
            scoring_low_quality_threshold: param(
                features,
                feature,
                "scoring_low_quality_threshold",
                500,
            ),
            name: string_param(features, feature, "name", ""),
            shortcut: string_param(features, feature, "shortcut", ""),
            search_url: string_param(features, feature, "search_url", ""),
            suggest_url: string_param(features, feature, "suggest_url", ""),
            icon_url: string_param(features, feature, "icon_url", ""),
            require_shortcut: bool_param(features, feature, "require_shortcut", false),
        }
    }
}

/// `OmniboxZpsSuggestionLimit`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OmniboxZpsSuggestionLimit {
    pub enabled: bool,
    /// Maximum number of ZPS suggestions to show.
    pub max_suggestions: usize,
    /// Maximum number of search ZPS suggestions to show.
    pub max_search_suggestions: usize,
    /// Maximum number of URL ZPS suggestions to show.
    pub max_url_suggestions: usize,
}

impl Config for OmniboxZpsSuggestionLimit {
    fn from_features(features: &FeatureList) -> Self {
        let feature = &OMNIBOX_ZPS_SUGGESTION_LIMIT;
        Self {
            enabled: features.is_enabled(feature),
            max_suggestions: param(features, feature, "OmniboxZpsMaxSuggestions", 6),
            max_search_suggestions: param(features, feature, "OmniboxZpsMaxSearchSuggestions", 6),
            max_url_suggestions: param(features, feature, "OmniboxZpsMaxUrlSuggestions", 0),
        }
    }
}

/// `OmniboxUrlSuggestionsOnFocus`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OmniboxUrlSuggestionsOnFocus {
    pub enabled: bool,
    pub show_recently_closed_tabs: bool,
    /// Number of days to consider for most visited sites (0-indexed).
    pub most_visited_recency_window: usize,
    /// The recency factor of the most visited sites. One of the values of the
    /// `kMvtScoringParamRecencyFactor` parameter.
    pub most_visited_recency_factor: String,
    /// Whether `MostVisitedProvider` queries the history service directly. When
    /// false, it queries top sites.
    pub directly_query_history_service: bool,
    /// Whether to prefetch the most visited sites.
    pub prefetch_most_visited_sites: bool,
    /// The debouncing delay, in milliseconds, for the history service requests.
    pub prefetch_most_visited_sites_delay_ms: i32,
    /// Max number of URLs requested from history.
    pub max_requested_urls_from_history: usize,
}

impl OmniboxUrlSuggestionsOnFocus {
    /// `MostVisitedPrefetchingEnabled()`.
    pub fn most_visited_prefetching_enabled(&self) -> bool {
        self.enabled && self.prefetch_most_visited_sites
    }
}

impl Config for OmniboxUrlSuggestionsOnFocus {
    fn from_features(features: &FeatureList) -> Self {
        // The default of the recency factor is the one of the classic scoring.
        let classic_recency_factor = "default";
        let feature = &OMNIBOX_URL_SUGGESTIONS_ON_FOCUS;
        Self {
            enabled: features.is_enabled(feature),
            show_recently_closed_tabs: bool_param(
                features,
                feature,
                "ShowRecentlyClosedTabs",
                false,
            ),
            most_visited_recency_window: param(
                features,
                feature,
                "OnFocusMostVisitedRecencyWindow",
                0,
            ),
            most_visited_recency_factor: string_param(
                features,
                feature,
                "OnFocusMostVisitedRecencyFactor",
                classic_recency_factor,
            ),
            directly_query_history_service: bool_param(
                features,
                feature,
                "OnFocusMostVisitedDirectlyQueryHistoryService",
                true,
            ),
            prefetch_most_visited_sites: bool_param(
                features,
                feature,
                "OnFocusPrefetchMostVisitedSites",
                true,
            ),
            prefetch_most_visited_sites_delay_ms: param(
                features,
                feature,
                "OnFocusPrefetchDelay",
                300,
            ),
            max_requested_urls_from_history: param(
                features,
                feature,
                "MaxRequestedUrlsFromHistory",
                500,
            ),
        }
    }
}

/// `HappinessTrackingSurveyForOmniboxOnFocusZps`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HappinessTrackingSurveyForOmniboxOnFocusZps {
    pub enabled: bool,
    /// Number of times the omnibox must be focused on SRP or web before the
    /// survey may be shown.
    pub focus_threshold: usize,
    /// Number of milliseconds before the survey may be shown.
    pub survey_delay: usize,
    /// Trigger ID of the Intent and Satisfaction survey.
    pub happiness_trigger_id: String,
    /// Trigger ID of the Usefulness and Distraction survey.
    pub utility_trigger_id: String,
}

impl Config for HappinessTrackingSurveyForOmniboxOnFocusZps {
    fn from_features(features: &FeatureList) -> Self {
        let feature = &HAPPINESS_TRACKING_SURVEY_FOR_OMNIBOX_ON_FOCUS_ZPS;
        Self {
            enabled: features.is_enabled(feature),
            focus_threshold: param(features, feature, "FocusThreshold", 5),
            survey_delay: param(features, feature, "SurveyDelay", 7000),
            happiness_trigger_id: string_param(features, feature, "HappinessTriggerId", ""),
            utility_trigger_id: string_param(features, feature, "UtilityTriggerId", ""),
        }
    }
}

/// `ComposeboxSuggestionLimit`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ComposeboxSuggestionLimit {
    pub enabled: bool,
    /// Maximum number of ZPS suggestions to show.
    pub max_suggestions: usize,
    /// Maximum number of AIM ZPS suggestions to show.
    pub max_aim_suggestions: usize,
    /// Maximum number of contextual ZPS suggestions to show.
    pub max_contextual_suggestions: usize,
}

impl Config for ComposeboxSuggestionLimit {
    fn from_features(features: &FeatureList) -> Self {
        let feature = &COMPOSEBOX_SUGGESTION_LIMIT;
        Self {
            enabled: features.is_enabled(feature),
            max_suggestions: param(features, feature, "ComposeboxMaxSuggestions", 8),
            max_aim_suggestions: param(features, feature, "ComposeboxMaxAimSuggestions", 8),
            max_contextual_suggestions: param(
                features,
                feature,
                "ComposeboxMaxContextualSuggestions",
                8,
            ),
        }
    }
}

/// `SuggestPathClientConfig`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SuggestPathClientConfig {
    pub enabled: bool,
    /// Whether the short path is enabled for all clients.
    pub enable_for_all: bool,
    /// The client names that are allowed to use the short path.
    pub allowed_clients: HashSet<String>,
}

impl SuggestPathClientConfig {
    /// `ShouldUseShortPath`: whether the short path is used for `client_name`.
    pub fn should_use_short_path(&self, client_name: &str) -> bool {
        if !self.enabled {
            return false;
        }
        self.enable_for_all || self.allowed_clients.contains(client_name)
    }
}

impl Config for SuggestPathClientConfig {
    fn from_features(features: &FeatureList) -> Self {
        let enabled = features.is_enabled(&USE_SHORT_SUGGEST_PATH_V1);
        let param_value = SUGGEST_PATH_CLIENT.get_string(features);
        if param_value.is_empty() {
            return Self {
                enabled,
                enable_for_all: true,
                allowed_clients: HashSet::new(),
            };
        }
        // Split on commas, trim the whitespace, and drop what is empty.
        let allowed_clients = param_value
            .split(',')
            .map(trim_ascii_whitespace)
            .filter(|client| !client.is_empty())
            .map(str::to_owned)
            .collect();
        Self {
            enabled,
            enable_for_all: false,
            allowed_clients,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::features::ScopedFeatureList;

    fn config_for_mobile() -> Rc<MobileContextualSuggestions> {
        MobileContextualSuggestions::get()
    }

    #[test]
    fn mobile_contextual_suggestions_disabled_by_default() {
        let mut scoped_config = ScopedConfigForTesting::<MobileContextualSuggestions>::new();
        let feature_list = ScopedFeatureList::new();
        feature_list.disable(&omnibox::MOBILE_CONTEXTUAL_SUGGESTIONS);
        scoped_config.reset();

        let config = config_for_mobile();
        assert!(!config.enabled);
        assert!(!config.show_section_title());
        assert!(!config.ask_shortcut_first());
        assert_eq!(config.effective_contextual_suggestions_limit(), 0);
        assert_eq!(config.ask_shortcut_limit(), 0);
    }

    #[test]
    fn mobile_default_arm_is_title_ask_bottom() {
        let mut scoped_config = ScopedConfigForTesting::<MobileContextualSuggestions>::new();
        let feature_list = ScopedFeatureList::new();
        feature_list.enable(&omnibox::MOBILE_CONTEXTUAL_SUGGESTIONS);
        scoped_config.reset();

        let config = config_for_mobile();
        assert!(config.enabled);
        assert_eq!(config.arm, MobileContextualSuggestionsArm::TitleAskBottom);
        assert!(config.show_section_title());
        assert!(!config.ask_shortcut_first());
        assert_eq!(config.effective_contextual_suggestions_limit(), 2);
        assert_eq!(config.ask_shortcut_limit(), 1);
    }

    #[test]
    fn mobile_mvt_ablation_arm() {
        let mut scoped_config = ScopedConfigForTesting::<MobileContextualSuggestions>::new();
        let feature_list = ScopedFeatureList::new();
        feature_list.enable_with_parameters(
            &omnibox::MOBILE_CONTEXTUAL_SUGGESTIONS,
            &[
                ("arm", "mvt_ablation"),
                ("contextual_suggestions_limit", "3"),
            ],
        );
        scoped_config.reset();

        let config = config_for_mobile();
        assert!(config.enabled);
        assert_eq!(config.arm, MobileContextualSuggestionsArm::MvtAblation);
        assert!(!config.show_section_title());
        assert!(!config.ask_shortcut_first());
        assert_eq!(config.effective_contextual_suggestions_limit(), 0);
        assert_eq!(config.ask_shortcut_limit(), 0);
    }

    #[test]
    fn mobile_title_ask_top_and_custom_limit() {
        let mut scoped_config = ScopedConfigForTesting::<MobileContextualSuggestions>::new();
        let feature_list = ScopedFeatureList::new();
        feature_list.enable_with_parameters(
            &omnibox::MOBILE_CONTEXTUAL_SUGGESTIONS,
            &[
                ("arm", "title_ask_top"),
                ("contextual_suggestions_limit", "3"),
            ],
        );
        scoped_config.reset();

        let config = config_for_mobile();
        assert!(config.enabled);
        assert_eq!(config.arm, MobileContextualSuggestionsArm::TitleAskTop);
        assert!(config.show_section_title());
        assert!(config.ask_shortcut_first());
        assert_eq!(config.effective_contextual_suggestions_limit(), 3);
        assert_eq!(config.ask_shortcut_limit(), 1);
    }

    #[test]
    fn mobile_no_title_ask_top_clamps_negative_limit() {
        let mut scoped_config = ScopedConfigForTesting::<MobileContextualSuggestions>::new();
        let feature_list = ScopedFeatureList::new();
        feature_list.enable_with_parameters(
            &omnibox::MOBILE_CONTEXTUAL_SUGGESTIONS,
            &[
                ("arm", "no_title_ask_top"),
                ("contextual_suggestions_limit", "-2"),
            ],
        );
        scoped_config.reset();

        let config = config_for_mobile();
        assert!(config.enabled);
        assert_eq!(config.arm, MobileContextualSuggestionsArm::NoTitleAskTop);
        assert!(!config.show_section_title());
        assert!(config.ask_shortcut_first());
        assert_eq!(config.effective_contextual_suggestions_limit(), 0);
        assert_eq!(config.ask_shortcut_limit(), 1);
    }

    #[test]
    fn scoped_config_update_and_restore() {
        let feature_list = ScopedFeatureList::new();
        feature_list.disable(&omnibox::MOBILE_CONTEXTUAL_SUGGESTIONS);
        {
            let mut scoped = ScopedConfigForTesting::<MobileContextualSuggestions>::new();
            scoped.update(|config| config.contextual_suggestions_limit = 9);
            assert_eq!(scoped.get().contextual_suggestions_limit, 9);
        }
        // The value that was cached before the scope is back.
        assert_eq!(config_for_mobile().contextual_suggestions_limit, 2);
    }

    #[test]
    fn calc_provider_reads_its_parameters() {
        let feature_list = ScopedFeatureList::new();
        feature_list.enable_with_parameters(
            &CALC_PROVIDER,
            &[
                ("CalcProviderScore", "700"),
                ("CalcProviderMaxMatches", "2"),
            ],
        );
        let config = CalcProvider::from_features(&features::current());
        assert!(config.enabled);
        assert_eq!(config.score, 700);
        assert_eq!(config.max_matches, 2);
        assert_eq!(config.num_non_calc_inputs, 3);
    }

    #[test]
    fn suggest_path_client_splits_the_list() {
        let feature_list = ScopedFeatureList::new();
        feature_list.enable_with_parameters(
            &USE_SHORT_SUGGEST_PATH_V1,
            &[("OmniboxSuggestPathClient", " chrome , , android ")],
        );
        let config = SuggestPathClientConfig::from_features(&features::current());
        assert!(!config.enable_for_all);
        assert!(config.should_use_short_path("chrome"));
        assert!(config.should_use_short_path("android"));
        assert!(!config.should_use_short_path("ios"));
    }

    #[test]
    fn suggest_path_client_without_list_is_for_all() {
        let feature_list = ScopedFeatureList::new();
        feature_list.enable(&USE_SHORT_SUGGEST_PATH_V1);
        let config = SuggestPathClientConfig::from_features(&features::current());
        assert!(config.should_use_short_path("anything"));
        feature_list.disable(&USE_SHORT_SUGGEST_PATH_V1);
        let config = SuggestPathClientConfig::from_features(&features::current());
        assert!(!config.should_use_short_path("anything"));
    }

    #[test]
    fn ai_mode_defaults() {
        let config = AiMode::from_features(&FeatureList::default());
        assert!(config.allow_ai_mode_matches);
        assert!(config.do_not_show_historic_aim_suggestions);
        assert!(config.check_ai_locale_client_side);
        assert!(!config.check_ai_eligibility_gws_side);
    }

    #[test]
    fn contextual_meta_feature_overrides_the_others() {
        let feature_list = ScopedFeatureList::new();
        feature_list.disable(&OMNIBOX_CONTEXTUAL_SUGGESTIONS);
        let config = ContextualSearch::from_features(&features::current());
        assert!(!config.show_open_lens_action);
        assert!(!config.contextual_zero_suggest_lens_fulfillment);
        assert!(!config.is_contextual_search_enabled());
    }

    #[test]
    fn document_provider_backoff_duration_is_a_time_delta() {
        let feature_list = ScopedFeatureList::new();
        feature_list.enable_with_parameters(
            &omnibox::DOCUMENT_PROVIDER,
            &[("DocumentProviderBackoffDuration", "10m")],
        );
        let config = DocumentProvider::from_features(&features::current());
        assert_eq!(config.backoff_duration, TimeDelta::from_minutes(10));
    }

    #[test]
    fn negative_size_parameter_wraps_like_the_int_conversion() {
        let feature_list = ScopedFeatureList::new();
        feature_list.enable_with_parameters(&CALC_PROVIDER, &[("CalcProviderMaxMatches", "-1")]);
        let config = CalcProvider::from_features(&features::current());
        assert_eq!(config.max_matches, usize::MAX);
    }

    #[test]
    fn negative_size_t_parameter_gives_the_default() {
        // `FeatureParam<size_t>` returns the default for a negative value, unlike
        // `FeatureParam<int>` assigned to a `size_t`, which wraps.
        let feature_list = ScopedFeatureList::new();
        feature_list.enable_with_parameters(
            &COMPOSEBOX_SUGGESTION_LIMIT,
            &[("ComposeboxMaxSuggestions", "-1")],
        );
        let config = ComposeboxSuggestionLimit::from_features(&features::current());
        assert_eq!(config.max_suggestions, 8);
    }

    #[test]
    fn two_argument_features_take_their_name_without_the_k() {
        assert_eq!(
            EMBEDDED_PERMISSION_ENABLED.name,
            "EmbeddedPermissionEnabled"
        );
        assert_eq!(
            OMNIBOX_DEDUPE_BY_SUGGEST_TEMPLATE_BEHAVIOR.name,
            "OmniboxDedupeBySuggestTemplateBehavior"
        );
    }

    #[test]
    fn search_aggregator_mock_engines_need_a_name_and_url() {
        let feature_list = ScopedFeatureList::new();
        let config = SearchAggregatorProvider::from_features(&features::current());
        assert!(!config.are_mock_engines_valid());
        feature_list.enable_with_parameters(
            &SEARCH_AGGREGATOR_PROVIDER,
            &[
                ("name", "Work"),
                ("shortcut", "w"),
                ("search_url", "https://s.example/?q={searchTerms}"),
                ("suggest_url", "https://s.example/suggest?q={searchTerms}"),
                ("icon_url", "https://s.example/icon.png"),
            ],
        );
        let config = SearchAggregatorProvider::from_features(&features::current());
        assert!(config.are_mock_engines_valid());
        let engines = config.create_mock_search_engines();
        let Value::Dict(featured) = &engines[0] else {
            panic!("the engine is a dictionary");
        };
        assert_eq!(
            featured.get("keyword"),
            Some(&Value::String("@w".to_owned()))
        );
        assert_eq!(featured.get("featured_by_policy"), Some(&Value::Bool(true)));
        assert_eq!(
            featured.get("favicon_url"),
            Some(&Value::String("https://s.example/icon.png".to_owned()))
        );
        let Value::Dict(unfeatured) = &engines[1] else {
            panic!("the engine is a dictionary");
        };
        assert_eq!(
            unfeatured.get("keyword"),
            Some(&Value::String("w".to_owned()))
        );
    }
}
