// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `autofill_driver_router.rs`, after
//! `autofill_driver_router_unittest.cc`.

use chromium_base::metrics::Histograms;
use components_autofill_s10::form_data_predictions::FormDataPredictions;
use components_autofill_s10::form_field_data_predictions::FormFieldDataPredictions;
use components_autofill_s3::unique_ids::LocalFrameToken;
use components_autofill_s4::field_types::FieldType;
use components_autofill_s8::form_data::FormData;
use components_autofill_s8::form_field_data::FormFieldData;
use url_s3::origin::Origin;

use components_autofill_s9::autofill_driver::AutofillDriver;

use super::AutofillDriverRouter;
use crate::test_support::{
    make_field_renderer_id, make_form_renderer_id, origin, AutofillPermissionPolicy, FakeDrivers,
};

const MAIN_URL: &str = "https://main.frame.com/";
const CROSS_ORIGIN_URL_A: &str = "https://cross-a.frame.com/";
const CROSS_ORIGIN_URL_B: &str = "https://cross-b.frame.com/";
const CROSS_ORIGIN_URL_C: &str = "https://cross-c.frame.com/";

use AutofillPermissionPolicy::{Default as PolicyDefault, Disabled, Enabled};

/// The fixture of `AutofillDriverRouterTest`: the drivers of the test and the
/// router that is tested.
struct RouterFixture {
    drivers: FakeDrivers,
    router: AutofillDriverRouter,
}

impl RouterFixture {
    fn new() -> Self {
        Self {
            drivers: FakeDrivers::new(),
            router: AutofillDriverRouter::new(Histograms::default()),
        }
    }

    /// `CreateDriver(origin, parent, policy)`.
    fn create_driver(
        &mut self,
        url: &str,
        parent: Option<LocalFrameToken>,
        policy: AutofillPermissionPolicy,
    ) -> LocalFrameToken {
        self.drivers.create_child_frame(origin(url), parent, policy)
    }

    /// `RegisterDriver(driver)`: tells the router about one form of the frame.
    fn register_driver(&mut self, frame: LocalFrameToken) {
        let driver_origin = self.drivers.get(frame).origin().clone();
        let mut form = FormData::new();
        form.set_host_frame(frame);
        form.set_renderer_id(make_form_renderer_id());
        form.set_url(url_parse_s1::gurl(&driver_origin.to_string()));
        let mut field = FormFieldData::new();
        field.set_host_frame(form.host_frame());
        field.set_host_form_id(form.renderer_id());
        field.set_origin(driver_origin);
        form.set_fields(vec![field]);
        self.router
            .forms_seen(&mut self.drivers, |_, _, _| {}, frame, vec![form], vec![]);
    }

    /// `CreateField(driver)`: a field of the frame of `frame`.
    fn create_field(&self, frame: LocalFrameToken) -> FormFieldData {
        let mut field = FormFieldData::new();
        field.set_host_frame(frame);
        field.set_origin(self.drivers.get(frame).origin().clone());
        field
    }

    fn is_policy_enabled(&self, frame: LocalFrameToken) -> bool {
        self.drivers
            .get(frame)
            .is_policy_controlled_feature_autofill_enabled()
    }

    fn is_safe_to_fill(
        &self,
        field: &FormFieldData,
        filled_type: FieldType,
        main_origin: &Origin,
        trigger_origin: &Origin,
    ) -> bool {
        self.router.is_safe_to_fill(
            &self.drivers,
            field,
            filled_type,
            main_origin,
            trigger_origin,
        )
    }
}

/// Same-origin fields are always safe to fill, regardless of sensitivity and
/// policy. This corresponds to Clause (1): "The field's origin is the
/// triggered origin."
#[test]
fn is_safe_to_fill_same_origin() {
    let mut fx = RouterFixture::new();
    let main_driver = fx.create_driver(MAIN_URL, None, PolicyDefault);
    let child_disabled = fx.create_driver(CROSS_ORIGIN_URL_A, Some(main_driver), PolicyDefault);
    let child_enabled = fx.create_driver(CROSS_ORIGIN_URL_B, Some(main_driver), Enabled);
    fx.register_driver(main_driver);
    fx.register_driver(child_disabled);
    fx.register_driver(child_enabled);

    let field_disabled = fx.create_field(child_disabled);
    let field_enabled = fx.create_field(child_enabled);

    // Case 1: Trigger is in an iframe with the "autofill" policy disabled.
    {
        let trigger_origin = origin(CROSS_ORIGIN_URL_A);
        let main_origin = origin(MAIN_URL);
        assert_eq!(*field_disabled.origin(), trigger_origin);
        assert!(!fx.is_policy_enabled(child_disabled));
        assert!(fx.is_safe_to_fill(
            &field_disabled,
            FieldType::CREDIT_CARD_NUMBER,
            &main_origin,
            &trigger_origin
        ));
        assert!(fx.is_safe_to_fill(
            &field_disabled,
            FieldType::CREDIT_CARD_NAME_FIRST,
            &main_origin,
            &trigger_origin
        ));
    }
    // Case 2: Trigger is in an iframe with the "autofill" policy enabled.
    {
        let trigger_origin = origin(CROSS_ORIGIN_URL_B);
        let main_origin = origin(MAIN_URL);
        assert_eq!(*field_enabled.origin(), trigger_origin);
        assert!(fx.is_policy_enabled(child_enabled));
        assert!(fx.is_safe_to_fill(
            &field_enabled,
            FieldType::CREDIT_CARD_NUMBER,
            &main_origin,
            &trigger_origin
        ));
        assert!(fx.is_safe_to_fill(
            &field_enabled,
            FieldType::CREDIT_CARD_NAME_FIRST,
            &main_origin,
            &trigger_origin
        ));
    }
}

