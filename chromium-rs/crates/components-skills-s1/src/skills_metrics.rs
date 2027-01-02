// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/skills/public/skills_metrics.h` and `.cc`.
//!
//! The C++ records into the global UMA system. Here each function takes the
//! [`Histograms`] to record into, as the `UmaHistogram*` macros do in C++, and
//! the feature list and clock that the C++ reads from globals.
//!
//! Enum samples are the numeric values of the enums, as
//! `base::UmaHistogramEnumeration` records them. The three `mojom` enums are
//! generated in C++. They are written here by hand, with the values of
//! `skill_metrics.mojom`.

use chromium_base::feature::FeatureList;
use chromium_base::metrics::Histograms;
use chromium_base::time::{Time, TimeDelta};
use chromium_base::value::double_to_string;
use chromium_proto::components::sync::protocol::skill_specifics::SkillSource;
use components_on_device_translation_s1::skills_features::SKILLS_WEB_VIEW_V2_ENABLED;
use components_on_device_translation_s1::skills_skill::Skill;
use url_s1::url_canon::Replacements;
use url_s2::gurl::GURL;

/// `skills::mojom`: the enums of `skill_metrics.mojom`.
pub mod mojom {
    /// `skills::mojom::SkillsManagementPage`.
    #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
    pub enum SkillsManagementPage {
        ErrorPage = 0,
        YourSkills = 1,
        BrowseSkills = 2,
    }

    /// `skills::mojom::SkillsManagementAction`.
    #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
    pub enum SkillsManagementAction {
        PageOpened = 0,
        ClickedAddSkill = 1,
        ClickedEditSkill = 2,
        ClickedDeleteSkill = 3,
        ClickedCopyInstructions = 4,
        ClickedBrowseSkills = 5,
        NonEmptySearch = 6,
        EmptySearch = 7,
    }

    /// `skills::mojom::SkillsPromptRefinementOutcome`.
    #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
    pub enum SkillsPromptRefinementOutcome {
        NotRefined = 0,
        UsedRefinedPrompt = 1,
        RevertedAndNotUsed = 2,
    }
}

/// `skills::SkillsDialogAction`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SkillsDialogAction {
    Opened = 0,
    Saved = 1,
    Cancelled = 2,
    Refined = 3,
    Deleted = 4,
}

impl SkillsDialogAction {
    /// `kMaxValue`.
    pub const MAX_VALUE: SkillsDialogAction = SkillsDialogAction::Deleted;
}

/// `skills::SkillsFetchResult`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SkillsFetchResult {
    Success = 0,
    EmptyResponseBody = 1,
    EmptyResponseHeader = 2,
    ProtoParseFailure = 3,
    NetworkError = 4,
}

impl SkillsFetchResult {
    /// `kMaxValue`.
    pub const MAX_VALUE: SkillsFetchResult = SkillsFetchResult::NetworkError;
}

/// `skills::SkillsInvokeAction`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SkillsInvokeAction {
    FirstParty = 0,
    UserCreated = 1,
    DerivedFromFirstParty = 2,
    Unknown = 3,
    Enterprise = 4,
    DerivedFromEnterprise = 5,
}

impl SkillsInvokeAction {
    /// `kMaxValue`.
    pub const MAX_VALUE: SkillsInvokeAction = SkillsInvokeAction::DerivedFromEnterprise;
}

/// `skills::SkillsInvokeResult`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SkillsInvokeResult {
    Success = 0,
    /// Tried to execute a nonexistent or deleted skill ID.
    SkillNotFound = 1,
    /// The Glic panel took too long to open.
    Timeout = 2,
}

impl SkillsInvokeResult {
    /// `kMaxValue`.
    pub const MAX_VALUE: SkillsInvokeResult = SkillsInvokeResult::Timeout;
}

/// `skills::SkillsSaveResult`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SkillsSaveResult {
    Success = 0,
    /// The UI was closed before the operation finished.
    UiContextLost = 1,
    /// Tried to update a nonexistent or deleted skill ID.
    SkillNotFound = 2,
    /// The underlying database or Sync layer failed to write the new data.
    WriteFailed = 3,
    /// SkillsService was not found.
    ServiceNotFound = 4,
    /// Sync hasn't finished initializing on startup.
    ServiceNotReady = 5,
    /// The UI sent an empty name or prompt.
    InvalidRequest = 6,
}

