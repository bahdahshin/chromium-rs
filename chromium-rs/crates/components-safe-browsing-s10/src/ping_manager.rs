// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/safe_browsing/core/browser/ping_manager/ping_manager.{h,cc}`.
//!
//! The C++ class is a `KeyedService` that sends threat details reports to
//! Google's Safe Browsing servers. The C++ `SequenceBound<Persister>` runs the
//! file operations on a thread pool. Here they run on the calling thread, and
//! [`PingManager::new`] returns an `Rc`, so that posted tasks can reach the
//! manager through a `Weak` reference.

use std::cell::RefCell;

use std::path::{Path, PathBuf};
use std::rc::{Rc, Weak};

use chromium_base::metrics::Histograms;
use chromium_base::strings::base64url_encode;
use chromium_base::task::TaskQueue;
use chromium_base::time::{Clock, Time, TimeDelta};
use chromium_base::token::{Random, SystemRandom};
use chromium_mojom::services::network::public::mojom::http_response_headers::HttpResponseHeaders as MojomHttpResponseHeaders;
use chromium_mojom::services::network::public::mojom::mutable_network_traffic_annotation_tag::MutableNetworkTrafficAnnotationTag as MojomMutableNetworkTrafficAnnotationTag;
use chromium_proto::components::safe_browsing::core::common::proto::csd::ClientSafeBrowsingReportRequest_InterstitialInteraction_SecurityInterstitialInteraction as SecurityInterstitialInteraction;
use chromium_proto::components::safe_browsing::core::common::proto::csd::{
    ChromeUserPopulation, ChromeUserPopulation_PageLoadToken, ClientSafeBrowsingReportRequest,
    ClientSafeBrowsingReportRequest_ReportType,
};
use chromium_proto::wire::Message;
use components_safe_browsing_s1::sb_protocol_config::SbProtocolConfig;
use components_safe_browsing_s2::features::LOCAL_LISTS_USE_S_BV5;
use components_safe_browsing_s2::utils::{record_http_response_or_error_code, set_access_token};
use components_safe_browsing_s3::safebrowsing_constants::{
    FLAGGED_URL, LEARN_MORE_CLICKED, MAIN_FRAME_URL, OPEN_DIAGNOSTIC, REFERRER_URL, REFERRING_APP,
    REPEAT_VISIT, REPORT_PHISHING_ERROR_CLICKED, REPORT_TYPE, SHOW_MORE_CLICKED,
    TIME_WARNING_VISIBLE, USER_ACTION, USER_ACTION_CLOSE_TAB, USER_ACTION_DONT_PROCEED,
    USER_ACTION_NAVIGATE_AWAY, USER_ACTION_PROCEED, USER_ACTION_UNKNOWN, USER_ACTIVITY_WITH_URLS,
};
use components_safe_browsing_s3::user_population::{get_experiment_status, FieldTrialLookup};
use components_safe_browsing_s4::sb_protocol_manager_util::SbProtocolManagerUtil;
use components_safe_browsing_s9::safe_browsing_hats_delegate::{
    SafeBrowsingHatsDelegate, SurveyBitsData, SurveyStringData,
};
use components_signin_s1::safe_browsing_token_fetcher::SafeBrowsingTokenFetcher;
use google_apis_gaia_s1::google_api_keys::ApiKeyCache;
use net_base_s1::registry_controlled_domain::RuleList;
use net_base_s2::load_flags::LOAD_DISABLE_CACHE;
use net_cookies_s2::site_for_cookies::SiteForCookies;
use net_http_s1::http_response_headers::{HttpResponseHeaders, ResponseHeadersDeps};
use net_http_s1::http_status_code::HttpStatusCode;
use net_log_s1::network_traffic_annotation::{
    define_network_traffic_annotation, StringLiteralToHash,
};
use services_network_s1::shared_url_loader_factory::SharedURLLoaderFactory;
use services_network_s6::resource_request::ResourceRequest;
use services_network_s7::simple_url_loader::SimpleURLLoader;
use url_parse_s1::gurl as parse_gurl;
use url_s2::gurl::GURL;

/// The directory under the persister root path, `PingManager::Persister`.
const PERSISTER_DIR_NAME: &str = "DownloadReports";

/// Delay before reading persisted reports at startup.
const READ_PERSISTED_REPORTS_DELAY_SECONDS: i64 = 15;

/// The traffic annotation of the report requests, copied from `ping_manager.cc`.
const TRAFFIC_ANNOTATION_TEXT: &str = r#"
      semantics {
        sender: "Safe Browsing Extended Reporting"
        description:
          "When a user is opted in to automatically reporting 'possible "
          "security incidents to Google,' and the security-relevant event "
          "happens in Chrome, Chrome will send a report to Google "
          "with information about the event. This helps Safe Browsing learn "
          "where threats originate and thus protect more users."
        trigger:
          "The security-relevant event, and the user is opted-in."
        data:
          "The report includes the URL and referrer chain of the page. If the "
          "warning is triggered by a subresource on a partially loaded page, "
          "the report will include the URL and referrer chain of sub frames "
          "and resources loaded into the page.  It may also include a subset "
          "of headers for resources loaded, and some Google ad identifiers to "
          "help block malicious ads. The specific data depends on the "
          "security-relevant event."
        destination: GOOGLE_OWNED_SERVICE
        legacy_api_url: "https://safebrowsing.google.com/safebrowsing/clientreport/malware"
      }
      policy {
        cookies_allowed: YES
        cookies_store: "Safe Browsing Cookie Store"
        setting:
          "Users can control this feature via the 'Automatically report "
          "details of possible security incidents to Google' setting under "
          "'Privacy'. The feature is disabled by default."
        chrome_policy {
          SafeBrowsingExtendedReportingEnabled {
            policy_options {mode: MANDATORY}
            SafeBrowsingExtendedReportingEnabled: false
          }
        }
      }"#;

/// The callback that gives the page load token of a page.
type PageLoadTokenCallback = Rc<dyn Fn(&GURL) -> ChromeUserPopulation_PageLoadToken>;

/// `PingManager::ReportThreatDetailsResult`. The values are persisted to logs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReportThreatDetailsResult {
    Success = 0,
    /// There was a problem serializing the report to a string.
    SerializationError = 1,
    /// The report is empty, so it is not sent.
    EmptyReport = 2,
}

/// `PingManager::PersistThreatDetailsResult`. The values are persisted to logs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PersistThreatDetailsResult {
    /// The task to persist the report has been posted. The write may still fail.
    PersistTaskPosted = 0,
    /// There was a problem serializing the report to a string.
    SerializationError = 1,
    /// The report is empty, so it is not sent.
    EmptyReport = 2,
}

/// `PingManager::WebUIDelegate`: surfaces events in WebUI. All methods run on
/// the UI thread.
pub trait WebUIDelegate {
    /// Tracks a client safe browsing report being sent.
    fn add_to_csbrrs_sent(&self, csbrr: Box<ClientSafeBrowsingReportRequest>);
}

/// `PingManager::Persister::WriteResult`. The values are persisted to logs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WriteResult {
    Success = 0,
    FailedCreateDirectory = 1,
    FailedWriteFile = 2,
}

/// `PingManager::Persister`: reads and writes reports on disk.
pub struct Persister {
    /// The directory that the files are written in.
    dir_path: PathBuf,
    histograms: Histograms,
}

impl Persister {
    /// `Persister(const base::FilePath& persister_root_path)`.
    pub fn new(persister_root_path: &Path, histograms: Histograms) -> Self {
        Self {
            dir_path: persister_root_path.join(PERSISTER_DIR_NAME),
            histograms,
        }
    }

    /// `WriteReport`: writes `serialized_report` to a new file in the directory.
    pub fn write_report(&self, serialized_report: &[u8]) {
        let result = self.write_report_inner(serialized_report);
        record_persister_write_result(&self.histograms, result);
    }

    fn write_report_inner(&self, serialized_report: &[u8]) -> WriteResult {
        if std::fs::create_dir_all(&self.dir_path).is_err() {
            return WriteResult::FailedCreateDirectory;
        }
        let file_name = get_rand_file_name();
        match std::fs::write(self.dir_path.join(file_name), serialized_report) {
            Ok(()) => WriteResult::Success,
            Err(_) => WriteResult::FailedWriteFile,
        }
    }

    /// `ReadAndDeleteReports`: reads all persisted reports in the directory.
    /// The directory is deleted whether or not the reads succeed. Returns the
    /// reports that could be read.
    pub fn read_and_delete_reports(&self) -> Vec<Vec<u8>> {
        if !self.dir_path.is_dir() {
            return Vec::new();
        }
        let mut persisted_reports = Vec::new();
        if let Ok(entries) = std::fs::read_dir(&self.dir_path) {
            for entry in entries.flatten() {
                let path = entry.path();
                if !path.is_file() {
                    continue;
                }
                let read = std::fs::read(&path);
                self.histograms.record(
                    "SafeBrowsing.ClientSafeBrowsingReport.PersisterReadReportSuccessful",
                    i64::from(read.is_ok()),
                );
                if let Ok(report) = read {
                    persisted_reports.push(report);
                }
            }
        }
        // Persisted reports are uncommon, so delete the directory, so that no
        // empty directory is left behind.
        let _ = std::fs::remove_dir_all(&self.dir_path);
        self.histograms.record(
            "SafeBrowsing.ClientSafeBrowsingReport.PersisterReportCountOnStartup",
            persisted_reports.len() as i64,
        );
        persisted_reports
    }
}

/// `base::RandGenerator(range)`: a random number in `[0, range)`.
fn rand_generator(random: &dyn Random, range: u64) -> u64 {
    random.next_u64() % range
}

/// `GetRandFileName`: a random decimal name for a new report file.
fn get_rand_file_name() -> String {
    rand_generator(&SystemRandom, u64::MAX).to_string()
}

/// `RecordPersisterWriteResult`.
fn record_persister_write_result(histograms: &Histograms, write_result: WriteResult) {
    histograms.record(
        "SafeBrowsing.ClientSafeBrowsingReport.PersisterWriteResult",
        write_result as i64,
    );
}

/// Everything that [`PingManager::create`] takes.
pub struct PingManagerParams {
    pub config: SbProtocolConfig,
    pub url_loader_factory: Rc<dyn SharedURLLoaderFactory>,
    pub token_fetcher: Option<Box<dyn SafeBrowsingTokenFetcher>>,
    pub get_should_fetch_access_token: Rc<dyn Fn() -> bool>,
    pub webui_delegate: Rc<dyn WebUIDelegate>,
    /// The UI task queue. It also gives the time, as `base::Time::Now()`.
    pub ui_task_runner: TaskQueue,
    pub get_user_population_callback: Option<Rc<dyn Fn() -> ChromeUserPopulation>>,
    pub get_page_load_token_callback: Option<PageLoadTokenCallback>,
    /// `None` when the HaTS survey is disabled by policy.
    pub hats_delegate: Option<Box<dyn SafeBrowsingHatsDelegate>>,
    pub persister_root_path: PathBuf,
    pub get_should_send_persisted_report: Rc<dyn Fn() -> bool>,
    /// The API keys, which the C++ reads from the global API key table.
    pub api_key_cache: Rc<dyn ApiKeyCache>,
    /// The field trials, which the C++ reads from `base::FieldTrialList`.
    pub field_trial_lookup: Rc<dyn FieldTrialLookup>,
}

