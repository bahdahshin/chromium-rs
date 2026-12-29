// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `get_logins_with_affiliations_request_handler`. The fakes stand in
//! for the password store backend and the affiliation service.

use std::cell::RefCell;
use std::rc::Rc;

use chromium_base::time::Time;
use components_affiliations_s1::affiliation_service::{AffiliationService, ResultCallback};
use components_affiliations_s1::affiliation_service::{ChangePasswordUrlCallback, GroupsCallback};
use components_affiliations_s1::affiliation_source::AffiliationSource;
use components_feature_engagement_s1::keyed_service::KeyedService;
use components_password_manager_s1::browser::password_store::actionable_error::ActionableError;
use components_password_manager_s1::browser::password_store::password_store_backend_error::PasswordStoreBackendError;
use components_password_manager_s10::affiliated_match_helper::AffiliatedMatchHelper;
use components_password_manager_s4::affiliations::match_type::MatchType;
use components_password_manager_s4::browser::password_form::{PasswordForm, Scheme, Store};
use components_password_manager_s4::browser::password_form_digest::PasswordFormDigest;
use components_password_manager_s4::browser::password_store::password_form_converters::{
    from_password_form, to_password_form,
};
use components_password_manager_s4::browser::password_store::stored_credential::{
    BackendLoginsOrErrorReply, StoredCredential,
};
use components_password_manager_s6::psl_matching_helper::{
    is_federated_realm, is_public_suffix_domain_match,
};
use components_password_manager_s7::password_store_backend::{
    LoginsOrErrorReply, PasswordChangesOrErrorReply, PasswordStoreBackend, RemoteChangesReceived,
};
use components_regional_capabilities_s1::affiliation_utils::{
    AffiliatedFacets, Facet, FacetBrandingInfo, FacetUri, GroupedFacets,
};
use components_regional_capabilities_s1::url_env::UrlEnv;
use net_base_s1::registry_controlled_domain::{RuleList, SuffixSet};
use third_party_api::icu::Idna;
use url_parse_s1::gurl;
use url_s2::gurl::GURL;
use url_s3::scheme_host_port::SchemeHostPort;

use crate::get_logins_with_affiliations_request_handler::{
    get_logins_with_affiliations_request_handler, HandlerEnv,
};

const TEST_WEB_URL: &str = "https://example.com/";
const TEST_PSL_URL: &str = "https://one.example.com/";
const AFFILIATED_WEB_URL: &str = "https://noneexample.com/";
const AFFILIATED_ANDROID_APP: &str = "android://5Z0D_o6B8BqileZyWhXmqO_wkO8uO0etCEXvMn5tUzEqkWUgfTSjMcTM7eMMTY_FGJC9RlpRNt_8Qp5tgDocXw==@com.bambuna.podcastaddict/";
const GROUP_WEB_URL: &str = "https://noneexample2.com/";

/// An IDNA converter for ASCII hosts. Every host in these tests is ASCII.
struct AsciiIdna;

impl Idna for AsciiIdna {
    fn to_ascii(&self, host: &[u16]) -> Option<Vec<u16>> {
        host.iter().all(|&c| c < 0x80).then(|| host.to_vec())
    }
}

/// `CreateFormDigest`.
fn create_form_digest(url: &str) -> PasswordFormDigest {
    PasswordFormDigest::new(Scheme::Html, url.to_string(), gurl(url))
}

/// `CreateForm`.
fn create_form(url: &str, username: &str, password: &str) -> PasswordForm {
    PasswordForm {
        username_value: username.encode_utf16().collect(),
        password_value:
            components_password_manager_s1::browser::password_string::PasswordString::new(
                password.encode_utf16().collect(),
            ),
        url: gurl(url),
        signon_realm: url.to_string(),
        in_store: Store::PROFILE_STORE,
        ..PasswordForm::default()
    }
}

/// `CreateStoredCredential`.
fn create_stored_credential(url: &str, username: &str, password: &str) -> StoredCredential {
    from_password_form(create_form(url, username, password))
}

