// Copyright 2021 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/core/browser/foundations/autofill_driver_router.{h,cc}`.
//!
//! [`AutofillDriverRouter`] routes the messages of the renderers to the browser
//! side of the right frame. It keeps a [`FormForest`] of the forms of all
//! frames, so that a frame-transcending form is handled in the frame of its
//! root form.
//!
//! The C++ router stores raw `AutofillDriver*` pointers and calls them with
//! `RoutedCallback`s. The port has no drivers of its own. Each routed method
//! takes a [`DriverSet`] that holds the drivers, and the `AutofillDriver&
//! source` of C++ becomes the [`LocalFrameToken`] of the source frame, which
//! is looked up in the set. The C++ `OnceCallback`s that a renderer answer
//! runs later take the router and the set as arguments, because they cannot
//! hold them.
//!
//! The C++ `base::BindOnce` handler of `ExtractFormWithField` is a
//! [`RendererFormHandler`]. The browser form handler receives the
//! [`LocalFrameToken`] of the driver that handles the form, where the C++
//! passes the `AutofillDriver*`. An empty token stands for a null driver.

use std::cell::Cell;
use std::collections::{BTreeMap, BTreeSet, HashMap};

use chromium_base::metrics::Histograms;
use chromium_base::time::TimeTicks;
use chromium_mojom::components::autofill::core::common::mojom::autofill_types::{
    ActionPersistence, AutofillSuggestionAvailability, AutofillSuggestionTriggerSource,
    FieldActionType, FillId, FormActionType, SubmissionSource,
};
use components_autofill_s10::form_data_predictions::FormDataPredictions;
use components_autofill_s10::form_field_data_predictions::FormFieldDataPredictions;
use components_autofill_s12::password_form_fill_data::PasswordSuggestionRequest;
use components_autofill_s3::unique_ids::{
    FieldGlobalId, FieldRendererId, FormGlobalId, LocalFrameToken,
};
use components_autofill_s4::field_types::FieldType;
use components_autofill_s8::form_data::FormData;
use components_autofill_s8::form_field_data::{
    FillData, FormFieldData, JavaScriptFieldModification,
};
use components_autofill_s9::autofill_driver::{
    AutofillDriver, AutofillDriverRouterAndFormForestPassKey, BrowserFormHandler,
    EmailVerificationParamsCallback,
};
use ui_gfx_s2::geometry::rect::Rect;
use url_s3::origin::Origin;

use crate::form_forest::{DriverSet, FormForest};

/// `AutofillDriverRouter::RendererFormHandler`: the callback that receives the
/// form that a renderer extracts. The router and the drivers are passed to it,
/// because the handler runs later and cannot hold them.
pub type RendererFormHandler<S> =
    Box<dyn FnOnce(&mut AutofillDriverRouter, &mut S, Option<FormData>)>;

/// Whether a field type is one of the credit card types that are not safe to
/// fill from another origin.
fn is_sensitive_field_type(filled_type: FieldType) -> bool {
    !matches!(
        filled_type,
        FieldType::CREDIT_CARD_TYPE
            | FieldType::CREDIT_CARD_NAME_FULL
            | FieldType::CREDIT_CARD_NAME_FIRST
            | FieldType::CREDIT_CARD_NAME_LAST
            | FieldType::CREDIT_CARD_EXP_MONTH
            | FieldType::CREDIT_CARD_EXP_2_DIGIT_YEAR
            | FieldType::CREDIT_CARD_EXP_4_DIGIT_YEAR
            | FieldType::CREDIT_CARD_EXP_DATE_2_DIGIT_YEAR
            | FieldType::CREDIT_CARD_EXP_DATE_4_DIGIT_YEAR
    )
}

/// `AutofillDriverRouter`.
#[derive(Debug)]
pub struct AutofillDriverRouter {
    form_forest: FormForest,
    /// The frame of the last form field that was focused.
    focused_frame: LocalFrameToken,
    /// Whether the focus-no-longer-on-form callbacks have fired since the last
    /// focus on a form field.
    focus_no_longer_on_form_has_fired: bool,
    /// The largest number of frames that the form forest had (`mutable` in C++).
    max_frame_datas: Cell<usize>,
    histograms: Histograms,
}

impl Default for AutofillDriverRouter {
    fn default() -> Self {
        Self::new(Histograms::default())
    }
}

impl Drop for AutofillDriverRouter {
    /// `~AutofillDriverRouter()`: records the largest number of frames.
    fn drop(&mut self) {
        let max = u64::try_from(self.max_frame_datas.get()).unwrap_or(u64::MAX);
        self.histograms.record(
            "Autofill.NumberOfFramesPerFormForest",
            i64::try_from(max).unwrap_or(i64::MAX),
        );
    }
}