impl SkillsSaveResult {
    /// `kMaxValue`.
    pub const MAX_VALUE: SkillsSaveResult = SkillsSaveResult::InvalidRequest;
}

/// `skills::SkillsRefineResult`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SkillsRefineResult {
    Success = 0,
    /// The model failed to return a response.
    ModelExecutionFailed = 1,
    /// The protobuf could not be parsed.
    ParseError = 2,
    /// The model returned a response, but the list was empty.
    NoSuggestions = 3,
    /// The OptimizationGuideKeyedService was null.
    ServiceUnavailable = 4,
    /// The UI sent an empty prompt.
    InvalidRequest = 5,
}

impl SkillsRefineResult {
    /// `kMaxValue`.
    pub const MAX_VALUE: SkillsRefineResult = SkillsRefineResult::InvalidRequest;
}

/// `skills::SkillsDownloadRequestStatus`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SkillsDownloadRequestStatus {
    Sent = 0,
    ResponseReceived = 1,
    AlreadyRunning = 2,
    TimedOut = 3,
}

impl SkillsDownloadRequestStatus {
    /// `kMaxValue`.
    pub const MAX_VALUE: SkillsDownloadRequestStatus = SkillsDownloadRequestStatus::TimedOut;
}

/// `skills::SkillsManagementError`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SkillsManagementError {
    TabControllerDne = 0,
    SkillsServiceNotReady = 1,
    /// A first-party skill does not exist (`k1pSkillDNE`).
    FirstPartySkillDne = 2,
}

impl SkillsManagementError {
    /// `kMaxValue`.
    pub const MAX_VALUE: SkillsManagementError = SkillsManagementError::FirstPartySkillDne;
}

/// `skills::EnterprisePublishedSkillsError`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum EnterprisePublishedSkillsError {
    Unknown = 0,
    /// The policy defined more skills than the maximum allowed limit.
    ExceedsLimit = 1,
    /// An entry in the list was not a JSON dictionary.
    InvalidType = 2,
    /// The skill was missing a required 'url' or 'hash' field.
    MissingUrlOrHash = 3,
    /// The URL was malformed or not using an HTTP/HTTPS scheme.
    InvalidUrl = 4,
    /// The URL was already declared by a previous entry in the list.
    DuplicateUrl = 5,
}

impl EnterprisePublishedSkillsError {
    /// `kMaxValue`.
    pub const MAX_VALUE: EnterprisePublishedSkillsError =
        EnterprisePublishedSkillsError::DuplicateUrl;
}

/// `skills::SkillsDialogEntryPoint`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SkillsDialogEntryPoint {
    Unknown = 0,
    /// The + button in the skill preview menu.
    WebClientBlank = 1,
    /// Save as a skill.
    WebClientPrefilled = 2,
    /// Edit a 1P skill.
    WebClientRemix = 3,
    /// Add a new skill.
    ManagementPageBlank = 4,
    /// Edit an existing skill.
    ManagementPagePrefilled = 5,
    /// Edit a 1P skill.
    ManagementPageRemix = 6,
}

impl SkillsDialogEntryPoint {
    /// `kMaxValue`.
    pub const MAX_VALUE: SkillsDialogEntryPoint = SkillsDialogEntryPoint::ManagementPageRemix;
}

