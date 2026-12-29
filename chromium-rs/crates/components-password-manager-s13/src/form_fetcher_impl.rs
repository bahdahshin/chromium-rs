// Copyright 2016 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/password_manager/core/browser/form_fetcher_impl.{h,cc}`.
//!
//! `FormFetcherImpl` fetches the credentials for one origin from the profile
//! store and, if there is one, from the account store. It also finishes the
//! HTTP-to-HTTPS migration of the passwords when the HTTPS site has none.
//!
//! The C++ class changes its state in the store callbacks, and its getters
//! return references into that state. Rust cannot return a reference out of a
//! `RefCell`, so each fetch keeps its results in a [`Cycle`]. The values of a
//! cycle are set at most once, in a `OnceCell`, and a new fetch creates a new
//! cycle linked from the last one. The getters read the newest value that a
//! cycle has set, as the C++ members keep their old values until they are
//! replaced.
//!
//! The C++ `PasswordManagerClient` is the trait [`FormFetcherClient`] here,
//! with the calls that this file makes on it.

use std::cell::{Cell, OnceCell, RefCell};
use std::collections::VecDeque;
use std::rc::{Rc, Weak};

use chromium_base::observers::{CallbackList, ObserverList, Subscription};
use chromium_mojom::services::network::public::mojom::network_context::NetworkContext;
use components_autofill_s14::save_password_progress_logger::StringId;
use components_password_manager_s1::browser::password_store::interactions_stats::InteractionsStats;
use components_password_manager_s1::browser::password_store::password_store_backend_error::PasswordStoreBackendError;
use components_password_manager_s4::affiliations::match_type::MatchType;
use components_password_manager_s4::browser::password_form::{PasswordForm, Scheme, Store};
use components_password_manager_s4::browser::password_form_digest::PasswordFormDigest;
use components_password_manager_s4::browser::password_store::password_form_converters::{
    clone_stored_credential, from_password_forms,
};
use components_password_manager_s4::browser::password_store::password_store_consumer::PasswordStoreConsumer;
use components_password_manager_s4::browser::password_store::password_store_interface::PasswordStoreInterface;
use components_password_manager_s4::browser::password_store::stored_credential::StoredCredential;
use components_password_manager_s6::password_store_util::get_logins_or_empty_list_on_failure;
use components_password_manager_s8::form_fetcher::{Consumer, FormFetcher, MatchedFormType, State};
use components_password_manager_s8::password_manager_util::{
    find_best_matches, get_match_type, GetLoginMatchType,
};
use components_signin_s1::gaia_id_hash::GaiaIdHash;
use net_http_s4::external::SequencedTaskRunner;
use url_parse_s1::Url;
use url_s3::origin::Origin;

use crate::http_password_store_migrator::{
    HttpPasswordStoreMigrator, HttpPasswordStoreMigratorConsumer,
};

/// The calls that `FormFetcherImpl` makes on the `PasswordManagerClient`.
pub trait FormFetcherClient {
    /// `GetProfilePasswordStore()`. `None` when there is no profile store.
    fn profile_password_store(&self) -> Option<Rc<dyn PasswordStoreInterface>>;

    /// `GetAccountPasswordStore()`. `None` when there is no account store.
    fn account_password_store(&self) -> Option<Rc<dyn PasswordStoreInterface>>;

    /// `GetPasswordFeatureManager()->IsAccountStorageActive()`.
    fn is_account_storage_active(&self) -> bool;

    /// `GetNetworkContext()`. `None` when there is no network context.
    fn network_context(&self) -> Option<Rc<dyn NetworkContext>>;

    /// The task runner of the current sequence. The C++ code uses the current
    /// default runner for the posted tasks and the HSTS query.
    fn task_runner(&self) -> Rc<dyn SequencedTaskRunner>;

    /// `IsLoggingActive(client_)` and `GetLoggerIfAvailable(client_)`: the
    /// logger of the messages of the fetch. `None` when logging is not active.
    fn logger(&self) -> Option<Box<dyn FormFetcherLogger + '_>>;
}

/// The messages that a fetch writes: `BrowserSavePasswordProgressLogger` in C++.
pub trait FormFetcherLogger {
    /// `LogMessage(message)`.
    fn log_message(&self, message: StringId);

    /// `LogNumber(label, number)`.
    fn log_number(&self, label: StringId, number: i32);

    /// `LogNumberResultsForStore(store, count)`.
    fn log_number_results_for_store(&self, store: Store, count: usize);
}

