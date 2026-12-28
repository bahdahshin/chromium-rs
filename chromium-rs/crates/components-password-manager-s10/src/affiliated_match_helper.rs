// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/password_manager/core/browser/affiliation/affiliated_match_helper.h`
//! and `.cc`: finds the affiliated and grouped realms of a web credential, and
//! injects affiliation and branding into Android credentials.
//!
//! The C++ `base::OnceCallback` chains and barrier closures are plain closures
//! that share their state through `Rc`. The C++ `WeakPtr` is
//! [`AffiliatedMatchHelperWeak`].

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::rc::{Rc, Weak};

use components_affiliations_s1::affiliation_service::{AffiliationService, ResultCallback};
use components_password_manager_s1::browser::password_store::password_store_backend_error::PasswordStoreBackendError;
use components_password_manager_s4::browser::password_form::Scheme;
use components_password_manager_s4::browser::password_form_digest::PasswordFormDigest;
use components_password_manager_s4::browser::password_store::stored_credential::StoredCredential;
use components_regional_capabilities_s1::affiliation_utils::{
    AffiliatedFacets, Facet, FacetUri, GroupedFacets,
};
use components_regional_capabilities_s1::url_env::UrlEnv;
use net_base_s1::registry_controlled_domain::SuffixSet;
use third_party_api::icu::Idna;
use url_s2::gurl::GURL;

/// `AffiliatedRealmsCallback`: the affiliated facets, the grouped facets and
/// the change password URL of the group.
pub type AffiliatedRealmsCallback = Box<dyn FnOnce(Vec<Facet>, Vec<Facet>, GURL)>;

/// `PSLExtensionCallback`.
pub type PslExtensionCallback = Box<dyn FnOnce(&BTreeSet<String>)>;

/// The result callback of [`AffiliatedMatchHelper::inject_affiliation_and_branding_information`].
pub type InjectResultCallback =
    Box<dyn FnOnce(Result<Vec<StoredCredential>, PasswordStoreBackendError>)>;

/// The affiliation service and the IDNA converter and suffix graph of the helper.
type ServiceParts = (
    Rc<RefCell<dyn AffiliationService>>,
    Rc<dyn Idna>,
    Rc<dyn SuffixSet>,
);

/// The final callback of `get_affiliated_and_grouped_realms`, with its arguments.
type RealmsOutput = (AffiliatedRealmsCallback, Vec<Facet>, Vec<Facet>, GURL);

/// The affiliated facets of one request, or the grouped facets of one request.
enum Realms {
    Affiliated(Vec<Facet>),
    Grouped(GroupedRealms),
}

/// `GroupedRealms`.
struct GroupedRealms {
    facets: Vec<Facet>,
    change_password_url: GURL,
}

/// The state that the callbacks share.
pub(crate) struct Inner {
    affiliation_service: Rc<RefCell<dyn AffiliationService>>,
    idna: Rc<dyn Idna>,
    suffixes: Rc<dyn SuffixSet>,
    psl_extensions: BTreeSet<String>,
    psl_extensions_callbacks: Vec<PslExtensionCallback>,
    /// True while the PSL request is on the stack and the service borrow is held.
    psl_dispatching: bool,
    /// An answer that came during the PSL request, to be delivered after it.
    psl_ready: Option<Vec<String>>,
}

/// `AffiliatedMatchHelper`.
pub struct AffiliatedMatchHelper {
    inner: Rc<RefCell<Inner>>,
}

/// `base::WeakPtr<AffiliatedMatchHelper>`.
#[derive(Clone)]
pub struct AffiliatedMatchHelperWeak {
    inner: Weak<RefCell<Inner>>,
}

impl AffiliatedMatchHelperWeak {
    /// The helper, if it still exists.
    pub fn upgrade(&self) -> Option<AffiliatedMatchHelper> {
        self.inner
            .upgrade()
            .map(|inner| AffiliatedMatchHelper { inner })
    }
}

/// `IsValidAndroidCredential`.
///
/// Reads the form's signon realm as an Android facet URI.
fn is_valid_android_credential(env: &UrlEnv, form: &StoredCredential) -> bool {
    form.scheme == Scheme::Html
        && components_regional_capabilities_s1::affiliation_utils::is_valid_android_facet_uri(
            env,
            form.signon_realm.as_bytes(),
        )
}

/// `GetFacets`: the facets of `facets` that are Android or web facets other
/// than `original_facet_uri`. Web facets are used on every platform except
/// Android, and this port is for Linux and ChromeOS.
///
/// # Panics
///
/// Panics if a web facet URI has a trailing slash, as the C++ `assert` does.
fn get_facets(original_facet_uri: &FacetUri, facets: &[Facet]) -> Vec<Facet> {
    let mut result = Vec::with_capacity(facets.len());
    for affiliated_facet in facets {
        if affiliated_facet.uri == *original_facet_uri {
            continue;
        }
        if affiliated_facet.uri.is_valid_android_facet_uri() {
            result.push(affiliated_facet.clone());
        }
        if affiliated_facet.uri.is_valid_web_facet_uri() {
            assert!(
                !affiliated_facet.uri.canonical_spec().ends_with(b"/"),
                "a web facet URI has no trailing slash"
            );
            result.push(affiliated_facet.clone());
        }
    }
    result
}