/// `GetSkillsDialogActionHistogramName`: the name of the per-entry-point
/// action histogram.
fn get_skills_dialog_action_histogram_name(
    entrypoint: SkillsDialogEntryPoint,
    is_edit_mode: bool,
) -> &'static str {
    use SkillsDialogEntryPoint as EntryPoint;
    match (entrypoint, is_edit_mode) {
        (EntryPoint::WebClientBlank, true) => "Skills.Dialog.Edit.WebClient.Blank.Action",
        (EntryPoint::WebClientBlank, false) => "Skills.Dialog.Creation.WebClient.Blank.Action",
        (EntryPoint::WebClientRemix, true) => "Skills.Dialog.Edit.WebClient.Remix.Action",
        (EntryPoint::WebClientRemix, false) => "Skills.Dialog.Creation.WebClient.Remix.Action",
        (EntryPoint::WebClientPrefilled, true) => "Skills.Dialog.Edit.WebClient.Prefilled.Action",
        (EntryPoint::WebClientPrefilled, false) => {
            "Skills.Dialog.Creation.WebClient.Prefilled.Action"
        }
        (EntryPoint::ManagementPageBlank, true) => "Skills.Dialog.Edit.ManagementPage.Blank.Action",
        (EntryPoint::ManagementPageBlank, false) => {
            "Skills.Dialog.Creation.ManagementPage.Blank.Action"
        }
        (EntryPoint::ManagementPagePrefilled, true) => {
            "Skills.Dialog.Edit.ManagementPage.Prefilled.Action"
        }
        (EntryPoint::ManagementPagePrefilled, false) => {
            "Skills.Dialog.Creation.ManagementPage.Prefilled.Action"
        }
        (EntryPoint::ManagementPageRemix, true) => "Skills.Dialog.Edit.ManagementPage.Remix.Action",
        (EntryPoint::ManagementPageRemix, false) => {
            "Skills.Dialog.Creation.ManagementPage.Remix.Action"
        }
        (EntryPoint::Unknown, true) => "Skills.Dialog.Edit.Unknown.Action",
        (EntryPoint::Unknown, false) => "Skills.Dialog.Creation.Unknown.Action",
    }
}

/// `GetSkillsPageHistogramName`: the name of the action histogram of a page.
fn get_skills_page_histogram_name(page: mojom::SkillsManagementPage) -> &'static str {
    match page {
        mojom::SkillsManagementPage::ErrorPage => "Skills.Management.ErrorPage.Action",
        mojom::SkillsManagementPage::YourSkills => "Skills.Management.YourSkills.Action",
        mojom::SkillsManagementPage::BrowseSkills => "Skills.Management.BrowseSkills.Action",
    }
}

/// `IsEditMode`: whether the dialog edits an existing skill. A missing skill,
/// or one without an id, is a new blank skill. A first-party template is
/// remixed, not edited.
pub fn is_edit_mode(skill: Option<&Skill>) -> bool {
    // If it has no value or id, it's a brand new blank skill.
    let Some(skill) = skill.filter(|skill| !skill.id.is_empty()) else {
        return false;
    };
    // If it's a raw 1P template, we are creating a remix from it.
    if skill.source == SkillSource::SKILL_SOURCE_FIRST_PARTY {
        return false;
    }
    // Otherwise (User Created or Derived), we are editing an existing skill.
    true
}

/// `ResolveEntryPointForWebClient`.
pub fn resolve_entry_point_for_web_client(skill: Option<&Skill>) -> SkillsDialogEntryPoint {
    // Brand new skill (no skill data exists yet).
    let Some(skill) = skill.filter(|skill| !skill.id.is_empty()) else {
        return SkillsDialogEntryPoint::WebClientBlank;
    };
    // Skill from template or a user skill derived from a template.
    if skill.source == SkillSource::SKILL_SOURCE_FIRST_PARTY
        || skill.source == SkillSource::SKILL_SOURCE_DERIVED_FROM_FIRST_PARTY
    {
        return SkillsDialogEntryPoint::WebClientRemix;
    }
    // Standard user skill.
    SkillsDialogEntryPoint::WebClientPrefilled
}

/// `ResolveEntryPointForManagementPage`.
pub fn resolve_entry_point_for_management_page(skill: Option<&Skill>) -> SkillsDialogEntryPoint {
    // Brand new skill (no skill data exists yet).
    let Some(skill) = skill.filter(|skill| !skill.id.is_empty()) else {
        return SkillsDialogEntryPoint::ManagementPageBlank;
    };
    // Skill from template or a user skill derived from a template.
    if skill.source == SkillSource::SKILL_SOURCE_FIRST_PARTY
        || skill.source == SkillSource::SKILL_SOURCE_DERIVED_FROM_FIRST_PARTY
    {
        return SkillsDialogEntryPoint::ManagementPageRemix;
    }
    // Standard user skill.
    SkillsDialogEntryPoint::ManagementPagePrefilled
}

