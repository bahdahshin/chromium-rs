// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/password_manager/core/browser/password_store/get_logins_with_affiliations_request_handler.h`
//! and `.cc`: gets the logins of one login and of its affiliated and grouped
//! realms in parallel, then merges them.
//!
//! The C++ `base::BarrierCallback` is [`Barrier`]. The `GetLoginsHelper`
//! object, which the bound callbacks keep alive, is an `Rc` of [`State`]. The
//! C++ `WeakPtr` of the backend is a `Weak`.
//!
//! The C++ code reads the Unicode and public suffix data from globals. Here the
//! caller gives them in a [`HandlerEnv`].

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::rc::{Rc, Weak};

use components_password_manager_s1::browser::password_store::password_store_backend_error::PasswordStoreBackendError;
use components_password_manager_s10::affiliated_match_helper::{
    AffiliatedMatchHelper, AffiliatedMatchHelperWeak,
};
use components_password_manager_s4::affiliations::match_type::{or_assign_optional, MatchType};
use components_password_manager_s4::browser::password_form::Scheme;
use components_password_manager_s4::browser::password_form_digest::PasswordFormDigest;
use components_password_manager_s4::browser::password_store::stored_credential::StoredCredential;
use components_password_manager_s6::psl_matching_helper::{
    get_match_result_for_stored_credential, get_registry_controlled_domain,
    is_public_suffix_domain_match, MatchResult,
};
use components_password_manager_s7::password_store_backend::{
    LoginsOrErrorReply, PasswordStoreBackend,
};
use components_regional_capabilities_s1::affiliation_utils::{
    is_extended_public_suffix_domain_match, is_valid_android_facet_uri, Facet, PslExtensions,
};
use components_regional_capabilities_s1::url_env::UrlEnv;
use net_base_s1::registry_controlled_domain::SuffixSet;
use third_party_api::icu::Idna;
use url_parse_s1::gurl;
use url_s2::gurl::GURL;
use url_s3::origin::Origin;

/// The result of one backend request.
type Forms = Result<Vec<StoredCredential>, PasswordStoreBackendError>;

/// The URL environment that the handler needs: the IDNA converter and the
/// public suffix list. The C++ code uses the global ones.
#[derive(Clone)]
pub struct HandlerEnv {
    /// Converts host names outside ASCII.
    pub idna: Rc<dyn Idna>,
    /// The public suffix list.
    pub suffixes: Rc<dyn SuffixSet>,
}

/// `base::BarrierCallback` with a count of `remaining` calls. The results are
/// kept in the order that they arrive, and `done` runs once all have arrived.
struct Barrier {
    remaining: usize,
    results: Vec<Forms>,
    done: Option<Box<dyn FnOnce(Vec<Forms>)>>,
}

/// A callback that delivers one result to a barrier.
type Sink = Rc<dyn Fn(Forms)>;

/// The state of one `GetLoginsHelper`.
struct State<B> {
    requested: PasswordFormDigest,
    /// All the affiliations for `requested`.
    affiliations: BTreeSet<String>,
    /// The group realms for `requested`.
    group: BTreeSet<String>,
    change_password_url: GURL,
    backend: Weak<RefCell<B>>,
    env: HandlerEnv,
}

fn barrier_add(barrier: &Rc<RefCell<Barrier>>, result: Forms) {
    let finished = {
        let mut barrier = barrier.borrow_mut();
        barrier.results.push(result);
        barrier.remaining = barrier.remaining.saturating_sub(1);
        if barrier.remaining == 0 {
            barrier
                .done
                .take()
                .map(|done| (done, std::mem::take(&mut barrier.results)))
        } else {
            None
        }
    };
    if let Some((done, results)) = finished {
        done(results);
    }
}

/// `FormSupportsPSL`.
fn form_supports_psl(env: &HandlerEnv, digest: &PasswordFormDigest) -> bool {
    let uenv = UrlEnv::new(&*env.idna, &*env.suffixes);
    let url = uenv.url();
    digest.scheme == Scheme::Html
        && !get_registry_controlled_domain(&url, &*env.suffixes, &gurl(&digest.signon_realm))
            .is_empty()
}