/// A facet of a URI, as the affiliation service gives it.
fn facet(env: &UrlEnv, spec: &str) -> Facet {
    Facet::new(
        FacetUri::from_potentially_invalid_spec(env, spec.as_bytes()),
        FacetBrandingInfo::default(),
        GURL::default(),
        Vec::new(),
    )
}

/// A facet of a group, with the change password URL of the group.
fn group_facet(env: &UrlEnv, spec: &str, change_password_url: GURL) -> Facet {
    Facet::new(
        FacetUri::from_potentially_invalid_spec(env, spec.as_bytes()),
        FacetBrandingInfo::default(),
        change_password_url,
        Vec::new(),
    )
}

/// The fake password store backend. Its logins are kept in the order that they
/// were added, and the matches are answered at once.
struct FakeBackend {
    env: HandlerEnv,
    /// The stored logins, kept as forms so that the fake can hand out copies.
    logins: Vec<PasswordForm>,
}

impl FakeBackend {
    /// `FillMatchingLoginsHelper`: the logins whose signon realm is the digest's
    /// realm, or a PSL match when `include_psl` is set, or a federated realm.
    fn fill_matching_logins(
        &self,
        form: &PasswordFormDigest,
        include_psl: bool,
    ) -> Vec<StoredCredential> {
        let uenv = UrlEnv::new(&*self.env.idna, &*self.env.suffixes);
        let url = uenv.url();
        let graph: &dyn SuffixSet = &*self.env.suffixes;
        self.logins
            .iter()
            .filter(|stored| {
                let realm_matches = stored.signon_realm == form.signon_realm;
                let realm_psl_matches = is_public_suffix_domain_match(
                    &url,
                    graph,
                    &stored.signon_realm,
                    &form.signon_realm,
                );
                realm_matches
                    || (realm_psl_matches && include_psl)
                    || (form.scheme == Scheme::Html
                        && is_federated_realm(&stored.signon_realm, &form.url))
            })
            .map(|stored| from_password_form(stored.clone()))
            .collect()
    }
}

impl PasswordStoreBackend for FakeBackend {
    type SmartBubbleStatsStore = ();
    type SyncService = ();
    type SyncControllerDelegate = ();

    fn init_backend(
        &mut self,
        _remote_form_changes_received: RemoteChangesReceived,
        _sync_enabled_or_disabled_cb: Box<dyn Fn()>,
        _completion: Box<dyn FnOnce(bool)>,
    ) {
        panic!("InitBackend is not expected in these tests");
    }

    fn shutdown(&mut self, _shutdown_completed: Box<dyn FnOnce()>) {
        panic!("Shutdown is not expected in these tests");
    }

    fn get_error(&mut self) -> ActionableError {
        panic!("GetError is not expected in these tests");
    }

    fn get_all_logins_async(&mut self, _callback: BackendLoginsOrErrorReply) {
        panic!("GetAllLoginsAsync is not expected in these tests");
    }

    fn get_all_logins_with_affiliation_and_branding_async(
        &mut self,
        _callback: BackendLoginsOrErrorReply,
    ) {
        panic!("GetAllLoginsWithAffiliationAndBrandingAsync is not expected in these tests");
    }

    fn get_autofillable_logins_async(&mut self, _callback: BackendLoginsOrErrorReply) {
        panic!("GetAutofillableLoginsAsync is not expected in these tests");
    }

    fn fill_matching_logins_async(
        &mut self,
        callback: BackendLoginsOrErrorReply,
        include_psl: bool,
        forms: &[PasswordFormDigest],
    ) {
        let mut results = Vec::new();
        for form in forms {
            results.extend(self.fill_matching_logins(form, include_psl));
        }
        callback(Ok(results));
    }

    fn get_grouped_matching_logins_async(
        &mut self,
        _form_digest: &PasswordFormDigest,
        _callback: BackendLoginsOrErrorReply,
    ) {
        panic!("GetGroupedMatchingLoginsAsync is not expected in these tests");
    }