/// `PingManager`.
pub struct PingManager {
    self_weak: Weak<PingManager>,
    config: SbProtocolConfig,
    // The reports that are being sent. The C++ set owns the loaders.
    safebrowsing_reports: RefCell<Vec<Rc<SimpleURLLoader>>>,
    url_loader_factory: RefCell<Rc<dyn SharedURLLoaderFactory>>,
    token_fetcher: RefCell<Option<Box<dyn SafeBrowsingTokenFetcher>>>,
    get_should_fetch_access_token: Rc<dyn Fn() -> bool>,
    webui_delegate: Rc<dyn WebUIDelegate>,
    ui_task_runner: TaskQueue,
    get_user_population_callback: Option<Rc<dyn Fn() -> ChromeUserPopulation>>,
    get_page_load_token_callback: Option<PageLoadTokenCallback>,
    hats_delegate: RefCell<Option<Box<dyn SafeBrowsingHatsDelegate>>>,
    persister: Persister,
    get_should_send_persisted_report: Rc<dyn Fn() -> bool>,
    // If set, called once the URL loader completes.
    on_url_loader_complete_callback: RefCell<Option<Box<dyn FnOnce()>>>,
    api_key_cache: Rc<dyn ApiKeyCache>,
    field_trial_lookup: Rc<dyn FieldTrialLookup>,
    histograms: Histograms,
}

impl PingManager {
    /// `PingManager::Create` and the constructor. Posts the read of the
    /// persisted reports, delayed, so that it does not run at startup.
    pub fn create(params: PingManagerParams) -> Rc<Self> {
        let histograms = Histograms::default();
        let persister = Persister::new(&params.persister_root_path, histograms.clone());
        let manager = Rc::new_cyclic(|self_weak| Self {
            self_weak: self_weak.clone(),
            config: params.config,
            safebrowsing_reports: RefCell::new(Vec::new()),
            url_loader_factory: RefCell::new(params.url_loader_factory),
            token_fetcher: RefCell::new(params.token_fetcher),
            get_should_fetch_access_token: params.get_should_fetch_access_token,
            webui_delegate: params.webui_delegate,
            ui_task_runner: params.ui_task_runner,
            get_user_population_callback: params.get_user_population_callback,
            get_page_load_token_callback: params.get_page_load_token_callback,
            hats_delegate: RefCell::new(params.hats_delegate),
            persister,
            get_should_send_persisted_report: params.get_should_send_persisted_report,
            on_url_loader_complete_callback: RefCell::new(None),
            api_key_cache: params.api_key_cache,
            field_trial_lookup: params.field_trial_lookup,
            histograms,
        });
        let weak = Rc::downgrade(&manager);
        manager.ui_task_runner.post_delayed(
            TimeDelta::from_secs(READ_PERSISTED_REPORTS_DELAY_SECONDS),
            move || {
                if let Some(manager) = weak.upgrade() {
                    manager.read_persisted_reports();
                }
            },
        );
        manager
    }

    /// The histograms that this manager records into.
    pub fn histograms(&self) -> &Histograms {
        &self.histograms
    }

    /// `ReportThreatDetails`: sends a detailed threat report after validating
    /// it, sanitizing the URLs and adding details. The result says whether the
    /// report was accepted for sending.
    pub fn report_threat_details(
        &self,
        mut report: Box<ClientSafeBrowsingReportRequest>,
    ) -> ReportThreatDetailsResult {
        let serialized_report = match self.finalize_and_serialize_report(&mut report) {
            Ok(serialized) => serialized,
            Err(result) => return result,
        };
        let report_type = report.r#type();

        let should_fetch = (self.get_should_fetch_access_token)();
        let fetcher_present = self.token_fetcher.borrow().is_some();
        if should_fetch && fetcher_present {
            let weak = self.self_weak.clone();
            let serialized = serialized_report.clone();
            let callback = Box::new(move |access_token: &str| {
                if let Some(manager) = weak.upgrade() {
                    manager.report_threat_details_on_got_access_token(
                        &serialized,
                        report_type,
                        access_token.as_bytes(),
                    );
                }
            });
            if let Some(fetcher) = self.token_fetcher.borrow_mut().as_mut() {
                fetcher.start(callback);
            }
        } else {
            // Without a fetcher, or when the user should not be asked for a token,
            // the report is sent with an empty access token.
            self.report_threat_details_on_got_access_token(&serialized_report, report_type, b"");
        }

        self.histograms.record(
            "SafeBrowsing.ClientSafeBrowsingReport.ReportType",
            i64::from(report_type.0),
        );
        if is_download_report(report_type) {
            self.histograms.record(
                "SafeBrowsing.ClientSafeBrowsingReport.DownloadReportSize",
                serialized_report.len() as i64,
            );
        }
        // Log this report on any open chrome://safe-browsing pages.
        let webui_delegate = Rc::clone(&self.webui_delegate);
        self.ui_task_runner.post(move || {
            webui_delegate.add_to_csbrrs_sent(report);
        });

        ReportThreatDetailsResult::Success
    }

    /// `PersistThreatDetailsAndReportOnNextStartup`: persists the report on disk
    /// and sends it on the next startup.
    pub fn persist_threat_details_and_report_on_next_startup(
        &self,
        mut report: Box<ClientSafeBrowsingReportRequest>,
    ) -> PersistThreatDetailsResult {
        self.sanitize_threat_details_report(&mut report);
        if !report.is_initialized() {
            return PersistThreatDetailsResult::SerializationError;
        }
        let serialized_report = report.encode();
        if serialized_report.is_empty() {
            return PersistThreatDetailsResult::EmptyReport;
        }
        self.persister.write_report(&serialized_report);
        PersistThreatDetailsResult::PersistTaskPosted
    }

