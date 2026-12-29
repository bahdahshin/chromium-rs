// Copyright 2020 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/password_manager/core/browser/http_password_store_migrator.{h,cc}`.
//!
//! The migrator moves or copies the passwords saved on an HTTP origin to its
//! HTTPS origin. Two asynchronous answers are needed before it acts: the
//! password store results, and the HSTS query of the network context.
//!
//! The C++ `HttpPasswordStoreMigrator` is owned by its embedder and is a
//! `PasswordStoreConsumer`. Here it lives in an `Rc`, and the store and the HSTS
//! reply hold a `Weak` to it, as the C++ code holds a `WeakPtr`.
//!
//! The C++ constructor posts the HSTS callback to the current sequence. Rust
//! has no current-sequence runner, so the constructor takes it as the
//! `task_runner` argument.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use components_password_manager_s2::browser::hsts_query::{
    post_hsts_query_for_host_and_network_context, HstsResult,
};
use components_password_manager_s4::browser::password_form::{
    GenerationUploadStatus, PasswordForm, Type,
};
use components_password_manager_s4::browser::password_form_digest::PasswordFormDigest;
use components_password_manager_s4::browser::password_store::password_form_converters::{
    from_password_form, to_password_forms,
};
use components_password_manager_s4::browser::password_store::password_store_consumer::PasswordStoreConsumer;
use components_password_manager_s4::browser::password_store::password_store_interface::PasswordStoreInterface;
use components_password_manager_s4::browser::password_store::stored_credential::StoredCredential;
use components_password_manager_s5::password_manager_metrics_util::histograms;
use components_password_manager_s8::password_manager_util::{
    get_match_type_of_form, get_signon_realm_with_protocol_excluded, GetLoginMatchType,
};
use net_http_s4::external::SequencedTaskRunner;
use url_parse_s1::Url;
use url_s1::url_canon::Replacements;
use url_s2::gurl::GURL;
use url_s3::origin::Origin;

/// `HttpPasswordMigrationMode`. These values are persisted to logs. Entries
/// should not be renumbered and numeric values should never be reused.
///
/// Needs to stay in sync with `HttpPasswordMigrationMode` in enums.xml.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HttpPasswordMigrationMode {
    /// HTTP credentials are deleted after migration to HTTPS.
    Move = 0,
    /// HTTP credentials are kept after migration to HTTPS.
    Copy = 1,
}

impl HttpPasswordMigrationMode {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::Copy;
}

/// The embedder of an [`HttpPasswordStoreMigrator`]. It is notified of the forms
/// that were migrated to HTTPS.
pub trait HttpPasswordStoreMigratorConsumer {
    /// Notify the embedder that `forms` were migrated to HTTPS. `forms` contain
    /// the updated HTTPS scheme.
    fn process_migrated_forms(&self, forms: Vec<PasswordForm>);
}

/// Migrates the passwords saved on HTTP to HTTPS. It determines whether HTTP
/// passwords should be moved or copied, depending on the site's HSTS status.
///
/// If a site has HSTS enabled, the HTTP password is considered obsolete and is
/// replaced by an HTTPS version. If HSTS is not enabled, some parts of the site
/// might still be served via HTTP, so the password is copied. If a site has
/// migrated to HTTPS and HSTS is enabled, the corresponding HTTP site
/// statistics are cleared as well, since they are obsolete.
pub struct HttpPasswordStoreMigrator {
    /// The store that holds the HTTP passwords.
    store: Rc<dyn PasswordStoreInterface>,
    /// The embedder that gets the migrated forms. Empty if it is gone.
    consumer: Option<Weak<dyn HttpPasswordStoreMigratorConsumer>>,
    // `ProcessPasswordStoreResults()` requires that both `OnHSTSQueryResult()`
    // and `OnGetPasswordStoreResults()` have returned. They can return in any
    // order, so two flags record which answers came in.
    got_hsts_query_result: Cell<bool>,
    got_password_store_results: Cell<bool>,
    mode: Cell<HttpPasswordMigrationMode>,
    results: RefCell<Vec<PasswordForm>>,
    http_origin_domain: Origin,
}

impl HttpPasswordStoreMigrator {
    /// Starts a migration for `https_origin`. `https_origin` must be a valid
    /// HTTPS origin, and `store` must be set. The C++ constructor queries the
    /// store and the HSTS state at once, so both answers come later.
    ///
    /// # Panics
    ///
    /// Panics if `https_origin` is opaque or is not HTTPS, as the C++ CHECKs do.
    pub fn new(
        https_origin: &Origin,
        store: Rc<dyn PasswordStoreInterface>,
        network_context: Option<
            &dyn chromium_mojom::services::network::public::mojom::network_context::NetworkContext,
        >,
        task_runner: &dyn SequencedTaskRunner,
        consumer: Option<Weak<dyn HttpPasswordStoreMigratorConsumer>>,
    ) -> Rc<Self> {
        assert!(
            !https_origin.opaque(),
            "CHECK(!https_origin.opaque()) failed"
        );
        assert_eq!(
            https_origin.scheme(),
            b"https",
            "CHECK_EQ(https_origin.scheme(), url::kHttpsScheme) failed"
        );
        let deps = Url::default();
        let mut rep = Replacements::<u8>::default();
        rep.set_scheme_str(b"http");
        let http_origin = https_origin.get_url(&deps).replace_components(&deps, &rep);
        let form = PasswordFormDigest::new(
            components_password_manager_s4::browser::password_form::Scheme::Html,
            String::from_utf8_lossy(http_origin.deprecated_get_origin_as_url(&deps).spec())
                .into_owned(),
            http_origin.clone(),
        );
        let migrator = Rc::new(Self {
            store: store.clone(),
            consumer,
            got_hsts_query_result: Cell::new(false),
            got_password_store_results: Cell::new(false),
            mode: Cell::new(HttpPasswordMigrationMode::Move),
            results: RefCell::new(Vec::new()),
            http_origin_domain: Origin::create(&deps, &http_origin),
        });
        let consumer_weak: Weak<dyn PasswordStoreConsumer> = Rc::downgrade(&migrator) as _;
        store.get_logins(&form, consumer_weak);
        let weak = Rc::downgrade(&migrator);
        post_hsts_query_for_host_and_network_context(
            task_runner,
            https_origin,
            network_context,
            Box::new(move |is_hsts| {
                if let Some(migrator) = weak.upgrade() {
                    migrator.on_hsts_query_result(is_hsts);
                }
            }),
        );
        migrator
    }

