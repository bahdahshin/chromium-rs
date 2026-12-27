// Copyright 2015 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Fakes for the fixture tests of `password_manager_util_unittest.cc`: the
//! `MockPasswordManagerClient`, `TestPasswordManagerDriver`,
//! `MockPasswordStoreInterface`, `MockPasswordFormManagerForUI` and the
//! `TestingPrefServiceSimple` of the C++ file.
//!
//! The traits have methods that the port's functions never call. Those panic
//! when they are called, so a test that reaches them fails.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_base::observers::Subscription;
use chromium_base::time::Time;
use chromium_base::value::{Dict, Value};
use components_autofill_s3::unique_ids::FieldRendererId;
use components_autofill_s6::components::password_manager::core::browser::password_store::smart_bubble_stats_store::SmartBubbleStatsStore;
use components_autofill_s9::password_generation_util::PasswordGenerationType;
use components_signin_s1::consent_level::ConsentLevel;
use components_signin_s5::account_info::CoreAccountInfo;
use components_sync_s1::base::user_selectable_type::UserSelectableType;
use components_feature_engagement_s1::device_auth_availability_checker::DeviceAuthAvailabilityChecker;
use components_feature_engagement_s1::device_authenticator::{AuthenticateCallback, DeviceAuthenticator};
use components_feature_engagement_s1::keyed_service::KeyedService;
use components_password_manager_s1::browser::password_store::actionable_error::ActionableError;
use components_password_manager_s1::browser::password_string::PasswordString;
use components_password_manager_s4::browser::password_form::{PasswordForm, Store};
use components_password_manager_s4::browser::password_form_digest::PasswordFormDigest;
use components_password_manager_s4::browser::password_store::password_store_consumer::PasswordStoreConsumer;
use components_password_manager_s4::browser::password_store::password_store_interface::{
    DataTypeControllerDelegate, OnceClosure, PasswordStoreBackend, PasswordStoreInterface,
    PasswordStoreInterfaceObserver, SyncService as StoreSyncService,
};
use components_password_manager_s4::browser::password_store::stored_credential::StoredCredential;
use components_password_manager_s4::common::driver_id::DriverId;
use components_password_manager_s5::password_form_manager_for_ui::PasswordFormManagerForUI;
use components_password_manager_s5::password_manager_driver::PasswordManagerDriver;
use components_password_manager_s7::password_manager_client::{
    CredentialsCallback, PasswordManagerClient,
};
use components_prefs_s1::persistent_pref_store::{
    PersistentPrefStore, PrefReadError, ReadErrorDelegate,
};
use components_prefs_s1::pref_registry::{PrefRegistry, NO_REGISTRATION_FLAGS};
use components_prefs_s1::pref_store::PrefStore;
use components_prefs_s1::writeable_pref_store::WriteablePrefStore;
use components_prefs_s2::pref_service::PrefService;
use components_prefs_s2::pref_service_factory::PrefServiceFactory;
use url_parse_s1::Url;
use url_s2::gurl::GURL;
use url_s3::origin::Origin;

use super::super::{
    ContextMenuAutofillClient, DriverLastCommittedOrigin, PasswordGenerationHelper,
};
use super::{pw, u};

/// The call of a fake that the port's tests never make.
fn not_used(name: &str) -> ! {
    panic!("the fake of `{name}` is not expected to be called")
}

// Preferences.

/// An in-memory user pref store, as the C++ `TestingPrefServiceSimple` has. The
/// keys are the full dotted names.
#[derive(Default)]
pub(super) struct MemoryPrefStore {
    values: RefCell<Dict>,
}

impl PrefStore for MemoryPrefStore {
    fn get_value(&self, key: &str) -> Option<Value> {
        self.values.borrow().get(key).cloned()
    }

    fn get_values(&self) -> Dict {
        self.values.borrow().clone()
    }
}

impl WriteablePrefStore for MemoryPrefStore {
    fn set_value(&self, key: &str, value: Value, flags: u32) {
        self.set_value_silently(key, value, flags);
    }

    fn remove_value(&self, key: &str, _flags: u32) {
        self.values.borrow_mut().remove(key);
    }