    /// `AttachThreatDetailsAndLaunchSurvey`: launches a survey and attaches the
    /// threat details to the survey response.
    ///
    /// # Panics
    ///
    /// Panics if the report type is not one that a survey supports (the C++
    /// `CHECK`).
    pub fn attach_threat_details_and_launch_survey(
        &self,
        mut report: Box<ClientSafeBrowsingReportRequest>,
        is_tab_closed: bool,
    ) {
        let hats_delegate = self.hats_delegate.borrow();
        // Return early if the HaTS survey is disabled by policy.
        let Some(hats_delegate) = hats_delegate.as_ref() else {
            return;
        };
        let valid_report_types = [
            ClientSafeBrowsingReportRequest_ReportType::URL_CLIENT_SIDE_PHISHING,
            ClientSafeBrowsingReportRequest_ReportType::URL_PHISHING,
            ClientSafeBrowsingReportRequest_ReportType::URL_UNWANTED,
            ClientSafeBrowsingReportRequest_ReportType::URL_MALWARE,
        ];
        assert!(
            valid_report_types.contains(&report.r#type()),
            "the report type does not support a survey"
        );

        let Ok(serialized_report) = self.finalize_and_serialize_report(&mut report) else {
            return;
        };
        let url_encoded_serialized_report = base64url_encode(&serialized_report, true);

        let mut user_action = USER_ACTION_UNKNOWN;
        let mut learn_more_clicked = false;
        let mut show_more_clicked = false;
        let mut open_diagnostic_clicked = false;
        let mut report_phishing_error_clicked = false;
        let mut did_proceed_cmd = false;
        let mut did_dont_proceed_cmd = false;
        let mut did_close_without_ui_cmd = false;

        for interaction in &report.interstitial_interactions {
            let Some(command) = interaction.security_interstitial_interaction else {
                continue;
            };
            use SecurityInterstitialInteraction as Interaction;
            match command {
                Interaction::CMD_PROCEED => did_proceed_cmd = true,
                Interaction::CMD_DONT_PROCEED => did_dont_proceed_cmd = true,
                Interaction::CMD_CLOSE_INTERSTITIAL_WITHOUT_UI => did_close_without_ui_cmd = true,
                Interaction::CMD_OPEN_HELP_CENTER => learn_more_clicked = true,
                Interaction::CMD_SHOW_MORE_SECTION => show_more_clicked = true,
                Interaction::CMD_OPEN_DIAGNOSTIC => open_diagnostic_clicked = true,
                Interaction::CMD_REPORT_PHISHING_ERROR => report_phishing_error_clicked = true,
                _ => {}
            }
        }

        if did_proceed_cmd {
            user_action = USER_ACTION_PROCEED;
        } else if did_dont_proceed_cmd {
            user_action = USER_ACTION_DONT_PROCEED;
        } else if did_close_without_ui_cmd {
            user_action = if is_tab_closed {
                USER_ACTION_CLOSE_TAB
            } else {
                USER_ACTION_NAVIGATE_AWAY
            };
        } else if let Some(did_proceed) = report.did_proceed {
            user_action = if did_proceed {
                USER_ACTION_PROCEED
            } else {
                USER_ACTION_DONT_PROCEED
            };
        }

        let repeat_visit = report.repeat_visit();
        let mut time_warning_visible = String::new();
        if let Some(warning_shown_timestamp_msec) = report.warning_shown_timestamp_msec {
            let now_msec = (self.ui_task_runner.now() - Time::UNIX_EPOCH).in_millis();
            // The C++ subtraction can overflow for a timestamp far in the past or
            // future; here it saturates.
            let elapsed_ms = now_msec.saturating_sub(warning_shown_timestamp_msec);
            time_warning_visible = format!("{}ms", elapsed_ms.max(0));
        }

        let mut string_data = SurveyStringData::new();
        string_data.insert(FLAGGED_URL.to_string(), report.url().to_string());
        string_data.insert(MAIN_FRAME_URL.to_string(), report.page_url().to_string());
        string_data.insert(REFERRER_URL.to_string(), report.referrer_url().to_string());
        // Populated by ChromeSafeBrowsingHatsDelegateAndroid::LaunchRedWarningSurvey
        // on Android.
        string_data.insert(REFERRING_APP.to_string(), String::new());
        string_data.insert(REPORT_TYPE.to_string(), report.r#type().name().to_string());
        string_data.insert(TIME_WARNING_VISIBLE.to_string(), time_warning_visible);
        string_data.insert(USER_ACTION.to_string(), user_action.to_string());
        string_data.insert(
            USER_ACTIVITY_WITH_URLS.to_string(),
            url_encoded_serialized_report,
        );

        let mut bits_data = SurveyBitsData::new();
        bits_data.insert(LEARN_MORE_CLICKED.to_string(), learn_more_clicked);
        bits_data.insert(OPEN_DIAGNOSTIC.to_string(), open_diagnostic_clicked);
        bits_data.insert(REPEAT_VISIT.to_string(), repeat_visit);
        bits_data.insert(
            REPORT_PHISHING_ERROR_CLICKED.to_string(),
            report_phishing_error_clicked,
        );
        bits_data.insert(SHOW_MORE_CLICKED.to_string(), show_more_clicked);

        hats_delegate.launch_red_warning_survey(string_data, bits_data, is_tab_closed);
    }

    /// `SetURLLoaderFactoryForTesting`.
    pub fn set_url_loader_factory_for_testing(
        &self,
        url_loader_factory: Rc<dyn SharedURLLoaderFactory>,
    ) {
        *self.url_loader_factory.borrow_mut() = url_loader_factory;
    }

    /// `SetTokenFetcherForTesting`.
    pub fn set_token_fetcher_for_testing(
        &self,
        token_fetcher: Option<Box<dyn SafeBrowsingTokenFetcher>>,
    ) {
        *self.token_fetcher.borrow_mut() = token_fetcher;
    }

    /// `SetHatsDelegateForTesting`.
    pub fn set_hats_delegate_for_testing(
        &self,
        hats_delegate: Option<Box<dyn SafeBrowsingHatsDelegate>>,
    ) {
        *self.hats_delegate.borrow_mut() = hats_delegate;
    }

    /// `SetOnURLLoaderCompleteCallbackForTesting`.
    pub fn set_on_url_loader_complete_callback_for_testing(&self, callback: Box<dyn FnOnce()>) {
        *self.on_url_loader_complete_callback.borrow_mut() = Some(callback);
    }

    /// `ThreatDetailsUrl`: the URL for reporting threat details.
    fn threat_details_url(&self) -> GURL {
        let url = SbProtocolManagerUtil::get_report_url(
            &self.config,
            "clientreport/malware",
            self.api_key_cache.as_ref(),
            None,
            false,
        );
        parse_gurl(&url)
    }

    /// `ReportThreatDetailsOnGotAccessToken`: attaches the token and sends the
    /// report. The report type is for logging.
    fn report_threat_details_on_got_access_token(
        &self,
        serialized_report: &[u8],
        report_type: ClientSafeBrowsingReportRequest_ReportType,
        access_token: &[u8],
    ) {
        let report_url = self.threat_details_url();
        let mut resource_request = ResourceRequest {
            url: report_url.clone(),
            load_flags: LOAD_DISABLE_CACHE,
            method: b"POST".to_vec(),
            site_for_cookies: SiteForCookies::from_url(
                &url_parse_s1::Url::default(),
                &RuleList::new(&[], &[]),
                &report_url,
            ),
            ..ResourceRequest::default()
        };

        if !access_token.is_empty() {
            set_access_token(&mut resource_request, access_token);
        }
        self.histograms.record(
            "SafeBrowsing.ClientSafeBrowsingReport.RequestHasToken",
            i64::from(!access_token.is_empty()),
        );

        let loader = Rc::new(SimpleURLLoader::create(
            self.ui_task_runner.clone(),
            Box::new(resource_request),
            traffic_annotation(),
        ));
        loader.attach_string_for_upload(
            serialized_report.to_vec(),
            Some(b"application/octet-stream"),
        );

        let has_access_token = !access_token.is_empty();
        let weak_manager = self.self_weak.clone();
        let weak_loader = Rc::downgrade(&loader);
        let factory = self.url_loader_factory.borrow().clone();
        loader.download_headers_only(
            Some(factory),
            Box::new(move |headers: Option<MojomHttpResponseHeaders>| {
                let (Some(manager), Some(source)) = (weak_manager.upgrade(), weak_loader.upgrade())
                else {
                    return;
                };
                let headers = headers.map(|raw| parse_response_headers(&raw.headers));
                manager.on_threat_details_report_url_loader_complete(
                    &source,
                    has_access_token,
                    report_type,
                    headers,
                );
            }),
        );
        self.safebrowsing_reports.borrow_mut().push(loader);
    }

    /// `FinalizeAndSerializeReport`: adds the population to the report, then
    /// serializes it.
    fn finalize_and_serialize_report(
        &self,
        report: &mut ClientSafeBrowsingReportRequest,
    ) -> Result<Vec<u8>, ReportThreatDetailsResult> {
        self.sanitize_threat_details_report(report);
        if let Some(population_callback) = &self.get_user_population_callback {
            let mut population = population_callback();
            // The experiment status of the SBv5 lists, which goes when the feature launches (crbug.com/372395685).
            get_experiment_status(
                &[&LOCAL_LISTS_USE_S_BV5],
                self.field_trial_lookup.as_ref(),
                &mut population,
            );
            report.population = Some(population);
        }
        if let Some(page_load_token_callback) = &self.get_page_load_token_callback {
            let token = page_load_token_callback(&parse_gurl(report.page_url()));
            report
                .population
                .get_or_insert_with(ChromeUserPopulation::default)
                .page_load_tokens
                .push(token);
        }

        if !report.is_initialized() {
            return Err(ReportThreatDetailsResult::SerializationError);
        }
        let serialized_report = report.encode();
        if serialized_report.is_empty() {
            return Err(ReportThreatDetailsResult::EmptyReport);
        }
        Ok(serialized_report)
    }

    /// `SanitizeThreatDetailsReport`: removes the user name and password from
    /// the URLs of the report.
    fn sanitize_threat_details_report(&self, report: &mut ClientSafeBrowsingReportRequest) {
        if let Some(url) = &mut report.url {
            *url = get_sanitized_url_spec(url);
        }
        if let Some(page_url) = &mut report.page_url {
            *page_url = get_sanitized_url_spec(page_url);
        }
        if let Some(referrer_url) = &mut report.referrer_url {
            *referrer_url = get_sanitized_url_spec(referrer_url);
        }
        for resource in &mut report.resources {
            if let Some(url) = &mut resource.url {
                *url = get_sanitized_url_spec(url);
            }
        }
    }

    /// `ReadPersistedReports`: reads the persisted reports on the background
    /// path, then calls [`Self::on_read_persisted_reports_done`].
    fn read_persisted_reports(&self) {
        let serialized_reports = self.persister.read_and_delete_reports();
        self.on_read_persisted_reports_done(serialized_reports);
    }

    /// `OnReadPersistedReportsDone`: sends the persisted reports, if the user
    /// has opted in to send them.
    fn on_read_persisted_reports_done(&self, serialized_reports: Vec<Vec<u8>>) {
        if !(self.get_should_send_persisted_report)() {
            return;
        }
        for serialized_report in serialized_reports {
            if serialized_report.is_empty() {
                continue;
            }
            if let Ok(report) = ClientSafeBrowsingReportRequest::decode(&serialized_report) {
                self.report_threat_details(Box::new(report));
            }
        }
    }

    /// `OnThreatDetailsReportURLLoaderComplete`: records the result, then
    /// completes the request.
    fn on_threat_details_report_url_loader_complete(
        &self,
        source: &Rc<SimpleURLLoader>,
        has_access_token: bool,
        report_type: ClientSafeBrowsingReportRequest_ReportType,
        headers: Option<HttpResponseHeaders>,
    ) {
        let response_code = headers
            .as_ref()
            .map_or(0, HttpResponseHeaders::response_code);
        let net_error = source.net_error();
        let metric = "SafeBrowsing.ClientSafeBrowsingReport.NetworkResult";
        let access_token_suffix = if has_access_token {
            ".YesAccessToken"
        } else {
            ".NoAccessToken"
        };
        let report_type_suffix = format!(".{}", report_type_suffix(report_type));
        record_http_response_or_error_code(&self.histograms, metric, net_error, response_code);
        record_http_response_or_error_code(
            &self.histograms,
            &format!("{metric}{access_token_suffix}"),
            net_error,
            response_code,
        );
        record_http_response_or_error_code(
            &self.histograms,
            &format!("{metric}{report_type_suffix}"),
            net_error,
            response_code,
        );
        if response_code == HttpStatusCode::HTTP_BAD_REQUEST.0 {
            self.histograms.record(
                "SafeBrowsing.ClientSafeBrowsingReport.BadRequestReportType",
                i64::from(report_type.0),
            );
        }
        self.histograms.record(
            "SafeBrowsing.ClientSafeBrowsingReport.ResponseReceived",
            i64::from(report_type.0),
        );
        if net_error == net_base_s2::net_error_list::OK
            && response_code == HttpStatusCode::HTTP_OK.0
        {
            self.histograms.record(
                "SafeBrowsing.ClientSafeBrowsingReport.ResponseSuccessful",
                i64::from(report_type.0),
            );
        }

        self.on_url_loader_complete(source);
    }

    /// `OnURLLoaderComplete`: removes the loader from the outstanding requests,
    /// then runs the test callback.
    ///
    /// # Panics
    ///
    /// Panics if `source` is not an outstanding request (the C++ `CHECK`).
    fn on_url_loader_complete(&self, source: &Rc<SimpleURLLoader>) {
        let removed = {
            let mut reports = self.safebrowsing_reports.borrow_mut();
            let position = reports.iter().position(|loader| Rc::ptr_eq(loader, source));
            match position {
                Some(index) => reports.remove(index),
                None => panic!("the loader is not an outstanding report"),
            }
        };
        // The loader is dropped here, after the borrow ends.
        drop(removed);
        let callback = self.on_url_loader_complete_callback.borrow_mut().take();
        if let Some(callback) = callback {
            callback();
        }
    }
}

/// The traffic annotation of the report requests.
fn traffic_annotation() -> MojomMutableNetworkTrafficAnnotationTag {
    let tag = define_network_traffic_annotation(
        StringLiteralToHash::new("safe_browsing_extended_reporting"),
        TRAFFIC_ANNOTATION_TEXT,
    );
    // The mojom tag keeps the hash as an unsigned number of the same bits.
    MojomMutableNetworkTrafficAnnotationTag {
        unique_id_hash_code: tag.unique_id_hash_code as u32,
    }
}

/// `IsDownloadReport`: whether the type is about a download.
fn is_download_report(report_type: ClientSafeBrowsingReportRequest_ReportType) -> bool {
    matches!(
        report_type,
        ClientSafeBrowsingReportRequest_ReportType::DANGEROUS_DOWNLOAD_RECOVERY
            | ClientSafeBrowsingReportRequest_ReportType::DANGEROUS_DOWNLOAD_WARNING
            | ClientSafeBrowsingReportRequest_ReportType::DANGEROUS_DOWNLOAD_BY_API
            | ClientSafeBrowsingReportRequest_ReportType::DANGEROUS_DOWNLOAD_OPENED
            | ClientSafeBrowsingReportRequest_ReportType::DANGEROUS_DOWNLOAD_AUTO_DELETED
            | ClientSafeBrowsingReportRequest_ReportType::DANGEROUS_DOWNLOAD_PROFILE_CLOSED
            | ClientSafeBrowsingReportRequest_ReportType::DANGEROUS_DOWNLOAD_WARNING_ANDROID
    )
}

/// `GetReportTypeSuffix`: the name of the report type, as used in histogram
/// names. The deprecated types and unknown numbers give `"Unknown"`, where the
/// C++ reaches `NOTREACHED()` or has no return.
fn report_type_suffix(report_type: ClientSafeBrowsingReportRequest_ReportType) -> &'static str {
    use ClientSafeBrowsingReportRequest_ReportType as T;
    match report_type {
        T::UNKNOWN => "Unknown",
        T::URL_PHISHING => "URLPhishing",
        T::URL_MALWARE => "URLMalware",
        T::URL_UNWANTED => "URLUnwanted",
        T::URL_CLIENT_SIDE_PHISHING => "URLClientSidePhishing",
        T::DANGEROUS_DOWNLOAD_RECOVERY => "DangerousDownloadRecovery",
        T::DANGEROUS_DOWNLOAD_WARNING => "DangerousDownloadWarning",
        T::DANGEROUS_DOWNLOAD_BY_API => "DangerousDownloadByAPI",
        T::URL_PASSWORD_PROTECTION_PHISHING => "URLPasswordProtectionPhishing",
        T::DANGEROUS_DOWNLOAD_OPENED => "DangerousDownloadOpened",
        T::AD_SAMPLE => "AdSample",
        T::URL_SUSPICIOUS => "URLSuspicious",
        T::BILLING => "URLBilling",
        T::APK_DOWNLOAD => "APKDownload",
        T::PHISHY_SITE_INTERACTIONS => "PhishySiteInteractions",
        T::WARNING_SHOWN => "WarningShown",
        T::NOTIFICATION_PERMISSION_ACCEPTED => "NotificationPermissionAccepted",
        T::DANGEROUS_DOWNLOAD_AUTO_DELETED => "DangerousDownloadAutoDeleted",
        T::DANGEROUS_DOWNLOAD_PROFILE_CLOSED => "DangerousDownloadProfileClosed",
        T::URL_REALTIME_AND_HASH_REALTIME_DISCREPANCY => "URLRealTimeAndHashRealTimeDiscrepancy",
        T::DANGEROUS_DOWNLOAD_WARNING_ANDROID => "DangerousDownloadWarningAndroid",
        T::SERVICE_WORKER_BEHAVIOR => "ServiceWorkerBehavior",
        _ => "Unknown",
    }
}

/// `GetSanitizedUrl(const GURL& url)`: the URL without its user name and
/// password.
fn get_sanitized_url(url: &GURL) -> GURL {
    let mut replacements = url_s1::url_canon::Replacements::<u8>::new(
        url.spec(),
        url.parsed_for_possibly_invalid_spec(),
    );
    replacements.clear_username();
    replacements.clear_password();
    let deps = url_parse_s1::Url::default();
    url.replace_components(&deps, &replacements)
}

/// `GetSanitizedUrl(const std::string& url_spec)`: the spec of the URL without
/// its user name and password. An invalid URL gives the empty string.
fn get_sanitized_url_spec(url_spec: &str) -> String {
    let url = get_sanitized_url(&parse_gurl(url_spec));
    String::from_utf8_lossy(url.spec()).into_owned()
}

/// The dependencies of `HttpResponseHeaders` that the loader does not use. Only
/// the response code is read, from the status line, as in `SimpleURLLoader`.
struct StatusLineOnlyDeps;

impl ResponseHeadersDeps for StatusLineOnlyDeps {
    fn time_from_utc_string(&self, _text: &[u8]) -> Option<Time> {
        None
    }
    fn time_from_string(&self, _text: &[u8]) -> Option<Time> {
        None
    }
    fn parse_content_type(
        &self,
        _value: &[u8],
        mime_type: &mut Vec<u8>,
        charset: &mut Vec<u8>,
        had_charset: &mut bool,
    ) {
        mime_type.clear();
        charset.clear();
        *had_charset = false;
    }
    fn cache_control_immutable_enabled(&self) -> bool {
        false
    }
    fn record_enumeration(
        &self,
        _histogram: &str,
        _sample: HttpStatusCode,
        _boundary: HttpStatusCode,
    ) {
    }
}

/// Parses the serialized header block that the loader gives.
fn parse_response_headers(raw: &[u8]) -> HttpResponseHeaders {
    HttpResponseHeaders::new(&StatusLineOnlyDeps, raw)
}

#[cfg(test)]
mod tests {
    use super::*;