/// `static_cast<int>(State)`: `WAITING` is 0 and `NOT_WAITING` is 1 in C++.
fn state_as_int(state: State) -> i32 {
    match state {
        State::Waiting => 0,
        State::NotWaiting => 1,
    }
}

/// The state of one fetch, and the values that it has found.
struct Cycle {
    state: Cell<State>,
    need_to_refetch: Cell<bool>,
    /// Number of in-flight store queries and HTTP migrations of this fetch.
    wait_counter: Cell<usize>,
    /// Credentials accumulated across stores and HTTP migrators.
    partial_results: RefCell<Vec<StoredCredential>>,
    /// The form type of the first grouped credential of this fetch.
    grouped_credentials_form_type: Cell<Option<MatchedFormType>>,
    non_federated: OnceCell<Vec<StoredCredential>>,
    federated: OnceCell<Vec<StoredCredential>>,
    insecure_credentials: OnceCell<Vec<StoredCredential>>,
    best_matches: OnceCell<Vec<StoredCredential>>,
    is_blocklisted_in_profile_store: OnceCell<bool>,
    is_blocklisted_in_account_store: OnceCell<bool>,
    interactions_stats: OnceCell<Vec<InteractionsStats>>,
    profile_store_backend_error: OnceCell<Option<PasswordStoreBackendError>>,
    account_store_backend_error: OnceCell<Option<PasswordStoreBackendError>>,
    /// The receiver of the replies of this fetch.
    callbacks: Rc<Callbacks>,
    /// The fetch that started after this one.
    next: OnceCell<Rc<Cycle>>,
}

/// The state that lives as long as the fetcher, shared with the replies.
struct Shared {
    form_digest: PasswordFormDigest,
    client: Rc<dyn FormFetcherClient>,
    /// Indicates whether HTTP passwords should be migrated to HTTPS.
    should_migrate_http_passwords: bool,
    /// Defines if the grouped (weakly affiliated) credentials should be filtered
    /// out from the password forms returned by any password store.
    filter_grouped_credentials: Cell<bool>,
    /// Consumers of the fetcher.
    consumers: ObserverList<dyn Consumer>,
    /// Consumers added while the fetch is done, awaiting `on_fetch_completed()`.
    /// Removed consumers are nulled in place, so each posted task keeps a 1:1
    /// FIFO correspondence with its `add_consumer()` call.
    pending_consumers_to_notify: RefCell<VecDeque<Option<Weak<dyn Consumer>>>>,
    /// The newest cycle. Posted tasks read its state.
    latest: RefCell<Weak<Cycle>>,
    /// Active HTTP-to-HTTPS migrators, keyed by the address of their store.
    http_migrators: RefCell<Vec<(usize, Rc<HttpPasswordStoreMigrator>)>>,
    /// Callbacks invoked when the fetcher is destroyed.
    destruction_callbacks: CallbackList<()>,
    /// Set when the fetcher is destroyed. The replies that arrive later do
    /// nothing, as the C++ weak pointers are invalidated.
    doomed: Cell<bool>,
}

/// The receiver of the store and migrator replies of one cycle. It holds
/// `Weak` pointers, so that a dropped fetcher ignores the replies.
struct Callbacks {
    shared: Weak<Shared>,
    cycle: Weak<Cycle>,
}

/// Production implementation of `FormFetcher`. Fetches the credentials of the
/// form digest from the profile and account stores.
pub struct FormFetcherImpl {
    shared: Rc<Shared>,
    /// The first cycle. The newest cycle is reached through `next`.
    root: Rc<Cycle>,
}

impl Cycle {
    fn new(shared: &Rc<Shared>, state: State) -> Rc<Cycle> {
        Rc::new_cyclic(|weak| Cycle {
            state: Cell::new(state),
            need_to_refetch: Cell::new(false),
            wait_counter: Cell::new(0),
            partial_results: RefCell::new(Vec::new()),
            grouped_credentials_form_type: Cell::new(None),
            non_federated: OnceCell::new(),
            federated: OnceCell::new(),
            insecure_credentials: OnceCell::new(),
            best_matches: OnceCell::new(),
            is_blocklisted_in_profile_store: OnceCell::new(),
            is_blocklisted_in_account_store: OnceCell::new(),
            interactions_stats: OnceCell::new(),
            profile_store_backend_error: OnceCell::new(),
            account_store_backend_error: OnceCell::new(),
            callbacks: Rc::new(Callbacks {
                shared: Rc::downgrade(shared),
                cycle: weak.clone(),
            }),
            next: OnceCell::new(),
        })
    }
}

