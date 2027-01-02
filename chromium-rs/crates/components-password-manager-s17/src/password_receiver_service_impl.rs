// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/password_manager/core/browser/sharing/password_receiver_service_impl.{h,cc}`
//! and of the interface `password_receiver_service.h`.
//!
//! The store replies to `GetLogins` and to `AddLogin` later, through its
//! consumer and completion callbacks, as the C++ store replies by posting a
//! task. The bridge that delivers invitations is the trait
//! [`IncomingSyncBridge`]. Sync is the trait [`ReceiverSyncService`].

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_base::time::Clock;
use chromium_proto::components::sync::protocol::password_sharing_invitation_specifics::{
    IncomingPasswordSharingInvitationSpecifics, PasswordSharingInvitationData_PasswordGroupData,
    PasswordSharingInvitationData_PasswordGroupElementData, UserDisplayInfo,
};
use components_feature_engagement_s1::keyed_service::KeyedService;
use components_password_manager_s1::browser::password_store::password_store_backend_error::PasswordStoreBackendError;
use components_password_manager_s15::get_logins_with_affiliations_request_handler::HandlerEnv;
use components_password_manager_s15::incoming_password_sharing_invitation_sync_bridge::IncomingInvitationReceiver;
use components_password_manager_s4::affiliations::match_type::MatchType;
use components_password_manager_s4::browser::password_form::{to_u16, PasswordForm, Scheme};
use components_password_manager_s4::browser::password_form_digest::PasswordFormDigest;
use components_password_manager_s4::browser::password_store::password_form_converters::{
    from_password_form, to_password_form,
};
use components_password_manager_s4::browser::password_store::password_store_consumer::PasswordStoreConsumer;
use components_password_manager_s4::browser::password_store::password_store_interface::{
    OnceClosure, PasswordStoreInterface,
};
use components_password_manager_s4::browser::password_store::stored_credential::StoredCredential;
use components_password_manager_s5::password_manager_metrics_util::{
    log_process_incoming_password_sharing_invitation_result,
    ProcessIncomingPasswordSharingInvitationResult,
};
use components_regional_capabilities_s1::affiliation_utils::FacetUri;
use components_regional_capabilities_s1::url_env::UrlEnv;
use components_sync_s2::model::data_type_controller_delegate::DataTypeControllerDelegate;
use url_s2::gurl::GURL;
use url_s3::origin::is_same_origin_with;

/// Maximum number of credential elements accepted in a single incoming password
/// sharing invitation.
pub const MAX_SHARED_CREDENTIALS_PER_INVITATION: usize = 100;

/// Copied from `components/autofill/core/common/autofill_constants.h`.
const MAX_STRING16_LENGTH: usize = 1024;

/// Upper bound on URL lengths in incoming invitations, matching
/// `kMaxUrlLengthForImport` used elsewhere in Password Manager.
const MAX_URL_LENGTH: usize = 2048;

/// `PasswordReceiverService`: the per-profile service that processes incoming
/// password sharing invitations.
pub trait PasswordReceiverService: KeyedService {
    /// `ProcessIncomingSharingInvitation`.
    fn process_incoming_sharing_invitation(
        &mut self,
        invitation: IncomingPasswordSharingInvitationSpecifics,
    );

    /// `GetControllerDelegate`: the delegate that wires the sync data type.
    fn get_controller_delegate(
        &self,
    ) -> Weak<dyn DataTypeControllerDelegate<ActivationResponse = ()>>;

    /// `OnSyncServiceInitialized`.
    fn on_sync_service_initialized(&mut self, service: Rc<dyn ReceiverSyncService>);
}

/// The calls of `syncer::SyncService` that this service makes.
pub trait ReceiverSyncService {
    /// `features_util::IsAccountStorageActive(sync_service)`.
    fn is_account_storage_active(&self) -> bool;

    /// `SyncService::IsSyncFeatureEnabled`.
    fn is_sync_feature_enabled(&self) -> bool;

