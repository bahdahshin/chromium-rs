// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Test fixtures shared by the tests of the form forest and the router. They
//! stand in for `TestAutofillDriver`, `TestAutofillDriverFactory` and
//! `test::CreateTestCreditCardFormData()` of the C++ tests.

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::Rc;

use chromium_base::token::{SystemRandom, UnguessableToken};
use chromium_mojom::components::autofill::core::common::mojom::autofill_types::FormControlType;
use components_autofill_s3::unique_ids::{
    FieldRendererId, FormRendererId, FrameToken, LocalFrameToken,
};
use components_autofill_s4::field_types::FieldType;
use components_autofill_s8::form_data::FormData;
use components_autofill_s8::form_field_data::{FormFieldData, U16String};
use components_autofill_s8::signatures::FormSignature;
use components_autofill_s9::autofill_driver::{
    AutofillDriver, AutofillDriverFactoryPassKey, AutofillDriverLifecycle,
    AutofillDriverRouterAndFormForestPassKey, LifecycleState,
};
use net_base_s4::isolation_info::IsolationInfo;
use services_metrics_s1::ukm_source_id::SourceId;
use url_parse_s1::{gurl, Url};
use url_s3::origin::Origin;

use crate::form_forest::DriverSet;

thread_local! {
    static NEXT_RENDERER_ID: Cell<u64> = const { Cell::new(1) };
}

/// `test::MakeFormRendererId()`: a new, non-zero form renderer id.
pub fn make_form_renderer_id() -> FormRendererId {
    FormRendererId::new(next_renderer_id())
}

/// `test::MakeFieldRendererId()`: a new, non-zero field renderer id.
pub fn make_field_renderer_id() -> FieldRendererId {
    FieldRendererId::new(next_renderer_id())
}

fn next_renderer_id() -> u64 {
    NEXT_RENDERER_ID.with(|next| {
        let id = next.get();
        next.set(id + 1);
        id
    })
}

/// `test::MakeLocalFrameToken()`: a new local frame token.
pub fn make_local_frame_token() -> LocalFrameToken {
    LocalFrameToken::from_unguessable(UnguessableToken::create(&SystemRandom))
}

/// `base::ASCIIToUTF16()` and `u"..."` literals.
pub fn u16s(text: &str) -> U16String {
    text.encode_utf16().collect()
}

/// `url::Origin::Create(GURL(url))`.
pub fn origin(url: &str) -> Origin {
    Origin::create(&Url::default(), &gurl(url))
}

/// `test::CreateTestCreditCardFormData(is_https, use_month_type, split_names)`
/// with `is_https = true`, `use_month_type = false` and `split_names = true`:
/// first name, last name, number, month, year and CVC, without values.
///
/// The C++ helper also sets the parsed autocomplete attribute. The tests of the
/// form forest do not compare it, so this fixture does not set it.
pub fn create_test_credit_card_form_data() -> FormData {
    let mut form = FormData::new();
    form.set_renderer_id(make_form_renderer_id());
    form.set_name(u16s("MyForm"));
    form.set_url(gurl("https://myform.com/form.html"));
    form.set_action(gurl("https://myform.com/submit.html"));
    let descriptions: [(&str, &str, &str); 6] = [
        ("First Name on Card", "firstnameoncard", "cc-given-name"),
        ("Last Name on Card", "lastnameoncard", "cc-family-name"),
        ("Card Number", "cardnumber", "cc-number"),
        ("Expiration Month", "ccmonth", "cc-exp-month"),
        ("Expiration Year", "ccyear", "cc-exp-year"),
        ("CVC", "cvc", ""),
    ];
    let fields = descriptions
        .iter()
        .map(|(label, name, autocomplete)| {
            let mut field = FormFieldData::new();
            field.set_renderer_id(make_field_renderer_id());
            field.set_label(u16s(label));
            field.set_name(u16s(name));
            field.set_form_control_type(FormControlType::kInputText);
            field.set_autocomplete_attribute(autocomplete.as_bytes().to_vec());
            field
        })
        .collect();
    form.set_fields(fields);
    form
}

/// A stand-in for the signature computation of the C++ `CalculateFormSignature`.
/// The obsolete hashes are not available outside the tests of their own crate,
/// so the tests use a 64 bit FNV-1a hash of the form name. The tests do not
/// assert signature values.
pub fn fake_form_signature(form: &FormData, salt: u64) -> FormSignature {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325 ^ salt;
    for unit in form.name() {
        for byte in unit.to_le_bytes() {
            hash ^= u64::from(byte);
            hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
        }
    }
    FormSignature::new(hash)
}