/// `ProcessExactAndPSLForms`: marks each form as an exact or PSL match. Errors
/// pass through unchanged.
///
/// A form that matches neither the digest nor its PSL keeps no match type, and
/// the merge removes it.
fn process_exact_and_psl_forms(
    env: &HandlerEnv,
    digest: &PasswordFormDigest,
    psl_extensions: &PslExtensions,
    logins_or_error: Forms,
) -> Forms {
    let mut forms = logins_or_error?;
    let uenv = UrlEnv::new(&*env.idna, &*env.suffixes);
    let url = uenv.url();
    for form in forms.iter_mut() {
        match get_match_result_for_stored_credential(&url, &*env.suffixes, form, digest) {
            MatchResult::NoMatch => {}
            MatchResult::ExactMatch | MatchResult::FederatedMatch => {
                form.match_type = Some(MatchType::EXACT);
            }
            MatchResult::PslMatch | MatchResult::FederatedPslMatch => {
                // The Linux and ChromeOS side of IsExtendedPSLMatch.
                if is_extended_public_suffix_domain_match(
                    &uenv,
                    &form.url,
                    &digest.url,
                    psl_extensions,
                ) {
                    form.match_type = Some(MatchType::PSL);
                }
            }
        }
    }
    Ok(forms)
}

/// `InjectAffiliationAndBrandingInformation`: fills in the affiliation and the
/// branding, if the helper is still alive and there are forms.
fn inject_affiliation_and_branding_information(
    helper: Option<AffiliatedMatchHelperWeak>,
    callback: LoginsOrErrorReply,
    forms_or_error: Forms,
) {
    let forms = match forms_or_error {
        Ok(forms) if !forms.is_empty() => forms,
        other => {
            callback(other);
            return;
        }
    };
    match helper.and_then(|helper| helper.upgrade()) {
        Some(helper) => {
            helper.inject_affiliation_and_branding_information(forms, callback);
        }
        None => callback(Ok(forms)),
    }
}

/// `TrimUsernameOnlyCredentials`: removes the username-only credentials that
/// are not federated, and sets `skip_zero_click` on the others.
fn trim_username_only_credentials(credentials: &mut Vec<StoredCredential>) {
    credentials.retain(|form| {
        !(form.scheme == Scheme::UsernameOnly && !form.federation_origin.is_valid())
    });
    for form in credentials.iter_mut() {
        if form.scheme == Scheme::UsernameOnly {
            form.skip_zero_click = true;
        }
    }
}

/// The realm of each facet: its canonical spec with a trailing slash. Facet
/// URIs have no trailing slash, whereas realms do. A canonical URI is ASCII, so
/// a spec that is not valid UTF-8 is left out.
fn facets_to_realms(facets: &[Facet]) -> BTreeSet<String> {
    facets
        .iter()
        .filter_map(|facet| {
            let mut spec = facet.uri.canonical_spec().to_vec();
            spec.push(b'/');
            String::from_utf8(spec).ok()
        })
        .collect()
}

/// `GetLoginsHelper::Init` without a helper: only the exact and PSL matches.
fn fill_without_helper<B: PasswordStoreBackend + 'static>(
    state: &Rc<RefCell<State<B>>>,
    callback: LoginsOrErrorReply,
) {
    let (backend, requested, env) = {
        let state = state.borrow();
        (
            state.backend.upgrade(),
            state.requested.clone(),
            state.env.clone(),
        )
    };
    let Some(backend) = backend else {
        return;
    };
    let include_psl = form_supports_psl(&env, &requested);
    let digests = [requested.clone()];
    let no_extensions = PslExtensions::new();
    backend.borrow_mut().fill_matching_logins_async(
        Box::new(move |forms| {
            callback(process_exact_and_psl_forms(
                &env,
                &requested,
                &no_extensions,
                forms,
            ));
        }),
        include_psl,
        &digests,
    );
}