    /// `SyncService::AddObserver(this)`. The observer is held weakly, as the
    /// receiver owns itself through its `Rc`.
    fn add_observer(&self, observer: Weak<RefCell<dyn ReceiverSyncObserver>>);

    /// `SyncService::RemoveObserver(this)`.
    fn remove_observer(&self, observer: &Weak<RefCell<dyn ReceiverSyncObserver>>);
}

/// `syncer::SyncServiceObserver` of the receiver: the one notification that the
/// receiver uses, `OnSyncShutdown`.
pub trait ReceiverSyncObserver {
    /// `OnSyncShutdown(service)`.
    fn on_sync_shutdown(&mut self, service: &Rc<dyn ReceiverSyncService>);
}

/// The calls of `IncomingPasswordSharingInvitationSyncBridge` that this service
/// makes. The bridge is held as an `Rc`, and the service as a `Weak`.
pub trait IncomingSyncBridge {
    /// `SetPasswordReceiverService`. It must be called before any interaction
    /// with the server has started.
    fn set_password_receiver_service(
        &mut self,
        service: Rc<RefCell<dyn IncomingInvitationReceiver>>,
    );

    /// `change_processor()->GetControllerDelegate()`.
    fn controller_delegate(&self) -> Weak<dyn DataTypeControllerDelegate<ActivationResponse = ()>>;
}

/// Whether `value` is at most the length of an autofill string.
fn is_valid_string16(value: &[u16]) -> bool {
    value.len() <= MAX_STRING16_LENGTH
}

/// The length check of [`is_valid_string16`] for a length that is known.
fn is_valid_string16_len(len: usize) -> bool {
    len <= MAX_STRING16_LENGTH
}

/// `IsValidString(const std::string&)`: the length is counted in bytes.
fn is_valid_string(value: &str) -> bool {
    value.len() <= MAX_STRING16_LENGTH
}

fn is_valid_http_or_https_url(url: &GURL) -> bool {
    url.is_valid() && url.scheme_is_http_or_https() && url.spec().len() <= MAX_URL_LENGTH
}

fn convert_scheme_from_proto(scheme: i32) -> Option<Scheme> {
    match scheme {
        s if s == Scheme::Html as i32 => Some(Scheme::Html),
        s if s == Scheme::Basic as i32 => Some(Scheme::Basic),
        s if s == Scheme::Digest as i32 => Some(Scheme::Digest),
        s if s == Scheme::Other as i32 => Some(Scheme::Other),
        s if s == Scheme::UsernameOnly as i32 => Some(Scheme::UsernameOnly),
        _ => None,
    }
}

/// Returns true if `icon_url` is empty, or if it is a valid HTTP/HTTPS URL
/// within length limits and same-origin with `credential_url`. Non-same-origin
/// or invalid icon URLs are cleared to keep icons scoped to the credential's
/// origin.
fn is_valid_icon_url_for_shared_credential(
    env: &UrlEnv,
    icon_url: &GURL,
    credential_url: &GURL,
) -> bool {
    if icon_url.is_empty() {
        return true;
    }
    is_valid_http_or_https_url(icon_url)
        && is_same_origin_with(&env.url(), icon_url, credential_url)
}

fn is_valid_android_credential(env: &UrlEnv, form: &PasswordForm) -> bool {
    if form.scheme != Scheme::Html {
        return false;
    }
    let url_facet = FacetUri::from_potentially_invalid_spec(env, form.url.spec());
    let realm_facet = FacetUri::from_potentially_invalid_spec(env, form.signon_realm.as_bytes());
    url_facet.is_valid_android_facet_uri()
        && realm_facet.is_valid_android_facet_uri()
        && url_facet == realm_facet
}