/// `ProcessAffiliatedFacets`: empty when the request failed.
fn process_affiliated_facets(
    original_facet_uri: &FacetUri,
    results: &AffiliatedFacets,
    success: bool,
) -> Vec<Facet> {
    if !success {
        return Vec::new();
    }
    get_facets(original_facet_uri, results)
}

/// `ProcessGroupedFacets`.
///
/// # Panics
///
/// Panics unless `results` has exactly one group, as the C++ `CHECK_EQ` does.
fn process_grouped_facets(
    original_facet_uri: &FacetUri,
    results: &[GroupedFacets],
) -> GroupedRealms {
    // GetGroupingInfo() returns one group for the requested facet, which holds
    // the requested realm itself.
    assert_eq!(1, results.len(), "one group for one facet");
    // In merged multi-domain groups this may pick another domain's URL rather
    // than `original_facet_uri`'s. This is intentional: callers only check
    // `.is_valid()` and never navigate to this cached URL directly.
    let change_password_url = results[0]
        .facets
        .iter()
        .find(|facet| facet.change_password_url.is_valid())
        .map(|facet| facet.change_password_url.clone())
        .unwrap_or_default();
    GroupedRealms {
        facets: get_facets(original_facet_uri, &results[0].facets),
        change_password_url,
    }
}

/// The barrier of the two requests of `get_affiliated_and_grouped_realms`.
/// Runs the final callback once both requests are done.
struct RealmsBarrier {
    pending: usize,
    affiliated: Option<Vec<Facet>>,
    grouped: Option<GroupedRealms>,
    callback: Option<AffiliatedRealmsCallback>,
    /// True while the service calls are on the stack and the service borrow is held.
    dispatching: bool,
    /// The output, when the last answer came during the service calls.
    ready: Option<RealmsOutput>,
}

/// Runs the final callback of `get_affiliated_and_grouped_realms`, or keeps its
/// output until the service call that is on the stack has returned. The
/// service is borrowed during that call, so the callback must not run inside it.
fn deliver_realms(barrier: &RefCell<RealmsBarrier>, output: RealmsOutput) {
    let (callback, affiliated, grouped, url) = {
        let mut barrier = barrier.borrow_mut();
        if barrier.dispatching {
            barrier.ready = Some(output);
            return;
        }
        output
    };
    callback(affiliated, grouped, url);
}

impl RealmsBarrier {
    /// Stores one result. Returns the callback and its arguments when this was
    /// the last result. The caller runs it, outside of any borrow.
    fn add(&mut self, result: Realms) -> Option<RealmsOutput> {
        match result {
            Realms::Affiliated(facets) => self.affiliated = Some(facets),
            Realms::Grouped(grouped) => self.grouped = Some(grouped),
        }
        self.pending -= 1;
        if self.pending > 0 {
            return None;
        }
        let callback = self.callback.take()?;
        // Both requests have answered, so both slots are filled.
        let affiliated = self.affiliated.take().unwrap_or_default();
        let grouped = self.grouped.take().unwrap_or(GroupedRealms {
            facets: Vec::new(),
            change_password_url: GURL::default(),
        });
        Some((
            callback,
            affiliated,
            grouped.facets,
            grouped.change_password_url,
        ))
    }
}

/// The state of `inject_affiliation_and_branding_information`.
struct InjectState {
    forms: Vec<StoredCredential>,
    pending: usize,
    callback: Option<InjectResultCallback>,
    /// True while the service calls are on the stack and the service borrow is held.
    dispatching: bool,
    /// True when the last answer came during the service calls, so the callback
    /// is due once they return.
    ready: bool,
}

impl AffiliatedMatchHelper {
    /// `AffiliatedMatchHelper(affiliation_service)`.
    pub fn new(
        affiliation_service: Rc<RefCell<dyn AffiliationService>>,
        idna: Rc<dyn Idna>,
        suffixes: Rc<dyn SuffixSet>,
    ) -> Self {
        Self {
            inner: Rc::new(RefCell::new(Inner {
                affiliation_service,
                idna,
                suffixes,
                psl_extensions: BTreeSet::new(),
                psl_extensions_callbacks: Vec::new(),
                psl_dispatching: false,
                psl_ready: None,
            })),
        }
    }

    /// `GetWeakPtr()`.
    pub fn get_weak_ptr(&self) -> AffiliatedMatchHelperWeak {
        AffiliatedMatchHelperWeak {
            inner: Rc::downgrade(&self.inner),
        }
    }

    /// The affiliation service, and a copy of the environment parts. The borrow
    /// of the helper ends before the service is called.
    fn service_and_parts(&self) -> ServiceParts {
        let inner = self.inner.borrow();
        (
            inner.affiliation_service.clone(),
            inner.idna.clone(),
            inner.suffixes.clone(),
        )
    }

