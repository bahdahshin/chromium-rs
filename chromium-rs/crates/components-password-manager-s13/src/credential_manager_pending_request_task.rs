// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/password_manager/core/browser/credential_manager_pending_request_task.{h,cc}`.
//!
//! A pending `navigator.credentials.get()` request. It fetches the credentials
//! of the origin, picks the one to return (auto sign-in, a silent answer, or
//! an account chooser), and replies through the delegate.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use components_autofill_s6::components::password_manager::core::common::credential_manager_types::{
    CredentialInfo, CredentialMediationRequirement, CredentialType,
};
use components_password_manager_s4::browser::password_form::PasswordForm;
use components_password_manager_s4::browser::password_form_digest::PasswordFormDigest;
use components_password_manager_s4::browser::password_store::password_form_converters::{
    from_password_form, to_password_form,
};
use components_password_manager_s4::browser::password_store::stored_credential::StoredCredential;
use components_password_manager_s5::password_manager_metrics_util::{
    log_credential_manager_federated_credential_get, log_credential_manager_get_result,
    CredentialManagerFederatedCredentialGet, CredentialManagerGetResult,
};
use components_password_manager_s8::form_fetcher::{Consumer, FormFetcher};
use components_password_manager_s8::password_manager_util::{get_match_type_of_form, GetLoginMatchType};
use net_cert_s2::cert_status_flags::{is_cert_status_error, CertStatus};
use url_s3::origin::Origin;
use url_s3::scheme_host_port::SchemeHostPort;

use crate::form_fetcher_impl::{is_valid_android_facet_uri, FormFetcherClient, FormFetcherImpl};

/// The reply of a pending request: the credential to return, or nothing.
pub type SendCredentialCallback = Box<dyn FnOnce(CredentialInfo)>;

/// The `PasswordManagerClient` calls that a pending request makes.
pub trait CredentialManagerPendingRequestClient: FormFetcherClient {
    /// `GetMainFrameCertStatus()`.
    fn main_frame_cert_status(&self) -> CertStatus;

    /// `IsFillingEnabled(origin)`.
    fn is_filling_enabled(&self, origin: &Origin) -> bool;

    /// `HasActorTaskOnTab()`.
    fn has_actor_task_on_tab(&self) -> bool;

    /// `base::FeatureList::IsEnabled(kDeviceReauthRefactor)`. The task picks
    /// the reauth check with it.
    fn is_device_reauth_refactor_enabled(&self) -> bool;

    /// `IsReauthBeforeFillingRequired(checker)`, used when the feature is enabled.
    fn is_reauth_before_filling_required(&self) -> bool;

    /// `IsReauthBeforeFillingRequiredLegacy(authenticator)`, used when the feature
    /// is disabled.
    fn is_reauth_before_filling_required_legacy(&self) -> bool;

    /// `ShouldShowAutoSignInPromptFirstRunExperience(GetPrefs())`.
    fn should_show_auto_sign_in_prompt_first_run_experience(&self) -> bool;

    /// `PasswordWasAutofilled(...)`.
    fn password_was_autofilled(
        &self,
        non_federated_matches: &[StoredCredential],
        origin: &Origin,
        federated_matches: &[StoredCredential],
        was_autofilled_on_pageload: bool,
    );

    /// `NotifyUserAutoSignin(forms, origin)`.
    fn notify_user_auto_signin(&self, forms: Vec<PasswordForm>, origin: &Origin);

    /// `NotifyUserCouldBeAutoSignedIn(form)`.
    fn notify_user_could_be_auto_signed_in(&self, form: PasswordForm);

    /// `PromptUserToChooseCredentials(forms, origin, callback)`. Returns false
    /// when no chooser is shown, in which case `callback` is dropped unused.
    fn prompt_user_to_choose_credentials(
        &self,
        forms: Vec<PasswordForm>,
        origin: &Origin,
        callback: Box<dyn FnOnce(Option<PasswordForm>)>,
    ) -> bool;
}