impl AutofillDriverRouter {
    /// `AutofillDriverRouter()`. The histograms record the number of frames.
    pub fn new(histograms: Histograms) -> Self {
        Self {
            form_forest: FormForest::new(histograms.clone()),
            focused_frame: LocalFrameToken::default(),
            focus_no_longer_on_form_has_fired: true,
            max_frame_datas: Cell::new(0),
            histograms,
        }
    }

    /// `DriverOfFrame(frame)`: the driver of `frame`, if the form forest knows
    /// one. Records the number of frames of the forest.
    fn driver_of_frame<'a, S: DriverSet + ?Sized>(
        &self,
        drivers: &'a mut S,
        frame: LocalFrameToken,
    ) -> Option<&'a mut S::Driver> {
        let frames = self.form_forest.frame_datas();
        self.max_frame_datas
            .set(self.max_frame_datas.get().max(frames.len()));
        match frames.get(&frame) {
            Some(frame_data) if frame_data.has_driver => drivers.driver_mut(frame),
            _ => None,
        }
    }

    /// `DriverOfFrame(frame)` for reading only. It also records the number of
    /// frames, as the C++ `const` function does.
    fn driver_of_frame_shared<'a, S: DriverSet + ?Sized>(
        &self,
        drivers: &'a S,
        frame: LocalFrameToken,
    ) -> Option<&'a S::Driver> {
        let frames = self.form_forest.frame_datas();
        self.max_frame_datas
            .set(self.max_frame_datas.get().max(frames.len()));
        match self.form_forest.frame_datas().get(&frame) {
            Some(frame_data) if frame_data.has_driver => drivers.driver(frame),
            _ => None,
        }
    }

    /// `ForEachFrame(form_forest, fun)`: calls `fun` on the driver of each frame
    /// of the forest that has a driver, in the order of the frame tokens.
    fn for_each_frame<S: DriverSet + ?Sized>(
        &self,
        drivers: &mut S,
        mut fun: impl FnMut(&mut S::Driver),
    ) {
        for frame_data in self.form_forest.frame_datas().values() {
            if frame_data.has_driver {
                if let Some(driver) = drivers.driver_mut(frame_data.frame_token) {
                    fun(driver);
                }
            }
        }
    }

    /// `TriggerFormExtractionExcept(exception)`: triggers the form extraction in
    /// all active frames of the forest, except in `exception`, and in the parent
    /// frames of the frames. The walk up the parents stops at a frame that was
    /// already triggered.
    fn trigger_form_extraction_except<S: DriverSet + ?Sized>(
        &self,
        drivers: &mut S,
        exception: LocalFrameToken,
    ) {
        let mut already_triggered: BTreeSet<LocalFrameToken> = BTreeSet::new();
        let frames: Vec<LocalFrameToken> = self
            .form_forest
            .frame_datas()
            .values()
            .filter(|frame_data| frame_data.has_driver)
            .map(|frame_data| frame_data.frame_token)
            .collect();
        let pass_key = AutofillDriverRouterAndFormForestPassKey;
        for frame in frames {
            let Some(mut driver) = drivers.driver_mut(frame) else {
                continue;
            };
            loop {
                let token = driver.get_frame_token();
                let stop = if token == exception || !driver.is_active() {
                    false
                } else if !already_triggered.insert(token) {
                    true
                } else {
                    driver.trigger_form_extraction_in_driver_frame(&pass_key, false);
                    false
                };
                if stop {
                    break;
                }
                match driver.get_parent() {
                    Some(parent) => driver = parent,
                    None => break,
                }
            }
        }
    }

    /// `UnregisterDriver(driver, driver_is_dying)`: removes the forms of the
    /// frame of `driver`. The frame itself is kept unless the driver is dying.
    pub fn unregister_driver<D: AutofillDriver>(&mut self, driver: &D, driver_is_dying: bool) {
        self.form_forest
            .erase_forms_of_frame(driver.get_frame_token(), !driver_is_dying);
    }

    /// `IsSafeToFill(field, filled_type, main_origin, trigger_origin)`: whether
    /// the value of a field may be filled, by the security policy of Autofill.
    pub fn is_safe_to_fill<S: DriverSet + ?Sized>(
        &self,
        drivers: &S,
        field: &FormFieldData,
        filled_type: FieldType,
        main_origin: &Origin,
        trigger_origin: &Origin,
    ) -> bool {
        let is_sensitive = is_sensitive_field_type(filled_type);
        let is_policy_controlled_autofill_enabled = self
            .driver_of_frame_shared(drivers, field.host_frame())
            .is_some_and(|target| target.is_policy_controlled_feature_autofill_enabled());
        field.origin() == trigger_origin
            || (field.origin() == main_origin
                && !is_sensitive
                && is_policy_controlled_autofill_enabled)
            || (trigger_origin == main_origin && is_policy_controlled_autofill_enabled)
    }

    /// `FormsSeen(callback, source, renderer_forms, removed_forms)`.
    pub fn forms_seen<S, F>(
        &mut self,
        drivers: &mut S,
        mut callback: F,
        source: LocalFrameToken,
        renderer_forms: Vec<FormData>,
        removed_forms: Vec<FormGlobalId>,
    ) where
        S: DriverSet + ?Sized,
        F: FnMut(&mut S::Driver, Vec<FormData>, Vec<FormGlobalId>),
    {
        let forms_with_removed_fields = self.form_forest.erase_forms(&removed_forms);
        let renderer_form_ids: Vec<FormGlobalId> =
            renderer_forms.iter().map(FormData::global_id).collect();
        for form in renderer_forms {
            self.form_forest.update_tree_of_renderer_form(form, drivers);
        }

        let mut browser_forms: Vec<FormData> = Vec::with_capacity(renderer_form_ids.len());
        let mut browser_form_ids: BTreeSet<FormGlobalId> = BTreeSet::new();
        for renderer_form_id in renderer_form_ids {
            if let Some(browser_form) = self.form_forest.get_browser_form(renderer_form_id) {
                if browser_form_ids.insert(browser_form.global_id()) {
                    browser_forms.push(browser_form.clone());
                }
            }
        }
        for form_id in forms_with_removed_fields {
            if let Some(browser_form) = self.form_forest.get_browser_form(form_id) {
                if browser_form_ids.insert(browser_form.global_id()) {
                    browser_forms.push(browser_form.clone());
                }
            }
        }

        if let Some(first) = browser_forms.first() {
            let frame = first.host_frame();
            if let Some(target) = self.driver_of_frame(drivers, frame) {
                callback(target, browser_forms, removed_forms);
            }
        } else if !removed_forms.is_empty() {
            if let Some(source_driver) = drivers.driver_mut(source) {
                callback(source_driver, Vec::new(), removed_forms);
            }
        }
    }

    /// `FormSubmitted(callback, source, form, submission_source)`.
    pub fn form_submitted<S, F>(
        &mut self,
        drivers: &mut S,
        mut callback: F,
        form: FormData,
        submission_source: SubmissionSource,
    ) where
        S: DriverSet + ?Sized,
        F: FnMut(&mut S::Driver, &FormData, SubmissionSource),
    {
        let form_id = form.global_id();
        self.form_forest.update_tree_of_renderer_form(form, drivers);
        let Some(browser_form) = self.form_forest.get_browser_form(form_id) else {
            return;
        };
        if let Some(target) = self.driver_of_frame(drivers, browser_form.host_frame()) {
            callback(target, browser_form, submission_source);
        }
    }

    /// `CaretMovedInFormField(callback, source, form, field_id, caret_bounds)`.
    pub fn caret_moved_in_form_field<S, F>(
        &mut self,
        drivers: &mut S,
        mut callback: F,
        form: FormData,
        field_id: &FieldGlobalId,
        caret_bounds: &Rect,
    ) where
        S: DriverSet + ?Sized,
        F: FnMut(&mut S::Driver, &FormData, &FieldGlobalId, &Rect),
    {
        let form_id = form.global_id();
        self.form_forest.update_tree_of_renderer_form(form, drivers);
        let Some(browser_form) = self.form_forest.get_browser_form(form_id) else {
            return;
        };
        if !browser_form
            .fields()
            .iter()
            .any(|f| f.global_id() == *field_id)
        {
            return;
        }
        if let Some(target) = self.driver_of_frame(drivers, browser_form.host_frame()) {
            callback(target, browser_form, field_id, caret_bounds);
        }
    }

    /// `TextFieldValueChanged(callback, source, form, field_id, timestamp)`.
    pub fn text_field_value_changed<S, F>(
        &mut self,
        drivers: &mut S,
        mut callback: F,
        source: LocalFrameToken,
        form: FormData,
        field_id: &FieldGlobalId,
        timestamp: TimeTicks,
    ) where
        S: DriverSet + ?Sized,
        F: FnMut(&mut S::Driver, &FormData, &FieldGlobalId, TimeTicks),
    {
        let form_id = form.global_id();
        self.form_forest.update_tree_of_renderer_form(form, drivers);
        self.trigger_form_extraction_except(drivers, source);
        let Some(browser_form) = self.form_forest.get_browser_form(form_id) else {
            return;
        };
        if !browser_form
            .fields()
            .iter()
            .any(|f| f.global_id() == *field_id)
        {
            return;
        }
        if let Some(target) = self.driver_of_frame(drivers, browser_form.host_frame()) {
            callback(target, browser_form, field_id, timestamp);
        }
    }

    /// `SelectControlSelectionChanged(callback, source, form, field_id)`.
    pub fn select_control_selection_changed<S, F>(
        &mut self,
        drivers: &mut S,
        mut callback: F,
        source: LocalFrameToken,
        form: FormData,
        field_id: &FieldGlobalId,
    ) where
        S: DriverSet + ?Sized,
        F: FnMut(&mut S::Driver, &FormData, &FieldGlobalId),
    {
        let form_id = form.global_id();
        self.form_forest.update_tree_of_renderer_form(form, drivers);
        self.trigger_form_extraction_except(drivers, source);
        let Some(browser_form) = self.form_forest.get_browser_form(form_id) else {
            return;
        };
        if !browser_form
            .fields()
            .iter()
            .any(|f| f.global_id() == *field_id)
        {
            return;
        }
        if let Some(target) = self.driver_of_frame(drivers, browser_form.host_frame()) {
            callback(target, browser_form, field_id);
        }
    }

    /// `AskForValuesToFill(callback, source, form, field_id, caret_bounds,
    /// trigger_source, password_request)`.
    #[allow(clippy::too_many_arguments)]
    pub fn ask_for_values_to_fill<S, F>(
        &mut self,
        drivers: &mut S,
        mut callback: F,
        source: LocalFrameToken,
        form: FormData,
        field_id: &FieldGlobalId,
        caret_bounds: &Rect,
        trigger_source: AutofillSuggestionTriggerSource,
        password_request: Option<PasswordSuggestionRequest>,
    ) where
        S: DriverSet + ?Sized,
        F: FnMut(
            &mut S::Driver,
            &FormData,
            &FieldGlobalId,
            &Rect,
            AutofillSuggestionTriggerSource,
            Option<PasswordSuggestionRequest>,
        ),
    {
        let form_id = form.global_id();
        self.form_forest.update_tree_of_renderer_form(form, drivers);
        self.trigger_form_extraction_except(drivers, source);
        let Some(browser_form) = self.form_forest.get_browser_form(form_id) else {
            return;
        };
        if !browser_form
            .fields()
            .iter()
            .any(|f| f.global_id() == *field_id)
        {
            return;
        }
        if let Some(target) = self.driver_of_frame(drivers, browser_form.host_frame()) {
            callback(
                target,
                browser_form,
                field_id,
                caret_bounds,
                trigger_source,
                password_request,
            );
        }
    }

    /// `HidePopup(callback, source)`.
    pub fn hide_popup<S: DriverSet + ?Sized>(
        &self,
        drivers: &mut S,
        callback: impl FnMut(&mut S::Driver),
    ) {
        self.for_each_frame(drivers, callback);
    }

    /// `SuppressAutomaticRefills(callback, source, fill_id)`.
    pub fn suppress_automatic_refills<S: DriverSet + ?Sized>(
        &self,
        drivers: &mut S,
        mut callback: impl FnMut(&mut S::Driver, &FillId),
        fill_id: &FillId,
    ) {
        self.for_each_frame(drivers, |driver| callback(driver, fill_id));
    }

    /// `RequestRefill(callback, source, fill_id)`.
    pub fn request_refill<S: DriverSet + ?Sized>(
        &self,
        drivers: &mut S,
        mut callback: impl FnMut(&mut S::Driver, &FillId),
        fill_id: &FillId,
    ) {
        self.for_each_frame(drivers, |driver| callback(driver, fill_id));
    }

    /// `FocusOnNonFormField(callback, source)`.
    pub fn focus_on_non_form_field<S: DriverSet + ?Sized>(
        &mut self,
        drivers: &mut S,
        callback: impl FnMut(&mut S::Driver),
        source: LocalFrameToken,
    ) {
        if self.focused_frame != source {
            return;
        }
        self.focus_no_longer_on_form_has_fired = true;
        self.trigger_form_extraction_except(drivers, source);
        self.for_each_frame(drivers, callback);
    }

    /// `FocusOnFormField(callback, source, form, field_id, focus_no_longer_on_form)`.
    pub fn focus_on_form_field<S, F>(
        &mut self,
        drivers: &mut S,
        mut callback: F,
        source: LocalFrameToken,
        form: FormData,
        field_id: &FieldGlobalId,
        mut focus_no_longer_on_form: impl FnMut(&mut S::Driver),
    ) where
        S: DriverSet + ?Sized,
        F: FnMut(&mut S::Driver, &FormData, &FieldGlobalId),
    {
        let form_id = form.global_id();
        self.form_forest.update_tree_of_renderer_form(form, drivers);
        if self.focused_frame != source && !self.focus_no_longer_on_form_has_fired {
            self.for_each_frame(drivers, &mut focus_no_longer_on_form);
        }
        self.focused_frame = source;
        self.focus_no_longer_on_form_has_fired = false;
        self.trigger_form_extraction_except(drivers, source);
        let Some(browser_form) = self.form_forest.get_browser_form(form_id) else {
            return;
        };
        if !browser_form
            .fields()
            .iter()
            .any(|f| f.global_id() == *field_id)
        {
            return;
        }
        if let Some(target) = self.driver_of_frame(drivers, browser_form.host_frame()) {
            callback(target, browser_form, field_id);
        }
    }

    /// `DidAutofillForm(callback, source, form)`.
    pub fn did_autofill_form<S, F>(&mut self, drivers: &mut S, mut callback: F, form: FormData)
    where
        S: DriverSet + ?Sized,
        F: FnMut(&mut S::Driver, &FormData),
    {
        let form_id = form.global_id();
        self.form_forest.update_tree_of_renderer_form(form, drivers);
        let Some(browser_form) = self.form_forest.get_browser_form(form_id) else {
            return;
        };
        if let Some(target) = self.driver_of_frame(drivers, browser_form.host_frame()) {
            callback(target, browser_form);
        }
    }

    /// `DidEndTextFieldEditing(callback, source)`.
    pub fn did_end_text_field_editing<S: DriverSet + ?Sized>(
        &self,
        drivers: &mut S,
        source: LocalFrameToken,
        callback: impl FnMut(&mut S::Driver),
    ) {
        self.trigger_form_extraction_except(drivers, source);
        self.for_each_frame(drivers, callback);
    }

    /// `FormWithEmailVerificationTokenSubmitted(callback, source, form,
    /// email_field_id)`.
    pub fn form_with_email_verification_token_submitted<S, F>(
        &mut self,
        drivers: &mut S,
        mut callback: F,
        form: FormData,
        email_field_id: &FieldGlobalId,
    ) where
        S: DriverSet + ?Sized,
        F: FnMut(&mut S::Driver, &FormData, &FieldGlobalId),
    {
        let form_id = form.global_id();
        self.form_forest.update_tree_of_renderer_form(form, drivers);
        let Some(browser_form) = self.form_forest.get_browser_form(form_id) else {
            return;
        };
        if !browser_form
            .fields()
            .iter()
            .any(|f| f.global_id() == *email_field_id)
        {
            return;
        }
        if let Some(target) = self.driver_of_frame(drivers, browser_form.host_frame()) {
            callback(target, browser_form, email_field_id);
        }
    }

    /// `DidDetectJavaScriptAutofill(callback, source, form, trigger_field_id,
    /// field_modifications, detection_start_timestamp)`.
    pub fn did_detect_java_script_autofill<S, F>(
        &mut self,
        drivers: &mut S,
        mut callback: F,
        form: FormData,
        trigger_field_id: &FieldGlobalId,
        field_modifications: &[JavaScriptFieldModification],
        detection_start_timestamp: TimeTicks,
    ) where
        S: DriverSet + ?Sized,
        F: FnMut(
            &mut S::Driver,
            &FormData,
            &FieldGlobalId,
            &[JavaScriptFieldModification],
            TimeTicks,
        ),
    {
        let form_id = form.global_id();
        self.form_forest.update_tree_of_renderer_form(form, drivers);
        let Some(browser_form) = self.form_forest.get_browser_form(form_id) else {
            return;
        };
        if !browser_form
            .fields()
            .iter()
            .any(|f| f.global_id() == *trigger_field_id)
        {
            return;
        }
        if let Some(target) = self.driver_of_frame(drivers, browser_form.host_frame()) {
            callback(
                target,
                browser_form,
                trigger_field_id,
                field_modifications,
                detection_start_timestamp,
            );
        }
    }

    /// `SelectFieldOptionsDidChange(callback, source, form, field_id)`.
    pub fn select_field_options_did_change<S, F>(
        &mut self,
        drivers: &mut S,
        mut callback: F,
        source: LocalFrameToken,
        form: FormData,
        field_id: &FieldGlobalId,
    ) where
        S: DriverSet + ?Sized,
        F: FnMut(&mut S::Driver, &FormData, &FieldGlobalId),
    {
        let form_id = form.global_id();
        self.form_forest.update_tree_of_renderer_form(form, drivers);
        self.trigger_form_extraction_except(drivers, source);
        let Some(browser_form) = self.form_forest.get_browser_form(form_id) else {
            return;
        };
        if !browser_form
            .fields()
            .iter()
            .any(|f| f.global_id() == *field_id)
        {
            return;
        }
        if let Some(target) = self.driver_of_frame(drivers, browser_form.host_frame()) {
            callback(target, browser_form, field_id);
        }
    }

    /// `JavaScriptChangedAutofilledValue(callback, source, form, field_id,
    /// old_value)`.
    pub fn java_script_changed_autofilled_value<S, F>(
        &mut self,
        drivers: &mut S,
        mut callback: F,
        source: LocalFrameToken,
        form: FormData,
        field_id: &FieldGlobalId,
        old_value: &[u16],
    ) where
        S: DriverSet + ?Sized,
        F: FnMut(&mut S::Driver, &FormData, &FieldGlobalId, &[u16]),
    {
        let form_id = form.global_id();
        self.form_forest.update_tree_of_renderer_form(form, drivers);
        self.trigger_form_extraction_except(drivers, source);
        let Some(browser_form) = self.form_forest.get_browser_form(form_id) else {
            return;
        };
        if !browser_form
            .fields()
            .iter()
            .any(|f| f.global_id() == *field_id)
        {
            return;
        }
        if let Some(target) = self.driver_of_frame(drivers, browser_form.host_frame()) {
            callback(target, browser_form, field_id, old_value);
        }
    }

    /// `ApplyFormAction(callback, action_type, action_persistence, data,
    /// fill_id, supports_refill, main_origin, triggered_origin, field_type_map)`.
    /// Returns the fields that may be filled.
    ///
    /// A field that the field type map does not hold is skipped, so it is not
    /// among the returned fields.
    #[allow(clippy::too_many_arguments)]
    pub fn apply_form_action<S, F>(
        &self,
        drivers: &mut S,
        mut callback: F,
        action_type: FormActionType,
        action_persistence: ActionPersistence,
        data: &[FormFieldData],
        fill_id: &FillId,
        supports_refill: bool,
        main_origin: &Origin,
        triggered_origin: &Origin,
        field_type_map: &HashMap<FieldGlobalId, FieldType>,
    ) -> BTreeSet<FieldGlobalId>
    where
        S: DriverSet + ?Sized,
        F: FnMut(&mut S::Driver, FormActionType, ActionPersistence, &[FillData], &FillId, bool),
    {
        let renderer_forms = self.form_forest.get_renderer_forms_of_browser_fields(data);
        // The C++ map is keyed by the driver. A BTreeMap keyed by the frame
        // token gives the same callbacks in a fixed order.
        let mut fields_of_driver: BTreeMap<LocalFrameToken, Vec<FillData>> = BTreeMap::new();
        let mut safe_fields: BTreeSet<FieldGlobalId> = BTreeSet::new();
        for renderer_form in &renderer_forms {
            if self
                .driver_of_frame_shared(drivers, renderer_form.host_frame())
                .is_none()
            {
                continue;
            }
            for field in renderer_form.fields() {
                let is_safe = action_type == FormActionType::kUndo
                    || field_type_map
                        .get(&field.global_id())
                        .is_some_and(|field_type| {
                            self.is_safe_to_fill(
                                drivers,
                                field,
                                *field_type,
                                main_origin,
                                triggered_origin,
                            )
                        });
                if is_safe {
                    fields_of_driver
                        .entry(renderer_form.host_frame())
                        .or_default()
                        .push(FillData::from_field(field));
                    safe_fields.insert(field.global_id());
                }
            }
        }
        for (frame, fields) in &fields_of_driver {
            if fields.is_empty() {
                continue;
            }
            if let Some(target) = self.driver_of_frame(drivers, *frame) {
                callback(
                    target,
                    action_type,
                    action_persistence,
                    fields,
                    fill_id,
                    supports_refill,
                );
            }
        }
        safe_fields
    }

    /// `ApplyFieldAction(callback, action_type, action_persistence, field_id,
    /// value)`.
    pub fn apply_field_action<S, F>(
        &self,
        drivers: &mut S,
        mut callback: F,
        action_type: FieldActionType,
        action_persistence: ActionPersistence,
        field_id: &FieldGlobalId,
        value: &[u16],
    ) where
        S: DriverSet + ?Sized,
        F: FnMut(&mut S::Driver, FieldActionType, ActionPersistence, FieldRendererId, &[u16]),
    {
        if let Some(target) = self.driver_of_frame(drivers, field_id.frame_token) {
            callback(
                target,
                action_type,
                action_persistence,
                field_id.renderer_id,
                value,
            );
        }
    }

    /// `ExtractFormWithField(callback, field_id, browser_form_handler)`.
    ///
    /// The renderer form handler that `callback` receives updates the forest
    /// with the form, and then calls `browser_form_handler` with the frame token
    /// of the driver of the browser form, or an empty token if there is none.
    pub fn extract_form_with_field<S, F>(
        &mut self,
        drivers: &mut S,
        mut callback: F,
        field_id: FieldGlobalId,
        browser_form_handler: BrowserFormHandler,
    ) where
        S: DriverSet + ?Sized,
        F: FnMut(&mut S::Driver, FieldRendererId, RendererFormHandler<S>),
    {
        if self
            .driver_of_frame(drivers, field_id.frame_token)
            .is_none()
        {
            browser_form_handler(LocalFrameToken::default(), None);
            return;
        }
        let renderer_form_handler: RendererFormHandler<S> = Box::new(
            move |router: &mut AutofillDriverRouter, drivers: &mut S, form: Option<FormData>| {
                let Some(form) = form else {
                    browser_form_handler(LocalFrameToken::default(), None);
                    return;
                };
                let form_id = form.global_id();
                router
                    .form_forest
                    .update_tree_of_renderer_form(form, drivers);
                let Some(browser_form) = router.form_forest.get_browser_form(form_id) else {
                    browser_form_handler(LocalFrameToken::default(), None);
                    return;
                };
                let host_frame = browser_form.host_frame();
                let response_target =
                    if router.driver_of_frame_shared(drivers, host_frame).is_some() {
                        host_frame
                    } else {
                        LocalFrameToken::default()
                    };
                browser_form_handler(response_target, Some(browser_form));
            },
        );
        if let Some(target) = self.driver_of_frame(drivers, field_id.frame_token) {
            callback(target, field_id.renderer_id, renderer_form_handler);
        }
    }

    /// `ObserveFieldVisibility(callback, field_id, observer)`.
    pub fn observe_field_visibility<S, F, O>(
        &self,
        drivers: &mut S,
        mut callback: F,
        field_id: &FieldGlobalId,
        observer: O,
    ) where
        S: DriverSet + ?Sized,
        F: FnMut(&mut S::Driver, FieldRendererId, O),
    {
        if let Some(target) = self.driver_of_frame(drivers, field_id.frame_token) {
            callback(target, field_id.renderer_id, observer);
        }
    }

    /// `SendTypePredictionsToRenderer(callback, browser_fdp)`: splits the type
    /// predictions of a browser form into the renderer forms, and calls
    /// `callback` once per frame.
    pub fn send_type_predictions_to_renderer<S, F>(
        &self,
        drivers: &mut S,
        mut callback: F,
        browser_fdp: &FormDataPredictions,
    ) where
        S: DriverSet + ?Sized,
        F: FnMut(&mut S::Driver, &[FormDataPredictions]),
    {
        let mut renderer_fdps: BTreeMap<LocalFrameToken, Vec<FormDataPredictions>> =
            BTreeMap::new();
        let mut field_predictions: BTreeMap<FieldGlobalId, FormFieldDataPredictions> =
            BTreeMap::new();
        for (field, field_prediction) in browser_fdp.data.fields().iter().zip(&browser_fdp.fields) {
            // `emplace` keeps the first prediction of a field that is listed twice.
            field_predictions
                .entry(field.global_id())
                .or_insert_with(|| field_prediction.clone());
        }
        let renderer_forms = self
            .form_forest
            .get_renderer_forms_of_browser_fields(browser_fdp.data.fields());
        for renderer_form in renderer_forms {
            let frame = renderer_form.host_frame();
            let mut renderer_fdp = FormDataPredictions {
                data: renderer_form,
                signature: browser_fdp.signature.clone(),
                alternative_signature: browser_fdp.alternative_signature.clone(),
                structural_form_signature: browser_fdp.structural_form_signature.clone(),
                fields: Vec::new(),
            };
            for field in renderer_fdp.data.fields() {
                // The C++ operator[] inserts a default value for a missing field.
                let prediction = field_predictions
                    .get(&field.global_id())
                    .cloned()
                    .unwrap_or_default();
                renderer_fdp.fields.push(prediction);
            }
            renderer_fdps.entry(frame).or_default().push(renderer_fdp);
        }
        for (frame, renderer_fdp) in &renderer_fdps {
            if let Some(target) = self.driver_of_frame(drivers, *frame) {
                callback(target, renderer_fdp);
            }
        }
    }

    /// `ScrollFieldIntoView(callback, field_id)`.
    pub fn scroll_field_into_view<S, F>(
        &self,
        drivers: &mut S,
        mut callback: F,
        field_id: &FieldGlobalId,
    ) where
        S: DriverSet + ?Sized,
        F: FnMut(&mut S::Driver, FieldRendererId),
    {
        if let Some(target) = self.driver_of_frame(drivers, field_id.frame_token) {
            callback(target, field_id.renderer_id);
        }
    }

    /// `RendererShouldAcceptDataListSuggestion(callback, field_id, value)`.
    pub fn renderer_should_accept_data_list_suggestion<S, F>(
        &self,
        drivers: &mut S,
        mut callback: F,
        field_id: &FieldGlobalId,
        value: &[u16],
    ) where
        S: DriverSet + ?Sized,
        F: FnMut(&mut S::Driver, FieldRendererId, &[u16]),
    {
        if let Some(target) = self.driver_of_frame(drivers, field_id.frame_token) {
            callback(target, field_id.renderer_id, value);
        }
    }

    /// `RendererShouldClearPreviewedForm(callback)`.
    pub fn renderer_should_clear_previewed_form<S: DriverSet + ?Sized>(
        &self,
        drivers: &mut S,
        callback: impl FnMut(&mut S::Driver),
    ) {
        self.for_each_frame(drivers, callback);
    }

    /// `RendererShouldTriggerSuggestions(callback, field_id, trigger_source)`.
    pub fn renderer_should_trigger_suggestions<S, F>(
        &self,
        drivers: &mut S,
        mut callback: F,
        field_id: &FieldGlobalId,
        trigger_source: AutofillSuggestionTriggerSource,
    ) where
        S: DriverSet + ?Sized,
        F: FnMut(&mut S::Driver, FieldRendererId, AutofillSuggestionTriggerSource),
    {
        if let Some(target) = self.driver_of_frame(drivers, field_id.frame_token) {
            callback(target, field_id.renderer_id, trigger_source);
        }
    }

    /// `GetEmailVerificationParams(callback, field_id, browser_callback)`. If
    /// there is no driver, `browser_callback` runs with no parameters.
    pub fn get_email_verification_params<S, F>(
        &self,
        drivers: &mut S,
        mut callback: F,
        field_id: &FieldGlobalId,
        browser_callback: EmailVerificationParamsCallback,
    ) where
        S: DriverSet + ?Sized,
        F: FnMut(&mut S::Driver, FieldRendererId, EmailVerificationParamsCallback),
    {
        if let Some(target) = self.driver_of_frame(drivers, field_id.frame_token) {
            callback(target, field_id.renderer_id, browser_callback);
        } else {
            browser_callback(None);
        }
    }

    /// `SendEmailVerificationToken(callback, email_field_id, email, token)`.
    pub fn send_email_verification_token<S, F>(
        &self,
        drivers: &mut S,
        mut callback: F,
        email_field_id: &FieldGlobalId,
        email: &[u8],
        token: &[u8],
    ) where
        S: DriverSet + ?Sized,
        F: FnMut(&mut S::Driver, FieldRendererId, &[u8], &[u8]),
    {
        if let Some(target) = self.driver_of_frame(drivers, email_field_id.frame_token) {
            callback(target, email_field_id.renderer_id, email, token);
        }
    }

    /// `ExposeDomNodeIdsInAllFrames(callback)`.
    pub fn expose_dom_node_ids_in_all_frames<S: DriverSet + ?Sized>(
        &self,
        drivers: &mut S,
        callback: impl FnMut(&mut S::Driver),
    ) {
        self.for_each_frame(drivers, callback);
    }

    /// `RendererShouldSetSuggestionAvailability(callback, field_id,
    /// suggestion_availability)`.
    pub fn renderer_should_set_suggestion_availability<S, F>(
        &self,
        drivers: &mut S,
        mut callback: F,
        field_id: &FieldGlobalId,
        suggestion_availability: AutofillSuggestionAvailability,
    ) where
        S: DriverSet + ?Sized,
        F: FnMut(&mut S::Driver, FieldRendererId, AutofillSuggestionAvailability),
    {
        if let Some(target) = self.driver_of_frame(drivers, field_id.frame_token) {
            callback(target, field_id.renderer_id, suggestion_availability);
        }
    }

    /// `GetRendererForms(browser_form)`: the renderer forms that host the fields
    /// of `browser_form`.
    pub fn get_renderer_forms(&self, browser_form: &FormData) -> Vec<FormData> {
        self.form_forest
            .get_renderer_forms_of_browser_fields(browser_form.fields())
    }
}

#[cfg(test)]
#[path = "autofill_driver_router_tests.rs"]
mod tests;