/// `GetLoginsHelper::OnPSLExtensionsReceived`.
fn on_psl_extensions_received<B: PasswordStoreBackend + 'static>(
    state: &Rc<RefCell<State<B>>>,
    sink: &Sink,
    psl_extensions: &BTreeSet<String>,
) {
    let (backend, requested, env) = {
        let state = state.borrow();
        (
            state.backend.upgrade(),
            state.requested.clone(),
            state.env.clone(),
        )
    };
    let Some(backend) = backend else {
        return;
    };
    let include_psl = form_supports_psl(&env, &requested);
    let extensions: PslExtensions = psl_extensions
        .iter()
        .map(|extension| extension.as_bytes().to_vec())
        .collect();
    let digests = [requested.clone()];
    let sink = sink.clone();
    backend.borrow_mut().fill_matching_logins_async(
        Box::new(move |forms| {
            sink(process_exact_and_psl_forms(
                &env,
                &requested,
                &extensions,
                forms,
            ));
        }),
        include_psl,
        &digests,
    );
}

/// `GetLoginsHelper::HandleAffiliationsAndGroupsReceived`: requests the realms
/// that are affiliated or grouped, except the PSL matches that the main request
/// returns.
fn handle_affiliations_and_groups_received<B: PasswordStoreBackend + 'static>(
    state: &Rc<RefCell<State<B>>>,
    sink: &Sink,
    affiliated_facets: Vec<Facet>,
    grouped_facets: Vec<Facet>,
    change_password_url: GURL,
) {
    let backend = state.borrow().backend.upgrade();
    let Some(backend) = backend else {
        return;
    };

    let digests = {
        let mut state = state.borrow_mut();
        state.change_password_url = change_password_url;
        state.affiliations = facets_to_realms(&affiliated_facets);
        state.group = facets_to_realms(&grouped_facets);

        let requested = state.requested.clone();
        let mut digests = Vec::new();
        for realm in &state.affiliations {
            // The PSL forms are requested in the main request.
            if !is_public_suffix_domain_match_for(&state.env, realm, &requested.signon_realm) {
                digests.push(PasswordFormDigest::new(
                    requested.scheme,
                    realm.clone(),
                    gurl(realm),
                ));
            }
        }
        for realm in &state.group {
            // The PSL forms are requested in the main request, and the affiliated
            // matches are not requested again.
            if !is_public_suffix_domain_match_for(&state.env, realm, &requested.signon_realm)
                && !state.affiliations.contains(realm)
            {
                digests.push(PasswordFormDigest::new(
                    requested.scheme,
                    realm.clone(),
                    gurl(realm),
                ));
            }
        }
        digests
    };

    let sink = sink.clone();
    backend.borrow_mut().fill_matching_logins_async(
        Box::new(move |forms| sink(forms)),
        false,
        &digests,
    );
}

/// `IsPublicSuffixDomainMatch` with the environment of the handler.
fn is_public_suffix_domain_match_for(env: &HandlerEnv, url1: &str, url2: &str) -> bool {
    let uenv = UrlEnv::new(&*env.idna, &*env.suffixes);
    let url = uenv.url();
    is_public_suffix_domain_match(&url, &*env.suffixes, url1, url2)
}