/// `RecordSkillsDialogAction`: records the action for the entry point, and the
/// aggregate of the mode.
pub fn record_skills_dialog_action(
    histograms: &Histograms,
    action: SkillsDialogAction,
    entrypoint: SkillsDialogEntryPoint,
    is_edit_mode: bool,
) {
    histograms.record(
        get_skills_dialog_action_histogram_name(entrypoint, is_edit_mode),
        action as i64,
    );
    // Log the aggregate.
    histograms.record(
        if is_edit_mode {
            "Skills.Dialog.Edit.Action"
        } else {
            "Skills.Dialog.Creation.Action"
        },
        action as i64,
    );
}

/// `RecordSkillsInvokeAction`.
pub fn record_skills_invoke_action(histograms: &Histograms, action: SkillsInvokeAction) {
    histograms.record("Skills.Invoke.Action", action as i64);
}

/// `RecordSkillsInvokeResult`.
pub fn record_skills_invoke_result(histograms: &Histograms, result: SkillsInvokeResult) {
    histograms.record("Skills.Invoke.Result", result as i64);
}

/// `RecordSkillsPromptRefinementOutcome`.
pub fn record_skills_prompt_refinement_outcome(
    histograms: &Histograms,
    outcome: mojom::SkillsPromptRefinementOutcome,
) {
    histograms.record("Skills.Dialog.PromptRefinementOutcome", outcome as i64);
}

/// `RecordSkillsSaveResult`.
pub fn record_skills_save_result(histograms: &Histograms, result: SkillsSaveResult) {
    histograms.record("Skills.Save.Result", result as i64);
}

/// `RecordSkillsRefineResult`.
pub fn record_skills_refine_result(histograms: &Histograms, result: SkillsRefineResult) {
    histograms.record("Skills.Refine.Result", result as i64);
}

/// `RecordSkillsRefineLatency`: `UmaHistogramMediumTimes`, in milliseconds.
pub fn record_skills_refine_latency(histograms: &Histograms, latency: TimeDelta) {
    histograms.record("Skills.Refine.Latency", latency.in_millis());
}

/// `RecordUserSkillCount`: `UmaHistogramCounts1000` of the count.
///
/// # Panics
///
/// If `skill_count` does not fit in an `int`. The C++ `base::checked_cast`
/// does the same.
pub fn record_user_skill_count(histograms: &Histograms, skill_count: usize) {
    let sample = match i32::try_from(skill_count) {
        Ok(sample) => sample,
        Err(_) => panic!("skill count {skill_count} does not fit in an int"),
    };
    histograms.record("Skills.UserSkills.Count", i64::from(sample));
}

/// `RecordSkillsManagementAction`: the action, in the histogram of the page.
pub fn record_skills_management_action(
    histograms: &Histograms,
    page: mojom::SkillsManagementPage,
    action: mojom::SkillsManagementAction,
) {
    histograms.record(get_skills_page_histogram_name(page), action as i64);
}

/// `RecordSkillsFetchResult`.
pub fn record_skills_fetch_result(histograms: &Histograms, result: SkillsFetchResult) {
    histograms.record("Skills.Downloader.FirstParty.FetchResult", result as i64);
}

/// `RecordSkillsHttpCode`: `UmaHistogramSparse` of the HTTP status code.
pub fn record_skills_http_code(histograms: &Histograms, http_code: i32) {
    histograms.record(
        "Skills.Downloader.FirstParty.HttpResponseCode",
        i64::from(http_code),
    );
}

/// `RecordSkillsDownloadRequestStatus`.
pub fn record_skills_download_request_status(
    histograms: &Histograms,
    status: SkillsDownloadRequestStatus,
) {
    histograms.record(
        "Skills.Management.FirstParty.DownloadRequestStatus",
        status as i64,
    );
}

/// `RecordSkillsManagementError`.
pub fn record_skills_management_error(histograms: &Histograms, error: SkillsManagementError) {
    histograms.record("Skills.Management.Error", error as i64);
}

/// `AppendOpenStartTime`: when the web view V2 feature is enabled in
/// `features`, adds `openStartTime=<now in milliseconds>` to the query of
/// `url`. The time is `now`, which the C++ reads from `base::Time::Now()`.
/// Otherwise `url` is returned unchanged.
pub fn append_open_start_time(features: &FeatureList, now: Time, url: &GURL) -> GURL {
    if !features.is_enabled(&SKILLS_WEB_VIEW_V2_ENABLED) {
        return url.clone();
    }
    // `InMillisecondsFSinceUnixEpoch`: the fractional milliseconds.
    let open_start_time_ms = (now - Time::UNIX_EPOCH).in_micros() as f64 / 1000.0;
    let mut query = url.query().to_vec();
    if !query.is_empty() {
        query.push(b'&');
    }
    query.extend_from_slice(b"openStartTime=");
    query.extend_from_slice(double_to_string(open_start_time_ms).as_bytes());
    let mut replacements = Replacements::<u8>::default();
    replacements.set_query_str(&query);
    url.replace_components(&url_parse_s1::Url::default(), &replacements)
}