    fn get_mutable_value(&self, key: &str, visit: &mut dyn FnMut(&mut Value)) -> bool {
        match self.values.borrow_mut().get_mut(key) {
            Some(value) => {
                visit(value);
                true
            }
            None => false,
        }
    }

    fn report_value_changed(&self, _key: &str, _flags: u32) {}

    fn set_value_silently(&self, key: &str, value: Value, _flags: u32) {
        self.values.borrow_mut().insert(key.to_owned(), value);
    }

    fn remove_values_by_prefix_silently(&self, prefix: &str) {
        self.values
            .borrow_mut()
            .retain(|key, _| !key.starts_with(prefix));
    }
}

impl PersistentPrefStore for MemoryPrefStore {
    fn read_only(&self) -> bool {
        false
    }

    fn get_read_error(&self) -> PrefReadError {
        PrefReadError::None
    }

    fn read_prefs(&self) -> PrefReadError {
        PrefReadError::None
    }

    fn read_prefs_async(&self, _error_delegate: Option<Box<dyn ReadErrorDelegate>>) {}

    fn schedule_pending_lossy_writes(&self) {}

    fn on_store_deletion_from_disk(&self) {}

    fn has_read_error_delegate(&self) -> bool {
        false
    }
}

/// A `PrefService` with the boolean preferences of the C++ fixture registered.
pub(super) fn make_prefs(names: &[&str]) -> Rc<PrefService> {
    let registry = Rc::new(PrefRegistry::new());
    for name in names {
        registry.register_preference(
            name,
            Value::Bool(false),
            NO_REGISTRATION_FLAGS,
            components_prefs_s1::pref_registry::RegisteredPrefType::Other,
        );
    }
    let mut factory = PrefServiceFactory::default();
    factory.set_user_prefs(Some(Rc::new(MemoryPrefStore::default())));
    factory.create(registry)
}

// Stores.

/// A password store whose `GetError` is the error that the test sets.
pub(super) struct FakeStore {
    pub error: ActionableError,
}

impl KeyedService for FakeStore {}

impl PasswordStoreInterface for FakeStore {
    fn get_error(&self) -> ActionableError {
        self.error
    }

    fn add_login(&self, _form: StoredCredential, _completion: OnceClosure) {
        not_used("add_login")
    }

    fn add_logins(&self, _forms: Vec<StoredCredential>, _completion: OnceClosure) {
        not_used("add_logins")
    }

    fn update_login(&self, _form: StoredCredential, _completion: OnceClosure) {
        not_used("update_login")
    }

    fn update_logins(&self, _forms: Vec<StoredCredential>, _completion: OnceClosure) {
        not_used("update_logins")
    }

    fn update_login_with_primary_key(
        &self,
        _new_form: StoredCredential,
        _old_primary_key: &StoredCredential,
        _completion: OnceClosure,
    ) {
        not_used("update_login_with_primary_key")
    }

    fn remove_login(&self, _form: &StoredCredential) {
        not_used("remove_login")
    }

    fn remove_logins_created_between(
        &self,
        _delete_begin: Time,
        _delete_end: Time,
        _completion: Option<Box<dyn FnOnce(bool)>>,
    ) {
        not_used("remove_logins_created_between")
    }

    fn disable_auto_sign_in_for_origins(
        &self,
        _origin_filter: &dyn Fn(&GURL) -> bool,
        _completion: Option<OnceClosure>,
    ) {
        not_used("disable_auto_sign_in_for_origins")
    }

    fn unblocklist(&self, _form_digest: &PasswordFormDigest, _completion: Option<OnceClosure>) {
        not_used("unblocklist")
    }

    fn get_logins(&self, _form: &PasswordFormDigest, _consumer: Weak<dyn PasswordStoreConsumer>) {
        not_used("get_logins")
    }

    fn get_autofillable_logins(&self, _consumer: Weak<dyn PasswordStoreConsumer>) {
        not_used("get_autofillable_logins")
    }

    fn get_all_logins(&self, _consumer: Weak<dyn PasswordStoreConsumer>) {
        not_used("get_all_logins")
    }

    fn get_all_logins_with_affiliation_and_branding_information(
        &self,
        _consumer: Weak<dyn PasswordStoreConsumer>,
    ) {
        not_used("get_all_logins_with_affiliation_and_branding_information")
    }