fn is_valid_shared_password_form(env: &UrlEnv, form: &PasswordForm) -> bool {
    if !form.url.is_valid() || form.url.is_empty() || form.url.spec().len() > MAX_URL_LENGTH {
        return false;
    }
    if !is_valid_string(&form.signon_realm) || form.signon_realm.is_empty() {
        return false;
    }
    if form.url.scheme_is_http_or_https() {
        let signon_realm_url = env.gurl(form.signon_realm.as_bytes());
        if !is_valid_http_or_https_url(&signon_realm_url)
            || !is_same_origin_with(&env.url(), &form.url, &signon_realm_url)
        {
            return false;
        }
    } else if !is_valid_android_credential(env, form) {
        return false;
    }
    if !is_valid_string16(&form.username_element)
        || !is_valid_string16(&form.username_value)
        || !is_valid_string16(&form.password_element)
    {
        return false;
    }
    if !is_valid_string16_len(form.password_value.size()) || form.password_value.empty() {
        return false;
    }
    if !is_valid_string16(&form.display_name)
        || !is_valid_string16(&form.sender_name)
        || !is_valid_string16(&form.sender_email)
    {
        return false;
    }
    if !form.sender_profile_image_url.is_empty()
        && !is_valid_http_or_https_url(&form.sender_profile_image_url)
    {
        return false;
    }
    is_valid_icon_url_for_shared_credential(env, &form.icon_url, &form.url)
}

/// Computes the status of processing sharing invitations when the invitation is
/// ignored due to having credentials with the same username and origin in the
/// password store.
fn get_process_sharing_invitation_result_for_ignored_invitations(
    existing_credentials: &PasswordForm,
    incoming_credentials: &PasswordForm,
) -> ProcessIncomingPasswordSharingInvitationResult {
    assert_eq!(
        existing_credentials.username_value, incoming_credentials.username_value,
        "CHECK_EQ(existing.username_value, incoming.username_value)"
    );
    let same_password =
        existing_credentials.password_value.value() == incoming_credentials.password_value.value();
    if existing_credentials.r#type
        != components_password_manager_s4::browser::password_form::Type::ReceivedViaSharing
    {
        return if same_password {
            ProcessIncomingPasswordSharingInvitationResult::CredentialsExistWithSamePassword
        } else {
            ProcessIncomingPasswordSharingInvitationResult::CredentialsExistWithDifferentPassword
        };
    }
    if existing_credentials.sender_email == incoming_credentials.sender_email {
        return if same_password {
            ProcessIncomingPasswordSharingInvitationResult::SharedCredentialsExistWithSameSenderAndSamePassword
        } else {
            ProcessIncomingPasswordSharingInvitationResult::SharedCredentialsExistWithSameSenderAndDifferentPassword
        };
    }
    if same_password {
        ProcessIncomingPasswordSharingInvitationResult::SharedCredentialsExistWithDifferentSenderAndSamePassword
    } else {
        ProcessIncomingPasswordSharingInvitationResult::SharedCredentialsExistWithDifferentSenderAndDifferentPassword
    }
}

/// Converts a single element from an `IncomingPasswordSharingInvitationSpecifics`
/// into a `PasswordForm`, or returns `None` if the scheme or a non-empty sender
/// profile image URL is invalid.
fn incoming_sharing_invitation_element_to_password_form(
    env: &UrlEnv,
    clock: &dyn Clock,
    invitation: &IncomingPasswordSharingInvitationSpecifics,
    incoming_credentials: &PasswordSharingInvitationData_PasswordGroupData,
    password_group_element_data: &PasswordSharingInvitationData_PasswordGroupElementData,
) -> Option<PasswordForm> {
    let scheme = convert_scheme_from_proto(password_group_element_data.scheme())?;
    let mut form = PasswordForm {
        username_value: to_u16(incoming_credentials.username_value()),
        password_value:
            components_password_manager_s1::browser::password_string::PasswordString::new(to_u16(
                incoming_credentials.password_value(),
            )),
        url: env.gurl(password_group_element_data.origin().as_bytes()),
        username_element: to_u16(password_group_element_data.username_element()),
        password_element: to_u16(password_group_element_data.password_element()),
        signon_realm: password_group_element_data.signon_realm().to_owned(),
        scheme,
        display_name: to_u16(password_group_element_data.display_name()),
        icon_url: env.gurl(password_group_element_data.avatar_url().as_bytes()),
        ..PasswordForm::default()
    };
    if !is_valid_icon_url_for_shared_credential(env, &form.icon_url, &form.url) {
        form.icon_url = GURL::default();
    }
    // `base::Time::Now()` is read for each field, as in the C++.
    form.date_created = clock.now();
    form.r#type = components_password_manager_s4::browser::password_form::Type::ReceivedViaSharing;
    form.skip_zero_click = true;

    // Invitation metadata.
    let sender_info: &UserDisplayInfo = invitation.sender_info().user_display_info();
    form.sender_email = to_u16(sender_info.email());
    form.sender_name = to_u16(sender_info.display_name());
    // Malformed or relative strings yield an empty invalid `GURL`, so validate
    // before `IsValidSharedPasswordForm()`'s `is_empty()` check.
    if !sender_info.profile_image_url().is_empty() {
        form.sender_profile_image_url = env.gurl(sender_info.profile_image_url().as_bytes());
        if !is_valid_http_or_https_url(&form.sender_profile_image_url) {
            return None;
        }
    }
    form.date_received = clock.now();
    form.sharing_notification_displayed = false;
    Some(form)
}