impl Shared {
    fn latest_state(&self) -> Option<State> {
        self.latest
            .borrow()
            .upgrade()
            .map(|cycle| cycle.state.get())
    }
}

/// The access to the values of a fetcher: the newest value that a cycle has
/// set, and the values of the cycles before it.
impl FormFetcherImpl {
    /// The cycles of this fetcher, from the first to the newest.
    fn cycles(&self) -> Vec<&Cycle> {
        let mut cycles = vec![&*self.root];
        let mut current: &Cycle = &self.root;
        while let Some(next) = current.next.get() {
            cycles.push(next);
            current = next;
        }
        cycles
    }

    /// The newest cycle.
    fn latest(&self) -> &Cycle {
        self.cycles().pop().unwrap_or(&*self.root)
    }

    /// The newest value set by any cycle, for a value that persists until it is
    /// replaced.
    fn newest_set<'a, T>(&'a self, get: impl Fn(&'a Cycle) -> &'a OnceCell<T>) -> Option<&'a T> {
        self.cycles()
            .into_iter()
            .rev()
            .find_map(|cycle| get(cycle).get())
    }

    fn non_federated(&self) -> &[StoredCredential] {
        self.newest_set(|c| &c.non_federated)
            .map(Vec::as_slice)
            .unwrap_or(&[])
    }

    fn federated(&self) -> &[StoredCredential] {
        self.newest_set(|c| &c.federated)
            .map(Vec::as_slice)
            .unwrap_or(&[])
    }

    fn insecure_credentials(&self) -> &[StoredCredential] {
        self.newest_set(|c| &c.insecure_credentials)
            .map(Vec::as_slice)
            .unwrap_or(&[])
    }

    fn best_matches(&self) -> &[StoredCredential] {
        self.newest_set(|c| &c.best_matches)
            .map(Vec::as_slice)
            .unwrap_or(&[])
    }

    /// `non_federated_` that have the scheme of the form digest, which are at
    /// the beginning of the vector.
    fn non_federated_same_scheme(&self) -> &[StoredCredential] {
        same_scheme_prefix(self.non_federated(), self.shared.form_digest.scheme)
    }

    /// Creates a fetcher for `form_digest`. `should_migrate_http_passwords` is
    /// only used for HTML forms.
    pub fn new(
        form_digest: PasswordFormDigest,
        client: Rc<dyn FormFetcherClient>,
        should_migrate_http_passwords: bool,
    ) -> Self {
        let should_migrate = should_migrate_http_passwords && form_digest.scheme == Scheme::Html;
        let shared = Rc::new(Shared {
            form_digest,
            client,
            should_migrate_http_passwords: should_migrate,
            filter_grouped_credentials: Cell::new(true),
            consumers: ObserverList::default(),
            pending_consumers_to_notify: RefCell::new(VecDeque::new()),
            latest: RefCell::new(Weak::new()),
            http_migrators: RefCell::new(Vec::new()),
            destruction_callbacks: CallbackList::default(),
            doomed: Cell::new(false),
        });
        let root = Cycle::new(&shared, State::NotWaiting);
        *shared.latest.borrow_mut() = Rc::downgrade(&root);
        Self { shared, root }
    }

    /// `set_filter_grouped_credentials()`.
    pub fn set_filter_grouped_credentials(&mut self, filter_grouped_credentials: bool) {
        self.shared
            .filter_grouped_credentials
            .set(filter_grouped_credentials);
    }

    /// `FormFetcherImpl::Fetch()`. The fetch of a state that is already waiting
    /// is started again when the current one is done.
    fn start_fetch(&mut self) {
        let latest = self.latest_rc();
        begin_fetch(&self.shared, &latest);
    }

    /// The newest cycle, as an `Rc`.
    fn latest_rc(&self) -> Rc<Cycle> {
        let mut current = Rc::clone(&self.root);
        while let Some(next) = current.next.get().cloned() {
            current = next;
        }
        current
    }

    /// `FormFetcherImpl::ProcessMigratedForms()` and the store replies go
    /// through [`Callbacks`]. This is the `GetState()` of the newest cycle.
    fn current_state(&self) -> State {
        self.latest().state.get()
    }
}

/// Returns the prefix of `list` that has the scheme `scheme`.
fn same_scheme_prefix(list: &[StoredCredential], scheme: Scheme) -> &[StoredCredential] {
    let same_scheme_count = list.iter().filter(|form| form.scheme == scheme).count();
    &list[..same_scheme_count]
}