    fn add_observer(&self, _observer: &Rc<dyn PasswordStoreInterfaceObserver>) {
        not_used("add_observer")
    }

    fn remove_observer(&self, _observer: &Rc<dyn PasswordStoreInterfaceObserver>) {
        not_used("remove_observer")
    }

    fn get_smart_bubble_stats_store(
        &self,
    ) -> Rc<RefCell<dyn SmartBubbleStatsStore<dyn PasswordStoreConsumer>>> {
        not_used("get_smart_bubble_stats_store")
    }

    fn create_sync_controller_delegate(&self) -> Box<dyn DataTypeControllerDelegate> {
        not_used("create_sync_controller_delegate")
    }

    fn on_sync_service_initialized(&self, _sync_service: &dyn StoreSyncService) {
        not_used("on_sync_service_initialized")
    }

    fn add_sync_enabled_or_disabled_callback(&self, _callback: Box<dyn Fn()>) -> Subscription {
        not_used("add_sync_enabled_or_disabled_callback")
    }

    fn get_backend_for_testing(&self) -> Option<&dyn PasswordStoreBackend> {
        not_used("get_backend_for_testing")
    }
}

// Form manager.

/// `MockPasswordFormManagerForUI` with the values that the test sets.
pub(super) struct FakeFormManager {
    pub pending: PasswordForm,
    pub best_matches: Vec<StoredCredential>,
    pub store_for_saving: Store,
    pub is_password_update: bool,
    pub update_affects_google_account: bool,
}

impl FakeFormManager {
    pub(super) fn new(pending: PasswordForm) -> Self {
        Self {
            pending,
            best_matches: Vec::new(),
            store_for_saving: Store::NOT_SET,
            is_password_update: false,
            update_affects_google_account: false,
        }
    }
}

impl PasswordFormManagerForUI for FakeFormManager {
    type MetricsRecorder = ();

    fn get_url(&self) -> &GURL {
        not_used("get_url")
    }

    fn get_best_matches(&self) -> &[StoredCredential] {
        &self.best_matches
    }

    fn get_federated_matches(&self) -> &[StoredCredential] {
        &[]
    }

    fn get_pending_credentials(&self) -> &PasswordForm {
        &self.pending
    }

    fn get_credential_source(
        &self,
    ) -> components_password_manager_s5::password_manager_metrics_util::CredentialSourceType {
        not_used("get_credential_source")
    }

    fn get_metrics_recorder(&mut self) -> Option<&mut Self::MetricsRecorder> {
        None
    }

    fn get_interactions_stats(
        &self,
    ) -> &[components_password_manager_s1::browser::password_store::interactions_stats::InteractionsStats]
    {
        &[]
    }

    fn get_insecure_credentials(&self) -> &[StoredCredential] {
        &[]
    }

    fn is_blocklisted(&self) -> bool {
        false
    }

    fn is_fetch_completed(&self) -> bool {
        true
    }

    fn is_movable_to_account_store(&self) -> bool {
        false
    }

    fn save(&mut self) {
        not_used("save")
    }

    fn is_password_update(&self) -> bool {
        self.is_password_update
    }

    fn is_update_affecting_passwords_stored_in_the_google_account(&self) -> bool {
        self.update_affects_google_account
    }

    fn on_update_username_from_prompt(&mut self, _new_username: &[u16]) {
        not_used("on_update_username_from_prompt")
    }

    fn on_update_password_from_prompt(&mut self, _new_password: &PasswordString) {
        not_used("on_update_password_from_prompt")
    }

    fn on_nope_update_clicked(&mut self) {
        not_used("on_nope_update_clicked")
    }

    fn on_never_clicked(&mut self) {
        not_used("on_never_clicked")
    }

    fn on_no_interaction(&mut self, _is_update: bool) {
        not_used("on_no_interaction")
    }

    fn blocklist(&mut self) {
        not_used("blocklist")
    }

    fn on_passwords_revealed(&mut self) {
        not_used("on_passwords_revealed")
    }

    fn move_credentials_to_account_store(&mut self) {
        not_used("move_credentials_to_account_store")
    }