    fn add_login_async(&mut self, cred: StoredCredential, callback: PasswordChangesOrErrorReply) {
        self.logins.push(to_password_form(&cred));
        callback(Ok(None));
    }

    fn update_login_async(
        &mut self,
        _cred: StoredCredential,
        _callback: PasswordChangesOrErrorReply,
    ) {
        panic!("UpdateLoginAsync is not expected in these tests");
    }

    fn remove_login_async(
        &mut self,
        _cred: StoredCredential,
        _callback: PasswordChangesOrErrorReply,
    ) {
        panic!("RemoveLoginAsync is not expected in these tests");
    }

    fn remove_logins_created_between_async(
        &mut self,
        _delete_begin: Time,
        _delete_end: Time,
        _callback: PasswordChangesOrErrorReply,
    ) {
        panic!("RemoveLoginsCreatedBetweenAsync is not expected in these tests");
    }

    fn disable_auto_sign_in_for_origins_async(
        &mut self,
        _origin_filter: &dyn Fn(&GURL) -> bool,
        _completion: Box<dyn FnOnce()>,
    ) {
        panic!("DisableAutoSignInForOriginsAsync is not expected in these tests");
    }

    fn get_smart_bubble_stats_store(&mut self) -> Option<&mut Self::SmartBubbleStatsStore> {
        None
    }

    fn create_sync_controller_delegate(&mut self) -> Box<Self::SyncControllerDelegate> {
        panic!("CreateSyncControllerDelegate is not expected in these tests");
    }

    fn on_sync_service_initialized(&mut self, _sync_service: &Self::SyncService) {}

    fn as_weak_ptr(this: &Rc<Self>) -> std::rc::Weak<Self> {
        Rc::downgrade(this)
    }
}

/// The fake affiliation service. It answers from canned data, at once.
#[derive(Default)]
struct FakeService {
    /// The facets that `get_affiliations_and_branding` answers with.
    affiliated: AffiliatedFacets,
    /// The groups that `get_grouping_info` answers with.
    groups: Vec<GroupedFacets>,
    /// The PSL extensions that `get_psl_extensions` answers with.
    psl: Vec<String>,
}

impl KeyedService for FakeService {}

impl AffiliationService for FakeService {
    fn fetch_change_password_url(&mut self, _url: &GURL, _callback: ChangePasswordUrlCallback) {
        panic!("FetchChangePasswordURL is not expected in these tests");
    }

    fn get_affiliations_and_branding(
        &mut self,
        _facet_uri: &FacetUri,
        result_callback: ResultCallback,
    ) {
        result_callback(&self.affiliated, true);
    }

    fn prefetch(&mut self, _facet_uri: &FacetUri, _keep_fresh_until: Time) {
        panic!("Prefetch is not expected in these tests");
    }

    fn cancel_prefetch(&mut self, _facet_uri: &FacetUri, _keep_fresh_until: Time) {
        panic!("CancelPrefetch is not expected in these tests");
    }

    fn keep_prefetch_for_facets(&mut self, _facet_uris: Vec<FacetUri>) {
        panic!("KeepPrefetchForFacets is not expected in these tests");
    }

    fn trim_unused_cache(&mut self, _facet_uris: Vec<FacetUri>) {
        panic!("TrimUnusedCache is not expected in these tests");
    }

    fn get_grouping_info(&mut self, _facet_uris: Vec<FacetUri>, callback: GroupsCallback) {
        callback(self.groups.as_slice());
    }

    fn get_psl_extensions(&mut self, callback: Box<dyn FnOnce(Vec<String>)>) {
        callback(self.psl.clone());
    }

    fn update_affiliations_and_branding(
        &mut self,
        _facets: &[FacetUri],
        _callback: Box<dyn FnOnce()>,
    ) {
        panic!("UpdateAffiliationsAndBranding is not expected in these tests");
    }

    fn register_source(&mut self, _source: Box<dyn AffiliationSource>) {
        panic!("RegisterSource is not expected in these tests");
    }
}

