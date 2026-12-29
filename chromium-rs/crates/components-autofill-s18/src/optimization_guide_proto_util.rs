// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/core/browser/form_processing/optimization_guide_proto_util.h`
//! and `.cc`: conversion of forms and fields to the optimization guide protos.

use chromium_mojom::components::autofill::core::common::mojom::autofill_types::FormControlType;
use chromium_proto::components::optimization_guide::proto::features::common_quality_data as proto;
use components_autofill_s3::unique_ids::{FieldGlobalId, FormGlobalId};
use components_autofill_s8::form_data::FormData;
use components_autofill_s8::form_field_data::FormFieldData;
use components_autofill_s8::signatures::{
    calculate_field_signature_for_field, calculate_form_signature,
};
use crypto_obsolete_s1::primitives::ObsoletePrimitives;

/// The same proto is used to make model requests and to collect data through
/// the extension API. In the former case, only a subset of fields are
/// necessary, and the proto is only partially populated.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FormDataProtoConversionReason {
    ModelRequest = 0,
    ExtensionAPI = 1,
}

/// Converts `form_control_type` to its corresponding proto enum.
///
/// Synthetic select elements map to `FORM_CONTROL_TYPE_UNSPECIFIED`: the model
/// was never evaluated on them.
pub fn to_form_control_type_proto(form_control_type: FormControlType) -> proto::FormControlType {
    match form_control_type {
        FormControlType::kContentEditable => {
            proto::FormControlType::FORM_CONTROL_TYPE_CONTENT_EDITABLE
        }
        FormControlType::kInputEmail => proto::FormControlType::FORM_CONTROL_TYPE_INPUT_EMAIL,
        FormControlType::kInputDate => proto::FormControlType::FORM_CONTROL_TYPE_INPUT_DATE,
        FormControlType::kInputMonth => proto::FormControlType::FORM_CONTROL_TYPE_INPUT_MONTH,
        FormControlType::kInputNumber => proto::FormControlType::FORM_CONTROL_TYPE_INPUT_NUMBER,
        FormControlType::kInputPassword => proto::FormControlType::FORM_CONTROL_TYPE_INPUT_PASSWORD,
        FormControlType::kInputSearch => proto::FormControlType::FORM_CONTROL_TYPE_INPUT_SEARCH,
        FormControlType::kInputTelephone => {
            proto::FormControlType::FORM_CONTROL_TYPE_INPUT_TELEPHONE
        }
        FormControlType::kInputText => proto::FormControlType::FORM_CONTROL_TYPE_INPUT_TEXT,
        FormControlType::kInputUrl => proto::FormControlType::FORM_CONTROL_TYPE_INPUT_URL,
        FormControlType::kSelectOne => proto::FormControlType::FORM_CONTROL_TYPE_SELECT_ONE,
        FormControlType::kTextArea => proto::FormControlType::FORM_CONTROL_TYPE_TEXT_AREA,
        FormControlType::kSyntheticSelectOne => {
            proto::FormControlType::FORM_CONTROL_TYPE_UNSPECIFIED
        }
    }
}

/// `base::UTF16ToUTF8`: unpaired surrogates become U+FFFD.
fn utf16_to_utf8(text: &[u16]) -> String {
    String::from_utf16_lossy(text)
}

/// `ToGlobalIdProto`: the frame token as text, and the renderer id.
fn to_global_id_proto(frame_token: String, renderer_id: u64) -> proto::AutofillGlobalId {
    proto::AutofillGlobalId {
        frame_token: Some(frame_token),
        renderer_id: Some(renderer_id),
        unknown_fields: Vec::new(),
    }
}

fn form_global_id_proto(global_id: FormGlobalId) -> proto::AutofillGlobalId {
    to_global_id_proto(
        global_id.frame_token.to_token_string(),
        global_id.renderer_id.value(),
    )
}