    fn block_moving_credentials_to_account_store(&mut self) {
        not_used("block_moving_credentials_to_account_store")
    }

    fn get_password_store_for_saving(&self, _password_form: &PasswordForm) -> Store {
        self.store_for_saving
    }
}

// Driver.

/// The password generation helper of the driver fake.
pub(super) struct FakeGenerationHelper {
    pub enabled: bool,
}

impl PasswordGenerationHelper for FakeGenerationHelper {
    fn is_generation_enabled(&self, _logging: bool) -> bool {
        self.enabled
    }
}

/// `TestPasswordManagerDriver`: a driver with a fixed frame URL and origin.
pub(super) struct FakeDriver {
    pub url: GURL,
    pub origin: Origin,
    pub generation_helper: Option<FakeGenerationHelper>,
}

impl FakeDriver {
    pub(super) fn new(url: GURL, origin: Origin) -> Self {
        Self {
            url,
            origin,
            generation_helper: None,
        }
    }
}

impl DriverLastCommittedOrigin for FakeDriver {
    fn get_last_committed_origin(&self) -> Origin {
        self.origin.clone()
    }
}

impl PasswordManagerDriver for FakeDriver {
    type GenerationHelper = FakeGenerationHelper;
    type PasswordManager = ();
    type PasswordAutofillManager = ();
    type PasswordManagerDelegate = ();
    type AutofillDriver = ();

    fn get_id(&self) -> DriverId {
        not_used("get_id")
    }

    fn propagate_fill_data_on_parsing_completion(
        &mut self,
        _form_data: &chromium_mojom::components::autofill::core::common::mojom::autofill_types::PasswordFormFillData,
    ) {
        not_used("propagate_fill_data_on_parsing_completion")
    }

    fn generated_password_accepted(&mut self, _password: &PasswordString) {
        not_used("generated_password_accepted")
    }

    fn fill_suggestion(
        &mut self,
        _username: &[u16],
        _password: &PasswordString,
        _success_callback: Box<dyn FnOnce(bool)>,
    ) {
        not_used("fill_suggestion")
    }

    fn fill_suggestion_by_id(
        &mut self,
        _username_element_id: FieldRendererId,
        _password_element_id: FieldRendererId,
        _username: &[u16],
        _password: &PasswordString,
        _suggestion_source: autofill_core_browser_1::trigger_source::AutofillSuggestionTriggerSource,
    ) {
        not_used("fill_suggestion_by_id")
    }

    fn preview_suggestion(&mut self, _username: &[u16], _password: &[u16]) {
        not_used("preview_suggestion")
    }

    fn preview_suggestion_by_id(
        &mut self,
        _username_element_id: FieldRendererId,
        _password_element_id: FieldRendererId,
        _username: &[u16],
        _password: &[u16],
    ) {
        not_used("preview_suggestion_by_id")
    }

    fn preview_generation_suggestion(&mut self, _password: &PasswordString) {
        not_used("preview_generation_suggestion")
    }

    fn clear_previewed_form(&mut self) {
        not_used("clear_previewed_form")
    }

    fn set_suggestion_availability(
        &mut self,
        _element_id: FieldRendererId,
        _suggestion_availability: chromium_mojom::components::autofill::core::common::mojom::autofill_types::AutofillSuggestionAvailability,
    ) {
        not_used("set_suggestion_availability")
    }

    fn get_password_generation_helper(&mut self) -> Option<&mut Self::GenerationHelper> {
        self.generation_helper.as_mut()
    }

    fn get_password_manager(&mut self) -> Option<&mut Self::PasswordManager> {
        None
    }

    fn get_password_autofill_manager(&mut self) -> Option<&mut Self::PasswordAutofillManager> {
        None
    }

    fn get_password_manager_delegate(&mut self) -> Option<&mut Self::PasswordManagerDelegate> {
        None
    }

    fn is_direct_child_of_primary_main_frame(&self) -> bool {
        true
    }

    fn is_in_primary_main_frame(&self) -> bool {
        true
    }

    fn is_nested_within_fenced_frame(&self) -> bool {
        false
    }

    fn can_show_autofill_ui(&self) -> bool {
        true
    }

    fn get_frame_id(&self) -> i32 {
        not_used("get_frame_id")
    }