/// The backend, the helper and the environment of one test.
struct Fixture {
    backend: Rc<RefCell<FakeBackend>>,
    helper: Option<AffiliatedMatchHelper>,
    env: HandlerEnv,
}

impl Fixture {
    fn new(service: FakeService, with_helper: bool) -> Self {
        let idna: Rc<dyn Idna> = Rc::new(AsciiIdna);
        let suffixes: Rc<dyn SuffixSet> = Rc::new(RuleList::new(&["com"], &[]));
        let env = HandlerEnv {
            idna: idna.clone(),
            suffixes: suffixes.clone(),
        };
        let helper = with_helper.then(|| {
            let service: Rc<RefCell<dyn AffiliationService>> = Rc::new(RefCell::new(service));
            AffiliatedMatchHelper::new(service, idna, suffixes)
        });
        Self {
            backend: Rc::new(RefCell::new(FakeBackend {
                env: env.clone(),
                logins: Vec::new(),
            })),
            helper,
            env,
        }
    }

    fn add(&self, cred: StoredCredential) {
        self.backend
            .borrow_mut()
            .add_login_async(cred, Box::new(|_| {}));
    }

    /// Runs the handler, and returns its result. The fakes answer at once, so
    /// the result is there when the handler returns.
    fn get(
        &self,
        digest: PasswordFormDigest,
    ) -> Result<Vec<StoredCredential>, PasswordStoreBackendError> {
        let slot = Rc::new(RefCell::new(None));
        let result_slot = slot.clone();
        let callback: LoginsOrErrorReply = Box::new(move |result| {
            *result_slot.borrow_mut() = Some(result);
        });
        get_logins_with_affiliations_request_handler(
            digest,
            &self.backend,
            self.helper.as_ref(),
            &self.env,
            callback,
        );
        let result = slot.borrow_mut().take();
        result.expect("the handler answered")
    }
}

/// `MatchesForms` and `ElementsAreArray`: the forms in the same order.
fn assert_forms_in_order(actual: &[StoredCredential], expected: &[PasswordForm]) {
    let actual: Vec<PasswordForm> = actual.iter().map(to_password_form).collect();
    assert_eq!(actual, expected);
}

/// `UnorderedElementsAreArray`.
fn assert_forms_unordered(actual: &[StoredCredential], expected: &[PasswordForm]) {
    let actual: Vec<PasswordForm> = actual.iter().map(to_password_form).collect();
    assert_eq!(actual.len(), expected.len(), "{actual:?}");
    for form in expected {
        assert!(actual.contains(form), "{form:?} is missing from {actual:?}");
    }
}

#[test]
fn no_matches_test() {
    let idna = AsciiIdna;
    let suffixes = RuleList::new(&["com"], &[]);
    let env = UrlEnv::new(&idna, &suffixes);
    let service = FakeService {
        groups: vec![GroupedFacets {
            facets: vec![facet(&env, TEST_WEB_URL)],
            branding_info: FacetBrandingInfo::default(),
        }],
        ..FakeService::default()
    };
    let fixture = Fixture::new(service, true);
    let result = fixture.get(create_form_digest(TEST_WEB_URL));
    assert_eq!(result, Ok(Vec::new()));
}

#[test]
fn exact_and_psl_matches_test() {
    let idna = AsciiIdna;
    let suffixes = RuleList::new(&["com"], &[]);
    let env = UrlEnv::new(&idna, &suffixes);
    let service = FakeService {
        groups: vec![GroupedFacets {
            facets: vec![facet(&env, TEST_WEB_URL)],
            branding_info: FacetBrandingInfo::default(),
        }],
        ..FakeService::default()
    };
    let fixture = Fixture::new(service, true);
    fixture.add(create_stored_credential(
        TEST_WEB_URL,
        "username1",
        "password",
    ));
    fixture.add(create_stored_credential(
        TEST_PSL_URL,
        "username2",
        "password",
    ));

    let result = fixture
        .get(create_form_digest(TEST_WEB_URL))
        .expect("no error");

    let mut expected_1 = create_form(TEST_WEB_URL, "username1", "password");
    expected_1.match_type = Some(MatchType::EXACT);
    let mut expected_2 = create_form(TEST_PSL_URL, "username2", "password");
    expected_2.match_type = Some(MatchType::PSL);
    assert_forms_in_order(&result, &[expected_1, expected_2]);
}