    use chromium_base::feature::Feature;
    use chromium_base::strings::{base64url_decode, Base64UrlDecodePolicy};
    use chromium_mojom::bindings::{PendingReceiver, PendingRemote};
    use chromium_mojom::services::network::public::mojom::mutable_network_traffic_annotation_tag::MutableNetworkTrafficAnnotationTag as MutableTag;
    use chromium_mojom::services::network::public::mojom::url_loader::{
        URLLoader, URLLoaderClient,
    };
    use chromium_mojom::services::network::public::mojom::url_loader_factory::URLLoaderFactory;
    use chromium_mojom::services::network::public::mojom::url_request::URLRequest;
    use chromium_proto::components::safe_browsing::core::common::proto::csd::{
        ChromeUserPopulation_UserPopulation,
        ClientSafeBrowsingReportRequest_InterstitialInteraction,
        ClientSafeBrowsingReportRequest_Resource,
    };
    use components_safe_browsing_s3::user_population::FieldTrialGroup;
    use google_apis_gaia_s1::google_api_keys::OAuth2Client;
    use services_network_s1::shared_url_loader_factory::PendingSharedURLLoaderFactory;
    use std::cell::{Cell, RefCell};

    /// The client of the tests: `GetTestSBProtocolConfig()`.
    fn test_config() -> SbProtocolConfig {
        SbProtocolConfig::new("unittest", false, "test_key_param", "1.0")
    }

    /// The factory of the tests that must not send a request.
    struct NoNetwork;

    impl URLLoaderFactory for NoNetwork {
        fn create_loader_and_start(
            &self,
            _loader: PendingReceiver<dyn URLLoader>,
            _request_id: i32,
            _options: u32,
            _request: URLRequest,
            _client: PendingRemote<dyn URLLoaderClient>,
            _traffic_annotation: MutableTag,
        ) {
            panic!("this test must not send a request");
        }

        fn clone(&self, _factory: PendingReceiver<dyn URLLoaderFactory>) {}
    }

    impl SharedURLLoaderFactory for NoNetwork {
        fn clone_pending(&self) -> Box<dyn PendingSharedURLLoaderFactory> {
            panic!("the factory is not cloned in these tests");
        }
    }

    /// No API key is configured, so the report URL has no `key` parameter.
    struct NoApiKey;

    macro_rules! empty_api_keys {
        ($($name:ident),* $(,)?) => {
            $(fn $name(&self) -> &str {
                ""
            })*
        };
    }

    impl ApiKeyCache for NoApiKey {
        fn has_api_key_configured(&self) -> bool {
            false
        }

        fn has_oauth_client_configured(&self) -> bool {
            false
        }

        fn get_client_id(&self, _client: OAuth2Client) -> &str {
            ""
        }

        fn get_client_secret(&self, _client: OAuth2Client) -> &str {
            ""
        }

        fn is_google_chrome_api_key_used(&self) -> bool {
            false
        }

        fn set_api_key(&mut self, _api_key: &str) {}

        fn set_client_id(&mut self, _client: OAuth2Client, _client_id: &str) {}

        fn set_client_secret(&mut self, _client: OAuth2Client, _client_secret: &str) {}

        empty_api_keys!(
            api_key,
            api_key_non_stable,
            api_key_remoting,
            api_key_soda,
            api_key_partial_translate,
            api_key_sharing,
            api_key_read_aloud,
            api_key_fresnel,
            api_key_boca,
            api_key_cros_system_geo,
            api_key_cros_chrome_geo,
            cdm_server_certificate,
            metrics_key,
        );
    }

    /// No field trial is active.
    struct NoFieldTrials;

    impl FieldTrialLookup for NoFieldTrials {
        fn get_field_trial(&self, _feature: &Feature) -> Option<FieldTrialGroup> {
            None
        }
    }

    /// What the survey delegate received.
    #[derive(Default)]
    struct SurveyState {
        string_data: SurveyStringData,
        bits_data: SurveyBitsData,
        is_tab_closed: bool,
    }

    /// The HaTS delegate of the tests. It keeps what it is given, so that the
    /// test can read it after the manager has been used.
    struct FakeHats(Rc<RefCell<SurveyState>>);

    impl SafeBrowsingHatsDelegate for FakeHats {
        fn launch_red_warning_survey(
            &self,
            product_specific_string_data: SurveyStringData,
            product_specific_bits_data: SurveyBitsData,
            is_tab_closed: bool,
        ) {
            let mut state = self.0.borrow_mut();
            state.string_data = product_specific_string_data;
            state.bits_data = product_specific_bits_data;
            state.is_tab_closed = is_tab_closed;
        }
    }

    /// Counts the reports that are shown on the WebUI.
    #[derive(Default)]
    struct WebUi(Cell<usize>);

    impl WebUIDelegate for WebUi {
        fn add_to_csbrrs_sent(&self, _csbrr: Box<ClientSafeBrowsingReportRequest>) {
            self.0.set(self.0.get() + 1);
        }
    }

    /// The parameters of a manager for one test.
    fn params(
        persister_root_path: PathBuf,
        hats_delegate: Option<Box<dyn SafeBrowsingHatsDelegate>>,
        user_population: Option<Rc<dyn Fn() -> ChromeUserPopulation>>,
        page_load_token: Option<PageLoadTokenCallback>,
    ) -> PingManagerParams {
        let webui: Rc<dyn WebUIDelegate> = Rc::new(WebUi::default());
        PingManagerParams {
            config: test_config(),
            url_loader_factory: Rc::new(NoNetwork),
            token_fetcher: None,
            get_should_fetch_access_token: Rc::new(|| false),
            webui_delegate: webui,
            ui_task_runner: TaskQueue::default(),
            get_user_population_callback: user_population,
            get_page_load_token_callback: page_load_token,
            hats_delegate,
            persister_root_path,
            get_should_send_persisted_report: Rc::new(|| false),
            api_key_cache: Rc::new(NoApiKey),
            field_trial_lookup: Rc::new(NoFieldTrials),
        }
    }

    /// A manager with no callbacks and no survey delegate.
    fn plain_manager() -> Rc<PingManager> {
        PingManager::create(params(PathBuf::new(), None, None, None))
    }

    /// A report of one type, with no other fields.
    fn report_of_type(
        report_type: ClientSafeBrowsingReportRequest_ReportType,
    ) -> ClientSafeBrowsingReportRequest {
        ClientSafeBrowsingReportRequest {
            r#type: Some(report_type),
            ..Default::default()
        }
    }

    /// An interstitial interaction with one command.
    fn interaction(
        command: SecurityInterstitialInteraction,
    ) -> ClientSafeBrowsingReportRequest_InterstitialInteraction {
        ClientSafeBrowsingReportRequest_InterstitialInteraction {
            security_interstitial_interaction: Some(command),
            ..Default::default()
        }
    }

    /// `operator[]` of the C++ survey maps: a missing string is empty.
    fn string_of(state: &SurveyState, key: &str) -> String {
        state.string_data.get(key).cloned().unwrap_or_default()
    }

    /// `operator[]` of the C++ survey maps: a missing bit is false.
    fn bit_of(state: &SurveyState, key: &str) -> bool {
        state.bits_data.get(key).copied().unwrap_or(false)
    }

    /// `RunAttachThreatDetailsAndLaunchSurvey` with the given callbacks. Returns
    /// what the survey delegate received.
    fn run_survey_with(
        report: ClientSafeBrowsingReportRequest,
        is_tab_closed: bool,
        user_population: Option<Rc<dyn Fn() -> ChromeUserPopulation>>,
        page_load_token: Option<PageLoadTokenCallback>,
    ) -> Rc<RefCell<SurveyState>> {
        let state = Rc::new(RefCell::new(SurveyState::default()));
        let hats: Box<dyn SafeBrowsingHatsDelegate> = Box::new(FakeHats(Rc::clone(&state)));
        let manager = PingManager::create(params(
            PathBuf::new(),
            Some(hats),
            user_population,
            page_load_token,
        ));
        manager.attach_threat_details_and_launch_survey(Box::new(report), is_tab_closed);
        state
    }

    /// `RunAttachThreatDetailsAndLaunchSurvey`: a population and a page load
    /// token that are empty.
    fn run_survey(
        report: ClientSafeBrowsingReportRequest,
        is_tab_closed: bool,
    ) -> Rc<RefCell<SurveyState>> {
        let population: Rc<dyn Fn() -> ChromeUserPopulation> =
            Rc::new(ChromeUserPopulation::default);
        let page_load_token: PageLoadTokenCallback =
            Rc::new(|_url: &GURL| ChromeUserPopulation_PageLoadToken::default());
        run_survey_with(
            report,
            is_tab_closed,
            Some(population),
            Some(page_load_token),
        )
    }