    fn get_last_committed_url(&self) -> &GURL {
        &self.url
    }

    fn get_last_committed_origin(&self) -> &Origin {
        &self.origin
    }

    fn has_cross_origin_ancestor(&self) -> bool {
        false
    }

    fn check_view_area_visible(
        &mut self,
        _field_id: FieldRendererId,
        _callback: Box<dyn FnOnce(bool)>,
    ) {
        not_used("check_view_area_visible")
    }

    fn has_valid_url(&mut self, _may_kill_renderer: bool) -> bool {
        true
    }

    fn is_render_frame_host_supported(&mut self) -> bool {
        true
    }

    fn get_autofill_driver(&self) -> Option<&Self::AutofillDriver> {
        None
    }
}

// Autofill client of the context menu.

/// Records the calls that hide the suggestions of the autofill client.
#[derive(Default)]
pub(super) struct FakeContextMenuAutofillClient {
    pub hidden_overlapping_suggestions: bool,
    pub hidden_field_iph: bool,
}

impl ContextMenuAutofillClient for FakeContextMenuAutofillClient {
    fn hide_suggestions_overlapping_with_password_generation(&mut self) {
        self.hidden_overlapping_suggestions = true;
    }

    fn hide_autofill_field_iph(&mut self) {
        self.hidden_field_iph = true;
    }
}

// Sync service.

/// The user settings of [`FakeSyncService`] are in `test_support`. This helper
/// makes a sync service that has passwords selected, as the fixture of the
/// C++ test does with `EnableSyncForTestAccount`.
pub(super) fn sync_service_with_passwords() -> crate::test_support::FakeSyncService {
    let mut service = crate::test_support::FakeSyncService::default();
    service.set_signed_in(ConsentLevel::Sync, CoreAccountInfo::default());
    service.set_selected_types(&[UserSelectableType::Passwords]);
    service
}

// Client.

/// `MockPasswordManagerClient` with the values that the test sets, and the
/// `GeneratePassword` calls it records.
pub(super) struct FakeClient {
    pub prefs: Rc<PrefService>,
    pub profile_store: FakeStore,
    pub account_store: FakeStore,
    pub sync_service: Option<crate::test_support::FakeSyncService>,
    pub last_committed_url: GURL,
    pub off_the_record: bool,
    /// The origins for which `IsFillingEnabled` is false.
    pub disabled_origins: Vec<Origin>,
    /// The origins that `IsFillingEnabled` was asked about, in order.
    pub filling_checks: RefCell<Vec<Origin>>,
    pub generated_passwords: RefCell<Vec<PasswordGenerationType>>,
    /// The checker that `GetDeviceAuthAvailabilityChecker` hands out once.
    pub device_checker: Option<Box<dyn DeviceAuthAvailabilityChecker>>,
    /// The authenticator that `GetDeviceAuthenticator` hands out once.
    pub device_authenticator: Option<Box<dyn DeviceAuthenticator>>,
    unit: (),
}

impl FakeClient {
    pub(super) fn new(prefs: Rc<PrefService>) -> Self {
        Self {
            prefs,
            profile_store: FakeStore {
                error: ActionableError::NoError,
            },
            account_store: FakeStore {
                error: ActionableError::NoError,
            },
            sync_service: None,
            last_committed_url: GURL::default(),
            off_the_record: false,
            disabled_origins: Vec::new(),
            filling_checks: RefCell::new(Vec::new()),
            generated_passwords: RefCell::new(Vec::new()),
            device_checker: None,
            device_authenticator: None,
            unit: (),
        }
    }
}

impl PasswordManagerClient for FakeClient {
    type FormManagerForUi = FakeFormManager;
    type IdentityManager = ();
    type SyncService = crate::test_support::FakeSyncService;
    type ProfileMetricsService = ();
    type AffiliationService = ();
    type PasswordStoreInterface = FakeStore;
    type PasswordReuseManager = ();
    type PasswordChangeService = ();
    type PasswordFeatureManager = ();
    type PasswordManagerInterface = ();
    type HttpAuthManager = ();
    type OtpManager = ();
    type AutofillCrowdsourcingManager = ();
    type LogManager = ();
    type FieldInfoManager = ();
    type PasswordRequirementsService = ();
    type FaviconService = ();
    type SharedUrlLoaderFactory = ();
    type NetworkContext = ();
    type PasswordManagerMetricsRecorder = ();
    type UndoPasswordChangeController = ();
    type StoreResultFilter = ();
    type WebAuthnCredentialsDelegate = ();
    type PasswordProtectionService = ();
    type LeakedPasswordDetails = ();
    type TrustedVaultUserActionTrigger = ();