/// `Fetch()`, when the state of `from` is `NOT_WAITING`: starts a new cycle
/// after `from` and issues the store queries of it. If `from` is still
/// waiting, the next fetch is requested instead.
fn begin_fetch(shared: &Rc<Shared>, from: &Rc<Cycle>) {
    // `Fetch()` logs before it checks whether a fetch is already waiting.
    let logger = shared.client.logger();
    if let Some(logger) = &logger {
        logger.log_message(StringId::FetchMethod);
        logger.log_number(StringId::FormFetcherState, state_as_int(from.state.get()));
    }
    if from.state.get() == State::Waiting {
        // There is currently a password store query in progress, need to re-fetch
        // store results later.
        from.need_to_refetch.set(true);
        return;
    }
    let cycle = Cycle::new(shared, State::Waiting);
    let linked = from.next.set(Rc::clone(&cycle));
    debug_assert!(linked.is_ok(), "the newest cycle has no successor");
    *shared.latest.borrow_mut() = Rc::downgrade(&cycle);
    issue_store_queries(shared, &cycle, logger.as_deref());
}

/// The store queries of a fetch. The count of the queries is set up before any
/// of them is sent, so that a synchronous reply does not finish the fetch early.
fn issue_store_queries(
    shared: &Rc<Shared>,
    cycle: &Rc<Cycle>,
    logger: Option<&dyn FormFetcherLogger>,
) {
    // Set up `wait_counter` *before* triggering any of the fetches.
    cycle.wait_counter.set(cycle.wait_counter.get() + 1);
    let profile_password_store = shared.client.profile_password_store();
    let Some(profile_password_store) = profile_password_store else {
        if let Some(logger) = logger {
            logger.log_message(StringId::NoStore);
        }
        add_results_and_finish_if_done(shared, cycle, Vec::new());
        return;
    };
    let account_password_store = shared.client.account_password_store();
    if account_password_store.is_some() {
        cycle.wait_counter.set(cycle.wait_counter.get() + 1);
    }
    let consumer: Weak<dyn PasswordStoreConsumer> = Rc::downgrade(&cycle.callbacks) as _;
    profile_password_store.get_logins(&shared.form_digest, consumer.clone());
    if let Some(account_password_store) = &account_password_store {
        account_password_store.get_logins(&shared.form_digest, consumer.clone());
    }
    // The statistics are needed for the "Save password?" bubble.
    let stats_store = profile_password_store.get_smart_bubble_stats_store();
    let origin_url = shared
        .form_digest
        .url
        .deprecated_get_origin_as_url(&Url::default());
    stats_store
        .borrow_mut()
        .get_site_stats(&origin_url, consumer);
}

/// `AddResultsAndFinishIfDone()`: appends `results` to the partial results of
/// `cycle`. Once all store queries and migrations of the cycle finish, splits the
/// matches and notifies the consumers, or starts a queued refetch.
fn add_results_and_finish_if_done(
    shared: &Rc<Shared>,
    cycle: &Rc<Cycle>,
    results: Vec<StoredCredential>,
) {
    cycle.partial_results.borrow_mut().extend(results);
    // If we're still awaiting more results, nothing else to do.
    let remaining = cycle.wait_counter.get().saturating_sub(1);
    cycle.wait_counter.set(remaining);
    if remaining > 0 {
        return;
    }
    if cycle.need_to_refetch.get() {
        // The received results are no longer up to date, need to re-request.
        cycle.state.set(State::NotWaiting);
        cycle.partial_results.borrow_mut().clear();
        begin_fetch(shared, cycle);
        cycle.need_to_refetch.set(false);
        return;
    }
    let results = std::mem::take(&mut *cycle.partial_results.borrow_mut());
    find_matches_and_notify_consumers(shared, cycle, results);
}