/// The callback that a task runs when it is done. It takes the task identifier.
type DoneCallback = Box<dyn FnOnce(u64)>;

/// `ProcessIncomingSharingInvitationTask`: an in-flight task that processes one
/// incoming credential. It caches the credential until the store has answered
/// the `GetLogins` query, and then writes it or ignores it.
pub struct ProcessIncomingSharingInvitationTask {
    /// Identifies the task to its owner, as the C++ pointer does.
    id: u64,
    /// The incoming credential. It is moved into the store on the auto-approve
    /// path, so it is an `Option`.
    incoming_credentials: RefCell<Option<PasswordForm>>,
    /// `password_store_`.
    password_store: Rc<dyn PasswordStoreInterface>,
    /// `done_processing_invitation_callback_`. It takes the task identifier.
    done_processing_invitation_callback: RefCell<Option<DoneCallback>>,
    /// The weak self pointer used as the consumer of the store and by the
    /// completion callbacks.
    weak_self: Weak<Self>,
}

impl ProcessIncomingSharingInvitationTask {
    /// The constructor. It does not query the store yet: call [`Self::start`]
    /// when the task is in its owner's list, so that a reply finds it there.
    pub fn new(
        id: u64,
        incoming_credentials: PasswordForm,
        password_store: Rc<dyn PasswordStoreInterface>,
        done_callback: DoneCallback,
    ) -> Rc<Self> {
        Rc::new_cyclic(|weak| Self {
            id,
            incoming_credentials: RefCell::new(Some(incoming_credentials)),
            password_store,
            done_processing_invitation_callback: RefCell::new(Some(done_callback)),
            weak_self: weak.clone(),
        })
    }

    /// The task identifier that the done callback receives.
    pub fn id(&self) -> u64 {
        self.id
    }

    /// Queries the store for the credentials of the same digest. The C++
    /// constructor does this. The task stays alive during the call.
    pub fn start(self: &Rc<Self>) {
        let digest = match self.incoming_credentials.borrow().as_ref() {
            Some(form) => PasswordFormDigest::from_password_form(form),
            None => return,
        };
        let consumer: Weak<dyn PasswordStoreConsumer> = self.weak_self.clone();
        let _keep_alive = Rc::clone(self);
        self.password_store.get_logins(&digest, consumer);
    }

    /// Runs the done callback once, with the task identifier.
    fn finish(&self) {
        let callback = self.done_processing_invitation_callback.borrow_mut().take();
        if let Some(callback) = callback {
            callback(self.id);
        }
    }

    /// `OnPasswordStoreWriteCompleted`.
    fn on_password_store_write_completed(&self) {
        self.finish();
    }
}