    /// `GetAffiliatedAndGroupedRealms(observed_form, result_callback)`.
    /// `result_callback` runs in both cases, on the same thread.
    pub fn get_affiliated_and_grouped_realms(
        &self,
        observed_form: &PasswordFormDigest,
        result_callback: AffiliatedRealmsCallback,
    ) {
        let (service, idna, suffixes) = self.service_and_parts();
        let env = UrlEnv::new(&*idna, &*suffixes);
        if !is_valid_web_credential(&env, observed_form) {
            result_callback(Vec::new(), Vec::new(), GURL::default());
            return;
        }

        let barrier = Rc::new(RefCell::new(RealmsBarrier {
            pending: 2,
            affiliated: None,
            grouped: None,
            callback: Some(result_callback),
            dispatching: true,
            ready: None,
        }));

        let facet_uri =
            FacetUri::from_potentially_invalid_spec(&env, observed_form.signon_realm.as_bytes());
        let affiliated_barrier = barrier.clone();
        let affiliated_uri = facet_uri.clone();
        let affiliated_done = Box::new(move |results: &AffiliatedFacets, success: bool| {
            let facets = process_affiliated_facets(&affiliated_uri, results, success);
            let done = affiliated_barrier
                .borrow_mut()
                .add(Realms::Affiliated(facets));
            if let Some(output) = done {
                deliver_realms(&affiliated_barrier, output);
            }
        });
        let grouped_barrier = barrier.clone();
        let grouped_uri = facet_uri.clone();
        let grouped_done = Box::new(move |results: &[GroupedFacets]| {
            let grouped = process_grouped_facets(&grouped_uri, results);
            let done = grouped_barrier.borrow_mut().add(Realms::Grouped(grouped));
            if let Some(output) = done {
                deliver_realms(&grouped_barrier, output);
            }
        });

        service
            .borrow_mut()
            .get_affiliations_and_branding(&facet_uri, affiliated_done);
        service
            .borrow_mut()
            .get_grouping_info(vec![facet_uri], grouped_done);

        // The service calls have returned and released its borrow. Deliver the
        // output now if an answer came during the calls.
        let ready = {
            let mut barrier = barrier.borrow_mut();
            barrier.dispatching = false;
            barrier.ready.take()
        };
        if let Some((callback, affiliated, grouped, url)) = ready {
            callback(affiliated, grouped, url);
        }
    }

    /// `InjectAffiliationAndBrandingInformation(forms, result_callback)`:
    /// fills in the affiliated web realm and the branding of each Android
    /// credential in `forms`, then calls `result_callback` with `forms`.
    pub fn inject_affiliation_and_branding_information(
        &self,
        forms: Vec<StoredCredential>,
        result_callback: InjectResultCallback,
    ) {
        let (service, idna, suffixes) = self.service_and_parts();
        let env = UrlEnv::new(&*idna, &*suffixes);
        let android: Vec<(usize, FacetUri)> = forms
            .iter()
            .enumerate()
            .filter(|(_, form)| is_valid_android_credential(&env, form))
            .map(|(index, form)| {
                let uri =
                    FacetUri::from_potentially_invalid_spec(&env, form.signon_realm.as_bytes());
                (index, uri)
            })
            .collect();

        let state = Rc::new(RefCell::new(InjectState {
            forms,
            pending: android.len(),
            callback: Some(result_callback),
            dispatching: false,
            ready: false,
        }));
        if android.is_empty() {
            // A barrier of zero callbacks runs at once.
            finish_inject(&state);
            return;
        }

        state.borrow_mut().dispatching = true;
        for (index, uri) in android {
            let weak = self.get_weak_ptr();
            let state = state.clone();
            let request_uri = uri.clone();
            let callback: ResultCallback =
                Box::new(move |results: &AffiliatedFacets, success: bool| {
                    // The C++ callback is a WeakPtr bound to the helper: once the
                    // helper is gone, the barrier never completes.
                    if weak.upgrade().is_none() {
                        return;
                    }
                    if let Some(form) = state.borrow_mut().forms.get_mut(index) {
                        inject_into_form(form, &request_uri, results, success);
                    }
                    finish_one(&state);
                });
            service
                .borrow_mut()
                .get_affiliations_and_branding(&uri, callback);
        }

        // The service calls have returned and released its borrow. Finish now
        // if the last answer came during the calls.
        let ready = {
            let mut state = state.borrow_mut();
            state.dispatching = false;
            std::mem::take(&mut state.ready)
        };
        if ready {
            finish_inject(&state);
        }
    }

    /// `GetPSLExtensions(callback)`.
    pub fn get_psl_extensions(&self, callback: PslExtensionCallback) {
        let cached = self.inner.borrow().psl_extensions.clone();
        if !cached.is_empty() {
            callback(&cached);
            return;
        }

        let (service, first) = {
            let mut inner = self.inner.borrow_mut();
            inner.psl_extensions_callbacks.push(callback);
            (
                inner.affiliation_service.clone(),
                inner.psl_extensions_callbacks.len() == 1,
            )
        };
        // Only the first request asks the service. The others wait for it.
        if !first {
            return;
        }
        let weak = self.get_weak_ptr();
        self.inner.borrow_mut().psl_dispatching = true;
        service
            .borrow_mut()
            .get_psl_extensions(Box::new(move |list: Vec<String>| {
                if let Some(helper) = weak.upgrade() {
                    helper.on_psl_extensions_received(list);
                }
            }));

        // The service call has returned and released its borrow. Deliver the
        // answer now if it came during the call.
        let ready = {
            let mut inner = self.inner.borrow_mut();
            inner.psl_dispatching = false;
            inner.psl_ready.take()
        };
        if let Some(psl_extensions) = ready {
            self.finish_psl_extensions(psl_extensions);
        }
    }

