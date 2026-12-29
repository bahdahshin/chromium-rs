// Copyright 2020 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `HttpPasswordStoreMigrator`, ported from
//! `http_password_store_migrator_unittest.cc`.
//!
//! The C++ `EXPECT_CHECK_DEATH_WITH` tests are `#[should_panic]` tests here: the
//! message of the panic contains the text of the CHECK.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use components_password_manager_s1::browser::password_store::password_store_backend_error::{
    PasswordStoreBackendError, PasswordStoreBackendErrorType,
};
use components_password_manager_s1::browser::password_string::PasswordString;
use components_password_manager_s4::affiliations::match_type::MatchType;
use components_password_manager_s4::browser::password_form::{PasswordForm, Scheme, Type};
use components_password_manager_s4::browser::password_form_digest::PasswordFormDigest;
use components_password_manager_s4::browser::password_store::password_form_converters::{
    from_password_form, from_password_forms,
};
use components_password_manager_s4::browser::password_store::password_store_consumer::PasswordStoreConsumer;
use components_password_manager_s4::browser::password_store::stored_credential::StoredCredential;
use components_password_manager_s5::password_manager_metrics_util::histograms;
use url_parse_s1::{gurl, Url};
use url_s2::gurl::GURL;
use url_s3::origin::Origin;
use url_s3::scheme_host_port::SchemeHostPort;

use crate::http_password_store_migrator::{
    HttpPasswordStoreMigrator, HttpPasswordStoreMigratorConsumer,
};
use crate::test_fakes::{FakeNetworkContext, FakeStore, FakeTaskRunner, Reply};

const TEST_HTTPS_URL: &str = "https://example.org/path";
const TEST_HOST: &str = "example.org";
const TEST_HTTP_URL: &str = "http://example.org/path";
const TEST_SUBDOMAIN_HTTP_URL: &str = "http://login.example.org/path2";

const HISTOGRAM_MIGRATION_COUNT: &str = "PasswordManager.HttpPasswordMigrationCount2";
const HISTOGRAM_MIGRATION_MODE: &str = "PasswordManager.HttpPasswordMigrationMode2";