#[test]
fn affiliated_matches_only_test() {
    let idna = AsciiIdna;
    let suffixes = RuleList::new(&["com"], &[]);
    let env = UrlEnv::new(&idna, &suffixes);
    let service = FakeService {
        affiliated: vec![
            facet(&env, AFFILIATED_WEB_URL),
            facet(&env, AFFILIATED_ANDROID_APP),
        ],
        groups: vec![GroupedFacets {
            facets: vec![facet(&env, TEST_WEB_URL)],
            branding_info: FacetBrandingInfo::default(),
        }],
        ..FakeService::default()
    };
    let fixture = Fixture::new(service, true);
    fixture.add(create_stored_credential(
        AFFILIATED_WEB_URL,
        "username1",
        "password",
    ));
    fixture.add(create_stored_credential(
        AFFILIATED_ANDROID_APP,
        "username2",
        "password",
    ));

    let result = fixture
        .get(create_form_digest(TEST_WEB_URL))
        .expect("no error");

    let mut expected_web = create_form(AFFILIATED_WEB_URL, "username1", "password");
    expected_web.match_type = Some(MatchType::AFFILIATED);
    let mut expected_android = create_form(AFFILIATED_ANDROID_APP, "username2", "password");
    expected_android.affiliated_web_realm = AFFILIATED_WEB_URL.to_string();
    expected_android.match_type = Some(MatchType::AFFILIATED);
    assert_forms_unordered(&result, &[expected_web, expected_android]);
}

#[test]
fn affiliated_and_psl_matches_test() {
    let idna = AsciiIdna;
    let suffixes = RuleList::new(&["com"], &[]);
    let env = UrlEnv::new(&idna, &suffixes);
    let service = FakeService {
        affiliated: vec![
            facet(&env, AFFILIATED_WEB_URL),
            facet(&env, AFFILIATED_ANDROID_APP),
        ],
        groups: vec![GroupedFacets {
            facets: vec![facet(&env, TEST_WEB_URL)],
            branding_info: FacetBrandingInfo::default(),
        }],
        ..FakeService::default()
    };
    let fixture = Fixture::new(service, true);
    fixture.add(create_stored_credential(
        TEST_WEB_URL,
        "username1",
        "password",
    ));
    fixture.add(create_stored_credential(
        TEST_PSL_URL,
        "username2",
        "password",
    ));
    fixture.add(create_stored_credential(
        AFFILIATED_WEB_URL,
        "username3",
        "password",
    ));
    fixture.add(create_stored_credential(
        AFFILIATED_ANDROID_APP,
        "username4",
        "password",
    ));

    let result = fixture
        .get(create_form_digest(TEST_WEB_URL))
        .expect("no error");

    let mut expected_1 = create_form(TEST_WEB_URL, "username1", "password");
    expected_1.match_type = Some(MatchType::EXACT);
    let mut expected_2 = create_form(TEST_PSL_URL, "username2", "password");
    expected_2.match_type = Some(MatchType::PSL);
    let mut expected_3 = create_form(AFFILIATED_WEB_URL, "username3", "password");
    expected_3.match_type = Some(MatchType::AFFILIATED);
    let mut expected_4 = create_form(AFFILIATED_ANDROID_APP, "username4", "password");
    expected_4.affiliated_web_realm = AFFILIATED_WEB_URL.to_string();
    expected_4.match_type = Some(MatchType::AFFILIATED);
    assert_forms_unordered(&result, &[expected_1, expected_2, expected_3, expected_4]);
}