    /// `OnPSLExtensionsReceived(psl_extensions)`. While the service call is on
    /// the stack, the answer is kept until the call returns.
    fn on_psl_extensions_received(&self, psl_extensions: Vec<String>) {
        {
            let mut inner = self.inner.borrow_mut();
            if inner.psl_dispatching {
                inner.psl_ready = Some(psl_extensions);
                return;
            }
        }
        self.finish_psl_extensions(psl_extensions);
    }

    /// Caches a non-empty answer and runs the waiting callbacks.
    fn finish_psl_extensions(&self, psl_extensions: Vec<String>) {
        let extensions: BTreeSet<String> = psl_extensions.into_iter().collect();
        let callbacks = {
            let mut inner = self.inner.borrow_mut();
            if !extensions.is_empty() {
                inner.psl_extensions = extensions.clone();
            }
            std::mem::take(&mut inner.psl_extensions_callbacks)
        };
        for callback in callbacks {
            callback(&extensions);
        }
    }
}

/// `IsValidWebCredential(form)`: whether `form` is a valid web credential for
/// affiliation-based matching.
pub fn is_valid_web_credential(env: &UrlEnv, form: &PasswordFormDigest) -> bool {
    let facet_uri = FacetUri::from_potentially_invalid_spec(env, form.signon_realm.as_bytes());
    form.scheme == Scheme::Html && facet_uri.is_valid_web_facet_uri()
}

/// `CompleteInjectAffiliationAndBrandingInformation` on one credential.
fn inject_into_form(
    form: &mut StoredCredential,
    facet_uri: &FacetUri,
    results: &AffiliatedFacets,
    success: bool,
) {
    // A web facet is not changed: only Android credentials get branding.
    if !success || !facet_uri.is_valid_android_facet_uri() {
        return;
    }
    let Some(facet) = results.iter().find(|facet| facet.uri == *facet_uri) else {
        return;
    };
    // Branding information: the app name and icon.
    form.app_display_name = facet.branding_info.name.clone();
    form.app_icon_url = facet.branding_info.icon_url.clone();

    // The first web realm of the affiliated facets, with a trailing slash.
    // Canonical facet URIs are ASCII, so a spec that is not UTF-8 is skipped.
    if let Some(affiliated) = results
        .iter()
        .find(|facet| facet.uri.is_valid_web_facet_uri())
    {
        if let Ok(spec) = std::str::from_utf8(affiliated.uri.canonical_spec()) {
            form.affiliated_web_realm = format!("{spec}/");
        }
    }
}

/// Runs the final callback of the injection, with the forms. While the service
/// calls are on the stack, only records that the callback is due.
fn finish_inject(state: &Rc<RefCell<InjectState>>) {
    let (callback, forms) = {
        let mut state = state.borrow_mut();
        if state.dispatching {
            state.ready = true;
            return;
        }
        let Some(callback) = state.callback.take() else {
            return;
        };
        (callback, std::mem::take(&mut state.forms))
    };
    callback(Ok(forms));
}