fn u(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

/// `GURL::DeprecatedGetOriginAsURL().spec()` as a string.
fn origin_spec(url: &GURL) -> String {
    let spec = url.deprecated_get_origin_as_url(&Url::default());
    String::from_utf8(spec.spec().to_vec()).expect("a URL spec is UTF-8")
}

/// `CreateTestForm()`.
fn create_test_form() -> PasswordForm {
    let url = gurl(TEST_HTTP_URL);
    PasswordForm {
        signon_realm: origin_spec(&url),
        url,
        action: gurl("https://example.org/action.html"),
        username_value: u("user"),
        password_value: PasswordString::new(u("password")),
        match_type: Some(MatchType::EXACT),
        ..PasswordForm::default()
    }
}

/// `CreateBlockedForm()`.
fn create_blocked_form() -> PasswordForm {
    let url = gurl(TEST_HTTP_URL);
    PasswordForm {
        signon_realm: origin_spec(&url),
        url,
        blocked_by_user: true,
        match_type: Some(MatchType::EXACT),
        ..PasswordForm::default()
    }
}

/// `CreateTestPSLForm()`.
fn create_test_psl_form() -> PasswordForm {
    let url = gurl(TEST_SUBDOMAIN_HTTP_URL);
    PasswordForm {
        signon_realm: origin_spec(&url),
        url: url.clone(),
        action: url,
        username_value: u("user2"),
        password_value: PasswordString::new(u("password2")),
        match_type: Some(MatchType::PSL),
        ..PasswordForm::default()
    }
}

/// `CreateAndroidCredential()`.
fn create_android_credential() -> PasswordForm {
    let signon_realm = "android://hash@com.example.android/".to_owned();
    PasswordForm {
        username_value: u("user3"),
        password_value: PasswordString::new(u("password3")),
        url: gurl(&signon_realm),
        signon_realm,
        action: GURL::default(),
        match_type: Some(MatchType::PSL),
        ..PasswordForm::default()
    }
}

/// `CreateLocalFederatedCredential()`.
fn create_local_federated_credential() -> PasswordForm {
    PasswordForm {
        username_value: u("user4"),
        signon_realm: "federation://localhost/federation.example.com".to_owned(),
        url: gurl("http://localhost/"),
        action: gurl("http://localhost/"),
        federation_origin: SchemeHostPort::from_gurl(
            &Url::default(),
            &gurl("https://federation.example.com"),
        ),
        match_type: Some(MatchType::EXACT),
        ..PasswordForm::default()
    }
}

/// The digest that the migrator asks the store for: `PasswordFormDigest(CreateTestForm())`
/// with its URL reduced to the origin.
fn expected_digest() -> PasswordFormDigest {
    PasswordFormDigest::new(
        Scheme::Html,
        "http://example.org/".to_owned(),
        gurl("http://example.org/"),
    )
}

/// The C++ `MockConsumer`: records the forms that it is given. The script, if
/// set, runs once after the forms are recorded.
#[derive(Default)]
struct MockConsumer {
    processed: RefCell<Vec<Vec<PasswordForm>>>,
    on_process: RefCell<Option<Box<dyn FnOnce()>>>,
}

impl HttpPasswordStoreMigratorConsumer for MockConsumer {
    fn process_migrated_forms(&self, forms: Vec<PasswordForm>) {
        self.processed.borrow_mut().push(forms);
        let script = self.on_process.borrow_mut().take();
        if let Some(script) = script {
            script();
        }
    }
}

/// The objects of one test. The network context answers the HSTS query with
/// `is_hsts`.
struct Harness {
    task_runner: Rc<FakeTaskRunner>,
    store: Rc<FakeStore>,
    network: Rc<FakeNetworkContext>,
    consumer: Rc<MockConsumer>,
}

impl Harness {
    fn new(is_hsts: bool) -> Self {
        Self {
            task_runner: Rc::new(FakeTaskRunner::default()),
            store: Rc::new(FakeStore::default()),
            network: Rc::new(FakeNetworkContext::new(Reply::Answer(is_hsts))),
            consumer: Rc::new(MockConsumer::default()),
        }
    }

    /// `HttpPasswordStoreMigrator(url::Origin::Create(GURL(kTestHttpsURL)), &store(),
    /// &mock_network_context(), &consumer())`.
    fn migrator(&self) -> Rc<HttpPasswordStoreMigrator> {
        let origin = Origin::create(&Url::default(), &gurl(TEST_HTTPS_URL));
        let weak: Weak<MockConsumer> = Rc::downgrade(&self.consumer);
        let consumer: Weak<dyn HttpPasswordStoreMigratorConsumer> = weak;
        HttpPasswordStoreMigrator::new(
            &origin,
            self.store.clone(),
            Some(&*self.network),
            &*self.task_runner,
            Some(consumer),
        )
    }

    /// `migrator.OnGetPasswordStoreResultsOrErrorFrom(nullptr, results)`.
    fn reply(
        &self,
        migrator: &HttpPasswordStoreMigrator,
        results: Result<Vec<StoredCredential>, PasswordStoreBackendError>,
    ) {
        PasswordStoreConsumer::on_get_password_store_results_or_error_from(
            migrator,
            &*self.store,
            results,
        );
    }

    /// `IsHSTSActiveForHost(kTestHost, _, _)` is called once, top-level.
    fn assert_hsts_queried(&self) {
        assert_eq!(
            *self.network.hosts.borrow(),
            vec![(TEST_HOST.to_owned(), true)]
        );
    }

    /// `RemoveSiteStats(http origin)` is called only if the site is HSTS.
    fn assert_site_stats_removed(&self, is_hsts: bool) {
        let expected: Vec<GURL> = if is_hsts {
            vec![gurl("http://example.org/")]
        } else {
            Vec::new()
        };
        assert_eq!(
            self.store.smart_bubble_stats.borrow().removed_site_stats,
            expected
        );
    }

    /// `GetLogins(form_digest, _)` is called once, with the HTTP digest.
    fn assert_get_logins_once(&self) {
        assert_eq!(
            self.store.get_logins_calls.borrow().len(),
            1,
            "GetLogins is called once"
        );
        assert_eq!(self.store.get_logins_calls.borrow()[0].0, expected_digest());
    }
}

fn test_empty_store(is_hsts: bool) {
    let h = Harness::new(is_hsts);
    let migrator = h.migrator();
    h.assert_get_logins_once();
    h.assert_hsts_queried();
    h.assert_site_stats_removed(is_hsts);
    h.reply(&migrator, Ok(Vec::new()));
    assert_eq!(
        *h.consumer.processed.borrow(),
        vec![Vec::<PasswordForm>::new()]
    );
}

fn test_full_store(is_hsts: bool) {
    let h = Harness::new(is_hsts);
    let migrator = h.migrator();
    h.assert_get_logins_once();
    h.assert_hsts_queried();
    h.assert_site_stats_removed(is_hsts);

    let form = create_test_form();
    let federated_form = create_local_federated_credential();
    let mut expected_form = form.clone();
    expected_form.url = gurl(TEST_HTTPS_URL);
    expected_form.signon_realm = origin_spec(&expected_form.url);
    let mut expected_federated_form = federated_form.clone();
    expected_federated_form.url = gurl("https://localhost");
    expected_federated_form.action = gurl("https://localhost");

    h.reply(
        &migrator,
        Ok(from_password_forms(vec![
            create_test_psl_form(),
            form.clone(),
            create_android_credential(),
            federated_form.clone(),
        ])),
    );
    {
        let added = h.store.add_login_calls.borrow();
        assert_eq!(added.len(), 2);
        assert!(added[0] == from_password_form(expected_form.clone()));
        assert!(added[1] == from_password_form(expected_federated_form.clone()));
    }
    {
        let removed = h.store.remove_login_calls.borrow();
        if is_hsts {
            assert_eq!(removed.len(), 2);
            assert!(removed[0] == from_password_form(form));
            assert!(removed[1] == from_password_form(federated_form));
        } else {
            assert!(removed.is_empty());
        }
    }
    assert_eq!(
        *h.consumer.processed.borrow(),
        vec![vec![expected_form, expected_federated_form]]
    );
}

fn test_migrator_deletion_by_consumer(is_hsts: bool) {
    let h = Harness::new(is_hsts);
    let holder: Rc<RefCell<Option<Rc<HttpPasswordStoreMigrator>>>> =
        Rc::new(RefCell::new(Some(h.migrator())));
    let migrator = holder.borrow().clone().expect("the migrator");
    let deleter = holder.clone();
    *h.consumer.on_process.borrow_mut() = Some(Box::new(move || {
        deleter.borrow_mut().take();
    }));
    drop(holder);
    h.reply(&migrator, Ok(Vec::new()));
    drop(migrator);
    assert_eq!(
        *h.consumer.processed.borrow(),
        vec![Vec::<PasswordForm>::new()]
    );
    h.assert_site_stats_removed(is_hsts);
}

fn test_migrator_receives_backend_error(is_hsts: bool) {
    let h = Harness::new(is_hsts);
    let migrator = h.migrator();
    h.assert_get_logins_once();
    h.assert_hsts_queried();
    h.assert_site_stats_removed(is_hsts);
    h.reply(
        &migrator,
        Err(PasswordStoreBackendError::new(
            PasswordStoreBackendErrorType::AuthErrorResolvable,
        )),
    );
    assert_eq!(
        *h.consumer.processed.borrow(),
        vec![Vec::<PasswordForm>::new()]
    );
}

#[test]
fn empty_store_with_hsts() {
    test_empty_store(true);
}

#[test]
fn empty_store_without_hsts() {
    test_empty_store(false);
}

#[test]
fn full_store_with_hsts() {
    test_full_store(true);
}

#[test]
fn full_store_without_hsts() {
    test_full_store(false);
}

#[test]
fn migrator_deletion_by_consumer_with_hsts() {
    test_migrator_deletion_by_consumer(true);
}

#[test]
fn migrator_deletion_by_consumer_without_hsts() {
    test_migrator_deletion_by_consumer(false);
}

#[test]
fn migrator_receives_backend_error_with_hsts() {
    test_migrator_receives_backend_error(true);
}

#[test]
fn migrator_receives_backend_error_without_hsts() {
    test_migrator_receives_backend_error(false);
}

#[test]
fn skips_blocklisted_forms_during_migration() {
    let h = Harness::new(true);
    let http_form = create_test_form();
    let mut expected_https_form = http_form.clone();
    expected_https_form.url = gurl(TEST_HTTPS_URL);
    expected_https_form.signon_realm = origin_spec(&expected_https_form.url);
    let migrator = h.migrator();
    h.reply(
        &migrator,
        Ok(from_password_forms(vec![
            create_blocked_form(),
            http_form.clone(),
        ])),
    );
    assert!(h.store.add_login_calls.borrow()[0] == from_password_form(expected_https_form.clone()));
    assert_eq!(h.store.add_login_calls.borrow().len(), 1);
    assert_eq!(h.store.remove_login_calls.borrow().len(), 1);
    assert!(h.store.remove_login_calls.borrow()[0] == from_password_form(http_form));
    assert_eq!(
        *h.consumer.processed.borrow(),
        vec![vec![expected_https_form]]
    );
}

#[test]
fn does_not_record_migration_metrics_for_blocklisted_form() {
    let h = Harness::new(false);
    let migrator = h.migrator();
    h.reply(
        &migrator,
        Ok(from_password_forms(vec![create_blocked_form()])),
    );
    assert_eq!(
        *h.consumer.processed.borrow(),
        vec![Vec::<PasswordForm>::new()]
    );
    assert_eq!(histograms().total(HISTOGRAM_MIGRATION_COUNT), 0);
    assert_eq!(histograms().total(HISTOGRAM_MIGRATION_MODE), 0);
}

#[test]
fn skips_non_http_url_forms_during_migration() {
    let h = Harness::new(true);
    let http_form = create_test_form();
    let mut expected_https_form = http_form.clone();
    expected_https_form.url = gurl(TEST_HTTPS_URL);
    expected_https_form.signon_realm = origin_spec(&expected_https_form.url);
    let mut mismatched_form = create_test_form();
    mismatched_form.url = gurl(TEST_HTTPS_URL);
    let mut invalid_http_form = create_test_form();
    invalid_http_form.url = gurl("http://");
    let migrator = h.migrator();
    h.reply(
        &migrator,
        Ok(from_password_forms(vec![
            mismatched_form,
            invalid_http_form,
            http_form.clone(),
        ])),
    );
    assert_eq!(h.store.add_login_calls.borrow().len(), 1);
    assert!(h.store.add_login_calls.borrow()[0] == from_password_form(expected_https_form.clone()));
    assert_eq!(h.store.remove_login_calls.borrow().len(), 1);
    assert!(h.store.remove_login_calls.borrow()[0] == from_password_form(http_form));
    assert_eq!(
        *h.consumer.processed.borrow(),
        vec![vec![expected_https_form]]
    );
}

#[test]
fn migrate_http_form_to_https_test_signon_realm() {
    let origins = [
        gurl("http://example.org/"),
        gurl("http://example.org/path/"),
    ];
    for origin in origins {
        let http_html_form = PasswordForm {
            url: origin.clone(),
            signon_realm: "http://example.org/".to_owned(),
            scheme: Scheme::Html,
            ..PasswordForm::default()
        };
        let non_html_empty_realm_form = PasswordForm {
            url: origin.clone(),
            signon_realm: "http://example.org/".to_owned(),
            scheme: Scheme::Basic,
            ..PasswordForm::default()
        };
        let non_html_form = PasswordForm {
            url: origin,
            signon_realm: "http://example.org/realm".to_owned(),
            scheme: Scheme::Basic,
            ..PasswordForm::default()
        };
        assert_eq!(
            HttpPasswordStoreMigrator::migrate_http_form_to_https(&http_html_form).signon_realm,
            "https://example.org/"
        );
        assert_eq!(
            HttpPasswordStoreMigrator::migrate_http_form_to_https(&non_html_empty_realm_form)
                .signon_realm,
            "https://example.org/"
        );
        assert_eq!(
            HttpPasswordStoreMigrator::migrate_http_form_to_https(&non_html_form).signon_realm,
            "https://example.org/realm"
        );
    }
}

#[test]
fn migrate_http_form_to_https_test_skip_zero_click() {
    let mut http_form = PasswordForm {
        url: gurl("http://example.org/"),
        signon_realm: "http://example.org/".to_owned(),
        scheme: Scheme::Html,
        skip_zero_click: true,
        r#type: Type::Generated,
        ..PasswordForm::default()
    };
    assert!(!HttpPasswordStoreMigrator::migrate_http_form_to_https(&http_form).skip_zero_click);
    http_form.skip_zero_click = true;
    http_form.r#type = Type::ReceivedViaSharing;
    assert!(HttpPasswordStoreMigrator::migrate_http_form_to_https(&http_form).skip_zero_click);
}

#[test]
#[should_panic(expected = "CHECK(!https_origin.opaque()) failed")]
fn constructor_check_fails_for_opaque_origin() {
    let h = Harness::new(true);
    let origin = Origin::create(&Url::default(), &gurl(""));
    let _ = HttpPasswordStoreMigrator::new(
        &origin,
        h.store.clone(),
        Some(&*h.network),
        &*h.task_runner,
        None,
    );
}

#[test]
#[should_panic(expected = "kHttpsScheme")]
fn constructor_check_fails_for_non_https_origin() {
    let h = Harness::new(true);
    let origin = Origin::create(&Url::default(), &gurl(TEST_HTTP_URL));
    let _ = HttpPasswordStoreMigrator::new(
        &origin,
        h.store.clone(),
        Some(&*h.network),
        &*h.task_runner,
        None,
    );
}

#[test]
#[should_panic(expected = "kHttpScheme")]
fn migrate_http_form_to_https_check_fails_for_https_form() {
    let mut https_form = create_test_form();
    https_form.url = gurl(TEST_HTTPS_URL);
    let _ = HttpPasswordStoreMigrator::migrate_http_form_to_https(&https_form);
}

#[test]
#[should_panic(expected = "is_valid")]
fn migrate_http_form_to_https_check_fails_for_empty_url() {
    let _ = HttpPasswordStoreMigrator::migrate_http_form_to_https(&PasswordForm::default());
}

#[test]
#[should_panic(expected = "is_valid")]
fn migrate_http_form_to_https_check_fails_for_invalid_http_url() {
    let mut invalid_http_form = create_test_form();
    invalid_http_form.url = gurl("http://");
    let _ = HttpPasswordStoreMigrator::migrate_http_form_to_https(&invalid_http_form);
}