#[test]
fn affiliations_are_psl_test() {
    let idna = AsciiIdna;
    let suffixes = RuleList::new(&["com"], &[]);
    let env = UrlEnv::new(&idna, &suffixes);
    let service = FakeService {
        affiliated: vec![facet(&env, TEST_WEB_URL), facet(&env, TEST_PSL_URL)],
        groups: vec![GroupedFacets {
            facets: vec![facet(&env, TEST_WEB_URL)],
            branding_info: FacetBrandingInfo::default(),
        }],
        ..FakeService::default()
    };
    let fixture = Fixture::new(service, true);
    fixture.add(create_stored_credential(
        TEST_WEB_URL,
        "username1",
        "password",
    ));
    fixture.add(create_stored_credential(
        TEST_PSL_URL,
        "username2",
        "password",
    ));

    let result = fixture
        .get(create_form_digest(TEST_WEB_URL))
        .expect("no error");

    let mut expected_1 = create_form(TEST_WEB_URL, "username1", "password");
    expected_1.match_type = Some(MatchType::EXACT);
    let mut expected_2 = create_form(TEST_PSL_URL, "username2", "password");
    expected_2.match_type = Some(MatchType::AFFILIATED | MatchType::PSL);
    assert_forms_in_order(&result, &[expected_1, expected_2]);
}

#[test]
fn grouped_matches_only_test() {
    let idna = AsciiIdna;
    let suffixes = RuleList::new(&["com"], &[]);
    let env = UrlEnv::new(&idna, &suffixes);
    let service = FakeService {
        groups: vec![GroupedFacets {
            facets: vec![facet(&env, TEST_WEB_URL), facet(&env, GROUP_WEB_URL)],
            branding_info: FacetBrandingInfo::default(),
        }],
        ..FakeService::default()
    };
    let fixture = Fixture::new(service, true);
    fixture.add(create_stored_credential(
        GROUP_WEB_URL,
        "username",
        "password",
    ));

    let result = fixture
        .get(create_form_digest(TEST_WEB_URL))
        .expect("no error");

    let mut expected = create_form(GROUP_WEB_URL, "username", "password");
    expected.match_type = Some(MatchType::GROUPED);
    assert_forms_in_order(&result, &[expected]);
}

#[test]
fn grouped_and_affiliated_matches_intersect_test() {
    let idna = AsciiIdna;
    let suffixes = RuleList::new(&["com"], &[]);
    let env = UrlEnv::new(&idna, &suffixes);
    let service = FakeService {
        affiliated: vec![
            facet(&env, TEST_WEB_URL),
            facet(&env, AFFILIATED_ANDROID_APP),
        ],
        groups: vec![GroupedFacets {
            facets: vec![
                facet(&env, TEST_WEB_URL),
                facet(&env, GROUP_WEB_URL),
                facet(&env, AFFILIATED_ANDROID_APP),
            ],
            branding_info: FacetBrandingInfo::default(),
        }],
        ..FakeService::default()
    };
    let fixture = Fixture::new(service, true);
    fixture.add(create_stored_credential(
        AFFILIATED_ANDROID_APP,
        "username1",
        "password",
    ));
    fixture.add(create_stored_credential(
        GROUP_WEB_URL,
        "username2",
        "password",
    ));

    let result = fixture
        .get(create_form_digest(TEST_WEB_URL))
        .expect("no error");

    let mut expected_1 = create_form(AFFILIATED_ANDROID_APP, "username1", "password");
    expected_1.affiliated_web_realm = TEST_WEB_URL.to_string();
    expected_1.match_type = Some(MatchType::AFFILIATED | MatchType::GROUPED);
    let mut expected_2 = create_form(GROUP_WEB_URL, "username2", "password");
    expected_2.match_type = Some(MatchType::GROUPED);
    assert_forms_in_order(&result, &[expected_1, expected_2]);
}