/// Main-origin fields are safe to fill across origins from a child frame only if
/// they are non-sensitive and the field's frame has the "autofill" policy
/// enabled. This corresponds to Clause (2).
#[test]
fn is_safe_to_fill_main_origin_non_sensitive() {
    let mut fx = RouterFixture::new();
    let main_driver = fx.create_driver(MAIN_URL, None, PolicyDefault);
    let child_same_origin = fx.create_driver(MAIN_URL, Some(main_driver), PolicyDefault);
    let child_cross_origin_disabled =
        fx.create_driver(CROSS_ORIGIN_URL_C, Some(main_driver), PolicyDefault);
    let child_cross_origin_enabled =
        fx.create_driver(CROSS_ORIGIN_URL_B, Some(main_driver), Enabled);
    fx.register_driver(main_driver);
    fx.register_driver(child_same_origin);
    fx.register_driver(child_cross_origin_disabled);
    fx.register_driver(child_cross_origin_enabled);

    let trigger_origin = origin(CROSS_ORIGIN_URL_A);
    let main_origin = origin(MAIN_URL);
    let field_main = fx.create_field(main_driver);
    let field_same_origin = fx.create_field(child_same_origin);
    let field_cross_disabled = fx.create_field(child_cross_origin_disabled);
    let field_cross_enabled = fx.create_field(child_cross_origin_enabled);

    // Assert preconditions.
    assert_eq!(*field_main.origin(), main_origin);
    assert_eq!(*field_same_origin.origin(), main_origin);
    assert_ne!(*field_cross_disabled.origin(), main_origin);
    assert_ne!(*field_cross_disabled.origin(), trigger_origin);
    assert_ne!(*field_cross_enabled.origin(), main_origin);
    assert_ne!(*field_cross_enabled.origin(), trigger_origin);
    assert!(fx.is_policy_enabled(main_driver));
    assert!(fx.is_policy_enabled(child_same_origin));
    assert!(!fx.is_policy_enabled(child_cross_origin_disabled));
    assert!(fx.is_policy_enabled(child_cross_origin_enabled));

    // 1. Main-origin fields (including same-origin child frames) are safe to fill
    // from a child frame only if they are non-sensitive and the frame has
    // autofill policy enabled.
    assert!(!fx.is_safe_to_fill(
        &field_main,
        FieldType::CREDIT_CARD_NUMBER,
        &main_origin,
        &trigger_origin
    ));
    assert!(fx.is_safe_to_fill(
        &field_main,
        FieldType::CREDIT_CARD_NAME_FIRST,
        &main_origin,
        &trigger_origin
    ));
    assert!(!fx.is_safe_to_fill(
        &field_same_origin,
        FieldType::CREDIT_CARD_NUMBER,
        &main_origin,
        &trigger_origin
    ));
    assert!(fx.is_safe_to_fill(
        &field_same_origin,
        FieldType::CREDIT_CARD_NAME_FIRST,
        &main_origin,
        &trigger_origin
    ));

    // 2. Cross-origin fields that are not the trigger origin are not safe to
    // fill, even if they are non-sensitive or have policy enabled (since trigger
    // is not main).
    assert!(!fx.is_safe_to_fill(
        &field_cross_disabled,
        FieldType::CREDIT_CARD_NUMBER,
        &main_origin,
        &trigger_origin
    ));
    assert!(!fx.is_safe_to_fill(
        &field_cross_disabled,
        FieldType::CREDIT_CARD_NAME_FIRST,
        &main_origin,
        &trigger_origin
    ));
    assert!(!fx.is_safe_to_fill(
        &field_cross_enabled,
        FieldType::CREDIT_CARD_NUMBER,
        &main_origin,
        &trigger_origin
    ));
    assert!(!fx.is_safe_to_fill(
        &field_cross_enabled,
        FieldType::CREDIT_CARD_NAME_FIRST,
        &main_origin,
        &trigger_origin
    ));
}