/// `FindMatchesAndNotifyConsumers()`.
fn find_matches_and_notify_consumers(
    shared: &Rc<Shared>,
    cycle: &Rc<Cycle>,
    results: Vec<StoredCredential>,
) {
    debug_assert_eq!(cycle.state.get(), State::Waiting);
    let logger = shared.client.logger();
    if let Some(logger) = &logger {
        logger.log_message(StringId::OnGetStoreResultsMethod);
        logger.log_number_results_for_store(
            Store::PROFILE_STORE,
            results
                .iter()
                .filter(|form| form.is_using_profile_store())
                .count(),
        );
        logger.log_number_results_for_store(
            Store::ACCOUNT_STORE,
            results
                .iter()
                .filter(|form| form.is_using_account_store())
                .count(),
        );
    }
    let split = split_results(&shared.form_digest, results);
    let mut non_federated = split.non_federated;
    let scheme_count = same_scheme_prefix(&non_federated, shared.form_digest.scheme).len();
    let best_matches = find_best_matches(&mut non_federated[..scheme_count]);
    if let Some(logger) = &logger {
        // C++ passes the size as an `int`.
        logger.log_number(
            StringId::NumberOfUniqueMatchedCredentials,
            best_matches.len() as i32,
        );
    }
    let _ = cycle.non_federated.set(non_federated);
    let _ = cycle.federated.set(split.federated);
    let _ = cycle.insecure_credentials.set(split.insecure_credentials);
    let _ = cycle
        .is_blocklisted_in_profile_store
        .set(split.is_blocklisted_in_profile_store);
    let _ = cycle
        .is_blocklisted_in_account_store
        .set(split.is_blocklisted_in_account_store);
    let _ = cycle.best_matches.set(best_matches);
    cycle.state.set(State::NotWaiting);
    shared.consumers.notify(|consumer| {
        // A consumer can destroy the fetcher. The C++ observer list belongs to
        // the fetcher, so the consumers that are left are not notified then.
        if !shared.doomed.get() {
            consumer.on_fetch_completed();
        }
    });
}

/// The result of `SplitResults()`.
struct SplitResult {
    non_federated: Vec<StoredCredential>,
    federated: Vec<StoredCredential>,
    insecure_credentials: Vec<StoredCredential>,
    is_blocklisted_in_profile_store: bool,
    is_blocklisted_in_account_store: bool,
}

/// `SplitResults()`: splits `forms` into the federated, the non-federated, the
/// insecure and the blocklisted credentials.
fn split_results(digest: &PasswordFormDigest, forms: Vec<StoredCredential>) -> SplitResult {
    let mut result = SplitResult {
        non_federated: Vec::new(),
        federated: Vec::new(),
        insecure_credentials: Vec::new(),
        is_blocklisted_in_profile_store: false,
        is_blocklisted_in_account_store: false,
    };
    let mut non_federated_other_schemas = Vec::new();
    for form in forms {
        if form.blocked_by_user {
            // Ignore non-exact matches for blocklisted entries. PLS, affiliated and
            // grouped matches are ignored.
            if get_match_type(&form) == GetLoginMatchType::Exact && form.scheme == digest.scheme {
                if form.is_using_account_store() {
                    result.is_blocklisted_in_account_store = true;
                } else {
                    result.is_blocklisted_in_profile_store = true;
                }
            }
        } else {
            if !form.password_issues.is_empty() {
                result
                    .insecure_credentials
                    .push(clone_stored_credential(&form));
            }
            if form.federation_origin.is_valid() {
                result.federated.push(form);
            } else if form.scheme == digest.scheme {
                result.non_federated.push(form);
            } else {
                non_federated_other_schemas.push(form);
            }
        }
    }
    result.non_federated.extend(non_federated_other_schemas);
    result
}

/// `OnGetPasswordStoreResultsOrErrorFrom()`.
fn on_get_password_store_results_or_error_from(
    shared: &Rc<Shared>,
    cycle: &Rc<Cycle>,
    store: &dyn PasswordStoreInterface,
    results_or_error: Result<Vec<StoredCredential>, PasswordStoreBackendError>,
) {
    if same_store(store, shared.client.profile_password_store().as_ref()) {
        let _ = cycle
            .profile_store_backend_error
            .set(results_or_error.as_ref().err().copied());
    } else if same_store(store, shared.client.account_password_store().as_ref()) {
        let _ = cycle
            .account_store_backend_error
            .set(results_or_error.as_ref().err().copied());
    }
    let has_backend_error = results_or_error.is_err();
    let mut results = get_logins_or_empty_list_on_failure(results_or_error);
    if shared.filter_grouped_credentials.get() {
        results.retain(|form| {
            if form.match_type != Some(MatchType::GROUPED) {
                return true;
            }
            // To achieve consistency for `GetPreferredOrPotentialMatchedFormType()`,
            // grouped website credentials are prioritized over grouped application
            // credentials if both are available.
            if is_valid_android_facet_uri(&form.signon_realm) {
                // To prioritize grouped website credentials, assign the form type
                // to `GroupedApp` only if it was not set before.
                if cycle.grouped_credentials_form_type.get().is_none() {
                    cycle
                        .grouped_credentials_form_type
                        .set(Some(MatchedFormType::GroupedApp));
                }
            } else {
                cycle
                    .grouped_credentials_form_type
                    .set(Some(MatchedFormType::GroupedWebsites));
            }
            false
        });
    }
    debug_assert_eq!(cycle.state.get(), State::Waiting);
    debug_assert!(cycle.wait_counter.get() > 0);
    // Migrate HTTP passwords when the HTTPS site has no usable credentials
    // (either nothing stored, or only a "Never save" blocklist entry).
    let has_usable_credentials = results.iter().any(|credential| !credential.blocked_by_user);
    if shared.should_migrate_http_passwords
        && !has_usable_credentials
        && !has_backend_error
        && shared.form_digest.url.scheme_is(b"https")
    {
        // Keep the fetch waiting until HTTP migration finishes in
        // `process_migrated_forms()`, while still passing `results` (which may hold
        // HTTPS blocklist entries) to `add_results_and_finish_if_done()` below.
        start_migration(shared, cycle, store);
    }
    add_results_and_finish_if_done(shared, cycle, results);
}