#[test]
fn psl_match_in_extension_list_but_affiliated_test() {
    let idna = AsciiIdna;
    let suffixes = RuleList::new(&["com"], &[]);
    let env = UrlEnv::new(&idna, &suffixes);
    let service = FakeService {
        affiliated: vec![
            facet(&env, "https://a.slack.com/"),
            facet(&env, "https://b.slack.com/"),
        ],
        groups: vec![GroupedFacets {
            facets: vec![facet(&env, TEST_WEB_URL)],
            branding_info: FacetBrandingInfo::default(),
        }],
        psl: vec!["slack.com".to_string()],
    };
    let fixture = Fixture::new(service, true);
    fixture.add(create_stored_credential(
        "https://a.slack.com/",
        "test",
        "test",
    ));
    fixture.add(create_stored_credential(
        "https://b.slack.com/",
        "test2",
        "test",
    ));
    fixture.add(create_stored_credential(
        "https://c.slack.com/",
        "test3",
        "test",
    ));

    let result = fixture
        .get(create_form_digest("https://a.slack.com/"))
        .expect("no error");

    let mut expected_1 = create_form("https://a.slack.com/", "test", "test");
    expected_1.match_type = Some(MatchType::EXACT);
    let mut expected_2 = create_form("https://b.slack.com/", "test2", "test");
    // The second form is only affiliated, not PSL matched.
    expected_2.match_type = Some(MatchType::AFFILIATED);
    assert_forms_in_order(&result, &[expected_1, expected_2]);
}

#[test]
fn psl_matches_filtered_because_of_extension_list_test() {
    let idna = AsciiIdna;
    let suffixes = RuleList::new(&["com"], &[]);
    let env = UrlEnv::new(&idna, &suffixes);
    let service = FakeService {
        groups: vec![GroupedFacets {
            facets: vec![facet(&env, TEST_WEB_URL)],
            branding_info: FacetBrandingInfo::default(),
        }],
        psl: vec!["slack.com".to_string()],
        ..FakeService::default()
    };
    let fixture = Fixture::new(service, true);
    fixture.add(create_stored_credential(
        "https://a.slack.com/",
        "test",
        "test",
    ));
    fixture.add(create_stored_credential(
        "https://b.slack.com/",
        "test",
        "test",
    ));

    let result = fixture
        .get(create_form_digest("https://a.slack.com/"))
        .expect("no error");

    let mut expected = create_form("https://a.slack.com/", "test", "test");
    expected.match_type = Some(MatchType::EXACT);
    assert_forms_in_order(&result, &[expected]);
}

#[test]
fn change_password_url_is_set_test() {
    let idna = AsciiIdna;
    let suffixes = RuleList::new(&["com"], &[]);
    let env = UrlEnv::new(&idna, &suffixes);
    let change_password_url = gurl("https://example.com/.well-known/change-password/");
    let service = FakeService {
        affiliated: vec![
            facet(&env, TEST_WEB_URL),
            facet(&env, AFFILIATED_ANDROID_APP),
        ],
        groups: vec![GroupedFacets {
            facets: vec![
                facet(&env, TEST_WEB_URL),
                group_facet(&env, GROUP_WEB_URL, change_password_url.clone()),
            ],
            branding_info: FacetBrandingInfo::default(),
        }],
        ..FakeService::default()
    };
    let fixture = Fixture::new(service, true);
    let exact_form = create_form(TEST_WEB_URL, "username1", "password");
    let affiliated_form = create_form(AFFILIATED_ANDROID_APP, "username2", "password");
    let grouped_form = create_form(GROUP_WEB_URL, "username3", "password");
    fixture.add(from_password_form(exact_form.clone()));
    fixture.add(from_password_form(affiliated_form.clone()));
    fixture.add(from_password_form(grouped_form.clone()));

    let result = fixture
        .get(create_form_digest(TEST_WEB_URL))
        .expect("no error");

    let mut exact = exact_form;
    exact.match_type = Some(MatchType::EXACT);
    exact.change_password_url = change_password_url.clone();
    let mut affiliated = affiliated_form;
    affiliated.match_type = Some(MatchType::AFFILIATED);
    affiliated.affiliated_web_realm = TEST_WEB_URL.to_string();
    affiliated.change_password_url = change_password_url.clone();
    let mut grouped = grouped_form;
    grouped.match_type = Some(MatchType::GROUPED);
    grouped.change_password_url = change_password_url;
    assert_forms_unordered(&result, &[exact, affiliated, grouped]);
}