/// `RecordEnterprisePublishedSkillsError`.
pub fn record_enterprise_published_skills_error(
    histograms: &Histograms,
    error: EnterprisePublishedSkillsError,
) {
    histograms.record("Enterprise.Skills.PolicyError", error as i64);
}

#[cfg(test)]
mod tests {
    use chromium_base::time::TimeDelta;
    use components_on_device_translation_s1::skills_skill::Skill;

    use super::*;

    /// The inputs and expected outputs of one case of the state resolution
    /// tests.
    struct StateCase {
        test_name: &'static str,
        /// `None` is no skill at all.
        skill: Option<(&'static str, SkillSource)>,
        is_web_client: bool,
        expected_is_edit_mode: bool,
        expected_entrypoint: SkillsDialogEntryPoint,
    }

    fn skill_of(id: &str, source: SkillSource) -> Skill {
        Skill {
            id: id.to_owned(),
            source,
            ..Default::default()
        }
    }

    fn state_cases() -> Vec<StateCase> {
        use SkillsDialogEntryPoint as EntryPoint;
        vec![
            StateCase {
                test_name: "NulloptWebClient",
                skill: None,
                is_web_client: true,
                expected_is_edit_mode: false,
                expected_entrypoint: EntryPoint::WebClientBlank,
            },
            StateCase {
                test_name: "NulloptMgmtPage",
                skill: None,
                is_web_client: false,
                expected_is_edit_mode: false,
                expected_entrypoint: EntryPoint::ManagementPageBlank,
            },
            StateCase {
                // Empty ID means it's still considered blank/new.
                test_name: "EmptyIdWebClient",
                skill: Some(("", SkillSource::SKILL_SOURCE_UNKNOWN)),
                is_web_client: true,
                expected_is_edit_mode: false,
                expected_entrypoint: EntryPoint::WebClientBlank,
            },
            StateCase {
                test_name: "FirstPartyWebClient",
                skill: Some(("default_id", SkillSource::SKILL_SOURCE_FIRST_PARTY)),
                is_web_client: true,
                expected_is_edit_mode: false,
                expected_entrypoint: EntryPoint::WebClientRemix,
            },
            StateCase {
                test_name: "FirstPartyMgmtPage",
                skill: Some(("default_id", SkillSource::SKILL_SOURCE_FIRST_PARTY)),
                is_web_client: false,
                expected_is_edit_mode: false,
                expected_entrypoint: EntryPoint::ManagementPageRemix,
            },
            StateCase {
                test_name: "DerivedWebClient",
                skill: Some((
                    "default_id",
                    SkillSource::SKILL_SOURCE_DERIVED_FROM_FIRST_PARTY,
                )),
                is_web_client: true,
                expected_is_edit_mode: true,
                expected_entrypoint: EntryPoint::WebClientRemix,
            },
            StateCase {
                test_name: "DerivedMgmtPage",
                skill: Some((
                    "default_id",
                    SkillSource::SKILL_SOURCE_DERIVED_FROM_FIRST_PARTY,
                )),
                is_web_client: false,
                expected_is_edit_mode: true,
                expected_entrypoint: EntryPoint::ManagementPageRemix,
            },
            StateCase {
                test_name: "UserCreatedWebClient",
                skill: Some(("default_id", SkillSource::SKILL_SOURCE_USER_CREATED)),
                is_web_client: true,
                expected_is_edit_mode: true,
                expected_entrypoint: EntryPoint::WebClientPrefilled,
            },
            StateCase {
                test_name: "UserCreatedMgmtPage",
                skill: Some(("default_id", SkillSource::SKILL_SOURCE_USER_CREATED)),
                is_web_client: false,
                expected_is_edit_mode: true,
                expected_entrypoint: EntryPoint::ManagementPagePrefilled,
            },
        ]
    }