/// `http_migrators_[store] = make_unique<HttpPasswordStoreMigrator>(...)`.
fn start_migration(shared: &Rc<Shared>, cycle: &Rc<Cycle>, store: &dyn PasswordStoreInterface) {
    let store_rc = if same_store(store, shared.client.profile_password_store().as_ref()) {
        shared.client.profile_password_store()
    } else {
        shared.client.account_password_store()
    };
    let Some(store_rc) = store_rc else {
        return;
    };
    // The migration keeps the fetch waiting until it finishes. A store that is
    // neither of the client's stores gets no migration, and no wait either.
    cycle.wait_counter.set(cycle.wait_counter.get() + 1);
    let key = store_address(&*store_rc);
    let https_origin = Origin::create(&Url::default(), &shared.form_digest.url);
    let network_context = shared.client.network_context();
    let task_runner = shared.client.task_runner();
    let consumer: Weak<dyn HttpPasswordStoreMigratorConsumer> =
        Rc::downgrade(&cycle.callbacks) as _;
    // The migrator is created before the table is borrowed, as its constructor
    // may reply at once.
    let migrator = HttpPasswordStoreMigrator::new(
        &https_origin,
        store_rc,
        network_context.as_deref(),
        task_runner.as_ref(),
        Some(consumer),
    );
    let mut migrators = shared.http_migrators.borrow_mut();
    migrators.retain(|(existing, _)| *existing != key);
    migrators.push((key, migrator));
}

/// Whether `store` is the store that `expected` holds.
fn same_store(
    store: &dyn PasswordStoreInterface,
    expected: Option<&Rc<dyn PasswordStoreInterface>>,
) -> bool {
    expected.is_some_and(|expected| std::ptr::addr_eq(store as *const _, Rc::as_ptr(expected)))
}

/// The address of a store, which identifies it in the table of migrators.
fn store_address(store: &dyn PasswordStoreInterface) -> usize {
    (store as *const dyn PasswordStoreInterface as *const ()) as usize
}

/// `NotifyNextPendingConsumer()`.
fn notify_next_pending_consumer(shared: &Rc<Shared>) {
    let next = shared.pending_consumers_to_notify.borrow_mut().pop_front();
    let Some(Some(consumer)) = next else {
        return;
    };
    let Some(consumer) = consumer.upgrade() else {
        return;
    };
    // If a fetch is still in progress, the consumer will be notified when it
    // finishes.
    if shared.latest_state() == Some(State::NotWaiting) {
        consumer.on_fetch_completed();
    }
}

/// Whether `uri` is a valid Android facet URI, as `IsValidAndroidFacetURI`.
pub(crate) fn is_valid_android_facet_uri(uri: &str) -> bool {
    let idna = NoIdna;
    let suffixes = net_base_s1::registry_controlled_domain::RuleList::new(&[], &[]);
    let env = components_regional_capabilities_s1::url_env::UrlEnv::new(&idna, &suffixes);
    components_regional_capabilities_s1::affiliation_utils::is_valid_android_facet_uri(
        &env,
        uri.as_bytes(),
    )
}

/// The IDNA support of the affiliation check. It only reads the Android
/// facet URIs, which have ASCII host names, so no name is converted.
struct NoIdna;

impl third_party_api::icu::Idna for NoIdna {
    fn to_ascii(&self, _host: &[u16]) -> Option<Vec<u16>> {
        None
    }
}

impl PasswordStoreConsumer for Callbacks {
    fn on_get_password_store_results_or_error_from(
        &self,
        store: &dyn PasswordStoreInterface,
        results_or_error: Result<Vec<StoredCredential>, PasswordStoreBackendError>,
    ) {
        let Some((shared, cycle)) = self.upgrade() else {
            return;
        };
        on_get_password_store_results_or_error_from(&shared, &cycle, store, results_or_error);
    }