#[test]
fn change_password_url_is_set_from_requested_realm_facet_test() {
    let idna = AsciiIdna;
    let suffixes = RuleList::new(&["com"], &[]);
    let env = UrlEnv::new(&idna, &suffixes);
    let change_password_url = gurl("https://example.com/settings/password");
    let service = FakeService {
        affiliated: vec![facet(&env, TEST_WEB_URL)],
        groups: vec![GroupedFacets {
            facets: vec![group_facet(&env, TEST_WEB_URL, change_password_url.clone())],
            branding_info: FacetBrandingInfo::default(),
        }],
        ..FakeService::default()
    };
    let fixture = Fixture::new(service, true);
    fixture.add(from_password_form(create_form(
        TEST_WEB_URL,
        "username1",
        "password",
    )));

    let result = fixture
        .get(create_form_digest(TEST_WEB_URL))
        .expect("no error");

    let mut exact = create_form(TEST_WEB_URL, "username1", "password");
    exact.match_type = Some(MatchType::EXACT);
    exact.change_password_url = change_password_url;
    assert_forms_in_order(&result, &[exact]);
}

#[test]
fn affiliated_match_helper_null_test() {
    let fixture = Fixture::new(FakeService::default(), false);
    fixture.add(create_stored_credential(
        TEST_WEB_URL,
        "username1",
        "password",
    ));
    fixture.add(create_stored_credential(
        TEST_PSL_URL,
        "username2",
        "password",
    ));

    let result = fixture
        .get(create_form_digest(TEST_WEB_URL))
        .expect("no error");

    let mut expected_1 = create_form(TEST_WEB_URL, "username1", "password");
    expected_1.match_type = Some(MatchType::EXACT);
    let mut expected_2 = create_form(TEST_PSL_URL, "username2", "password");
    expected_2.match_type = Some(MatchType::PSL);
    assert_forms_in_order(&result, &[expected_1, expected_2]);
}

#[test]
fn trim_username_only_credentials_test() {
    let idna = AsciiIdna;
    let suffixes = RuleList::new(&["com"], &[]);
    let env = UrlEnv::new(&idna, &suffixes);
    let service = FakeService {
        affiliated: vec![
            facet(&env, AFFILIATED_WEB_URL),
            facet(&env, AFFILIATED_ANDROID_APP),
        ],
        groups: vec![GroupedFacets {
            facets: vec![facet(&env, AFFILIATED_WEB_URL)],
            branding_info: FacetBrandingInfo::default(),
        }],
        ..FakeService::default()
    };
    let fixture = Fixture::new(service, true);

    let username_only = PasswordForm {
        scheme: Scheme::UsernameOnly,
        signon_realm: AFFILIATED_ANDROID_APP.to_string(),
        username_value: "test".encode_utf16().collect(),
        in_store: Store::PROFILE_STORE,
        ..PasswordForm::default()
    };
    let federated = PasswordForm {
        scheme: Scheme::UsernameOnly,
        signon_realm: AFFILIATED_ANDROID_APP.to_string(),
        username_value: "test".encode_utf16().collect(),
        in_store: Store::PROFILE_STORE,
        federation_origin: SchemeHostPort::from_gurl(&env.url(), &gurl("https://google.com/")),
        skip_zero_click: false,
        ..PasswordForm::default()
    };
    fixture.add(from_password_form(username_only));
    fixture.add(from_password_form(federated.clone()));

    let result = fixture
        .get(create_form_digest(AFFILIATED_WEB_URL))
        .expect("no error");

    let mut expected = federated;
    expected.match_type = Some(MatchType::AFFILIATED);
    expected.skip_zero_click = true;
    assert_forms_in_order(&result, &[expected]);
}