    /// A unique directory for the files of one test.
    fn temp_root(test_name: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!(
            "ping-manager-test-{}-{test_name}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&root);
        root
    }

    #[test]
    fn test_threat_details_url() {
        let manager = plain_manager();
        assert_eq!(
            manager.threat_details_url().spec(),
            b"https://safebrowsing.google.com/safebrowsing/clientreport/malware?client=unittest&appver=1.0&pver=4.0"
        );
    }

    #[test]
    fn test_report_threat_details_empty_report() {
        let manager = plain_manager();
        let result = manager.report_threat_details(Box::default());
        assert_eq!(result, ReportThreatDetailsResult::EmptyReport);
    }

    #[test]
    fn test_sanitize_threat_details_report() {
        let manager = plain_manager();

        // Blank report.
        let mut report = ClientSafeBrowsingReportRequest::default();
        manager.sanitize_threat_details_report(&mut report);
        assert_eq!(report.url(), "");

        // One field needs sanitizing.
        let mut report = ClientSafeBrowsingReportRequest {
            url: Some("http://user1:pass2@some.url.com/".to_string()),
            page_url: Some("http://some.page.url.com/".to_string()),
            ..Default::default()
        };
        manager.sanitize_threat_details_report(&mut report);
        assert_eq!(report.url(), "http://some.url.com/");
        assert_eq!(report.page_url(), "http://some.page.url.com/");

        // Multiple fields need sanitizing.
        let mut report = ClientSafeBrowsingReportRequest {
            url: Some("http://user1:pass2@some.url.com/".to_string()),
            page_url: Some("http://u1:p2@some.page.url.com/".to_string()),
            referrer_url: Some("http://a:b@some.referrer.url.com/".to_string()),
            resources: vec![
                ClientSafeBrowsingReportRequest_Resource {
                    url: Some("http://c:d@first.resource.com/".to_string()),
                    ..Default::default()
                },
                // The second resource has a blank URL.
                ClientSafeBrowsingReportRequest_Resource::default(),
                ClientSafeBrowsingReportRequest_Resource {
                    url: Some("http://e:f@third.resource.com/".to_string()),
                    ..Default::default()
                },
            ],
            ..Default::default()
        };
        manager.sanitize_threat_details_report(&mut report);
        assert_eq!(report.url(), "http://some.url.com/");
        assert_eq!(report.page_url(), "http://some.page.url.com/");
        assert_eq!(report.referrer_url(), "http://some.referrer.url.com/");
        assert_eq!(report.resources[0].url(), "http://first.resource.com/");
        assert_eq!(report.resources[1].url(), "");
        assert_eq!(report.resources[2].url(), "http://third.resource.com/");
    }

    #[test]
    fn persist_threat_details_at_shutdown() {
        let root = temp_root("persist_threat_details_at_shutdown");
        let manager = PingManager::create(params(root.clone(), None, None, None));
        let report = ClientSafeBrowsingReportRequest {
            r#type: Some(
                ClientSafeBrowsingReportRequest_ReportType::DANGEROUS_DOWNLOAD_PROFILE_CLOSED,
            ),
            url: Some("https://some.url.com/".to_string()),
            ..Default::default()
        };

        let result = manager.persist_threat_details_and_report_on_next_startup(Box::new(report));
        assert_eq!(result, PersistThreatDetailsResult::PersistTaskPosted);

        let dir = root.join(PERSISTER_DIR_NAME);
        assert!(dir.is_dir());
        let files: Vec<PathBuf> = std::fs::read_dir(&dir)
            .expect("the directory is readable")
            .flatten()
            .map(|entry| entry.path())
            .collect();
        assert_eq!(files.len(), 1);
        let bytes = std::fs::read(&files[0]).expect("the file is readable");
        let persisted = ClientSafeBrowsingReportRequest::decode(&bytes).expect("the report parses");
        assert_eq!(
            persisted.r#type(),
            ClientSafeBrowsingReportRequest_ReportType::DANGEROUS_DOWNLOAD_PROFILE_CLOSED
        );
        assert_eq!(persisted.url(), "https://some.url.com/");
        assert_eq!(
            manager
                .histograms()
                .samples("SafeBrowsing.ClientSafeBrowsingReport.PersisterWriteResult"),
            vec![WriteResult::Success as i64]
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn persist_threat_details_at_shutdown_empty_report() {
        let manager = plain_manager();
        let result = manager.persist_threat_details_and_report_on_next_startup(Box::default());
        assert_eq!(result, PersistThreatDetailsResult::EmptyReport);
    }

    #[test]
    fn attach_threat_details_and_launch_survey() {
        let report = ClientSafeBrowsingReportRequest {
            url: Some("http://url.com".to_string()),
            page_url: Some("http://page-url.com".to_string()),
            referrer_url: Some("http://referrer-url.com".to_string()),
            ..report_of_type(ClientSafeBrowsingReportRequest_ReportType::URL_CLIENT_SIDE_PHISHING)
        };
        let population: Rc<dyn Fn() -> ChromeUserPopulation> = Rc::new(|| ChromeUserPopulation {
            user_population: Some(ChromeUserPopulation_UserPopulation::SAFE_BROWSING),
            ..Default::default()
        });
        let page_load_token: PageLoadTokenCallback =
            Rc::new(|_url: &GURL| ChromeUserPopulation_PageLoadToken {
                token_value: Some(b"testing_page_load_token".to_vec()),
                ..Default::default()
            });
        let state = run_survey_with(report, false, Some(population), Some(page_load_token));
        let state = state.borrow();

        let serialized = base64url_decode(
            &string_of(&state, USER_ACTIVITY_WITH_URLS),
            Base64UrlDecodePolicy::IgnorePadding,
        )
        .expect("the serialized report is base64url");
        let actual = ClientSafeBrowsingReportRequest::decode(&serialized)
            .expect("the serialized report parses");
        assert_eq!(
            actual.r#type(),
            ClientSafeBrowsingReportRequest_ReportType::URL_CLIENT_SIDE_PHISHING
        );
        let actual_population = actual.population().clone();
        assert_eq!(
            actual_population.user_population(),
            ChromeUserPopulation_UserPopulation::SAFE_BROWSING
        );
        assert_eq!(
            actual_population.page_load_tokens[0].token_value(),
            &b"testing_page_load_token"[..]
        );

        assert_eq!(state.string_data.len(), 8);
        assert_eq!(state.bits_data.len(), 5);
        assert_eq!(string_of(&state, FLAGGED_URL), "http://url.com/");
        assert_eq!(string_of(&state, MAIN_FRAME_URL), "http://page-url.com/");
        assert_eq!(string_of(&state, REFERRER_URL), "http://referrer-url.com/");
        assert_eq!(string_of(&state, USER_ACTION), USER_ACTION_UNKNOWN);
        assert!(!bit_of(&state, LEARN_MORE_CLICKED));
        assert!(!bit_of(&state, SHOW_MORE_CLICKED));
        assert!(!bit_of(&state, OPEN_DIAGNOSTIC));
        assert!(!bit_of(&state, REPORT_PHISHING_ERROR_CLICKED));
        assert!(!bit_of(&state, REPEAT_VISIT));
        assert_eq!(string_of(&state, REPORT_TYPE), "URL_CLIENT_SIDE_PHISHING");
    }

    #[test]
    fn attach_threat_details_and_launch_survey_proceed() {
        let report = ClientSafeBrowsingReportRequest {
            did_proceed: Some(true),
            ..report_of_type(ClientSafeBrowsingReportRequest_ReportType::URL_CLIENT_SIDE_PHISHING)
        };
        let state = run_survey(report, false);
        let state = state.borrow();
        assert!(!bit_of(&state, LEARN_MORE_CLICKED));
        assert_eq!(string_of(&state, USER_ACTION), USER_ACTION_PROCEED);
    }

    #[test]
    fn attach_threat_details_and_launch_survey_dont_proceed() {
        let report = ClientSafeBrowsingReportRequest {
            did_proceed: Some(false),
            ..report_of_type(ClientSafeBrowsingReportRequest_ReportType::URL_CLIENT_SIDE_PHISHING)
        };
        let state = run_survey(report, false);
        let state = state.borrow();
        assert!(!bit_of(&state, LEARN_MORE_CLICKED));
        assert_eq!(string_of(&state, USER_ACTION), USER_ACTION_DONT_PROCEED);
    }

    #[test]
    fn attach_threat_details_and_launch_survey_interaction_proceed() {
        let report = ClientSafeBrowsingReportRequest {
            did_proceed: Some(false),
            interstitial_interactions: vec![interaction(
                SecurityInterstitialInteraction::CMD_PROCEED,
            )],
            ..report_of_type(ClientSafeBrowsingReportRequest_ReportType::URL_CLIENT_SIDE_PHISHING)
        };
        let state = run_survey(report, false);
        let state = state.borrow();
        assert!(!bit_of(&state, LEARN_MORE_CLICKED));
        assert_eq!(string_of(&state, USER_ACTION), USER_ACTION_PROCEED);
    }

    #[test]
    fn attach_threat_details_and_launch_survey_interaction_dont_proceed() {
        let report = ClientSafeBrowsingReportRequest {
            interstitial_interactions: vec![interaction(
                SecurityInterstitialInteraction::CMD_DONT_PROCEED,
            )],
            ..report_of_type(ClientSafeBrowsingReportRequest_ReportType::URL_CLIENT_SIDE_PHISHING)
        };
        let state = run_survey(report, false);
        let state = state.borrow();
        assert!(!bit_of(&state, LEARN_MORE_CLICKED));
        assert_eq!(string_of(&state, USER_ACTION), USER_ACTION_DONT_PROCEED);
    }

    #[test]
    fn attach_threat_details_and_launch_survey_interaction_proceed_overrides_close() {
        let report = ClientSafeBrowsingReportRequest {
            interstitial_interactions: vec![
                interaction(SecurityInterstitialInteraction::CMD_CLOSE_INTERSTITIAL_WITHOUT_UI),
                interaction(SecurityInterstitialInteraction::CMD_PROCEED),
            ],
            ..report_of_type(ClientSafeBrowsingReportRequest_ReportType::URL_CLIENT_SIDE_PHISHING)
        };
        let state = run_survey(report, true);
        assert_eq!(string_of(&state.borrow(), USER_ACTION), USER_ACTION_PROCEED);
    }

    #[test]
    fn attach_threat_details_and_launch_survey_interaction_dont_proceed_overrides_close() {
        let report = ClientSafeBrowsingReportRequest {
            interstitial_interactions: vec![
                interaction(SecurityInterstitialInteraction::CMD_CLOSE_INTERSTITIAL_WITHOUT_UI),
                interaction(SecurityInterstitialInteraction::CMD_DONT_PROCEED),
            ],
            ..report_of_type(ClientSafeBrowsingReportRequest_ReportType::URL_CLIENT_SIDE_PHISHING)
        };
        let state = run_survey(report, true);
        assert_eq!(
            string_of(&state.borrow(), USER_ACTION),
            USER_ACTION_DONT_PROCEED
        );
    }

    #[test]
    fn attach_threat_details_and_launch_survey_interaction_close_tab() {
        let report = ClientSafeBrowsingReportRequest {
            did_proceed: Some(false),
            interstitial_interactions: vec![interaction(
                SecurityInterstitialInteraction::CMD_CLOSE_INTERSTITIAL_WITHOUT_UI,
            )],
            ..report_of_type(ClientSafeBrowsingReportRequest_ReportType::URL_CLIENT_SIDE_PHISHING)
        };
        let state = run_survey(report, true);
        let state = state.borrow();
        assert!(!bit_of(&state, LEARN_MORE_CLICKED));
        assert_eq!(string_of(&state, USER_ACTION), USER_ACTION_CLOSE_TAB);
        assert!(state.is_tab_closed);
    }

    #[test]
    fn attach_threat_details_and_launch_survey_interaction_navigate_away() {
        let report = ClientSafeBrowsingReportRequest {
            did_proceed: Some(false),
            interstitial_interactions: vec![interaction(
                SecurityInterstitialInteraction::CMD_CLOSE_INTERSTITIAL_WITHOUT_UI,
            )],
            ..report_of_type(ClientSafeBrowsingReportRequest_ReportType::URL_CLIENT_SIDE_PHISHING)
        };
        let state = run_survey(report, false);
        let state = state.borrow();
        assert!(!bit_of(&state, LEARN_MORE_CLICKED));
        assert_eq!(string_of(&state, USER_ACTION), USER_ACTION_NAVIGATE_AWAY);
    }

    #[test]
    fn attach_threat_details_and_launch_survey_interaction_learn_more() {
        let report = ClientSafeBrowsingReportRequest {
            interstitial_interactions: vec![interaction(
                SecurityInterstitialInteraction::CMD_OPEN_HELP_CENTER,
            )],
            ..report_of_type(ClientSafeBrowsingReportRequest_ReportType::URL_CLIENT_SIDE_PHISHING)
        };
        let state = run_survey(report, false);
        let state = state.borrow();
        assert!(bit_of(&state, LEARN_MORE_CLICKED));
        assert_eq!(string_of(&state, USER_ACTION), USER_ACTION_UNKNOWN);
    }

    #[test]
    fn attach_threat_details_and_launch_survey_interaction_show_more() {
        let report = ClientSafeBrowsingReportRequest {
            url: Some("http://url.com".to_string()),
            page_url: Some("http://page-url.com".to_string()),
            referrer_url: Some("http://referrer-url.com".to_string()),
            interstitial_interactions: vec![interaction(
                SecurityInterstitialInteraction::CMD_SHOW_MORE_SECTION,
            )],
            ..report_of_type(ClientSafeBrowsingReportRequest_ReportType::URL_CLIENT_SIDE_PHISHING)
        };
        let state = run_survey(report, false);
        let state = state.borrow();
        assert!(bit_of(&state, SHOW_MORE_CLICKED));
        assert!(!bit_of(&state, OPEN_DIAGNOSTIC));
        assert!(!bit_of(&state, REPORT_PHISHING_ERROR_CLICKED));
    }

    #[test]
    fn attach_threat_details_and_launch_survey_interaction_open_diagnostic() {
        let report = ClientSafeBrowsingReportRequest {
            url: Some("http://url.com".to_string()),
            page_url: Some("http://page-url.com".to_string()),
            referrer_url: Some("http://referrer-url.com".to_string()),
            interstitial_interactions: vec![interaction(
                SecurityInterstitialInteraction::CMD_OPEN_DIAGNOSTIC,
            )],
            ..report_of_type(ClientSafeBrowsingReportRequest_ReportType::URL_CLIENT_SIDE_PHISHING)
        };
        let state = run_survey(report, false);
        let state = state.borrow();
        assert!(!bit_of(&state, SHOW_MORE_CLICKED));
        assert!(bit_of(&state, OPEN_DIAGNOSTIC));
        assert!(!bit_of(&state, REPORT_PHISHING_ERROR_CLICKED));
    }

    #[test]
    fn attach_threat_details_and_launch_survey_interaction_report_phishing_error() {
        let report = ClientSafeBrowsingReportRequest {
            url: Some("http://url.com".to_string()),
            page_url: Some("http://page-url.com".to_string()),
            referrer_url: Some("http://referrer-url.com".to_string()),
            interstitial_interactions: vec![interaction(
                SecurityInterstitialInteraction::CMD_REPORT_PHISHING_ERROR,
            )],
            ..report_of_type(ClientSafeBrowsingReportRequest_ReportType::URL_CLIENT_SIDE_PHISHING)
        };
        let state = run_survey(report, false);
        let state = state.borrow();
        assert!(bit_of(&state, REPORT_PHISHING_ERROR_CLICKED));
    }

    #[test]
    fn attach_threat_details_and_launch_survey_proceed_overrides_close() {
        let report = ClientSafeBrowsingReportRequest {
            interstitial_interactions: vec![
                interaction(SecurityInterstitialInteraction::CMD_CLOSE_INTERSTITIAL_WITHOUT_UI),
                interaction(SecurityInterstitialInteraction::CMD_PROCEED),
            ],
            ..report_of_type(ClientSafeBrowsingReportRequest_ReportType::URL_CLIENT_SIDE_PHISHING)
        };
        let state = run_survey(report, true);
        let state = state.borrow();
        assert_eq!(string_of(&state, USER_ACTION), USER_ACTION_PROCEED);
    }

    #[test]
    fn attach_threat_details_and_launch_survey_dont_proceed_overrides_close() {
        let report = ClientSafeBrowsingReportRequest {
            interstitial_interactions: vec![
                interaction(SecurityInterstitialInteraction::CMD_CLOSE_INTERSTITIAL_WITHOUT_UI),
                interaction(SecurityInterstitialInteraction::CMD_DONT_PROCEED),
            ],
            ..report_of_type(ClientSafeBrowsingReportRequest_ReportType::URL_CLIENT_SIDE_PHISHING)
        };
        let state = run_survey(report, true);
        let state = state.borrow();
        assert_eq!(string_of(&state, USER_ACTION), USER_ACTION_DONT_PROCEED);
    }

    #[test]
    fn attach_threat_details_and_launch_survey_multiple_interactions() {
        let report = ClientSafeBrowsingReportRequest {
            interstitial_interactions: vec![
                interaction(SecurityInterstitialInteraction::CMD_SHOW_MORE_SECTION),
                interaction(SecurityInterstitialInteraction::CMD_OPEN_DIAGNOSTIC),
                interaction(SecurityInterstitialInteraction::CMD_OPEN_HELP_CENTER),
                interaction(SecurityInterstitialInteraction::CMD_REPORT_PHISHING_ERROR),
                interaction(SecurityInterstitialInteraction::CMD_PROCEED),
            ],
            ..report_of_type(ClientSafeBrowsingReportRequest_ReportType::URL_CLIENT_SIDE_PHISHING)
        };
        let state = run_survey(report, false);
        let state = state.borrow();
        assert_eq!(string_of(&state, USER_ACTION), USER_ACTION_PROCEED);
        assert!(bit_of(&state, SHOW_MORE_CLICKED));
        assert!(bit_of(&state, OPEN_DIAGNOSTIC));
        assert!(bit_of(&state, LEARN_MORE_CLICKED));
        assert!(bit_of(&state, REPORT_PHISHING_ERROR_CLICKED));
    }

    #[test]
    fn attach_threat_details_and_launch_survey_null_delegate() {
        // No survey delegate: the call returns early, as the C++ does.
        let manager = plain_manager();
        manager.attach_threat_details_and_launch_survey(
            Box::new(report_of_type(
                ClientSafeBrowsingReportRequest_ReportType::URL_CLIENT_SIDE_PHISHING,
            )),
            false,
        );
    }

    #[test]
    #[should_panic(expected = "the report type does not support a survey")]
    fn attach_threat_details_and_launch_survey_invalid_report_type() {
        let state = Rc::new(RefCell::new(SurveyState::default()));
        let hats: Box<dyn SafeBrowsingHatsDelegate> = Box::new(FakeHats(state));
        let manager = PingManager::create(params(PathBuf::new(), Some(hats), None, None));
        manager.attach_threat_details_and_launch_survey(
            Box::new(report_of_type(
                ClientSafeBrowsingReportRequest_ReportType::UNKNOWN,
            )),
            false,
        );
    }

    use chromium_base::time::TimeTicks;
    use chromium_mojom::bindings::{Receiver, Remote};
    use chromium_mojom::services::network::public::mojom::fetch_api::CredentialsMode;
    use chromium_mojom::services::network::public::mojom::http_request_headers::{
        HttpRequestHeaderKeyValuePair, HttpRequestHeadersUpdateParams,
    };
    use chromium_mojom::services::network::public::mojom::http_response_headers::HttpResponseHeaders as MojomHeaders;
    use chromium_mojom::services::network::public::mojom::request_priority::RequestPriority;
    use chromium_mojom::services::network::public::mojom::url_request::{
        DataElement, DataElementBytes, URLRequestBody,
    };
    use chromium_mojom::services::network::public::mojom::url_response_head::URLResponseHead;
    use chromium_mojom::url::mojom::url::Url as MojomUrl;
    use components_signin_s1::safe_browsing_token_fetcher::Callback;
    use net_base_s2::net_error_list::OK as NET_OK;
    use services_network_s4::url_loader_completion_status::from_error_code;

    /// The access token that the fake token fetcher gives.
    const ACCESS_TOKEN: &str = "testing_access_token";

    /// The URL of the threat details reports, with the parameters of the tests.
    const THREAT_DETAILS_URL: &str = "https://safebrowsing.google.com/safebrowsing/clientreport/malware?client=unittest&appver=1.0&pver=4.0";

    use chromium_mojom::bindings::{DataPipeConsumer, DataPipeProducer};
    use chromium_mojom::services::network::public::mojom::http_request_headers::HttpRequestHeaders as MojomRequestHeaders;
    use net_http_s1::http_request_headers::Iterator as RequestHeadersIterator;
    use services_network_s7::simple_url_loader::environment::SimpleUrlLoaderEnvironment;
    use services_network_s7::simple_watcher::{SimpleWatcher, SimpleWatcherFactory};

    /// The watcher of a pipe in the tests. Its callback runs as a task of the queue.
    struct TestWatcher {
        queue: TaskQueue,
        on_ready: Rc<dyn Fn()>,
    }

    impl SimpleWatcher for TestWatcher {
        fn arm_or_notify(&self) {
            let on_ready = self.on_ready.clone();
            self.queue.post(move || on_ready());
        }
    }

    /// The environment of the loaders of the tests, which the network stack
    /// provides in production. It converts requests to mojom and watches pipes.
    struct TestEnvironment {
        queue: TaskQueue,
    }

    impl SimpleWatcherFactory for TestEnvironment {
        fn watch_consumer(
            &self,
            _pipe: &DataPipeConsumer,
            on_ready: Rc<dyn Fn()>,
        ) -> Box<dyn SimpleWatcher> {
            Box::new(TestWatcher {
                queue: self.queue.clone(),
                on_ready,
            })
        }

        fn watch_producer(
            &self,
            _pipe: &DataPipeProducer,
            on_ready: Rc<dyn Fn()>,
        ) -> Box<dyn SimpleWatcher> {
            Box::new(TestWatcher {
                queue: self.queue.clone(),
                on_ready,
            })
        }
    }

    impl SimpleUrlLoaderEnvironment for TestEnvironment {
        fn watcher_factory(&self) -> Rc<dyn SimpleWatcherFactory> {
            Rc::new(TestEnvironment {
                queue: self.queue.clone(),
            })
        }

        fn to_mojom_url_request(&self, request: &ResourceRequest) -> Option<URLRequest> {
            let mut mojom = URLRequest::default();
            mojom.method = String::from_utf8(request.method.clone()).ok()?;
            mojom.url = chromium_mojom::url::mojom::url::Url {
                url: String::from_utf8(request.url.spec().to_vec()).ok()?,
            };
            let mut headers = MojomRequestHeaders::default();
            let mut iterator = RequestHeadersIterator::new(&request.headers);
            while iterator.get_next() {
                headers.headers.push(HttpRequestHeaderKeyValuePair {
                    key: String::from_utf8(iterator.name().to_vec()).ok()?,
                    value: iterator.value().to_vec(),
                });
            }
            mojom.headers = headers;
            mojom.credentials_mode = request.credentials_mode;
            mojom.request_body = request.request_body.as_ref().map(|body| URLRequestBody {
                elements: body
                    .elements()
                    .iter()
                    .filter_map(|element| match element {
                        services_network_s1::data_element::DataElement::Bytes(bytes) => {
                            Some(DataElement::Bytes(DataElementBytes {
                                data: bytes.bytes().to_vec(),
                            }))
                        }
                        _ => None,
                    })
                    .collect(),
                ..URLRequestBody::default()
            });
            Some(mojom)
        }
    }

    /// The loader side of a fake request. The tests do not call it.
    struct FakeLoader;

    impl URLLoader for FakeLoader {
        fn follow_redirect(
            &self,
            _headers_update_params: HttpRequestHeadersUpdateParams,
            _new_url: Option<MojomUrl>,
        ) {
        }

        fn set_priority(&self, _priority: RequestPriority, _intra_priority_value: i32) {}
    }

    /// A request that the fake network has received, and the client that answers it.
    struct FakeRequest {
        url: String,
        method: String,
        headers: Vec<HttpRequestHeaderKeyValuePair>,
        upload: Vec<u8>,
        credentials_mode: CredentialsMode,
        _loader: Receiver<dyn URLLoader>,
        client: Remote<dyn URLLoaderClient>,
    }

    /// The network of the tests. It keeps each request until the test answers it.
    #[derive(Default)]
    struct FakeNetwork {
        requests: RefCell<Vec<FakeRequest>>,
        total_requests: Cell<usize>,
    }

    impl FakeNetwork {
        /// The C++ `AddResponse` with the headers of `code` and an empty body: the
        /// first pending request for `url` gets its response and completes.
        fn respond(&self, url: &str, code: u16) {
            let request = {
                let mut requests = self.requests.borrow_mut();
                let index = requests.iter().position(|request| request.url == url);
                let Some(index) = index else {
                    panic!("no pending request for {url}");
                };
                requests.remove(index)
            };
            let head = URLResponseHead {
                headers: Some(MojomHeaders {
                    headers: format!("HTTP/1.1 {code}\0\0").into_bytes(),
                }),
                ..URLResponseHead::default()
            };
            // A success needs a body pipe, as the C++ loader has one. The body is
            // empty, and the headers-only download does not read it.
            let (producer, consumer) = chromium_mojom::bindings::data_pipe(1);
            drop(producer);
            let status = from_error_code(NET_OK, TimeTicks::default());
            request
                .client
                .call(move |client| client.on_receive_response(head, Some(consumer), None));
            request
                .client
                .call(move |client| client.on_complete(status));
        }
    }

    impl URLLoaderFactory for FakeNetwork {
        fn create_loader_and_start(
            &self,
            loader: PendingReceiver<dyn URLLoader>,
            _request_id: i32,
            _options: u32,
            request: URLRequest,
            client: PendingRemote<dyn URLLoaderClient>,
            _traffic_annotation: MutableTag,
        ) {
            let upload = match request
                .request_body
                .as_ref()
                .and_then(|body| body.elements.first())
            {
                Some(DataElement::Bytes(bytes)) => bytes.data.clone(),
                _ => Vec::new(),
            };
            self.total_requests.set(self.total_requests.get() + 1);
            self.requests.borrow_mut().push(FakeRequest {
                url: request.url.url.clone(),
                method: request.method.clone(),
                headers: request.headers.headers.clone(),
                upload,
                credentials_mode: request.credentials_mode,
                _loader: loader.bind(Rc::new(FakeLoader)),
                client: client.bind(),
            });
        }

        fn clone(&self, _factory: PendingReceiver<dyn URLLoaderFactory>) {}
    }

    impl SharedURLLoaderFactory for FakeNetwork {
        fn clone_pending(&self) -> Box<dyn PendingSharedURLLoaderFactory> {
            panic!("the fake network is not cloned in these tests");
        }
    }

    /// The token fetcher of the tests. It keeps the callback until the test
    /// answers with [`ACCESS_TOKEN`].
    struct FakeTokenFetcher {
        started: Rc<Cell<bool>>,
        callback: Rc<RefCell<Option<Callback>>>,
    }

    impl SafeBrowsingTokenFetcher for FakeTokenFetcher {
        fn start(&mut self, callback: Callback) {
            self.started.set(true);
            *self.callback.borrow_mut() = Some(callback);
        }

        fn on_invalid_access_token(&mut self, _invalid_access_token: &str) {}
    }

    /// The field trial of the SBv5 feature, if the test sets one.
    struct SbV5Trial(Option<FieldTrialGroup>);

    impl FieldTrialLookup for SbV5Trial {
        fn get_field_trial(&self, feature: &Feature) -> Option<FieldTrialGroup> {
            if feature.name == LOCAL_LISTS_USE_S_BV5.name {
                self.0.clone()
            } else {
                None
            }
        }
    }

    /// What a test sets in the parameters of a manager that sends reports.
    #[derive(Default)]
    struct NetworkSetup {
        token_fetcher: Option<Box<dyn SafeBrowsingTokenFetcher>>,
        should_fetch_access_token: bool,
        user_population: Option<Rc<dyn Fn() -> ChromeUserPopulation>>,
        page_load_token: Option<PageLoadTokenCallback>,
        should_send_persisted_report: bool,
        field_trial: Option<FieldTrialGroup>,
    }

    /// A manager that sends its requests to `network`, and runs its tasks on `queue`.
    fn network_manager(
        setup: NetworkSetup,
        network: &Rc<FakeNetwork>,
        webui: &Rc<WebUi>,
        queue: &TaskQueue,
        persister_root_path: PathBuf,
    ) -> Rc<PingManager> {
        SimpleURLLoader::set_environment(Rc::new(TestEnvironment {
            queue: queue.clone(),
        }));
        let url_loader_factory: Rc<dyn SharedURLLoaderFactory> = network.clone();
        let webui_delegate: Rc<dyn WebUIDelegate> = webui.clone();
        let should_fetch = setup.should_fetch_access_token;
        let should_send = setup.should_send_persisted_report;
        PingManager::create(PingManagerParams {
            config: test_config(),
            url_loader_factory,
            token_fetcher: setup.token_fetcher,
            get_should_fetch_access_token: Rc::new(move || should_fetch),
            webui_delegate,
            ui_task_runner: queue.clone(),
            get_user_population_callback: setup.user_population,
            get_page_load_token_callback: setup.page_load_token,
            hats_delegate: None,
            persister_root_path,
            get_should_send_persisted_report: Rc::new(move || should_send),
            api_key_cache: Rc::new(NoApiKey),
            field_trial_lookup: Rc::new(SbV5Trial(setup.field_trial)),
        })
    }

    /// A threat details report of type `URL_PHISHING`, with no other fields.
    fn phishing_report() -> ClientSafeBrowsingReportRequest {
        report_of_type(ClientSafeBrowsingReportRequest_ReportType::URL_PHISHING)
    }

    /// `RunReportThreatDetailsTest`: sends one report, then checks the request
    /// and the histograms.
    fn run_report_threat_details_test(
        mut setup: NetworkSetup,
        expect_access_token: bool,
        expected_population: Option<ChromeUserPopulation>,
        expected_page_load_token: Option<&[u8]>,
    ) {
        let network = Rc::new(FakeNetwork::default());
        let webui = Rc::new(WebUi::default());
        let queue = TaskQueue::default();
        let started = Rc::new(Cell::new(false));
        let token_callback: Rc<RefCell<Option<Callback>>> = Rc::new(RefCell::new(None));
        setup.token_fetcher = Some(Box::new(FakeTokenFetcher {
            started: Rc::clone(&started),
            callback: Rc::clone(&token_callback),
        }));
        let manager = network_manager(setup, &network, &webui, &queue, PathBuf::new());

        let mut expected = phishing_report();
        expected.population = expected_population;
        if let Some(token_value) = expected_page_load_token {
            expected
                .population
                .get_or_insert_with(ChromeUserPopulation::default)
                .page_load_tokens
                .push(ChromeUserPopulation_PageLoadToken {
                    token_value: Some(token_value.to_vec()),
                    ..Default::default()
                });
        }
        let expected_content = expected.encode();

        let done = Rc::new(Cell::new(false));
        let done_flag = Rc::clone(&done);
        manager
            .set_on_url_loader_complete_callback_for_testing(Box::new(move || done_flag.set(true)));
        let result = manager.report_threat_details(Box::new(phishing_report()));
        assert_eq!(result, ReportThreatDetailsResult::Success);
        assert_eq!(started.get(), expect_access_token);
        let callback = token_callback.borrow_mut().take();
        if let Some(callback) = callback {
            callback(ACCESS_TOKEN);
        }
        queue.run_until_idle();

        {
            let requests = network.requests.borrow();
            assert_eq!(requests.len(), 1);
            let request = &requests[0];
            assert_eq!(request.url, THREAT_DETAILS_URL);
            assert_eq!(request.method, "POST");
            assert_eq!(request.upload, expected_content);
            let authorization = request
                .headers
                .iter()
                .find(|header| header.key == "Authorization")
                .map(|header| header.value.clone());
            let expected_authorization =
                expect_access_token.then(|| format!("Bearer {ACCESS_TOKEN}").into_bytes());
            assert_eq!(authorization, expected_authorization);
            assert_eq!(request.credentials_mode, CredentialsMode::kInclude);
        }
        let histograms = manager.histograms();
        assert_eq!(
            histograms.samples("SafeBrowsing.ClientSafeBrowsingReport.RequestHasToken"),
            vec![i64::from(expect_access_token)]
        );

        network.respond(THREAT_DETAILS_URL, 200);
        queue.run_until_idle();
        assert!(done.get());
        let report_type = URL_PHISHING_VALUE;
        assert_eq!(
            histograms.samples("SafeBrowsing.ClientSafeBrowsingReport.NetworkResult"),
            vec![200]
        );
        let token_suffix = if expect_access_token {
            "YesAccessToken"
        } else {
            "NoAccessToken"
        };
        assert_eq!(
            histograms.samples(&format!(
                "SafeBrowsing.ClientSafeBrowsingReport.NetworkResult.{token_suffix}"
            )),
            vec![200]
        );
        assert_eq!(
            histograms.samples("SafeBrowsing.ClientSafeBrowsingReport.NetworkResult.URLPhishing"),
            vec![200]
        );
        assert_eq!(
            histograms.total("SafeBrowsing.ClientSafeBrowsingReport.BadRequestReportType"),
            0
        );
        assert_eq!(
            histograms.samples("SafeBrowsing.ClientSafeBrowsingReport.ResponseReceived"),
            vec![report_type]
        );
        assert_eq!(
            histograms.samples("SafeBrowsing.ClientSafeBrowsingReport.ResponseSuccessful"),
            vec![report_type]
        );
        assert_eq!(webui.0.get(), 1);
    }

    /// The value of `ClientSafeBrowsingReportRequest::URL_PHISHING`, as a histogram sample.
    const URL_PHISHING_VALUE: i64 =
        ClientSafeBrowsingReportRequest_ReportType::URL_PHISHING.0 as i64;

    #[test]
    fn report_threat_details_with_access_token() {
        let setup = NetworkSetup {
            should_fetch_access_token: true,
            ..Default::default()
        };
        run_report_threat_details_test(setup, true, None, None);
    }

    #[test]
    fn report_threat_details_with_access_token_remove_cookies_feature_disabled() {
        let setup = NetworkSetup {
            should_fetch_access_token: true,
            ..Default::default()
        };
        run_report_threat_details_test(setup, true, None, None);
    }

    #[test]
    fn report_threat_details_with_user_population() {
        let population = ChromeUserPopulation {
            user_population: Some(ChromeUserPopulation_UserPopulation::SAFE_BROWSING),
            ..Default::default()
        };
        let population_for_callback = population.clone();
        let user_population: Rc<dyn Fn() -> ChromeUserPopulation> =
            Rc::new(move || population_for_callback.clone());
        let setup = NetworkSetup {
            user_population: Some(user_population),
            ..Default::default()
        };
        run_report_threat_details_test(setup, false, Some(population), None);
    }

    #[test]
    fn report_threat_details_with_page_load_token() {
        let page_load_token: PageLoadTokenCallback =
            Rc::new(|_url: &GURL| ChromeUserPopulation_PageLoadToken {
                token_value: Some(b"testing_page_load_token".to_vec()),
                ..Default::default()
            });
        let setup = NetworkSetup {
            page_load_token: Some(page_load_token),
            ..Default::default()
        };
        run_report_threat_details_test(setup, false, None, Some(b"testing_page_load_token"));
    }

    /// `ReportThreatDetails_PopulatesFinchActiveGroups_*`: the finch groups of
    /// the SBv5 trial are sent with the report.
    fn run_finch_test(group: &str, expected_groups: &[&str]) {
        let network = Rc::new(FakeNetwork::default());
        let webui = Rc::new(WebUi::default());
        let queue = TaskQueue::default();
        let user_population: Rc<dyn Fn() -> ChromeUserPopulation> =
            Rc::new(ChromeUserPopulation::default);
        let setup = NetworkSetup {
            user_population: Some(user_population),
            field_trial: Some(FieldTrialGroup {
                trial_name: "SafeBrowsingLocalListsUseSBv5".to_string(),
                group_name_without_activation: group.to_string(),
            }),
            ..Default::default()
        };
        let manager = network_manager(setup, &network, &webui, &queue, PathBuf::new());
        let done = Rc::new(Cell::new(false));
        let done_flag = Rc::clone(&done);
        manager
            .set_on_url_loader_complete_callback_for_testing(Box::new(move || done_flag.set(true)));
        let result = manager.report_threat_details(Box::new(phishing_report()));
        assert_eq!(result, ReportThreatDetailsResult::Success);
        queue.run_until_idle();

        let upload = network.requests.borrow()[0].upload.clone();
        let sent = ClientSafeBrowsingReportRequest::decode(&upload).expect("the report parses");
        let groups: Vec<&str> = sent
            .population()
            .finch_active_groups
            .iter()
            .map(String::as_str)
            .collect();
        assert_eq!(groups, expected_groups);

        network.respond(THREAT_DETAILS_URL, 200);
        queue.run_until_idle();
        assert!(done.get());
    }

    #[test]
    fn report_threat_details_populates_finch_active_groups_enabled() {
        run_finch_test("Enabled", &["SafeBrowsingLocalListsUseSBv5.Enabled"]);
    }

    #[test]
    fn report_threat_details_populates_finch_active_groups_control() {
        run_finch_test("Control", &["SafeBrowsingLocalListsUseSBv5.Control"]);
    }

    #[test]
    fn report_threat_details_populates_finch_active_groups_default() {
        run_finch_test("Default", &[]);
    }

    #[test]
    fn test_report_threat_details_bad_request_log() {
        let network = Rc::new(FakeNetwork::default());
        let webui = Rc::new(WebUi::default());
        let queue = TaskQueue::default();
        let manager = network_manager(
            NetworkSetup::default(),
            &network,
            &webui,
            &queue,
            PathBuf::new(),
        );
        let done = Rc::new(Cell::new(false));
        let done_flag = Rc::clone(&done);
        manager
            .set_on_url_loader_complete_callback_for_testing(Box::new(move || done_flag.set(true)));
        let result = manager.report_threat_details(Box::new(phishing_report()));
        assert_eq!(result, ReportThreatDetailsResult::Success);
        network.respond(
            THREAT_DETAILS_URL,
            HttpStatusCode::HTTP_BAD_REQUEST.0 as u16,
        );
        queue.run_until_idle();
        assert!(done.get());

        let histograms = manager.histograms();
        assert_eq!(
            histograms.samples("SafeBrowsing.ClientSafeBrowsingReport.BadRequestReportType"),
            vec![URL_PHISHING_VALUE]
        );
        assert_eq!(
            histograms.samples("SafeBrowsing.ClientSafeBrowsingReport.ResponseReceived"),
            vec![URL_PHISHING_VALUE]
        );
        assert_eq!(
            histograms.total("SafeBrowsing.ClientSafeBrowsingReport.ResponseSuccessful"),
            0
        );
        assert_eq!(
            histograms.samples("SafeBrowsing.ClientSafeBrowsingReport.NetworkResult.URLPhishing"),
            vec![i64::from(HttpStatusCode::HTTP_BAD_REQUEST.0)]
        );
    }

    /// A report of the type that the persisted reports have, for `url`.
    fn persisted_report(url: &str) -> ClientSafeBrowsingReportRequest {
        ClientSafeBrowsingReportRequest {
            r#type: Some(
                ClientSafeBrowsingReportRequest_ReportType::DANGEROUS_DOWNLOAD_PROFILE_CLOSED,
            ),
            url: Some(url.to_string()),
            ..Default::default()
        }
    }

    #[test]
    fn send_persisted_threat_details_on_startup() {
        let root = temp_root("send_persisted_threat_details_on_startup");
        let dir = root.join(PERSISTER_DIR_NAME);

        // The first run persists two reports and then stops.
        let first_queue = TaskQueue::default();
        let first_webui = Rc::new(WebUi::default());
        let first_network = Rc::new(FakeNetwork::default());
        let first = network_manager(
            NetworkSetup::default(),
            &first_network,
            &first_webui,
            &first_queue,
            root.clone(),
        );
        let report1 = persisted_report("https://some.url1.com/");
        let report2 = persisted_report("https://some.url2.com/");
        let persisted1 = report1.encode();
        let persisted2 = report2.encode();
        assert_eq!(
            first.persist_threat_details_and_report_on_next_startup(Box::new(report1)),
            PersistThreatDetailsResult::PersistTaskPosted
        );
        assert_eq!(
            first.persist_threat_details_and_report_on_next_startup(Box::new(report2)),
            PersistThreatDetailsResult::PersistTaskPosted
        );
        assert!(dir.is_dir());

        // The second run sends them, after a delay.
        let queue = TaskQueue::default();
        let webui = Rc::new(WebUi::default());
        let network = Rc::new(FakeNetwork::default());
        let setup = NetworkSetup {
            should_send_persisted_report: true,
            ..Default::default()
        };
        let manager = network_manager(setup, &network, &webui, &queue, root.clone());
        queue.fast_forward_by(TimeDelta::from_secs(14));
        assert_eq!(network.total_requests.get(), 0);
        queue.fast_forward_by(TimeDelta::from_secs(1));
        assert_eq!(network.total_requests.get(), 2);
        let mut uploads: Vec<Vec<u8>> = network
            .requests
            .borrow()
            .iter()
            .map(|request| request.upload.clone())
            .collect();
        uploads.sort();
        let mut expected = vec![persisted1, persisted2];
        expected.sort();
        assert_eq!(uploads, expected);
        queue.run_until_idle();
        assert_eq!(webui.0.get(), 2);

        // The directory is deleted.
        assert!(!dir.exists());
        let histograms = manager.histograms();
        assert_eq!(
            histograms
                .samples("SafeBrowsing.ClientSafeBrowsingReport.PersisterReadReportSuccessful"),
            vec![1, 1]
        );
        assert_eq!(
            histograms
                .samples("SafeBrowsing.ClientSafeBrowsingReport.PersisterReportCountOnStartup"),
            vec![2]
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn send_persisted_threat_details_on_startup_malformed_reports() {
        let root = temp_root("send_persisted_threat_details_on_startup_malformed");
        let dir = root.join(PERSISTER_DIR_NAME);
        std::fs::create_dir_all(&dir).expect("the directory is created");
        std::fs::write(dir.join("empty"), b"").expect("the file is written");
        std::fs::write(dir.join("malformed"), b"malformed_report").expect("the file is written");

        let queue = TaskQueue::default();
        let webui = Rc::new(WebUi::default());
        let network = Rc::new(FakeNetwork::default());
        let setup = NetworkSetup {
            should_send_persisted_report: true,
            ..Default::default()
        };
        let _manager = network_manager(setup, &network, &webui, &queue, root.clone());
        queue.fast_forward_by(TimeDelta::from_secs(15));

        // The persisted reports are invalid, so none is sent.
        assert_eq!(network.total_requests.get(), 0);
        // The persisted reports are deleted anyway.
        assert!(!dir.exists());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn send_persisted_threat_details_on_startup_empty_directory() {
        let root = temp_root("send_persisted_threat_details_on_startup_empty");
        let dir = root.join(PERSISTER_DIR_NAME);
        std::fs::create_dir_all(&dir).expect("the directory is created");

        let queue = TaskQueue::default();
        let webui = Rc::new(WebUi::default());
        let network = Rc::new(FakeNetwork::default());
        let setup = NetworkSetup {
            should_send_persisted_report: true,
            ..Default::default()
        };
        let _manager = network_manager(setup, &network, &webui, &queue, root.clone());
        queue.fast_forward_by(TimeDelta::from_secs(15));

        // The directory is cleaned up.
        assert!(!dir.exists());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn send_persisted_threat_details_on_startup_should_not_send_report() {
        let root = temp_root("send_persisted_threat_details_on_startup_not_sent");
        let dir = root.join(PERSISTER_DIR_NAME);

        let first_queue = TaskQueue::default();
        let first_webui = Rc::new(WebUi::default());
        let first_network = Rc::new(FakeNetwork::default());
        let first = network_manager(
            NetworkSetup::default(),
            &first_network,
            &first_webui,
            &first_queue,
            root.clone(),
        );
        let report = persisted_report("https://some.url1.com/");
        assert_eq!(
            first.persist_threat_details_and_report_on_next_startup(Box::new(report)),
            PersistThreatDetailsResult::PersistTaskPosted
        );
        assert!(dir.is_dir());

        // The user has not opted in, so the persisted report is not sent.
        let queue = TaskQueue::default();
        let webui = Rc::new(WebUi::default());
        let network = Rc::new(FakeNetwork::default());
        let _manager = network_manager(
            NetworkSetup::default(),
            &network,
            &webui,
            &queue,
            root.clone(),
        );
        queue.fast_forward_by(TimeDelta::from_secs(15));

        assert_eq!(network.total_requests.get(), 0);
        assert!(!dir.exists());
        let _ = std::fs::remove_dir_all(&root);
    }
}