/// Counts one credential as done, and finishes when none is left.
fn finish_one(state: &Rc<RefCell<InjectState>>) {
    let done = {
        let mut state = state.borrow_mut();
        state.pending -= 1;
        state.pending == 0
    };
    if done {
        finish_inject(state);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;

    use chromium_base::time::Time;
    use components_affiliations_s1::affiliation_service::{
        ChangePasswordUrlCallback, GroupsCallback,
    };
    use components_affiliations_s1::affiliation_source::AffiliationSource;
    use components_feature_engagement_s1::keyed_service::KeyedService;
    use components_regional_capabilities_s1::affiliation_utils::FacetBrandingInfo;
    use net_base_s1::registry_controlled_domain::RuleList;

    const WEB_ALPHA1: &str = "https://one.alpha.example.com";
    const WEB_ALPHA2: &str = "https://two.alpha.example.com";
    const ANDROID_ALPHA3: &str = "android://hash@com.example.alpha.android";
    const ALPHA3_NAME: &str = "Facet Name Alpha 3";
    const ALPHA3_ICON: &str = "https://example.com/alpha_3.png";
    const REALM_WEB_ALPHA1: &str = "https://one.alpha.example.com/";
    const REALM_WEB_ALPHA2: &str = "https://two.alpha.example.com/";
    const REALM_ANDROID_ALPHA3: &str = "android://hash@com.example.alpha.android/";

    const WEB_BETA1: &str = "https://one.beta.example.com";
    const ANDROID_BETA2: &str = "android://hash@com.example.beta.android";
    const BETA2_NAME: &str = "Facet Name Beta 2";
    const BETA2_ICON: &str = "https://example.com/beta_2.png";
    const ANDROID_BETA3: &str = "android://hash@com.yetanother.beta.android";
    const BETA3_NAME: &str = "Facet Name Beta 3";
    const BETA3_ICON: &str = "https://example.com/beta_3.png";
    const REALM_WEB_BETA1: &str = "https://one.beta.example.com/";
    const REALM_ANDROID_BETA2: &str = "android://hash@com.example.beta.android/";

    const ANDROID_GAMMA: &str = "android://hash@com.example.gamma.android";
    const REALM_ANDROID_GAMMA: &str = "android://hash@com.example.gamma.android/";

    const CHANGE_PASSWORD_URL: &str = "https://one.alpha.example.com/change-pwd";

    /// A converter for ASCII hosts. Every host in these tests is ASCII.
    struct AsciiIdna;

    impl Idna for AsciiIdna {
        fn to_ascii(&self, host: &[u16]) -> Option<Vec<u16>> {
            host.iter().all(|&c| c < 0x80).then(|| host.to_vec())
        }
    }

    /// A fake of `AffiliationService`. It answers from canned data, and records
    /// the calls that the tests check. The answers are given at once, as the
    /// C++ tests do with `RunOnceCallback`, except for the PSL requests when
    /// `hold_psl` is set.
    #[derive(Default)]
    struct FakeService {
        /// The answer of `get_affiliations_and_branding` for each facet URI.
        affiliations: Vec<(FacetUri, AffiliatedFacets, bool)>,
        /// The answer of `get_grouping_info`.
        grouping: Vec<GroupedFacets>,
        /// The answers of `get_psl_extensions`, in order.
        psl_answers: VecDeque<Vec<String>>,
        /// Keeps the PSL callbacks instead of answering them.
        hold_psl: bool,
        /// The PSL callbacks that are kept.
        pending_psl: Vec<Box<dyn FnOnce(Vec<String>)>>,
        affiliation_calls: Vec<FacetUri>,
        grouping_calls: Vec<Vec<FacetUri>>,
        psl_calls: usize,
    }

    impl KeyedService for FakeService {}

    impl AffiliationService for FakeService {
        fn fetch_change_password_url(&mut self, _url: &GURL, _callback: ChangePasswordUrlCallback) {
            panic!("FetchChangePasswordURL is not expected in these tests");
        }

        fn get_affiliations_and_branding(
            &mut self,
            facet_uri: &FacetUri,
            result_callback: ResultCallback,
        ) {
            self.affiliation_calls.push(facet_uri.clone());
            let Some((_, facets, success)) = self
                .affiliations
                .iter()
                .find(|(uri, _, _)| uri == facet_uri)
                .cloned()
            else {
                panic!("unexpected GetAffiliationsAndBranding");
            };
            result_callback(&facets, success);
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

        fn get_grouping_info(&mut self, facet_uris: Vec<FacetUri>, callback: GroupsCallback) {
            self.grouping_calls.push(facet_uris);
            callback(self.grouping.as_slice());
        }

        fn get_psl_extensions(&mut self, callback: Box<dyn FnOnce(Vec<String>)>) {
            self.psl_calls += 1;
            if self.hold_psl {
                self.pending_psl.push(callback);
                return;
            }
            let answer = self.psl_answers.pop_front().unwrap_or_default();
            callback(answer);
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

    /// The fake, shared with the helper, which holds it as a service.
    struct Fixture {
        fake: Rc<RefCell<FakeService>>,
        helper: AffiliatedMatchHelper,
    }

    fn fixture(fake: FakeService) -> Fixture {
        let fake = Rc::new(RefCell::new(fake));
        let service: Rc<RefCell<dyn AffiliationService>> = fake.clone();
        let idna: Rc<dyn Idna> = Rc::new(AsciiIdna);
        let suffixes: Rc<dyn SuffixSet> = Rc::new(RuleList::new(&["com"], &[]));
        Fixture {
            fake,
            helper: AffiliatedMatchHelper::new(service, idna, suffixes),
        }
    }

    fn facet_uri(spec: &str) -> FacetUri {
        FacetUri::from_canonical_spec(spec.as_bytes())
    }

    /// `Facet(FacetURI)`: no branding and no change password URL.
    fn plain_facet(spec: &str) -> Facet {
        Facet::new(
            facet_uri(spec),
            FacetBrandingInfo::default(),
            GURL::default(),
            Vec::new(),
        )
    }

    /// `Facet(FacetURI, FacetBrandingInfo{name, icon})`.
    fn branded_facet(spec: &str, name: &str, icon: &str) -> Facet {
        Facet::new(
            facet_uri(spec),
            FacetBrandingInfo {
                name: name.to_string(),
                icon_url: url_parse_s1::gurl(icon),
            },
            GURL::default(),
            Vec::new(),
        )
    }

    fn equivalence_class_alpha() -> AffiliatedFacets {
        vec![
            plain_facet(WEB_ALPHA1),
            plain_facet(WEB_ALPHA2),
            branded_facet(ANDROID_ALPHA3, ALPHA3_NAME, ALPHA3_ICON),
        ]
    }

    fn equivalence_class_beta() -> AffiliatedFacets {
        vec![
            plain_facet(WEB_BETA1),
            branded_facet(ANDROID_BETA2, BETA2_NAME, BETA2_ICON),
            branded_facet(ANDROID_BETA3, BETA3_NAME, BETA3_ICON),
        ]
    }

    /// The grouped facets of the alpha class, with the branding of the group.
    fn equivalence_group_class_alpha() -> Vec<GroupedFacets> {
        vec![GroupedFacets {
            facets: vec![
                plain_facet(WEB_ALPHA1),
                plain_facet(WEB_ALPHA2),
                plain_facet(ANDROID_ALPHA3),
            ],
            branding_info: FacetBrandingInfo {
                name: ALPHA3_NAME.to_string(),
                icon_url: url_parse_s1::gurl(ALPHA3_ICON),
            },
        }]
    }

    /// An Android credential with the signon realm, as stored.
    fn android_credential(signon_realm: &str) -> StoredCredential {
        StoredCredential {
            scheme: Scheme::Html,
            signon_realm: signon_realm.to_string(),
            ..Default::default()
        }
    }

    /// The digest of an observed web form.
    fn observed_web_form(signon_realm: &str) -> PasswordFormDigest {
        PasswordFormDigest::new(Scheme::Html, signon_realm.to_string(), GURL::default())
    }

    type Realms = (Vec<Facet>, Vec<Facet>, GURL);

    /// A realms callback that records its arguments.
    fn realms_recorder() -> (AffiliatedRealmsCallback, Rc<RefCell<Vec<Realms>>>) {
        let calls: Rc<RefCell<Vec<Realms>>> = Rc::new(RefCell::new(Vec::new()));
        let sink = calls.clone();
        let callback: AffiliatedRealmsCallback = Box::new(move |affiliated, grouped, url| {
            sink.borrow_mut().push((affiliated, grouped, url));
        });
        (callback, calls)
    }

    /// The one result of a realms request. The callback must have run once.
    fn single_result(calls: &Rc<RefCell<Vec<Realms>>>) -> Realms {
        let calls = calls.borrow();
        assert_eq!(calls.len(), 1, "the callback runs once");
        calls[0].clone()
    }

    /// `UnorderedElementsAre` for facets. The facets are distinct.
    fn assert_same_facets(actual: &[Facet], expected: &[Facet]) {
        assert_eq!(actual.len(), expected.len(), "facets: {actual:?}");
        for facet in expected {
            assert!(actual.contains(facet), "missing {facet:?} in {actual:?}");
        }
    }

    fn assert_no_url(url: &GURL) {
        assert!(url.possibly_invalid_spec().is_empty(), "url: {url:?}");
    }

    /// The realms of a request that yields nothing.
    fn assert_empty_result(calls: &Rc<RefCell<Vec<Realms>>>) {
        let (affiliated, grouped, url) = single_result(calls);
        assert!(affiliated.is_empty());
        assert!(grouped.is_empty());
        assert_no_url(&url);
    }

    fn set_of(items: &[&str]) -> BTreeSet<String> {
        items.iter().map(|item| item.to_string()).collect()
    }

    type PslResults = Rc<RefCell<Vec<BTreeSet<String>>>>;

    /// The result that the injection callback records.
    type InjectOutput =
        Rc<RefCell<Option<Result<Vec<StoredCredential>, PasswordStoreBackendError>>>>;

    /// A PSL callback that records the extensions it gets.
    fn psl_recorder() -> (PslExtensionCallback, PslResults) {
        let calls: PslResults = Rc::new(RefCell::new(Vec::new()));
        let sink = calls.clone();
        let callback: PslExtensionCallback = Box::new(move |extensions: &BTreeSet<String>| {
            sink.borrow_mut().push(extensions.clone());
        });
        (callback, calls)
    }

    #[test]
    fn get_affiliated_android_realms() {
        let fake = FakeService {
            affiliations: vec![(facet_uri(WEB_BETA1), equivalence_class_beta(), true)],
            grouping: vec![GroupedFacets {
                facets: vec![plain_facet(WEB_BETA1)],
                ..Default::default()
            }],
            ..Default::default()
        };
        let fx = fixture(fake);
        let (callback, calls) = realms_recorder();

        fx.helper
            .get_affiliated_and_grouped_realms(&observed_web_form(REALM_WEB_BETA1), callback);

        assert_eq!(
            fx.fake.borrow().affiliation_calls,
            vec![facet_uri(WEB_BETA1)]
        );
        assert_eq!(
            fx.fake.borrow().grouping_calls,
            vec![vec![facet_uri(WEB_BETA1)]]
        );
        let (affiliated, grouped, url) = single_result(&calls);
        assert_same_facets(
            &affiliated,
            &[
                branded_facet(ANDROID_BETA2, BETA2_NAME, BETA2_ICON),
                branded_facet(ANDROID_BETA3, BETA3_NAME, BETA3_ICON),
            ],
        );
        assert!(grouped.is_empty());
        assert_no_url(&url);
    }

    #[test]
    fn get_affiliated_android_realms_and_websites() {
        let fake = FakeService {
            affiliations: vec![(facet_uri(WEB_ALPHA1), equivalence_class_alpha(), true)],
            grouping: vec![GroupedFacets {
                facets: vec![plain_facet(WEB_ALPHA1)],
                ..Default::default()
            }],
            ..Default::default()
        };
        let fx = fixture(fake);
        let (callback, calls) = realms_recorder();

        fx.helper
            .get_affiliated_and_grouped_realms(&observed_web_form(REALM_WEB_ALPHA1), callback);

        let (affiliated, grouped, url) = single_result(&calls);
        assert_same_facets(
            &affiliated,
            &[
                plain_facet(WEB_ALPHA2),
                branded_facet(ANDROID_ALPHA3, ALPHA3_NAME, ALPHA3_ICON),
            ],
        );
        assert!(grouped.is_empty());
        assert_no_url(&url);
    }

    #[test]
    fn get_affiliated_android_realms_yields_empty_results_for_http_basic_auth_forms() {
        let fx = fixture(FakeService::default());
        let mut observed = observed_web_form(REALM_WEB_ALPHA1);
        observed.scheme = Scheme::Basic;
        let (callback, calls) = realms_recorder();

        fx.helper
            .get_affiliated_and_grouped_realms(&observed, callback);

        assert!(fx.fake.borrow().affiliation_calls.is_empty());
        assert_empty_result(&calls);
    }

    #[test]
    fn get_affiliated_android_realms_yields_empty_results_for_http_digest_auth_forms() {
        let fx = fixture(FakeService::default());
        let mut observed = observed_web_form(REALM_WEB_ALPHA1);
        observed.scheme = Scheme::Digest;
        let (callback, calls) = realms_recorder();

        fx.helper
            .get_affiliated_and_grouped_realms(&observed, callback);

        assert!(fx.fake.borrow().affiliation_calls.is_empty());
        assert_empty_result(&calls);
    }

    #[test]
    fn get_affiliated_android_realms_yields_empty_results_for_android_keyed_forms() {
        let fx = fixture(FakeService::default());
        let observed = observed_web_form(REALM_ANDROID_BETA2);
        let (callback, calls) = realms_recorder();

        fx.helper
            .get_affiliated_and_grouped_realms(&observed, callback);

        assert!(fx.fake.borrow().affiliation_calls.is_empty());
        assert_empty_result(&calls);
    }

    #[test]
    fn get_grouped_realms() {
        let fake = FakeService {
            affiliations: vec![(facet_uri(WEB_ALPHA1), Vec::new(), true)],
            grouping: equivalence_group_class_alpha(),
            ..Default::default()
        };
        let fx = fixture(fake);
        let (callback, calls) = realms_recorder();

        fx.helper
            .get_affiliated_and_grouped_realms(&observed_web_form(REALM_WEB_ALPHA1), callback);

        let (affiliated, grouped, url) = single_result(&calls);
        assert!(affiliated.is_empty());
        assert_same_facets(
            &grouped,
            &[plain_facet(WEB_ALPHA2), plain_facet(ANDROID_ALPHA3)],
        );
        assert_no_url(&url);
    }

    #[test]
    fn get_grouped_and_affiliated_realms() {
        let fake = FakeService {
            affiliations: vec![(facet_uri(WEB_ALPHA1), equivalence_class_alpha(), true)],
            grouping: equivalence_group_class_alpha(),
            ..Default::default()
        };
        let fx = fixture(fake);
        let (callback, calls) = realms_recorder();

        fx.helper
            .get_affiliated_and_grouped_realms(&observed_web_form(REALM_WEB_ALPHA1), callback);

        let (affiliated, grouped, url) = single_result(&calls);
        assert_same_facets(
            &affiliated,
            &[
                plain_facet(WEB_ALPHA2),
                branded_facet(ANDROID_ALPHA3, ALPHA3_NAME, ALPHA3_ICON),
            ],
        );
        assert_same_facets(
            &grouped,
            &[plain_facet(WEB_ALPHA2), plain_facet(ANDROID_ALPHA3)],
        );
        assert_no_url(&url);
    }

    #[test]
    fn get_grouped_realms_when_no_match() {
        let fake = FakeService {
            affiliations: vec![(facet_uri(WEB_ALPHA1), Vec::new(), true)],
            grouping: vec![GroupedFacets {
                facets: vec![plain_facet(WEB_ALPHA1)],
                ..Default::default()
            }],
            ..Default::default()
        };
        let fx = fixture(fake);
        let (callback, calls) = realms_recorder();

        fx.helper
            .get_affiliated_and_grouped_realms(&observed_web_form(REALM_WEB_ALPHA1), callback);

        assert_empty_result(&calls);
    }

    #[test]
    fn get_grouped_realms_extracts_change_password_url_from_requested_facet() {
        let change_password_url = url_parse_s1::gurl(CHANGE_PASSWORD_URL);
        let fake = FakeService {
            affiliations: vec![(facet_uri(WEB_ALPHA1), Vec::new(), true)],
            grouping: vec![GroupedFacets {
                facets: vec![Facet::new(
                    facet_uri(WEB_ALPHA1),
                    FacetBrandingInfo::default(),
                    change_password_url,
                    Vec::new(),
                )],
                ..Default::default()
            }],
            ..Default::default()
        };
        let fx = fixture(fake);
        let (callback, calls) = realms_recorder();

        fx.helper
            .get_affiliated_and_grouped_realms(&observed_web_form(REALM_WEB_ALPHA1), callback);

        let (affiliated, grouped, url) = single_result(&calls);
        assert!(affiliated.is_empty());
        assert!(grouped.is_empty());
        assert_eq!(url.possibly_invalid_spec(), CHANGE_PASSWORD_URL.as_bytes());
    }

    #[test]
    fn inject_affiliation_and_branding_information() {
        let fake = FakeService {
            affiliations: vec![
                (facet_uri(ANDROID_ALPHA3), equivalence_class_alpha(), true),
                (facet_uri(ANDROID_BETA2), equivalence_class_beta(), true),
                (facet_uri(ANDROID_GAMMA), Vec::new(), false),
            ],
            ..Default::default()
        };
        let fx = fixture(fake);
        let web_form = StoredCredential {
            scheme: Scheme::Html,
            signon_realm: REALM_WEB_BETA1.to_string(),
            ..Default::default()
        };
        let forms = vec![
            android_credential(REALM_ANDROID_ALPHA3),
            android_credential(REALM_ANDROID_BETA2),
            android_credential(REALM_ANDROID_GAMMA),
            web_form,
        ];
        let expected_form_count = forms.len();

        let result: InjectOutput = Rc::new(RefCell::new(None));
        let sink = result.clone();
        fx.helper.inject_affiliation_and_branding_information(
            forms,
            Box::new(move |res| {
                *sink.borrow_mut() = Some(res);
            }),
        );

        let credentials = match result.borrow_mut().take() {
            Some(Ok(credentials)) => credentials,
            Some(Err(_)) => panic!("the injection failed"),
            None => panic!("the callback did not run"),
        };
        assert_eq!(credentials.len(), expected_form_count);
        assert_eq!(fx.fake.borrow().affiliation_calls.len(), 3);

        assert!([REALM_WEB_ALPHA1, REALM_WEB_ALPHA2]
            .contains(&credentials[0].affiliated_web_realm.as_str()));
        assert_eq!(credentials[0].app_display_name, ALPHA3_NAME);
        assert_eq!(
            credentials[0].app_icon_url.possibly_invalid_spec(),
            ALPHA3_ICON.as_bytes()
        );

        assert_eq!(credentials[1].affiliated_web_realm, REALM_WEB_BETA1);
        assert_eq!(credentials[1].app_display_name, BETA2_NAME);
        assert_eq!(
            credentials[1].app_icon_url.possibly_invalid_spec(),
            BETA2_ICON.as_bytes()
        );

        assert!(credentials[2].affiliated_web_realm.is_empty());
    }

    #[test]
    fn get_psl_extensions() {
        let fake = FakeService {
            hold_psl: true,
            ..Default::default()
        };
        let fx = fixture(fake);
        let (callback, calls) = psl_recorder();

        fx.helper.get_psl_extensions(callback);

        assert_eq!(fx.fake.borrow().psl_calls, 1);
        // The callback is not called immediately.
        assert!(calls.borrow().is_empty());

        // The service answers later.
        let answer = fx.fake.borrow_mut().pending_psl.remove(0);
        answer(vec!["a.com".to_string(), "b.com".to_string()]);
        assert_eq!(*calls.borrow(), vec![set_of(&["a.com", "b.com"])]);
    }

    #[test]
    fn get_psl_extensions_caches_result() {
        let fake = FakeService {
            psl_answers: VecDeque::from(vec![vec!["a.com".to_string(), "b.com".to_string()]]),
            ..Default::default()
        };
        let fx = fixture(fake);
        let (callback, calls) = psl_recorder();

        fx.helper.get_psl_extensions(callback);
        assert_eq!(fx.fake.borrow().psl_calls, 1);
        assert_eq!(*calls.borrow(), vec![set_of(&["a.com", "b.com"])]);

        // Now the service is not called.
        let (callback, calls) = psl_recorder();
        fx.helper.get_psl_extensions(callback);
        assert_eq!(fx.fake.borrow().psl_calls, 1);
        assert_eq!(*calls.borrow(), vec![set_of(&["a.com", "b.com"])]);
    }

    #[test]
    fn get_psl_extensions_does_not_cache_empty_result() {
        let fake = FakeService {
            psl_answers: VecDeque::from(vec![
                Vec::new(),
                vec!["a.com".to_string(), "b.com".to_string()],
            ]),
            ..Default::default()
        };
        let fx = fixture(fake);

        let (first_callback, first) = psl_recorder();
        fx.helper.get_psl_extensions(first_callback);
        assert_eq!(fx.fake.borrow().psl_calls, 1);
        assert_eq!(*first.borrow(), vec![BTreeSet::new()]);

        let (second_callback, second) = psl_recorder();
        fx.helper.get_psl_extensions(second_callback);
        assert_eq!(fx.fake.borrow().psl_calls, 2);
        assert_eq!(*second.borrow(), vec![set_of(&["a.com", "b.com"])]);

        let (third_callback, third) = psl_recorder();
        fx.helper.get_psl_extensions(third_callback);
        assert_eq!(fx.fake.borrow().psl_calls, 2);
        assert_eq!(*third.borrow(), vec![set_of(&["a.com", "b.com"])]);
    }

    #[test]
    fn callback_may_call_back_into_the_helper_during_the_service_call() {
        // A synchronous answer runs the callback while the service call is on the
        // stack. The callback asks for the PSL extensions again, which must not
        // borrow the service a second time.
        let fake = FakeService {
            affiliations: vec![(facet_uri(WEB_ALPHA1), equivalence_class_alpha(), true)],
            grouping: equivalence_group_class_alpha(),
            psl_answers: VecDeque::from(vec![vec!["a.com".to_string()]]),
            ..Default::default()
        };
        let fx = fixture(fake);
        let helper = Rc::new(fx.helper);
        let nested_helper = helper.clone();
        let nested_result: PslResults = Rc::new(RefCell::new(Vec::new()));
        let nested_sink = nested_result.clone();
        let callback: AffiliatedRealmsCallback = Box::new(move |_affiliated, _grouped, _url| {
            let sink = nested_sink.clone();
            nested_helper.get_psl_extensions(Box::new(move |extensions: &BTreeSet<String>| {
                sink.borrow_mut().push(extensions.clone());
            }));
        });

        helper.get_affiliated_and_grouped_realms(&observed_web_form(REALM_WEB_ALPHA1), callback);

        assert_eq!(*nested_result.borrow(), vec![set_of(&["a.com"])]);
    }
}