/// `GetLoginsHelper::MergeResults`.
fn merge_results<B>(state: &State<B>, results: Vec<Forms>) -> Forms {
    let mut final_result = Vec::new();
    for result in results {
        final_result.extend(result?);
    }

    let uenv = UrlEnv::new(&*state.env.idna, &*state.env.suffixes);
    let url = uenv.url();
    let graph: &dyn SuffixSet = &*state.env.suffixes;
    for form in final_result.iter_mut() {
        form.change_password_url = state.change_password_url.clone();
        match get_match_result_for_stored_credential(&url, graph, form, &state.requested) {
            MatchResult::ExactMatch | MatchResult::FederatedMatch => {}
            MatchResult::NoMatch | MatchResult::PslMatch | MatchResult::FederatedPslMatch => {
                let mut signon_realm = form.signon_realm.clone();
                // For web federated credentials the signon realm has another
                // style. The origin of the URL is used for the lookup instead.
                if form.federation_origin.is_valid()
                    && !is_valid_android_facet_uri(&uenv, signon_realm.as_bytes())
                {
                    let origin_spec = Origin::create(&url, &form.url).get_url(&url);
                    if let Ok(spec) = String::from_utf8(origin_spec.spec().to_vec()) {
                        signon_realm = spec;
                    }
                }
                if state.affiliations.contains(&signon_realm) {
                    or_assign_optional(&mut form.match_type, MatchType::AFFILIATED);
                }
                if state.group.contains(&signon_realm) {
                    or_assign_optional(&mut form.match_type, MatchType::GROUPED);
                }
            }
        }
    }

    // Erase any form which has no match type. This happens when a PSL match was
    // not marked in ProcessExactAndPSLForms, because of the PSL extension list.
    final_result.retain(|form| form.match_type.is_some());
    trim_username_only_credentials(&mut final_result);
    Ok(final_result)
}

/// `GetLoginsHelper::Init` with a helper.
fn init_with_helper<B: PasswordStoreBackend + 'static>(
    state: &Rc<RefCell<State<B>>>,
    helper: &AffiliatedMatchHelper,
    callback: LoginsOrErrorReply,
) {
    let helper_weak = helper.get_weak_ptr();
    let requested = state.borrow().requested.clone();

    // Two calls: one for the exact and PSL matches, one for the affiliations.
    let barrier = Rc::new(RefCell::new(Barrier {
        remaining: 2,
        results: Vec::new(),
        done: None,
    }));
    {
        let merge_state = state.clone();
        barrier.borrow_mut().done = Some(Box::new(move |results| {
            let merged = merge_results(&merge_state.borrow(), results);
            inject_affiliation_and_branding_information(Some(helper_weak), callback, merged);
        }));
    }
    let sink: Sink = {
        let barrier = barrier.clone();
        Rc::new(move |result| barrier_add(&barrier, result))
    };

    let psl_state = state.clone();
    let psl_sink = sink.clone();
    helper.get_psl_extensions(Box::new(move |psl_extensions: &BTreeSet<String>| {
        on_psl_extensions_received(&psl_state, &psl_sink, psl_extensions);
    }));

    let realms_state = state.clone();
    helper.get_affiliated_and_grouped_realms(
        &requested,
        Box::new(move |affiliated, grouped, change_password_url| {
            handle_affiliations_and_groups_received(
                &realms_state,
                &sink,
                affiliated,
                grouped,
                change_password_url,
            );
        }),
    );
}

/// `GetLoginsWithAffiliationsRequestHandler`: gets the logins for `form` and
/// its affiliated, grouped and PSL matches, then calls `callback` with them.
///
/// `affiliated_match_helper` can be `None`, and then only the exact and PSL
/// matches are returned. If the backend is dropped before an answer comes, the
/// callback does not run, as in the C++ code.
pub fn get_logins_with_affiliations_request_handler<B: PasswordStoreBackend + 'static>(
    form: PasswordFormDigest,
    backend: &Rc<RefCell<B>>,
    affiliated_match_helper: Option<&AffiliatedMatchHelper>,
    env: &HandlerEnv,
    callback: LoginsOrErrorReply,
) {
    let state = Rc::new(RefCell::new(State {
        requested: form,
        affiliations: BTreeSet::new(),
        group: BTreeSet::new(),
        change_password_url: GURL::default(),
        backend: Rc::downgrade(backend),
        env: env.clone(),
    }));
    match affiliated_match_helper {
        None => fill_without_helper(&state, callback),
        Some(helper) => init_with_helper(&state, helper, callback),
    }
}