    /// `MigrateHttpFormToHttps(http_form)`: the HTTPS version of `http_form`.
    ///
    /// # Panics
    ///
    /// Panics if the URL of `http_form` is not a valid HTTP URL, as the C++
    /// CHECK does.
    pub fn migrate_http_form_to_https(http_form: &PasswordForm) -> PasswordForm {
        assert!(
            http_form.url.is_valid() && http_form.url.scheme_is(b"http"),
            "CHECK(http_form.url.is_valid() && http_form.url.SchemeIs(url::kHttpScheme)) failed"
        );
        let deps = Url::default();
        let mut https_form = http_form.clone();
        let mut rep = Replacements::<u8>::default();
        rep.set_scheme_str(b"https");
        https_form.url = http_form.url.replace_components(&deps, &rep);
        // Only replace the scheme of the signon_realm in case it is HTTP. Do not
        // change the signon_realm for federated credentials.
        if GURL::from_bytes(&deps, http_form.signon_realm.as_bytes()).scheme_is(b"http") {
            https_form.signon_realm = format!(
                "https://{}",
                get_signon_realm_with_protocol_excluded(&https_form)
            );
        }
        // If `action` is not HTTPS then it's most likely obsolete. Otherwise, it
        // may still be valid.
        if !http_form.action.scheme_is(b"https") {
            https_form.action = https_form.url.clone();
        }
        https_form.form_data = Default::default();
        https_form.generation_upload_status = GenerationUploadStatus::NoSignalSent;
        if https_form.r#type != Type::ReceivedViaSharing {
            https_form.skip_zero_click = false;
        }
        https_form
    }

    /// `OnHSTSQueryResult`: the HSTS state of the site is known.
    fn on_hsts_query_result(&self, is_hsts: HstsResult) {
        self.mode.set(if is_hsts == HstsResult::Yes {
            HttpPasswordMigrationMode::Move
        } else {
            HttpPasswordMigrationMode::Copy
        });
        self.got_hsts_query_result.set(true);
        if is_hsts == HstsResult::Yes {
            let stats_store = self.store.get_smart_bubble_stats_store();
            stats_store
                .borrow_mut()
                .remove_site_stats(&self.http_origin_domain.get_url(&Url::default()));
        }
        if self.got_password_store_results.get() {
            self.process_password_store_results();
        }
    }

    /// `ProcessPasswordStoreResults`: migrates the exact HTTP matches, and
    /// notifies the consumer.
    fn process_password_store_results(&self) {
        let mut results = self.results.borrow_mut();
        // Only migrate exact-match HTTP credentials. `GetLogins()` also returns
        // HTTP "Never save" (`blocked_by_user`) entries, which should not carry
        // over to HTTPS or be counted as migrated passwords. Exact matching
        // compares `signon_realm`, which can disagree with `url` for persisted or
        // synced entries, so skip entries whose URL is invalid or not HTTP.
        results.retain(|form| {
            !form.blocked_by_user
                && get_match_type_of_form(form) == GetLoginMatchType::Exact
                && form.url.is_valid()
                && form.url.scheme_is(b"http")
        });
        // Add the new credentials to the password store. The HTTP forms are
        // removed if `mode_` is `Move`.
        for form in results.iter_mut() {
            let new_form = Self::migrate_http_form_to_https(form);
            self.store
                .add_login(from_password_form(new_form.clone()), Box::new(|| {}));
            if self.mode.get() == HttpPasswordMigrationMode::Move {
                self.store.remove_login(&from_password_form(form.clone()));
            }
            *form = new_form;
        }
        // Only log data if there was at least one migrated password.
        if !results.is_empty() {
            let histograms = histograms();
            histograms.record(
                "PasswordManager.HttpPasswordMigrationCount2",
                i64::try_from(results.len()).unwrap_or(i64::MAX),
            );
            histograms.record(
                "PasswordManager.HttpPasswordMigrationMode2",
                i64::from(self.mode.get() as i32),
            );
        }
        let forms = std::mem::take(&mut *results);
        // The borrow ends before the consumer runs, since the consumer may call
        // back into the migrator.
        drop(results);
        if let Some(consumer) = self.consumer.as_ref().and_then(Weak::upgrade) {
            consumer.process_migrated_forms(forms);
        }
    }
}

impl PasswordStoreConsumer for HttpPasswordStoreMigrator {
    fn on_get_password_store_results_or_error_from(
        &self,
        _store: &dyn PasswordStoreInterface,
        results_or_error: Result<
            Vec<StoredCredential>,
            components_password_manager_s1::browser::password_store::password_store_backend_error::PasswordStoreBackendError,
        >,
    ) {
        if let Ok(results) = results_or_error {
            *self.results.borrow_mut() = to_password_forms(results);
        }
        self.got_password_store_results.set(true);
        if self.got_hsts_query_result.get() {
            self.process_password_store_results();
        }
    }
}