impl PasswordStoreConsumer for ProcessIncomingSharingInvitationTask {
    /// `OnGetPasswordStoreResultsOrErrorFrom`.
    fn on_get_password_store_results_or_error_from(
        &self,
        _store: &dyn PasswordStoreInterface,
        results_or_error: Result<Vec<StoredCredential>, PasswordStoreBackendError>,
    ) {
        let Ok(mut results) = results_or_error else {
            self.finish();
            return;
        };
        // Grouped credentials are ignored because they have different domains.
        results.retain(|form| form.match_type != Some(MatchType::GROUPED));

        // PSL-matched and affiliated credentials are treated like exact matches,
        // so an existing credential with the same username on any of them is
        // handled as a conflict below.
        // The cached credential is copied, so that no borrow is held while the
        // store or the callback runs.
        let incoming = self.incoming_credentials.borrow().clone();
        let Some(incoming) = incoming else {
            self.finish();
            return;
        };
        let same_username = results
            .iter()
            .find(|result| result.username_value == incoming.username_value)
            .map(to_password_form);
        let Some(existing) = same_username else {
            log_process_incoming_password_sharing_invitation_result(
                ProcessIncomingPasswordSharingInvitationResult::InvitationAutoApproved,
            );
            let weak = self.weak_self.clone();
            let completion: OnceClosure = Box::new(move || {
                if let Some(task) = weak.upgrade() {
                    task.on_password_store_write_completed();
                }
            });
            self.password_store
                .add_login(from_password_form(incoming), completion);
            return;
        };
        log_process_incoming_password_sharing_invitation_result(
            get_process_sharing_invitation_result_for_ignored_invitations(&existing, &incoming),
        );
        // Run the callback anyway to cleanup the processing task.
        self.finish();
    }
}

/// `PasswordReceiverServiceImpl`.
///
/// The service is shared as `Rc<RefCell<Self>>`, because the bridge keeps a
/// reference to it and the tasks call back into it.
pub struct PasswordReceiverServiceImpl {
    /// `sync_service_`: set by `on_sync_service_initialized`, cleared by
    /// `on_sync_shutdown`.
    sync_service: Option<Rc<dyn ReceiverSyncService>>,
    /// `sync_bridge_`: may be absent in tests.
    sync_bridge: Option<Rc<RefCell<dyn IncomingSyncBridge>>>,
    /// `profile_password_store_`: may be absent in tests.
    profile_password_store: Option<Rc<dyn PasswordStoreInterface>>,
    /// `account_password_store_`: may be absent in tests.
    account_password_store: Option<Rc<dyn PasswordStoreInterface>>,
    /// The url environment of the public suffix list and IDNA.
    env: HandlerEnv,
    /// `base::Time::Now()`.
    clock: Rc<dyn Clock>,
    /// The identifier of the next task.
    next_task_id: u64,
    /// `process_invitations_tasks_`: the tasks that are in flight.
    process_invitations_tasks: Vec<Rc<ProcessIncomingSharingInvitationTask>>,
    /// The weak self pointer, passed to the sync bridge and to the done
    /// callbacks of the tasks.
    weak_self: Weak<RefCell<Self>>,
}

impl PasswordReceiverServiceImpl {
    /// The constructor. It gives `this` to the sync bridge, if there is one.
    /// `sync_bridge`, `profile_password_store` and `account_password_store` may
    /// be absent in tests.
    pub fn new(
        sync_bridge: Option<Rc<RefCell<dyn IncomingSyncBridge>>>,
        profile_password_store: Option<Rc<dyn PasswordStoreInterface>>,
        account_password_store: Option<Rc<dyn PasswordStoreInterface>>,
        env: HandlerEnv,
        clock: Rc<dyn Clock>,
    ) -> Rc<RefCell<Self>> {
        let service = Rc::new_cyclic(|weak| {
            RefCell::new(Self {
                sync_service: None,
                sync_bridge: sync_bridge.clone(),
                profile_password_store,
                account_password_store,
                env,
                clock,
                next_task_id: 0,
                process_invitations_tasks: Vec::new(),
                weak_self: weak.clone(),
            })
        });
        // `sync_bridge_` can be empty in tests. The bridge gets a target that
        // holds the service weakly: the service owns the bridge, so a strong
        // reference from the bridge back to the service would be a cycle.
        if let Some(bridge) = sync_bridge {
            let receiver: Rc<RefCell<dyn IncomingInvitationReceiver>> =
                Rc::new(RefCell::new(ReceiverTarget {
                    service: Rc::downgrade(&service),
                }));
            bridge.borrow_mut().set_password_receiver_service(receiver);
        }
        service
    }