    fn prompt_user_to_save_or_update_password(
        &mut self,
        _form_to_save: Box<Self::FormManagerForUi>,
        _is_update: bool,
    ) -> bool {
        not_used("prompt_user_to_save_or_update_password")
    }

    fn prompt_user_to_move_password_to_account(
        &mut self,
        _form_to_move: Box<Self::FormManagerForUi>,
    ) {
        not_used("prompt_user_to_move_password_to_account")
    }

    fn show_manual_fallback_for_saving(
        &mut self,
        _form_to_save: Box<Self::FormManagerForUi>,
        _has_generated_password: bool,
        _is_update: bool,
    ) {
        not_used("show_manual_fallback_for_saving")
    }

    fn hide_manual_fallback_for_saving(&mut self) {
        not_used("hide_manual_fallback_for_saving")
    }

    fn focused_input_changed<D: PasswordManagerDriver>(
        &mut self,
        _driver: &mut D,
        _focused_field_id: FieldRendererId,
        _focused_field_type: chromium_mojom::components::autofill::core::common::mojom::autofill_types::FocusedFieldType,
    ) {
        not_used("focused_input_changed")
    }

    fn prompt_user_to_choose_credentials(
        &mut self,
        _local_forms: Vec<Box<PasswordForm>>,
        _origin: &Origin,
        _callback: CredentialsCallback,
    ) -> bool {
        not_used("prompt_user_to_choose_credentials")
    }

    fn notify_user_auto_signin(&mut self, _local_forms: Vec<Box<PasswordForm>>, _origin: &Origin) {
        not_used("notify_user_auto_signin")
    }

    fn notify_user_could_be_auto_signed_in(&mut self, _form: Box<PasswordForm>) {
        not_used("notify_user_could_be_auto_signed_in")
    }

    fn notify_successful_login_with_existing_password(
        &mut self,
        _submitted_manager: Box<Self::FormManagerForUi>,
    ) {
        not_used("notify_successful_login_with_existing_password")
    }

    fn notify_keychain_error(&mut self) {
        not_used("notify_keychain_error")
    }

    fn is_password_change_ongoing(&mut self) -> bool {
        false
    }

    fn notify_store_password_called(&mut self) {
        not_used("notify_store_password_called")
    }

    fn automatic_password_save(
        &mut self,
        _saved_form_manager: Box<Self::FormManagerForUi>,
        _is_update_confirmation: bool,
    ) {
        not_used("automatic_password_save")
    }

    fn get_prefs(&self) -> &PrefService {
        &self.prefs
    }

    fn get_profile_metrics_service(&mut self) -> &mut Self::ProfileMetricsService {
        &mut self.unit
    }

    fn get_local_state_prefs(&self) -> &PrefService {
        &self.prefs
    }

    fn get_sync_service(&self) -> Option<&Self::SyncService> {
        self.sync_service.as_ref()
    }

    fn get_affiliation_service(&mut self) -> &mut Self::AffiliationService {
        &mut self.unit
    }

    fn get_profile_password_store(&self) -> &Self::PasswordStoreInterface {
        &self.profile_store
    }

    fn get_account_password_store(&self) -> &Self::PasswordStoreInterface {
        &self.account_store
    }

    fn get_password_reuse_manager(&self) -> &Self::PasswordReuseManager {
        &self.unit
    }

    fn get_password_change_service(&self) -> &Self::PasswordChangeService {
        &self.unit
    }

    fn get_last_committed_url(&self) -> &GURL {
        &self.last_committed_url
    }

    fn get_last_committed_origin(&self) -> Origin {
        Origin::create(&Url::default(), &self.last_committed_url)
    }

    fn get_store_result_filter(&self) -> &Self::StoreResultFilter {
        &self.unit
    }