/// The calls that the pending request makes on its delegate.
pub trait CredentialManagerPendingRequestTaskDelegate {
    /// `IsZeroClickAllowed()`.
    fn is_zero_click_allowed(&self) -> bool;

    /// `GetOrigin()`.
    fn origin(&self) -> Origin;

    /// `client()`.
    fn client(&self) -> Rc<dyn CredentialManagerPendingRequestClient>;

    /// `SendCredential(callback, credential)`.
    fn send_credential(&self, send_callback: SendCredentialCallback, credential: CredentialInfo);

    /// `SendPasswordForm(callback, mediation, form)`.
    fn send_password_form(
        &self,
        send_callback: SendCredentialCallback,
        mediation: CredentialMediationRequirement,
        form: Option<&PasswordForm>,
    );
}

/// One pending `navigator.credentials.get()` request.
pub struct CredentialManagerPendingRequestTask {
    delegate: Weak<dyn CredentialManagerPendingRequestTaskDelegate>,
    send_callback: Rc<RefCell<Option<SendCredentialCallback>>>,
    mediation: CredentialMediationRequirement,
    origin: Origin,
    include_passwords: bool,
    federations: Vec<Origin>,
    /// The fetcher. It is taken out while `fetch()` and `add_consumer()` run,
    /// so a reply that comes back at once is recorded in `fetch_completed_early`.
    form_fetcher: RefCell<Option<Box<dyn FormFetcher>>>,
    fetch_completed_early: Cell<bool>,
    /// The task itself, for the chooser callback.
    weak_self: Weak<Self>,
}

impl CredentialManagerPendingRequestTask {
    /// Creates the task and starts its fetch. `request_federations` lists the
    /// federations of the request; opaque origins are ignored.
    ///
    /// The C++ `CHECK` on the main frame certificate status is an `assert!`
    /// here.
    pub fn new(
        delegate: Rc<dyn CredentialManagerPendingRequestTaskDelegate>,
        send_callback: SendCredentialCallback,
        mediation: CredentialMediationRequirement,
        include_passwords: bool,
        request_federations: &[Origin],
        form_digest: PasswordFormDigest,
    ) -> Rc<Self> {
        let origin = delegate.origin();
        let client = delegate.client();
        assert!(
            !is_cert_status_error(client.main_frame_cert_status()),
            "a pending request must not start on a certificate error"
        );
        let federations: Vec<Origin> = request_federations
            .iter()
            .filter(|federation| !federation.opaque())
            .cloned()
            .collect();
        let fetcher_client: Rc<dyn FormFetcherClient> = client;
        let form_fetcher = FormFetcherImpl::new(form_digest, fetcher_client, true);
        let task = Rc::new_cyclic(|weak_self| Self {
            delegate: Rc::downgrade(&delegate),
            send_callback: Rc::new(RefCell::new(Some(send_callback))),
            mediation,
            origin,
            include_passwords,
            federations,
            form_fetcher: RefCell::new(None),
            fetch_completed_early: Cell::new(false),
            weak_self: weak_self.clone(),
        });
        let mut form_fetcher: Box<dyn FormFetcher> = Box::new(form_fetcher);
        form_fetcher.fetch();
        let consumer: Rc<dyn Consumer> = task.clone();
        form_fetcher.add_consumer(consumer);
        *task.form_fetcher.borrow_mut() = Some(form_fetcher);
        if task.fetch_completed_early.replace(false) {
            task.on_fetch_completed();
        }
        task
    }

    /// The origin of the request, as `origin()`.
    pub fn origin(&self) -> &Origin {
        &self.origin
    }