    /// `OnGetSiteStatistics()`.
    fn on_get_site_statistics(&self, stats: Vec<InteractionsStats>) {
        let Some((_, cycle)) = self.upgrade() else {
            return;
        };
        let _ = cycle.interactions_stats.set(stats);
    }
}

impl HttpPasswordStoreMigratorConsumer for Callbacks {
    /// `ProcessMigratedForms()`.
    fn process_migrated_forms(&self, forms: Vec<PasswordForm>) {
        let Some((shared, cycle)) = self.upgrade() else {
            return;
        };
        add_results_and_finish_if_done(&shared, &cycle, from_password_forms(forms));
    }
}

impl Callbacks {
    /// The fetcher and the cycle of a reply, if both still exist.
    fn upgrade(&self) -> Option<(Rc<Shared>, Rc<Cycle>)> {
        let shared = self.shared.upgrade()?;
        if shared.doomed.get() {
            return None;
        }
        let cycle = self.cycle.upgrade()?;
        Some((shared, cycle))
    }
}

impl Drop for FormFetcherImpl {
    /// Clears the queued notifications and the migrations, then runs the
    /// destruction callbacks. The replies that arrive later do nothing.
    fn drop(&mut self) {
        self.shared.doomed.set(true);
        self.shared.pending_consumers_to_notify.borrow_mut().clear();
        let migrators = std::mem::take(&mut *self.shared.http_migrators.borrow_mut());
        drop(migrators);
        self.shared.destruction_callbacks.notify(&());
    }
}

impl FormFetcher for FormFetcherImpl {
    fn add_consumer(&mut self, consumer: Rc<dyn Consumer>) {
        self.shared.consumers.add(&consumer);
        if self.current_state() == State::NotWaiting {
            // Notify the consumer immediately, but do it async so that it's in line
            // with the regular form fetcher behavior.
            self.shared
                .pending_consumers_to_notify
                .borrow_mut()
                .push_back(Some(Rc::downgrade(&consumer)));
            let shared = Rc::downgrade(&self.shared);
            self.shared
                .client
                .task_runner()
                .post_task(Box::new(move || {
                    if let Some(shared) = shared.upgrade() {
                        notify_next_pending_consumer(&shared);
                    }
                }));
        }
    }

    fn remove_consumer(&mut self, consumer: &Rc<dyn Consumer>) {
        self.shared.consumers.remove(consumer);
        // Null matching slots in place instead of erasing so each posted
        // `notify_next_pending_consumer()` task keeps 1:1 FIFO ordering with its
        // corresponding `add_consumer()` call.
        let consumer = Rc::downgrade(consumer);
        for pending in self
            .shared
            .pending_consumers_to_notify
            .borrow_mut()
            .iter_mut()
        {
            if pending
                .as_ref()
                .is_some_and(|pending| Weak::ptr_eq(pending, &consumer))
            {
                *pending = None;
            }
        }
    }

    fn fetch(&mut self) {
        self.start_fetch();
    }

    fn get_state(&self) -> State {
        self.current_state()
    }

    fn get_interactions_stats(&self) -> &[InteractionsStats] {
        self.newest_set(|c| &c.interactions_stats)
            .map(Vec::as_slice)
            .unwrap_or(&[])
    }

    fn get_insecure_credentials(&self) -> &[StoredCredential] {
        self.insecure_credentials()
    }

    fn get_non_federated_matches(&self) -> &[StoredCredential] {
        self.non_federated()
    }

    fn get_federated_matches(&self) -> &[StoredCredential] {
        self.federated()
    }

    fn is_blocklisted(&self) -> bool {
        let field = if self.shared.client.is_account_storage_active() {
            self.newest_set(|c| &c.is_blocklisted_in_account_store)
        } else {
            self.newest_set(|c| &c.is_blocklisted_in_profile_store)
        };
        field.copied().unwrap_or(false)
    }

    fn is_moving_blocked(&self, destination: &GaiaIdHash, username: &[u16]) -> bool {
        for matches in [self.federated(), self.non_federated()] {
            for form in matches {
                // Only local entries can be moved to the account store (though
                // account store matches should never have `moving_blocked_for_list`
                // entries anyway).
                if form.is_using_account_store() {
                    continue;
                }
                // Ignore non-exact matches for blocking moving. PLS, affiliated and
                // grouped matches are ignored.
                if get_match_type(form) != GetLoginMatchType::Exact {
                    continue;
                }
                if form.username_value != username {
                    continue;
                }
                if form.moving_blocked_for_list.contains(destination) {
                    return true;
                }
            }
        }
        false
    }