fn field_global_id_proto(global_id: FieldGlobalId) -> proto::AutofillGlobalId {
    to_global_id_proto(
        global_id.frame_token.to_token_string(),
        global_id.renderer_id.value(),
    )
}

/// `PopulateExtensionAPISpecificFormLevelMetadata`.
fn populate_extension_api_specific_form_level_metadata(
    form_data: &FormData,
    form_proto: &mut proto::FormData,
) {
    form_proto.global_id = Some(form_global_id_proto(form_data.global_id()));
}

/// `PopulateExtensionAPISpecificFieldLevelMetadata`.
fn populate_extension_api_specific_field_level_metadata(
    field_data: &FormFieldData,
    field_proto: &mut proto::FormFieldData,
) {
    field_proto.global_id = Some(field_global_id_proto(field_data.global_id()));
}

/// Converts `form_data` to its corresponding form data proto, populating all
/// fields necessary for the `conversion_reason`. The signatures are computed
/// with `deps`.
pub fn to_form_data_proto(
    deps: &dyn ObsoletePrimitives,
    form_data: &FormData,
    conversion_reason: FormDataProtoConversionReason,
) -> proto::FormData {
    let mut form_data_proto = proto::FormData {
        form_signature: Some(calculate_form_signature(deps, form_data).value()),
        form_name: Some(utf16_to_utf8(form_data.name())),
        ..Default::default()
    };
    for field in form_data.fields() {
        let form_control_type = to_form_control_type_proto(field.form_control_type());
        if form_control_type == proto::FormControlType::FORM_CONTROL_TYPE_UNSPECIFIED {
            continue;
        }
        let mut field_proto = proto::FormFieldData {
            field_signature: Some(calculate_field_signature_for_field(deps, field).value()),
            // Unconditionally assign html meta data to the field.
            field_name: Some(utf16_to_utf8(field.name())),
            field_label: Some(utf16_to_utf8(field.label())),
            aria_label: Some(utf16_to_utf8(field.aria_label())),
            aria_description: Some(utf16_to_utf8(field.aria_description())),
            is_focusable: Some(field.is_focusable()),
            placeholder: Some(utf16_to_utf8(field.placeholder())),
            form_control_type: Some(form_control_type),
            form_control_ax_node_id: Some(field.form_control_ax_id()),
            ..Default::default()
        };
        for option in field.options() {
            field_proto.select_options.push(proto::SelectOption {
                value: Some(utf16_to_utf8(&option.value)),
                text: Some(utf16_to_utf8(&option.text)),
                ..Default::default()
            });
        }
        match conversion_reason {
            FormDataProtoConversionReason::ModelRequest => {}
            FormDataProtoConversionReason::ExtensionAPI => {
                populate_extension_api_specific_field_level_metadata(field, &mut field_proto);
            }
        }
        form_data_proto.fields.push(field_proto);
    }

    match conversion_reason {
        FormDataProtoConversionReason::ModelRequest => {}
        FormDataProtoConversionReason::ExtensionAPI => {
            populate_extension_api_specific_form_level_metadata(form_data, &mut form_data_proto);
        }
    }
    form_data_proto
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::token::UnguessableToken;
    use components_autofill_s3::unique_ids::{FieldRendererId, FormRendererId, LocalFrameToken};
    use components_autofill_s8::form_field_data::{SelectOption, U16String};
    use crypto_s1::primitives::{HashState, HmacState};

    /// The SHA-1 of the signatures, computed by the reference implementation
    /// of `crypto-s1`. The C++ test uses the real hashes too.
    struct ReferencePrimitives;

    struct ReferenceSha1 {
        data: Vec<u8>,
    }

    impl HashState for ReferenceSha1 {
        fn update(&mut self, data: &[u8]) {
            self.data.extend_from_slice(data);
        }
        fn finish(&mut self) -> Vec<u8> {
            crypto_s1::reference::digest(crypto_s1::reference::Alg::Sha1, &self.data)
        }
        fn digest_size(&self) -> usize {
            20
        }
        fn clone_state(&self) -> Box<dyn HashState> {
            Box::new(ReferenceSha1 {
                data: self.data.clone(),
            })
        }
    }

    impl ObsoletePrimitives for ReferencePrimitives {
        fn sha1_start(&self) -> Box<dyn HashState> {
            Box::new(ReferenceSha1 { data: Vec::new() })
        }
        fn md5_start(&self) -> Box<dyn HashState> {
            panic!("MD5 is not used by the signatures of these tests")
        }
        fn hmac_sha1_start(&self, _key: &[u8]) -> Box<dyn HmacState> {
            panic!("HMAC is not used by the signatures of these tests")
        }
    }

    fn frame_token(n: u64) -> LocalFrameToken {
        match UnguessableToken::deserialize(1, n) {
            Some(token) => LocalFrameToken::from_unguessable(token),
            None => LocalFrameToken::empty(),
        }
    }

    fn utf16(text: &str) -> U16String {
        text.encode_utf16().collect()
    }

    /// A field of the form, as the test form of `GetFormData` builds it: in the
    /// frame of the form, with a renderer id.
    fn field(renderer_id: u64) -> FormFieldData {
        let mut field = FormFieldData::default();
        field.set_host_frame(frame_token(1));
        field.set_renderer_id(FieldRendererId::new(renderer_id));
        field
    }

    fn form(fields: Vec<FormFieldData>) -> FormData {
        let mut form = FormData::new();
        form.set_host_frame(frame_token(1));
        form.set_renderer_id(FormRendererId::new(1));
        form.set_url(url_parse_s1::gurl("https://www.foo.com"));
        form.set_fields(fields);
        form
    }

    fn reasons() -> [FormDataProtoConversionReason; 2] {
        [
            FormDataProtoConversionReason::ModelRequest,
            FormDataProtoConversionReason::ExtensionAPI,
        ]
    }

    #[test]
    fn converts_form_data_proto() {
        for reason in reasons() {
            let mut first = field(1);
            first.set_is_focusable(true);
            first.set_label(utf16("label"));
            first.set_name(utf16("name"));
            first.set_value(utf16("val"));
            first.set_placeholder(utf16("placeholder"));
            first.set_aria_label(utf16("aria-label"));
            first.set_form_control_ax_id(123);

            let mut second = field(2);
            second.set_is_focusable(false);
            second.set_label(utf16("label2"));
            second.set_name(utf16("name2"));
            second.set_value(utf16("value"));
            second.set_aria_description(utf16("aria-description"));
            second.set_form_control_ax_id(124);

            let mut select = field(3);
            select.set_is_focusable(false);
            select.set_label(utf16("select"));
            select.set_form_control_type(FormControlType::kSelectOne);
            select.set_options(vec![
                SelectOption {
                    value: utf16("1"),
                    text: utf16("text1"),
                },
                SelectOption {
                    value: utf16("2"),
                    text: utf16("text2"),
                },
            ]);

            let form = form(vec![first, second, select]);
            let form_proto = to_form_data_proto(&ReferencePrimitives, &form, reason);
            assert_eq!(form_proto.fields.len(), 3);

            assert_eq!(
                form_proto.form_signature,
                Some(calculate_form_signature(&ReferencePrimitives, &form).value())
            );

            let field1 = &form_proto.fields[0];
            assert_eq!(
                field1.field_signature,
                Some(
                    calculate_field_signature_for_field(&ReferencePrimitives, &form.fields()[0])
                        .value()
                )
            );
            assert_eq!(field1.field_label(), "label");
            assert_eq!(field1.field_value(), "");
            assert_eq!(field1.field_name(), "name");
            assert!(field1.is_focusable());
            assert_eq!(field1.placeholder(), "placeholder");
            assert_eq!(field1.aria_label(), "aria-label");
            assert_eq!(field1.aria_description(), "");
            assert_eq!(field1.form_control_ax_node_id(), 123);

            let field2 = &form_proto.fields[1];
            assert_eq!(
                field2.field_signature,
                Some(
                    calculate_field_signature_for_field(&ReferencePrimitives, &form.fields()[1])
                        .value()
                )
            );
            assert_eq!(field2.field_label(), "label2");
            assert_eq!(field2.field_value(), "");
            assert_eq!(field2.field_name(), "name2");
            assert!(!field2.is_focusable());
            assert_eq!(field2.placeholder(), "");
            assert_eq!(field2.aria_label(), "");
            assert_eq!(field2.aria_description(), "aria-description");
            assert_eq!(field2.form_control_ax_node_id(), 124);

            // The options are extracted from the select element.
            let field3 = &form_proto.fields[2];
            assert_eq!(
                field3.field_signature,
                Some(
                    calculate_field_signature_for_field(&ReferencePrimitives, &form.fields()[2])
                        .value()
                )
            );
            assert_eq!(field3.field_label(), "select");
            assert!(field3.field_value().is_empty());
            assert!(field3.field_name().is_empty());
            let options: Vec<(&str, &str)> = field3
                .select_options
                .iter()
                .map(|o| (o.value(), o.text()))
                .collect();
            assert_eq!(options, vec![("1", "text1"), ("2", "text2")]);
        }
    }

    // Tests that the "ForExtensionAPI" flavor additionally populates global ids.
    #[test]
    fn extension_api_populates_global_ids() {
        let form_id = FormGlobalId {
            frame_token: frame_token(7),
            renderer_id: FormRendererId::new(8),
        };
        let field_id = FieldGlobalId {
            frame_token: frame_token(9),
            renderer_id: FieldRendererId::new(10),
        };
        let mut field = FormFieldData::default();
        field.set_host_frame(field_id.frame_token);
        field.set_renderer_id(field_id.renderer_id);
        field.set_name(utf16("name"));
        let mut form = FormData::new();
        form.set_host_frame(form_id.frame_token);
        form.set_renderer_id(form_id.renderer_id);
        form.set_fields(vec![field]);

        let form_proto = to_form_data_proto(
            &ReferencePrimitives,
            &form,
            FormDataProtoConversionReason::ExtensionAPI,
        );

        // Form-level metadata.
        let form_global_id = form_proto.global_id.as_ref().expect("form global id");
        assert_eq!(
            form_global_id.frame_token(),
            form_id.frame_token.to_token_string()
        );
        assert_eq!(form_global_id.renderer_id(), form_id.renderer_id.value());

        // Field-level metadata.
        assert_eq!(form_proto.fields.len(), 1);
        let field_proto = &form_proto.fields[0];
        let field_global_id = field_proto.global_id.as_ref().expect("field global id");
        assert_eq!(
            field_global_id.frame_token(),
            field_id.frame_token.to_token_string()
        );
        assert_eq!(field_global_id.renderer_id(), field_id.renderer_id.value());
    }

    // Tests that `to_form_data_proto()` excludes fields of type kSyntheticSelectOne.
    #[test]
    fn synthetic_select_is_excluded() {
        let mut text = field(1);
        text.set_form_control_type(FormControlType::kInputText);
        let mut select = field(2);
        select.set_form_control_type(FormControlType::kSelectOne);
        let mut synthetic = field(3);
        synthetic.set_form_control_type(FormControlType::kSyntheticSelectOne);
        let form = form(vec![text, select, synthetic]);

        let form_proto = to_form_data_proto(
            &ReferencePrimitives,
            &form,
            FormDataProtoConversionReason::ExtensionAPI,
        );

        assert_eq!(form_proto.fields.len(), 2);
        assert_eq!(
            form_proto.fields[0].form_control_type(),
            proto::FormControlType::FORM_CONTROL_TYPE_INPUT_TEXT
        );
        assert_eq!(
            form_proto.fields[1].form_control_type(),
            proto::FormControlType::FORM_CONTROL_TYPE_SELECT_ONE
        );
    }
}