    /// `ProcessForms()`: picks the reply from `results`.
    fn process_forms(&self, results: Vec<PasswordForm>) {
        let Some(delegate) = self.delegate.upgrade() else {
            return;
        };
        let client = delegate.client();
        let Some(send_callback) = self.send_callback.borrow_mut().take() else {
            return;
        };

        if delegate.origin() != self.origin
            || !client.is_filling_enabled(&self.origin)
            || client.has_actor_task_on_tab()
        {
            log_credential_manager_get_result(CredentialManagerGetResult::None, self.mediation);
            delegate.send_credential(send_callback, CredentialInfo::default());
            return;
        }

        let is_reauth_before_filling_required = if client.is_device_reauth_refactor_enabled() {
            client.is_reauth_before_filling_required()
        } else {
            client.is_reauth_before_filling_required_legacy()
        };

        if is_reauth_before_filling_required
            && self.mediation == CredentialMediationRequirement::Silent
        {
            log_credential_manager_get_result(CredentialManagerGetResult::None, self.mediation);
            delegate.send_credential(send_callback, CredentialInfo::default());
            return;
        }

        let can_use_autosignin = !is_reauth_before_filling_required
            && self.mediation != CredentialMediationRequirement::Required
            && results.len() == 1
            && delegate.is_zero_click_allowed()
            && is_form_valid_for_auto_sign_in(&results[0]);

        if can_use_autosignin
            && !results[0].skip_zero_click
            && !client.should_show_auto_sign_in_prompt_first_run_experience()
        {
            let info =
                crate::credential_manager_utils::password_form_to_credential_info(&results[0]);
            log_credential_manager_get_result(
                CredentialManagerGetResult::AutoSignIn,
                self.mediation,
            );
            if info.credential_type == CredentialType::Federated {
                log_credential_manager_federated_credential_get(
                    CredentialManagerFederatedCredentialGet::ReturnedViaAutoSignIn,
                );
            }
            delegate.send_credential(send_callback, info);
            client.notify_user_auto_signin(results, &self.origin);
            return;
        }

        if self.mediation == CredentialMediationRequirement::Silent {
            let get_result = if results.is_empty() {
                CredentialManagerGetResult::NoneEmptyStore
            } else if results.len() > 1 {
                CredentialManagerGetResult::NoneManyCredentials
            } else if results[0].skip_zero_click {
                CredentialManagerGetResult::NoneSignedOut
            } else {
                CredentialManagerGetResult::NoneFirstRun
            };
            if !results.is_empty() {
                let mut non_federated_matches = Vec::new();
                let mut federated_matches = Vec::new();
                for result in &results {
                    if is_federated_credential(result) {
                        federated_matches.push(from_password_form(result.clone()));
                    } else {
                        non_federated_matches.push(from_password_form(result.clone()));
                    }
                }
                client.password_was_autofilled(
                    &non_federated_matches,
                    &self.origin,
                    &federated_matches,
                    false,
                );
            }
            if can_use_autosignin {
                if let Some(first) = results.into_iter().next() {
                    client.notify_user_could_be_auto_signed_in(first);
                }
            }
            log_credential_manager_get_result(get_result, self.mediation);
            delegate.send_credential(send_callback, CredentialInfo::default());
            return;
        }

        if results.is_empty() {
            log_credential_manager_get_result(
                CredentialManagerGetResult::NoneEmptyStore,
                self.mediation,
            );
            delegate.send_credential(send_callback, CredentialInfo::default());
            return;
        }

        let has_federated_credential = results.iter().any(is_federated_credential);
        // The send callback is shared with the chooser reply. If no chooser is
        // shown, the callback is taken back below and gets the empty reply.
        let pending_send = Rc::new(RefCell::new(Some(send_callback)));
        let chooser_send = Rc::clone(&pending_send);
        let weak = self.weak_self.clone();
        let delegate_weak = self.delegate.clone();
        let mediation = self.mediation;
        let shown = client.prompt_user_to_choose_credentials(
            results,
            &self.origin,
            Box::new(move |form| {
                if weak.upgrade().is_none() {
                    return;
                }
                let Some(send_callback) = chooser_send.borrow_mut().take() else {
                    return;
                };
                if let Some(delegate) = delegate_weak.upgrade() {
                    delegate.send_password_form(send_callback, mediation, form.as_ref());
                }
            }),
        );
        if shown {
            if has_federated_credential {
                log_credential_manager_federated_credential_get(
                    CredentialManagerFederatedCredentialGet::AccountChooserShown,
                );
            }
            return;
        }
        log_credential_manager_get_result(CredentialManagerGetResult::None, self.mediation);
        let send_callback = pending_send.borrow_mut().take();
        if let Some(send_callback) = send_callback {
            delegate.send_credential(send_callback, CredentialInfo::default());
        }
    }
}