    /// `ProcessIncomingSharingInvitation` for a service that is shared. The
    /// service is not borrowed while the tasks query the store, so the store
    /// may reply through the callbacks of the tasks.
    pub fn receive_invitation(
        this: &Rc<RefCell<Self>>,
        invitation: IncomingPasswordSharingInvitationSpecifics,
    ) {
        let tasks = this.borrow_mut().collect_tasks(invitation);
        for task in tasks {
            task.start();
        }
    }

    /// `OnSyncServiceInitialized`.
    pub fn on_sync_service_initialized(&mut self, service: Rc<dyn ReceiverSyncService>) {
        assert!(self.sync_service.is_none(), "CHECK(!sync_service_)");
        // `sync_service_->AddObserver(this)`.
        let observer: Weak<RefCell<dyn ReceiverSyncObserver>> = self.weak_self.clone();
        service.add_observer(observer);
        self.sync_service = Some(service);
    }

    /// `OnSyncShutdown`, without the observer removal. The trait
    /// [`ReceiverSyncObserver`] removes the observer, then calls this.
    pub fn on_sync_shutdown(&mut self, service: &Rc<dyn ReceiverSyncService>) {
        let current = self.sync_service.take();
        assert!(
            current
                .as_ref()
                .is_some_and(|current| Rc::ptr_eq(current, service)),
            "CHECK_EQ(service, sync_service_)"
        );
    }

    /// `RemoveTaskFromTasksList`.
    fn remove_task_from_tasks_list(&mut self, task_id: u64) {
        self.process_invitations_tasks
            .retain(|cached_task| cached_task.id() != task_id);
    }

    /// The body of `ProcessIncomingSharingInvitation` up to the start of the
    /// queries. The new tasks are in the list and are returned for the start.
    fn collect_tasks(
        &mut self,
        invitation: IncomingPasswordSharingInvitationSpecifics,
    ) -> Vec<Rc<ProcessIncomingSharingInvitationTask>> {
        let is_active = self
            .sync_service
            .as_deref()
            .is_some_and(|sync| sync.is_account_storage_active());
        let sync_feature_enabled = self
            .sync_service
            .as_deref()
            .is_some_and(|sync| sync.is_sync_feature_enabled());

        // Although at this time, the sync service must exist already since it is
        // responsible for fetching the incoming sharing invitations for the sync
        // server. In case the sync service is absent, both checks below evaluate
        // to false and hence the invitation will be ignored.
        let password_store = if is_active {
            self.account_password_store.clone()
        } else if sync_feature_enabled {
            self.profile_password_store.clone()
        } else {
            None
        };

        // `password_store` shouldn't generally be null. This is a safety net so
        // that no password is written to any of the stores in such a scenario.
        let Some(password_store) = password_store else {
            log_process_incoming_password_sharing_invitation_result(
                ProcessIncomingPasswordSharingInvitationResult::NoPasswordStore,
            );
            return Vec::new();
        };

        if !invitation
            .client_only_unencrypted_data()
            .has_password_group_data()
        {
            return Vec::new();
        }
        let incoming_credentials = invitation
            .client_only_unencrypted_data()
            .password_group_data()
            .clone();

        // Reject the entire invitation with a single `kInvalidInvitation` metric
        // sample if it exceeds the element cap.
        if incoming_credentials.element_data.len() > MAX_SHARED_CREDENTIALS_PER_INVITATION {
            log_process_incoming_password_sharing_invitation_result(
                ProcessIncomingPasswordSharingInvitationResult::InvalidInvitation,
            );
            return Vec::new();
        }

        let env = UrlEnv::new(&*self.env.idna, &*self.env.suffixes);
        let mut new_tasks = Vec::new();
        for password_group_element_data in &incoming_credentials.element_data {
            let form = incoming_sharing_invitation_element_to_password_form(
                &env,
                &*self.clock,
                &invitation,
                &incoming_credentials,
                password_group_element_data,
            );
            let Some(form) = form.filter(|form| is_valid_shared_password_form(&env, form)) else {
                log_process_incoming_password_sharing_invitation_result(
                    ProcessIncomingPasswordSharingInvitationResult::InvalidInvitation,
                );
                continue;
            };
            let id = self.next_task_id;
            self.next_task_id += 1;
            let weak = self.weak_self.clone();
            let done_callback: DoneCallback = Box::new(move |task_id| {
                if let Some(service) = weak.upgrade() {
                    service.borrow_mut().remove_task_from_tasks_list(task_id);
                }
            });
            let task = ProcessIncomingSharingInvitationTask::new(
                id,
                form,
                Rc::clone(&password_store),
                done_callback,
            );
            self.process_invitations_tasks.push(Rc::clone(&task));
            new_tasks.push(task);
        }
        new_tasks
    }
}