/// A driver of the test. It mimics a frame whose parent is known, and whose
/// `autofill` policy can be enabled or disabled.
///
/// The parent is a copy of the parent driver, made when this driver is created.
/// The copy shares the log of form extraction triggers, so calls on the copy
/// are visible in the test. The copy keeps the policy state of the parent at
/// the time of the copy, which is enough because the tests create a parent
/// before its children.
pub struct FakeDriver {
    frame: LocalFrameToken,
    origin: Origin,
    lifecycle: AutofillDriverLifecycle,
    parent: Option<Box<FakeDriver>>,
    policy_enabled: bool,
    /// Whether the test considers this frame a root of its subtree, although it
    /// has a parent. See `FormForestTestWithMockedTree::MockFlattening()`.
    is_sub_root: bool,
    triggers: Rc<RefCell<Vec<LocalFrameToken>>>,
}

/// `FakeAutofillDriver::AutofillPermissionPolicy`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AutofillPermissionPolicy {
    Default,
    Enabled,
    Disabled,
}

impl FakeDriver {
    fn new(
        frame: LocalFrameToken,
        origin: Origin,
        parent: Option<Box<FakeDriver>>,
        triggers: Rc<RefCell<Vec<LocalFrameToken>>>,
    ) -> Self {
        let mut lifecycle = AutofillDriverLifecycle::default();
        lifecycle.set_state(LifecycleState::kActive, &AutofillDriverFactoryPassKey);
        Self {
            frame,
            origin,
            lifecycle,
            parent,
            policy_enabled: false,
            is_sub_root: false,
            triggers,
        }
    }

    /// A copy of this driver with its own lifecycle, for use as a parent.
    fn copy_for_parent(&self) -> FakeDriver {
        let mut copy = FakeDriver::new(
            self.frame,
            self.origin.clone(),
            self.parent
                .as_ref()
                .map(|parent| Box::new(parent.copy_for_parent())),
            self.triggers.clone(),
        );
        copy.policy_enabled = self.policy_enabled;
        copy
    }

    pub fn origin(&self) -> &Origin {
        &self.origin
    }

    /// `FakeAutofillDriver::main_origin()`.
    pub fn main_origin(&self) -> Origin {
        let mut driver = self;
        while let Some(parent) = driver.parent.as_deref() {
            driver = parent;
        }
        driver.origin.clone()
    }

    /// `GetParent()`, read only.
    pub fn parent(&self) -> Option<&FakeDriver> {
        self.parent.as_deref()
    }

    pub fn is_sub_root(&self) -> bool {
        self.is_sub_root
    }

    pub fn set_sub_root(&mut self, value: bool) {
        self.is_sub_root = value;
    }

    /// `FakeAutofillDriver::GetClosestSameOriginAncestor()`.
    fn closest_same_origin_ancestor(&self) -> Option<&FakeDriver> {
        let mut ancestor = self.parent();
        while let Some(current) = ancestor {
            if current.origin == self.origin {
                return Some(current);
            }
            ancestor = current.parent();
        }
        None
    }

    /// `FakeAutofillDriver::SetAutofillPermissionPolicy()`.
    pub fn set_autofill_permission_policy(&mut self, policy: AutofillPermissionPolicy) {
        let enabled = match policy {
            AutofillPermissionPolicy::Default => {
                self.parent().is_none()
                    || self
                        .closest_same_origin_ancestor()
                        .is_some_and(|ancestor| ancestor.policy_enabled)
            }
            AutofillPermissionPolicy::Enabled => {
                assert!(
                    self.parent().is_none_or(|parent| parent.policy_enabled),
                    "A parent frame can enable the policy-controlled feature \"autofill\" \
                     in a subframe only if \"autofill\" is enabled in that parent frame"
                );
                true
            }
            AutofillPermissionPolicy::Disabled => false,
        };
        self.policy_enabled = enabled;
    }
}

impl Drop for FakeDriver {
    /// The C++ `TestAutofillDriverFactory::DeleteAll()` moves each driver to
    /// `kPendingDeletion` before it is destroyed. The lifecycle checks this.
    fn drop(&mut self) {
        if self.lifecycle.state() != LifecycleState::kPendingDeletion {
            self.lifecycle.set_state(
                LifecycleState::kPendingDeletion,
                &AutofillDriverFactoryPassKey,
            );
        }
    }
}

fn unused(what: &str) -> ! {
    unreachable!("{what} is not used by the tests of this crate")
}

impl AutofillDriver for FakeDriver {
    type Client = ();
    type Manager = ();
    type FormStructure = ();

    fn lifecycle(&self) -> &AutofillDriverLifecycle {
        &self.lifecycle
    }

    fn lifecycle_mut(&mut self) -> &mut AutofillDriverLifecycle {
        &mut self.lifecycle
    }