impl Consumer for CredentialManagerPendingRequestTask {
    /// `OnFetchCompleted()`: collects the federated and the best matches, then
    /// processes them.
    fn on_fetch_completed(&self) {
        let mut all_matches: Vec<PasswordForm> = {
            let fetcher = self.form_fetcher.borrow();
            let Some(fetcher) = fetcher.as_ref() else {
                // The fetcher is still being set up in `new()`, which runs this
                // again once it is stored.
                self.fetch_completed_early.set(true);
                return;
            };
            let mut all_matches: Vec<PasswordForm> = fetcher
                .get_federated_matches()
                .iter()
                .map(to_password_form)
                .collect();
            filter_duplicates_in_federated_credentials(&mut all_matches);
            all_matches.extend(fetcher.get_best_matches().iter().map(to_password_form));
            all_matches
        };
        filter_irrelevant_forms(&mut all_matches, self.include_passwords, &self.federations);
        // The fetcher's borrow has ended: the delegate and the client run next,
        // and they may reach the fetcher again.
        self.process_forms(all_matches);
    }
}

/// `IsFederatedCredential()` of a form: a non-empty federation origin.
fn is_federated_credential(form: &PasswordForm) -> bool {
    form.federation_origin.is_valid()
}

/// `InsertOrReplaceIf()` over a set of forms that is keyed by
/// (`username_value`, `federation_origin`). The new form replaces the one with
/// the same key when `replace` is true.
fn insert_or_replace_if(
    set: &mut Vec<PasswordForm>,
    form: PasswordForm,
    replace: impl Fn(&PasswordForm, &PasswordForm) -> bool,
) -> bool {
    let key = federated_key(&form);
    let position = set.partition_point(|existing| federated_key(existing) < key);
    if position == set.len() || key < federated_key(&set[position]) {
        set.insert(position, form);
        return true;
    }
    if replace(&set[position], &form) {
        set[position] = form;
        return true;
    }
    false
}

/// The key of a federated form: its username and its federation origin.
fn federated_key(form: &PasswordForm) -> (Vec<u16>, SchemeHostPort) {
    (form.username_value.clone(), form.federation_origin.clone())
}

/// `FilterDuplicatesInFederatedCredentials()`: keeps one federated form per
/// username and federation, preferring the account store.
fn filter_duplicates_in_federated_credentials(forms: &mut Vec<PasswordForm>) {
    let mut unique: Vec<PasswordForm> = Vec::new();
    for form in std::mem::take(forms) {
        assert!(
            form.federation_origin.is_valid(),
            "federated forms must have a valid federation origin"
        );
        insert_or_replace_if(&mut unique, form, |_old, new| new.is_using_account_store());
    }
    *forms = unique;
}

/// `FilterIrrelevantForms()`: drops the forms without a username, the
/// passwords when they were not requested, and the federations that were not
/// requested.
fn filter_irrelevant_forms(
    forms: &mut Vec<PasswordForm>,
    include_passwords: bool,
    federations: &[Origin],
) {
    forms.retain(|form| {
        if form.username_value.is_empty() {
            return false;
        }
        if !is_federated_credential(form) {
            return include_passwords;
        }
        let federation = Origin::create_from_normalized_tuple(
            form.federation_origin.scheme().to_vec(),
            form.federation_origin.host().to_vec(),
            form.federation_origin.port(),
        );
        federations.contains(&federation)
    });
}

/// `IsFormValidForAutoSignIn()`: an exact match, or an affiliated Android app.
fn is_form_valid_for_auto_sign_in(form: &PasswordForm) -> bool {
    let match_type = get_match_type_of_form(form);
    match_type == GetLoginMatchType::Exact
        || (match_type == GetLoginMatchType::Affiliated
            && is_valid_android_facet_uri(&form.signon_realm))
}