    fn get_all_relevant_matches(&self) -> &[StoredCredential] {
        self.non_federated_same_scheme()
    }

    fn get_best_matches(&self) -> &[StoredCredential] {
        self.best_matches()
    }

    fn get_preferred_match(&self) -> Option<&StoredCredential> {
        self.best_matches().first()
    }

    fn get_preferred_or_potential_matched_form_type(&self) -> Option<MatchedFormType> {
        let Some(preferred_match) = self.get_preferred_match() else {
            return self.latest().grouped_credentials_form_type.get();
        };
        match get_match_type(preferred_match) {
            GetLoginMatchType::Exact => Some(MatchedFormType::ExactMatch),
            GetLoginMatchType::Affiliated => {
                if is_valid_android_facet_uri(&preferred_match.signon_realm) {
                    Some(MatchedFormType::AffiliatedApp)
                } else {
                    Some(MatchedFormType::AffiliatedWebsites)
                }
            }
            GetLoginMatchType::Psl => Some(MatchedFormType::PublicSuffixMatch),
            GetLoginMatchType::Grouped => {
                // Reaching this block implies the `FormFetched` is configured to include
                // grouped credentials in the result set.
                if is_valid_android_facet_uri(&preferred_match.signon_realm) {
                    Some(MatchedFormType::GroupedApp)
                } else {
                    Some(MatchedFormType::GroupedWebsites)
                }
            }
        }
    }

    fn clone_fetcher(&mut self) -> Box<dyn FormFetcher> {
        // Create the copy without the "HTTPS migration" activated. If it was needed,
        // then it was done by `self` already.
        let mut result = FormFetcherImpl::new(
            self.shared.form_digest.clone(),
            Rc::clone(&self.shared.client),
            false,
        );
        if self.current_state() != State::NotWaiting {
            // There are no store results to copy, trigger a fetch on the clone instead.
            result.fetch();
            return Box::new(result);
        }
        let target = &result.root;
        let _ = target.non_federated.set(
            self.non_federated()
                .iter()
                .map(clone_stored_credential)
                .collect(),
        );
        let _ = target.federated.set(
            self.federated()
                .iter()
                .map(clone_stored_credential)
                .collect(),
        );
        let _ = target
            .is_blocklisted_in_account_store
            .set(self.is_blocklisted_flag(true));
        let _ = target
            .is_blocklisted_in_profile_store
            .set(self.is_blocklisted_flag(false));
        let _ = target.best_matches.set(
            self.best_matches()
                .iter()
                .map(clone_stored_credential)
                .collect(),
        );
        let _ = target
            .interactions_stats
            .set(self.get_interactions_stats().to_vec());
        let _ = target.insecure_credentials.set(
            self.insecure_credentials()
                .iter()
                .map(clone_stored_credential)
                .collect(),
        );
        target.state.set(self.current_state());
        target
            .need_to_refetch
            .set(self.latest().need_to_refetch.get());
        let _ = target
            .profile_store_backend_error
            .set(self.get_profile_store_backend_error());
        let _ = target
            .account_store_backend_error
            .set(self.get_account_store_backend_error());
        Box::new(result)
    }

    fn get_profile_store_backend_error(&self) -> Option<PasswordStoreBackendError> {
        self.newest_set(|c| &c.profile_store_backend_error)
            .copied()
            .flatten()
    }

    fn get_account_store_backend_error(&self) -> Option<PasswordStoreBackendError> {
        self.newest_set(|c| &c.account_store_backend_error)
            .copied()
            .flatten()
    }

    fn register_destruction_callback(&mut self, callback: Box<dyn FnOnce()>) -> Subscription {
        let callback = RefCell::new(Some(callback));
        self.shared.destruction_callbacks.add(move |_: &()| {
            if let Some(callback) = callback.borrow_mut().take() {
                callback();
            }
        })
    }
}

impl FormFetcherImpl {
    /// `is_blocklisted_in_account_store_` or `is_blocklisted_in_profile_store_`.
    fn is_blocklisted_flag(&self, account: bool) -> bool {
        let field = if account {
            self.newest_set(|c| &c.is_blocklisted_in_account_store)
        } else {
            self.newest_set(|c| &c.is_blocklisted_in_profile_store)
        };
        field.copied().unwrap_or(false)
    }
}