    fn get_frame_token(&self) -> LocalFrameToken {
        self.frame
    }

    fn resolve(&self, query: FrameToken) -> Option<LocalFrameToken> {
        match query {
            FrameToken::Local(frame) => Some(frame),
            FrameToken::Remote(_) => None,
        }
    }

    fn get_parent(&mut self) -> Option<&mut Self> {
        self.parent.as_deref_mut()
    }

    fn is_main(&self) -> bool {
        self.parent.is_none()
    }

    fn is_active(&self) -> bool {
        self.lifecycle.state() == LifecycleState::kActive
    }

    fn is_embedded(&self) -> bool {
        self.parent.is_some()
    }

    fn get_autofill_client(&mut self) -> &mut Self::Client {
        unused("get_autofill_client")
    }

    fn get_autofill_manager(&mut self) -> &mut Self::Manager {
        unused("get_autofill_manager")
    }

    fn get_page_ukm_source_id(&self) -> SourceId {
        unused("get_page_ukm_source_id")
    }

    fn is_policy_controlled_feature_autofill_enabled(&self) -> bool {
        self.policy_enabled
    }

    fn is_policy_controlled_feature_manual_text_enabled(&self) -> bool {
        unused("is_policy_controlled_feature_manual_text_enabled")
    }

    fn get_isolation_info(&mut self) -> Option<IsolationInfo> {
        unused("get_isolation_info")
    }

    fn can_show_autofill_ui(&self) -> bool {
        unused("can_show_autofill_ui")
    }

    fn trigger_form_extraction_in_driver_frame(
        &mut self,
        _pass_key: &AutofillDriverRouterAndFormForestPassKey,
        _force: bool,
    ) {
        self.triggers.borrow_mut().push(self.frame);
    }

    fn trigger_form_extraction_in_all_frames(
        &mut self,
        _force: bool,
        _form_extraction_finished_callback: Box<dyn FnOnce(bool)>,
    ) {
        unused("trigger_form_extraction_in_all_frames")
    }

    fn extract_form_with_field(
        &mut self,
        _field_id: components_autofill_s3::unique_ids::FieldGlobalId,
        _response_handler: components_autofill_s9::autofill_driver::BrowserFormHandler,
    ) {
        unused("extract_form_with_field")
    }

    fn apply_form_action(
        &mut self,
        _action_type: chromium_mojom::components::autofill::core::common::mojom::autofill_types::FormActionType,
        _action_persistence: chromium_mojom::components::autofill::core::common::mojom::autofill_types::ActionPersistence,
        _fields: &[FormFieldData],
        _fill_id: &chromium_mojom::components::autofill::core::common::mojom::autofill_types::FillId,
        _supports_refill: bool,
        _triggered_origin: &Origin,
        _field_type_map: &std::collections::HashMap<
            components_autofill_s3::unique_ids::FieldGlobalId,
            FieldType,
        >,
    ) -> std::collections::BTreeSet<components_autofill_s3::unique_ids::FieldGlobalId> {
        unused("apply_form_action")
    }

    fn apply_field_action(
        &mut self,
        _action_type: chromium_mojom::components::autofill::core::common::mojom::autofill_types::FieldActionType,
        _action_persistence: chromium_mojom::components::autofill::core::common::mojom::autofill_types::ActionPersistence,
        _field_id: &components_autofill_s3::unique_ids::FieldGlobalId,
        _value: &[u16],
    ) {
        unused("apply_field_action")
    }

    fn send_type_predictions_to_renderer(&mut self, _forms: &Self::FormStructure) {
        unused("send_type_predictions_to_renderer")
    }

    fn expose_dom_node_ids_in_all_frames(&mut self) {
        unused("expose_dom_node_ids_in_all_frames")
    }

    fn renderer_should_accept_data_list_suggestion(
        &mut self,
        _field_id: &components_autofill_s3::unique_ids::FieldGlobalId,
        _value: &[u16],
    ) {
        unused("renderer_should_accept_data_list_suggestion")
    }

    fn renderer_should_clear_previewed_form(&mut self) {
        unused("renderer_should_clear_previewed_form")
    }

    fn renderer_should_trigger_suggestions(
        &mut self,
        _field_id: &components_autofill_s3::unique_ids::FieldGlobalId,
        _trigger_source: chromium_mojom::components::autofill::core::common::mojom::autofill_types::AutofillSuggestionTriggerSource,
    ) {
        unused("renderer_should_trigger_suggestions")
    }

    fn renderer_should_set_suggestion_availability(
        &mut self,
        _field_id: &components_autofill_s3::unique_ids::FieldGlobalId,
        _suggestion_availability: chromium_mojom::components::autofill::core::common::mojom::autofill_types::AutofillSuggestionAvailability,
    ) {
        unused("renderer_should_set_suggestion_availability")
    }