    #[test]
    fn state_resolution_evaluates_correctly() {
        for case in state_cases() {
            let skill = case.skill.map(|(id, source)| skill_of(id, source));
            let skill_ref = skill.as_ref();
            assert_eq!(
                is_edit_mode(skill_ref),
                case.expected_is_edit_mode,
                "IsEditMode logic failed for test case: {}",
                case.test_name
            );
            let actual = if case.is_web_client {
                resolve_entry_point_for_web_client(skill_ref)
            } else {
                resolve_entry_point_for_management_page(skill_ref)
            };
            assert_eq!(
                actual, case.expected_entrypoint,
                "ResolveEntryPoint logic failed for test case: {}",
                case.test_name
            );
        }
    }

    #[test]
    fn dialog_action_records_entry_point_and_aggregate() {
        let histograms = Histograms::default();
        record_skills_dialog_action(
            &histograms,
            SkillsDialogAction::Saved,
            SkillsDialogEntryPoint::WebClientBlank,
            false,
        );
        assert_eq!(
            vec![SkillsDialogAction::Saved as i64],
            histograms.samples("Skills.Dialog.Creation.WebClient.Blank.Action")
        );
        assert_eq!(
            vec![SkillsDialogAction::Saved as i64],
            histograms.samples("Skills.Dialog.Creation.Action")
        );
        assert_eq!(0, histograms.total("Skills.Dialog.Edit.Action"));
    }

    #[test]
    fn dialog_action_edit_mode_names() {
        assert_eq!(
            "Skills.Dialog.Edit.ManagementPage.Remix.Action",
            get_skills_dialog_action_histogram_name(
                SkillsDialogEntryPoint::ManagementPageRemix,
                true
            )
        );
        assert_eq!(
            "Skills.Dialog.Creation.Unknown.Action",
            get_skills_dialog_action_histogram_name(SkillsDialogEntryPoint::Unknown, false)
        );
    }

    #[test]
    fn management_action_uses_page_histogram() {
        let histograms = Histograms::default();
        record_skills_management_action(
            &histograms,
            mojom::SkillsManagementPage::BrowseSkills,
            mojom::SkillsManagementAction::ClickedBrowseSkills,
        );
        assert_eq!(
            vec![mojom::SkillsManagementAction::ClickedBrowseSkills as i64],
            histograms.samples("Skills.Management.BrowseSkills.Action")
        );
    }

    #[test]
    fn refine_latency_is_in_milliseconds() {
        let histograms = Histograms::default();
        record_skills_refine_latency(&histograms, TimeDelta::from_millis(1234));
        assert_eq!(vec![1234], histograms.samples("Skills.Refine.Latency"));
    }

    #[test]
    fn user_skill_count_and_http_code() {
        let histograms = Histograms::default();
        record_user_skill_count(&histograms, 7);
        record_skills_http_code(&histograms, 404);
        assert_eq!(vec![7], histograms.samples("Skills.UserSkills.Count"));
        assert_eq!(
            vec![404],
            histograms.samples("Skills.Downloader.FirstParty.HttpResponseCode")
        );
    }

    #[test]
    fn append_open_start_time_is_off_without_the_feature() {
        let url = url_parse_s1::gurl("https://example.com/path?a=1");
        let features = FeatureList::default();
        let now = Time::UNIX_EPOCH + TimeDelta::from_millis(1_700_000_000_123);
        assert_eq!(url, append_open_start_time(&features, now, &url));
    }

    #[test]
    fn append_open_start_time_adds_the_query_when_enabled() {
        let url = url_parse_s1::gurl("https://example.com/path?a=1");
        let mut features = FeatureList::default();
        features.set_enabled(&SKILLS_WEB_VIEW_V2_ENABLED, true);
        // 1700000000123 ms plus 456 us, as the fractional milliseconds. The
        // C++ converter (`-6`, `12`) writes exponents from 12 up in the
        // exponential form.
        let now = Time::UNIX_EPOCH + TimeDelta::from_micros(1_700_000_000_123_456);
        let expected =
            url_parse_s1::gurl("https://example.com/path?a=1&openStartTime=1.700000000123456e+12");
        assert_eq!(expected, append_open_start_time(&features, now, &url));
    }
}