/// Main-origin fields are not safe to fill across origins if the "autofill"
/// policy is disabled on the target frame, even for non-sensitive types. This
/// is a subcase of Clause (2).
#[test]
fn is_safe_to_fill_main_origin_non_sensitive_policy_disabled() {
    let mut fx = RouterFixture::new();
    let main_driver = fx.create_driver(MAIN_URL, None, Disabled);
    let child_same_origin = fx.create_driver(MAIN_URL, Some(main_driver), PolicyDefault);
    fx.register_driver(main_driver);
    fx.register_driver(child_same_origin);

    let trigger_origin = origin(CROSS_ORIGIN_URL_A);
    let main_origin = origin(MAIN_URL);
    let field_main = fx.create_field(main_driver);
    let field_same_origin = fx.create_field(child_same_origin);

    // Assert preconditions.
    assert_eq!(*field_main.origin(), main_origin);
    assert_eq!(*field_same_origin.origin(), main_origin);
    assert!(!fx.is_policy_enabled(main_driver));
    assert!(!fx.is_policy_enabled(child_same_origin));

    // If the policy is disabled, main-origin fields are not safe to fill even for
    // non-sensitive types.
    assert!(!fx.is_safe_to_fill(
        &field_main,
        FieldType::CREDIT_CARD_NAME_FIRST,
        &main_origin,
        &trigger_origin
    ));
    assert!(!fx.is_safe_to_fill(
        &field_same_origin,
        FieldType::CREDIT_CARD_NAME_FIRST,
        &main_origin,
        &trigger_origin
    ));
}

/// If triggered from the main origin, subframes with the "autofill" policy
/// enabled are safe to fill (both sensitive and non-sensitive). This corresponds
/// to Clause (3): "The triggered origin is the main origin and the policy-controlled
/// feature "autofill" is enabled in the field's frame."
#[test]
fn is_safe_to_fill_triggered_from_main_origin() {
    let mut fx = RouterFixture::new();
    let main_driver = fx.create_driver(MAIN_URL, None, PolicyDefault);
    let allowed_driver = fx.create_driver(CROSS_ORIGIN_URL_A, Some(main_driver), Enabled);
    let disallowed_driver = fx.create_driver(CROSS_ORIGIN_URL_B, Some(main_driver), PolicyDefault);
    fx.register_driver(main_driver);
    fx.register_driver(allowed_driver);
    fx.register_driver(disallowed_driver);

    let trigger_origin = origin(MAIN_URL);
    let main_origin = origin(MAIN_URL);
    let field_allowed = fx.create_field(allowed_driver);
    let field_disallowed = fx.create_field(disallowed_driver);

    // Assert preconditions.
    assert_eq!(trigger_origin, main_origin);
    assert_ne!(*field_allowed.origin(), trigger_origin);
    assert!(fx.is_policy_enabled(allowed_driver));
    assert_ne!(*field_disallowed.origin(), trigger_origin);
    assert!(!fx.is_policy_enabled(disallowed_driver));

    // If triggered from the main origin, subframes with the "autofill" policy
    // enabled are safe to fill (both sensitive and non-sensitive).
    assert!(fx.is_safe_to_fill(
        &field_allowed,
        FieldType::CREDIT_CARD_NUMBER,
        &main_origin,
        &trigger_origin
    ));
    assert!(fx.is_safe_to_fill(
        &field_allowed,
        FieldType::CREDIT_CARD_NAME_FIRST,
        &main_origin,
        &trigger_origin
    ));

    // Subframes with policy disabled are not safe to fill.
    assert!(!fx.is_safe_to_fill(
        &field_disallowed,
        FieldType::CREDIT_CARD_NUMBER,
        &main_origin,
        &trigger_origin
    ));
    assert!(!fx.is_safe_to_fill(
        &field_disallowed,
        FieldType::CREDIT_CARD_NAME_FIRST,
        &main_origin,
        &trigger_origin
    ));
}

/// A field that the browser form lists twice gets the first of its two
/// predictions, as in the C++ `std::map::emplace`.
#[test]
fn send_type_predictions_keeps_first_prediction_of_duplicate_field() {
    let mut fx = RouterFixture::new();
    let main_driver = fx.create_driver(MAIN_URL, None, PolicyDefault);
    let mut form = FormData::new();
    form.set_host_frame(main_driver);
    form.set_renderer_id(make_form_renderer_id());
    form.set_url(url_parse_s1::gurl(&origin(MAIN_URL).to_string()));
    let mut field = FormFieldData::new();
    field.set_host_frame(main_driver);
    field.set_host_form_id(form.renderer_id());
    field.set_renderer_id(make_field_renderer_id());
    field.set_origin(origin(MAIN_URL));
    form.set_fields(vec![field.clone(), field]);
    fx.router.forms_seen(
        &mut fx.drivers,
        |_, _, _| {},
        main_driver,
        vec![form.clone()],
        vec![],
    );

    let first = FormFieldDataPredictions {
        heuristic_type: "first".to_string(),
        ..Default::default()
    };
    let second = FormFieldDataPredictions {
        heuristic_type: "second".to_string(),
        ..Default::default()
    };
    let browser_fdp = FormDataPredictions {
        data: form,
        signature: "signature".to_string(),
        alternative_signature: String::new(),
        structural_form_signature: String::new(),
        fields: vec![first, second],
    };
    let mut received: Vec<String> = Vec::new();
    fx.router.send_type_predictions_to_renderer(
        &mut fx.drivers,
        |_, fdps| {
            for fdp in fdps {
                received.extend(fdp.fields.iter().map(|f| f.heuristic_type.clone()));
            }
        },
        &browser_fdp,
    );
    assert_eq!(received.first().map(String::as_str), Some("first"));
}