    fn get_password_protection_service(&self) -> &Self::PasswordProtectionService {
        &self.unit
    }

    fn check_safe_browsing_reputation(&mut self, _form_action: &GURL, _frame_url: &GURL) {
        not_used("check_safe_browsing_reputation")
    }

    fn get_ukm_source_id(&mut self) -> services_metrics_s1::ukm_source_id::SourceId {
        not_used("get_ukm_source_id")
    }

    fn get_metrics_recorder(&mut self) -> Option<&mut Self::PasswordManagerMetricsRecorder> {
        None
    }

    fn get_identity_manager(&mut self) -> &mut Self::IdentityManager {
        &mut self.unit
    }

    fn get_identity_manager_ref(&self) -> &Self::IdentityManager {
        &self.unit
    }

    fn get_url_loader_factory(&mut self) -> Rc<Self::SharedUrlLoaderFactory> {
        Rc::new(())
    }

    fn is_isolation_for_password_sites_enabled(&self) -> bool {
        false
    }

    fn is_new_tab_page(&self) -> bool {
        false
    }

    fn open_password_details_bubble(&mut self, _form: &PasswordForm) {
        not_used("open_password_details_bubble")
    }

    fn maybe_show_save_password_priming_promo(&mut self, _origin: &Origin) {
        not_used("maybe_show_save_password_priming_promo")
    }

    fn show_cross_domain_confirmation_popup(
        &mut self,
        _element_bounds: &ui_gfx_s2::geometry::rect_f::RectF,
        _text_direction: chromium_mojom::mojo::public::mojom::base::text_direction::TextDirection,
        _domain: &GURL,
        _password_hostname: &[u16],
        _show_warning_text: bool,
        _confirmation_callback: Box<dyn FnOnce()>,
    ) -> Box<
        dyn components_password_manager_s1::browser::password_cross_domain_confirmation_popup_controller::PasswordCrossDomainConfirmationPopupController,
    >{
        not_used("show_cross_domain_confirmation_popup")
    }

    fn is_off_the_record(&self) -> bool {
        self.off_the_record
    }

    fn is_filling_enabled(&self, origin: &Origin) -> bool {
        self.filling_checks.borrow_mut().push(origin.clone());
        !self.disabled_origins.contains(origin)
    }

    fn get_device_auth_availability_checker(
        &mut self,
    ) -> Option<Box<dyn DeviceAuthAvailabilityChecker>> {
        self.device_checker.take()
    }

    fn get_device_authenticator(&mut self) -> Option<Box<dyn DeviceAuthenticator>> {
        self.device_authenticator.take()
    }

    fn generate_password(&mut self, type_: PasswordGenerationType) {
        self.generated_passwords.borrow_mut().push(type_);
    }
}

// Device authentication.

/// The device authenticator and availability checker of the C++ tests, which
/// answer with the biometric availability that the test sets.
pub(super) struct FakeDeviceAuth {
    pub can_authenticate_with_biometrics: bool,
}

impl DeviceAuthAvailabilityChecker for FakeDeviceAuth {
    fn can_authenticate_with_biometrics(&mut self) -> bool {
        self.can_authenticate_with_biometrics
    }

    fn can_authenticate_with_biometric_or_screen_lock(&mut self) -> bool {
        not_used("can_authenticate_with_biometric_or_screen_lock")
    }
}

impl DeviceAuthenticator for FakeDeviceAuth {
    fn can_authenticate_with_biometrics(&mut self) -> bool {
        self.can_authenticate_with_biometrics
    }

    fn can_authenticate_with_biometric_or_screen_lock(&mut self) -> bool {
        not_used("can_authenticate_with_biometric_or_screen_lock")
    }

    fn authenticate_with_message(&mut self, _message: &[u16], _callback: AuthenticateCallback) {
        not_used("authenticate_with_message")
    }

    fn cancel(&mut self) {
        not_used("cancel")
    }
}

// Helpers shared by the fixture tests.

/// A form with the username of `username` and the password of the C++
/// `GetTestCredential`.
pub(super) fn form_with_username(username: &str) -> PasswordForm {
    PasswordForm {
        username_value: u(username),
        password_value: pw("12345"),
        ..PasswordForm::default()
    }
}