    fn observe_field_visibility(
        &mut self,
        _field_id: &components_autofill_s3::unique_ids::FieldGlobalId,
        _observer: Box<dyn chromium_mojom::components::autofill::core::common::mojom::autofill_types::AutofillVisibilityObserver>,
    ) {
        unused("observe_field_visibility")
    }

    fn get_four_digit_combinations_from_dom(
        &mut self,
        _potential_matches: components_autofill_s9::autofill_driver::PotentialMatchesCallback,
    ) {
        unused("get_four_digit_combinations_from_dom")
    }

    fn extract_labeled_text_node_value(
        &mut self,
        _value_regex: &[u16],
        _label_regex: &[u16],
        _number_of_ancestor_levels_to_search: u32,
        _response_callback: components_autofill_s9::autofill_driver::LabeledTextCallback,
    ) {
        unused("extract_labeled_text_node_value")
    }

    fn get_email_verification_params(
        &mut self,
        _email_field_id: components_autofill_s3::unique_ids::FieldGlobalId,
        _callback: components_autofill_s9::autofill_driver::EmailVerificationParamsCallback,
    ) {
        unused("get_email_verification_params")
    }

    fn send_email_verification_token(
        &mut self,
        _email_field_id: components_autofill_s3::unique_ids::FieldGlobalId,
        _email: &[u8],
        _token: &[u8],
    ) {
        unused("send_email_verification_token")
    }

    fn scroll_field_into_view(
        &mut self,
        _field_id: components_autofill_s3::unique_ids::FieldGlobalId,
    ) {
        unused("scroll_field_into_view")
    }

    fn load_custom_form_control_script(
        &mut self,
        _script: &[u8],
        _callback: Box<
            dyn FnOnce(chromium_mojom::components::autofill::core::common::mojom::autofill_types::CustomFormControlOperationResult),
        >,
    ) {
        unused("load_custom_form_control_script")
    }

    fn is_safe_to_fill(
        &self,
        _field: &FormFieldData,
        _filled_type: FieldType,
        _main_origin: &Origin,
        _trigger_origin: &Origin,
    ) -> bool {
        unused("is_safe_to_fill")
    }
}

/// The drivers of a test, by frame. It implements the `DriverSet` that the form
/// forest and the router take.
#[derive(Default)]
pub struct FakeDrivers {
    drivers: BTreeMap<LocalFrameToken, FakeDriver>,
    triggers: Rc<RefCell<Vec<LocalFrameToken>>>,
}

impl FakeDrivers {
    pub fn new() -> Self {
        Self::default()
    }

    /// `FakeAutofillDriver::CreateChildFrame()`: creates and activates a driver
    /// whose parent is `parent`, if any, and returns its frame.
    pub fn create_child_frame(
        &mut self,
        origin: Origin,
        parent: Option<LocalFrameToken>,
        policy: AutofillPermissionPolicy,
    ) -> LocalFrameToken {
        let frame = make_local_frame_token();
        let parent_copy = parent.and_then(|parent| {
            self.drivers
                .get(&parent)
                .map(|driver| Box::new(driver.copy_for_parent()))
        });
        let mut driver = FakeDriver::new(frame, origin, parent_copy, self.triggers.clone());
        driver.set_autofill_permission_policy(policy);
        self.drivers.insert(frame, driver);
        frame
    }

    /// The driver of `frame`, which the test is sure to have created.
    pub fn get(&self, frame: LocalFrameToken) -> &FakeDriver {
        self.drivers
            .get(&frame)
            .unwrap_or_else(|| unreachable!("the test created the driver of this frame"))
    }

    /// The driver of `frame` for changes, which the test is sure to have created.
    pub fn get_mut(&mut self, frame: LocalFrameToken) -> &mut FakeDriver {
        self.drivers
            .get_mut(&frame)
            .unwrap_or_else(|| unreachable!("the test created the driver of this frame"))
    }

    /// Returns and clears the frames of the form extraction triggers since the
    /// last call. This is how the tests check `EXPECT_CALL(...).Times(n)`.
    pub fn take_triggers(&self) -> Vec<LocalFrameToken> {
        std::mem::take(&mut *self.triggers.borrow_mut())
    }
}

impl DriverSet for FakeDrivers {
    type Driver = FakeDriver;

    fn driver(&self, frame: LocalFrameToken) -> Option<&FakeDriver> {
        self.drivers.get(&frame)
    }

    fn driver_mut(&mut self, frame: LocalFrameToken) -> Option<&mut FakeDriver> {
        self.drivers.get_mut(&frame)
    }
}