impl PasswordReceiverService for PasswordReceiverServiceImpl {
    /// `ProcessIncomingSharingInvitation`. The tasks are started while this
    /// service is borrowed. Use [`PasswordReceiverServiceImpl::receive_invitation`]
    /// on a shared service, which starts them without a borrow.
    fn process_incoming_sharing_invitation(
        &mut self,
        invitation: IncomingPasswordSharingInvitationSpecifics,
    ) {
        let tasks = self.collect_tasks(invitation);
        for task in tasks {
            task.start();
        }
    }

    /// `GetControllerDelegate`.
    fn get_controller_delegate(
        &self,
    ) -> Weak<dyn DataTypeControllerDelegate<ActivationResponse = ()>> {
        let Some(bridge) = self.sync_bridge.as_ref() else {
            panic!("CHECK(sync_bridge_)");
        };
        let delegate = bridge.borrow().controller_delegate();
        delegate
    }

    /// `OnSyncServiceInitialized`.
    fn on_sync_service_initialized(&mut self, service: Rc<dyn ReceiverSyncService>) {
        PasswordReceiverServiceImpl::on_sync_service_initialized(self, service);
    }
}

impl ReceiverSyncObserver for PasswordReceiverServiceImpl {
    fn on_sync_shutdown(&mut self, service: &Rc<dyn ReceiverSyncService>) {
        // `CHECK_EQ(service, sync_service_)`, then `RemoveObserver(this)`, then
        // `sync_service_ = nullptr`.
        assert!(
            self.sync_service
                .as_ref()
                .is_some_and(|current| Rc::ptr_eq(current, service)),
            "CHECK_EQ(service, sync_service_)"
        );
        let observer: Weak<RefCell<dyn ReceiverSyncObserver>> = self.weak_self.clone();
        service.remove_observer(&observer);
        PasswordReceiverServiceImpl::on_sync_shutdown(self, service);
    }
}

impl KeyedService for PasswordReceiverServiceImpl {}

/// The receiver that the sync bridge keeps. It holds the service weakly, as the
/// C++ bridge holds a raw pointer to it, so that the bridge and the service do
/// not own each other. It starts the invitations without a borrow of the
/// service, see [`PasswordReceiverServiceImpl::receive_invitation`].
struct ReceiverTarget {
    service: Weak<RefCell<PasswordReceiverServiceImpl>>,
}

impl IncomingInvitationReceiver for ReceiverTarget {
    fn process_incoming_sharing_invitation(
        &mut self,
        invitation: IncomingPasswordSharingInvitationSpecifics,
    ) {
        if let Some(service) = self.service.upgrade() {
            PasswordReceiverServiceImpl::receive_invitation(&service, invitation);
        }
    }
}

impl IncomingInvitationReceiver for PasswordReceiverServiceImpl {
    fn process_incoming_sharing_invitation(
        &mut self,
        invitation: IncomingPasswordSharingInvitationSpecifics,
    ) {
        PasswordReceiverService::process_incoming_sharing_invitation(self, invitation);
    }
}

#[cfg(test)]
mod tests;
