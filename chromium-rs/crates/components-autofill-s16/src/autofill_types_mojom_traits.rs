// Copyright 2016 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/core/common/mojom/autofill_types_mojom_traits.{h,cc}`:
//! the conversions between the Autofill types and their Mojo messages.
//!
//! Each C++ `StructTraits<FooDataView, Foo>` is a pair of functions here:
//! `foo_to_mojom` (the accessors of the C++ traits) and `foo_from_mojom` (the
//! C++ `Read`). A C++ `Read` that returns `false` is `None` here, and the
//! caller must not use the value. A `Read` that always succeeds returns the
//! value itself.
//!
//! The Mojo messages are the generated types of `chromium_mojom`, which own
//! their data. So the C++ `DataView` accessors become fields.
//!
//! ## Strings
//!
//! The generated Rust type of `mojo_base.mojom.String16` is `String`, which
//! cannot hold an unpaired UTF-16 surrogate. A UTF-16 value is sent as
//! `String::from_utf16_lossy`, which replaces each unpaired surrogate with
//! U+FFFD. A received `String` is always valid, and is kept exactly.
//!
//! The C++ `std::string` fields that Mojo sends as `string` are `String` here.
//! `FormFieldData::autocomplete_attribute` is `Vec<u8>` in Rust, and it is sent
//! with `String::from_utf8_lossy`.
//!
//! ## Other types
//!
//! `base::UnguessableToken` is sent as its high and low words. The empty token
//! is a zero token, which a `Read` refuses, as the C++ `Read` does.
//!
//! `GURL` is sent as its spec, as in `url/mojom/url_gurl_mojom_traits.cc`.

use chromium_base::token::UnguessableToken;
use chromium_mojom::components::autofill::core::common::mojom::autofill_types as mojom;
use chromium_mojom::mojo::public::mojom::base::unguessable_token::UnguessableToken as MojomUnguessableToken;
use chromium_mojom::ui::gfx::geometry::mojom::geometry::RectF as MojomRectF;
use chromium_mojom::url::mojom::url::Url as MojomUrl;
use components_autofill_s10::form_data_predictions::FormDataPredictions;
use components_autofill_s10::form_field_data_predictions::FormFieldDataPredictions;
use components_autofill_s12::password_form_fill_data::{
    ParsingResult, PasswordAndMetadata, PasswordFormFillData, PasswordSuggestionRequest,
    TriggeringField,
};
use components_autofill_s3::autofill_constants::{
    K_MAX_EMAIL_VERIFICATION_ACCEPTED_ALGS, K_MAX_STRING_LENGTH,
};
use components_autofill_s3::unique_ids::{
    FieldGlobalId, FieldRendererId, FillId, FormRendererId, FrameToken, GlobalId, LocalFrameToken,
    RemoteFrameToken,
};
use components_autofill_s5::email_verification_params::EmailVerificationParams;
use components_autofill_s5::password_form_generation_data::PasswordFormGenerationData;
use components_autofill_s8::autocomplete_parsing_result::AutocompleteParsingResult;
use components_autofill_s8::form_data::{FormData, FrameTokenWithPredecessor};
use components_autofill_s8::form_field_data::{FillData, FormFieldData, SelectOption};
use components_autofill_s9::password_generation_util::PasswordGenerationUIData;
use ui_gfx_s2::geometry::rect_f::RectF;
use url_parse_s1::gurl;
use url_s2::gurl::GURL;

/// `kMaxURLChars` of `url/url_constants.h`: the longest URL that the Mojo
/// traits accept.
const K_MAX_URL_CHARS: usize = 2 * 1024 * 1024;

// ---------------------------------------------------------------------------
// Shared conversions.
// ---------------------------------------------------------------------------

/// `mojo_base::mojom::UnguessableToken` of a token. The empty token is zero.
pub fn unguessable_token_to_mojom(token: Option<UnguessableToken>) -> MojomUnguessableToken {
    match token {
        Some(token) => {
            let token = token.token();
            MojomUnguessableToken {
                high: token.high,
                low: token.low,
            }
        }
        None => MojomUnguessableToken { high: 0, low: 0 },
    }
}

/// `StructTraits<UnguessableTokenDataView, base::UnguessableToken>::Read`: a
/// zero token is refused.
pub fn unguessable_token_from_mojom(data: &MojomUnguessableToken) -> Option<UnguessableToken> {
    UnguessableToken::deserialize(data.high, data.low)
}

/// Converts the UTF-16 text of a field to the `String` of the Mojo message.
/// An unpaired surrogate becomes U+FFFD (see the module documentation).
fn text_to_mojom(text: &[u16]) -> String {
    String::from_utf16_lossy(text)
}

/// Converts the text of a Mojo message to UTF-16 code units.
fn text_from_mojom(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

/// `gfx::RectF` to the Mojo struct.
fn rect_to_mojom(rect: &RectF) -> MojomRectF {
    MojomRectF {
        x: rect.x(),
        y: rect.y(),
        width: rect.width(),
        height: rect.height(),
    }
}

/// The Mojo struct to `gfx::RectF`.
fn rect_from_mojom(rect: &MojomRectF) -> RectF {
    RectF::from_xywh(rect.x, rect.y, rect.width, rect.height)
}

/// `url::mojom::Url` of a GURL: the spec, or an empty string when the URL is
/// invalid or too long (`StructTraits<url::mojom::UrlDataView, GURL>::url`).
pub fn gurl_to_mojom(url: &GURL) -> MojomUrl {
    let spec = url.spec();
    let url_string = match std::str::from_utf8(spec) {
        Ok(text) if spec.len() <= K_MAX_URL_CHARS && url.is_valid() => text.to_owned(),
        _ => String::new(),
    };
    MojomUrl { url: url_string }
}

/// `StructTraits<url::mojom::UrlDataView, GURL>::Read`. An empty string is the
/// empty GURL. Any other string must be valid and no longer than
/// `K_MAX_URL_CHARS`, or the read fails.
pub fn gurl_from_mojom(url: &MojomUrl) -> Option<GURL> {
    if url.url.len() > K_MAX_URL_CHARS {
        return None;
    }
    let parsed = gurl(&url.url);
    if !url.url.is_empty() && (!parsed.is_valid() || parsed.spec().len() > K_MAX_URL_CHARS) {
        return None;
    }
    Some(parsed)
}

// ---------------------------------------------------------------------------
// Frame tokens and renderer ids.
// ---------------------------------------------------------------------------

/// `StructTraits<FrameTokenDataView, FrameToken>`: the token and whether it is
/// local.
pub fn frame_token_to_mojom(r: &FrameToken) -> mojom::FrameToken {
    let (token, is_local) = match r {
        FrameToken::Local(token) => (token.value(), true),
        FrameToken::Remote(token) => (token.value(), false),
    };
    mojom::FrameToken {
        token: unguessable_token_to_mojom(token),
        is_local,
    }
}

/// `StructTraits<FrameTokenDataView, FrameToken>::Read`.
pub fn frame_token_from_mojom(data: &mojom::FrameToken) -> Option<FrameToken> {
    let token = unguessable_token_from_mojom(&data.token)?;
    Some(if data.is_local {
        FrameToken::Local(LocalFrameToken::from_unguessable(token))
    } else {
        FrameToken::Remote(RemoteFrameToken::from_unguessable(token))
    })
}

/// `StructTraits<FrameTokenWithPredecessorDataView, FrameTokenWithPredecessor>`.
pub fn frame_token_with_predecessor_to_mojom(
    r: &FrameTokenWithPredecessor,
) -> mojom::FrameTokenWithPredecessor {
    mojom::FrameTokenWithPredecessor {
        token: frame_token_to_mojom(&r.token),
        predecessor: r.predecessor,
    }
}

/// `StructTraits<FrameTokenWithPredecessorDataView, FrameTokenWithPredecessor>::Read`.
/// A predecessor below -1 is refused.
pub fn frame_token_with_predecessor_from_mojom(
    data: &mojom::FrameTokenWithPredecessor,
) -> Option<FrameTokenWithPredecessor> {
    let token = frame_token_from_mojom(&data.token)?;
    if data.predecessor < -1 {
        return None;
    }
    Some(FrameTokenWithPredecessor {
        token,
        predecessor: data.predecessor,
    })
}

/// `StructTraits<FormRendererIdDataView, FormRendererId>`.
pub fn form_renderer_id_to_mojom(r: &FormRendererId) -> mojom::FormRendererId {
    mojom::FormRendererId { id: r.value() }
}

/// `StructTraits<FormRendererIdDataView, FormRendererId>::Read`. Any id is valid.
pub fn form_renderer_id_from_mojom(data: &mojom::FormRendererId) -> FormRendererId {
    FormRendererId::new(data.id)
}

/// `StructTraits<FieldRendererIdDataView, FieldRendererId>`.
pub fn field_renderer_id_to_mojom(r: &FieldRendererId) -> mojom::FieldRendererId {
    mojom::FieldRendererId { id: r.value() }
}

/// `StructTraits<FieldRendererIdDataView, FieldRendererId>::Read`. Any id is valid.
pub fn field_renderer_id_from_mojom(data: &mojom::FieldRendererId) -> FieldRendererId {
    FieldRendererId::new(data.id)
}

/// `StructTraits<FillIdDataView, FillId>`.
pub fn fill_id_to_mojom(r: &FillId) -> mojom::FillId {
    mojom::FillId {
        id: unguessable_token_to_mojom(r.value()),
    }
}

/// `StructTraits<FillIdDataView, FillId>::Read`.
pub fn fill_id_from_mojom(data: &mojom::FillId) -> Option<FillId> {
    Some(FillId::from_unguessable(unguessable_token_from_mojom(
        &data.id,
    )?))
}

/// A field id of a [`GlobalId`] that the Mojo message carries only as a
/// renderer id. The frame token stays empty, as in C++.
fn global_field_id_from_renderer_id(renderer_id: FieldRendererId) -> FieldGlobalId {
    GlobalId {
        frame_token: LocalFrameToken::empty(),
        renderer_id,
    }
}

// ---------------------------------------------------------------------------
// Options, autocomplete and email verification.
// ---------------------------------------------------------------------------

/// `StructTraits<SelectOptionDataView, SelectOption>`.
pub fn select_option_to_mojom(r: &SelectOption) -> mojom::SelectOption {
    mojom::SelectOption {
        value: text_to_mojom(&r.value),
        text: text_to_mojom(&r.text),
    }
}

/// `StructTraits<SelectOptionDataView, SelectOption>::Read`.
pub fn select_option_from_mojom(data: &mojom::SelectOption) -> SelectOption {
    SelectOption {
        value: text_from_mojom(&data.value),
        text: text_from_mojom(&data.text),
    }
}

/// `StructTraits<AutocompleteParsingResultDataView, AutocompleteParsingResult>`.
pub fn autocomplete_parsing_result_to_mojom(
    r: &AutocompleteParsingResult,
) -> mojom::AutocompleteParsingResult {
    mojom::AutocompleteParsingResult {
        section: r.section.clone(),
        mode: r.mode,
        field_type: r.field_type,
        webauthn: r.webauthn,
        webidentity: r.webidentity,
        email_verification_token: r.email_verification_token,
    }
}

/// `StructTraits<AutocompleteParsingResultDataView, AutocompleteParsingResult>::Read`.
pub fn autocomplete_parsing_result_from_mojom(
    data: &mojom::AutocompleteParsingResult,
) -> AutocompleteParsingResult {
    AutocompleteParsingResult {
        section: data.section.clone(),
        mode: data.mode,
        field_type: data.field_type,
        webauthn: data.webauthn,
        webidentity: data.webidentity,
        email_verification_token: data.email_verification_token,
    }
}

/// `StructTraits<EmailVerificationParamsDataView, EmailVerificationParams>`.
pub fn email_verification_params_to_mojom(
    r: &EmailVerificationParams,
) -> mojom::EmailVerificationParams {
    mojom::EmailVerificationParams {
        nonce: r.nonce.clone(),
        accepted_algs: r.accepted_algs.clone(),
    }
}

/// `StructTraits<EmailVerificationParamsDataView, EmailVerificationParams>::Read`.
/// The nonce is at most `kMaxStringLength` bytes. There are at most
/// `kMaxEmailVerificationAcceptedAlgs` algorithms, each at most
/// `kMaxStringLength` bytes. A longer value fails the read.
pub fn email_verification_params_from_mojom(
    data: &mojom::EmailVerificationParams,
) -> Option<EmailVerificationParams> {
    let max_string_length = K_MAX_STRING_LENGTH as usize;
    if data.nonce.len() > max_string_length {
        return None;
    }
    if let Some(algs) = &data.accepted_algs {
        if algs.len() > K_MAX_EMAIL_VERIFICATION_ACCEPTED_ALGS {
            return None;
        }
        if algs.iter().any(|alg| alg.len() > max_string_length) {
            return None;
        }
    }
    Some(EmailVerificationParams {
        nonce: data.nonce.clone(),
        accepted_algs: data.accepted_algs.clone(),
    })
}

// ---------------------------------------------------------------------------
// Form fields.
// ---------------------------------------------------------------------------

/// `StructTraits<FormFieldDataDataView, FormFieldData>`. Only the fields that
/// the Mojo message carries are set; the rest keep their defaults.
pub fn form_field_data_to_mojom(r: &FormFieldData) -> mojom::FormFieldData {
    mojom::FormFieldData {
        label: text_to_mojom(r.label()),
        name: text_to_mojom(r.name()),
        id_attribute: text_to_mojom(r.id_attribute()),
        name_attribute: text_to_mojom(r.name_attribute()),
        value: text_to_mojom(r.value()),
        selected_option_text: r.selected_option_text().as_ref().map(|t| text_to_mojom(t)),
        selected_text: text_to_mojom(r.selected_text()),
        form_control_type: r.form_control_type(),
        autocomplete_attribute: String::from_utf8_lossy(r.autocomplete_attribute()).into_owned(),
        parsed_autocomplete: r
            .parsed_autocomplete()
            .as_ref()
            .map(autocomplete_parsing_result_to_mojom),
        pattern: text_to_mojom(r.pattern()),
        placeholder: text_to_mojom(r.placeholder()),
        placeholder_attribute: text_to_mojom(r.placeholder_attribute()),
        css_classes: text_to_mojom(r.css_classes()),
        aria_label: text_to_mojom(r.aria_label()),
        aria_description: text_to_mojom(r.aria_description()),
        nonce: text_to_mojom(r.nonce()),
        renderer_id: field_renderer_id_to_mojom(&r.renderer_id()),
        host_form_id: form_renderer_id_to_mojom(&r.host_form_id()),
        properties_mask: r.properties_mask(),
        form_control_ax_id: r.form_control_ax_id(),
        max_length: r.max_length(),
        is_autofilled_according_to_renderer: r.is_autofilled_according_to_renderer(),
        is_focusable: r.is_focusable(),
        is_visible: r.is_visible(),
        should_autocomplete: r.should_autocomplete(),
        role: r.role(),
        text_direction: r.text_direction(),
        is_enabled: r.is_enabled(),
        is_readonly: r.is_readonly(),
        user_input: text_to_mojom(r.user_input()),
        allows_writing_suggestions: r.allows_writing_suggestions(),
        options: r.options().iter().map(select_option_to_mojom).collect(),
        label_source: r.label_source(),
        bounds: rect_to_mojom(r.bounds()),
        datalist_options: r
            .datalist_options()
            .iter()
            .map(select_option_to_mojom)
            .collect(),
        force_override: r.force_override(),
    }
}

/// `StructTraits<FormFieldDataDataView, FormFieldData>::Read`. Fails when a
/// nested value fails.
pub fn form_field_data_from_mojom(data: &mojom::FormFieldData) -> Option<FormFieldData> {
    let mut out = FormFieldData::new();
    out.set_label(text_from_mojom(&data.label));
    out.set_name(text_from_mojom(&data.name));
    out.set_id_attribute(text_from_mojom(&data.id_attribute));
    out.set_name_attribute(text_from_mojom(&data.name_attribute));
    out.set_value(text_from_mojom(&data.value));
    if let Some(selected_option_text) = &data.selected_option_text {
        out.set_selected_option_text(text_from_mojom(selected_option_text));
    }
    out.set_selected_text(text_from_mojom(&data.selected_text));
    out.set_form_control_type(data.form_control_type);
    out.set_autocomplete_attribute(data.autocomplete_attribute.clone().into_bytes());
    if let Some(parsed) = &data.parsed_autocomplete {
        out.set_parsed_autocomplete(Some(autocomplete_parsing_result_from_mojom(parsed)));
    } else {
        out.set_parsed_autocomplete(None);
    }
    out.set_pattern(text_from_mojom(&data.pattern));
    out.set_placeholder(text_from_mojom(&data.placeholder));
    out.set_placeholder_attribute(text_from_mojom(&data.placeholder_attribute));
    out.set_css_classes(text_from_mojom(&data.css_classes));
    out.set_aria_label(text_from_mojom(&data.aria_label));
    out.set_aria_description(text_from_mojom(&data.aria_description));
    out.set_nonce(text_from_mojom(&data.nonce));
    out.set_properties_mask(data.properties_mask);
    out.set_renderer_id(field_renderer_id_from_mojom(&data.renderer_id));
    out.set_host_form_id(form_renderer_id_from_mojom(&data.host_form_id));
    out.set_form_control_ax_id(data.form_control_ax_id);
    out.set_max_length(data.max_length);
    out.set_is_autofilled_according_to_renderer(data.is_autofilled_according_to_renderer);
    out.set_is_focusable(data.is_focusable);
    out.set_is_visible(data.is_visible);
    out.set_should_autocomplete(data.should_autocomplete);
    out.set_role(data.role);
    out.set_text_direction(data.text_direction);
    out.set_is_enabled(data.is_enabled);
    out.set_is_readonly(data.is_readonly);
    out.set_user_input(text_from_mojom(&data.user_input));
    out.set_allows_writing_suggestions(data.allows_writing_suggestions);
    out.set_options(data.options.iter().map(select_option_from_mojom).collect());
    out.set_label_source(data.label_source);
    out.set_bounds(rect_from_mojom(&data.bounds));
    out.set_datalist_options(
        data.datalist_options
            .iter()
            .map(select_option_from_mojom)
            .collect(),
    );
    out.set_force_override(data.force_override);
    Some(out)
}

/// `StructTraits<FormFieldData_FillDataDataView, FormFieldData::FillData>`.
pub fn fill_data_to_mojom(r: &FillData) -> mojom::FormFieldData_FillData {
    mojom::FormFieldData_FillData {
        value: text_to_mojom(&r.value),
        selected_option_text: r.selected_option_text.as_ref().map(|t| text_to_mojom(t)),
        renderer_id: field_renderer_id_to_mojom(&r.renderer_id),
        host_form_id: form_renderer_id_to_mojom(&r.host_form_id),
        is_autofilled: r.is_autofilled,
        force_override: r.force_override,
    }
}

/// `StructTraits<FormFieldData_FillDataDataView, FormFieldData::FillData>::Read`.
pub fn fill_data_from_mojom(data: &mojom::FormFieldData_FillData) -> FillData {
    FillData {
        value: text_from_mojom(&data.value),
        selected_option_text: data
            .selected_option_text
            .as_ref()
            .map(|t| text_from_mojom(t)),
        renderer_id: field_renderer_id_from_mojom(&data.renderer_id),
        host_form_id: form_renderer_id_from_mojom(&data.host_form_id),
        is_autofilled: data.is_autofilled,
        force_override: data.force_override,
    }
}

/// `StructTraits<ButtonTitleInfoDataView, ButtonTitleInfo>`: the title and the
/// type of a button. A `ButtonTitleInfo` is the pair of the two.
pub fn button_title_info_to_mojom(
    r: &components_autofill_s8::form_data::ButtonTitleInfo,
) -> mojom::ButtonTitleInfo {
    mojom::ButtonTitleInfo {
        title: text_to_mojom(&r.0),
        r#type: r.1,
    }
}

/// `StructTraits<ButtonTitleInfoDataView, ButtonTitleInfo>::Read`.
pub fn button_title_info_from_mojom(
    data: &mojom::ButtonTitleInfo,
) -> components_autofill_s8::form_data::ButtonTitleInfo {
    (text_from_mojom(&data.title), data.r#type)
}

// ---------------------------------------------------------------------------
// Forms.
// ---------------------------------------------------------------------------

/// `StructTraits<FormDataDataView, FormData>`. The URL and the origin of the
/// form are not in the Mojo message.
pub fn form_data_to_mojom(r: &FormData) -> mojom::FormData {
    mojom::FormData {
        id_attribute: text_to_mojom(r.id_attribute()),
        name_attribute: text_to_mojom(r.name_attribute()),
        name: text_to_mojom(r.name()),
        button_titles: r
            .button_titles()
            .iter()
            .map(button_title_info_to_mojom)
            .collect(),
        action: gurl_to_mojom(r.action()),
        is_action_empty: r.is_action_empty(),
        renderer_id: form_renderer_id_to_mojom(&r.renderer_id()),
        child_frames: r
            .child_frames()
            .iter()
            .map(frame_token_with_predecessor_to_mojom)
            .collect(),
        submission_event: r.submission_event(),
        fields: r.fields().iter().map(form_field_data_to_mojom).collect(),
        username_predictions: r
            .username_predictions()
            .iter()
            .map(field_renderer_id_to_mojom)
            .collect(),
        is_gaia_with_skip_save_password_form: r.is_gaia_with_skip_save_password_form(),
        likely_contains_captcha: r.likely_contains_captcha(),
    }
}

/// `StructTraits<FormDataDataView, FormData>::Read`. Fails when a nested value
/// fails, or when a child frame names a field that does not exist: its
/// predecessor must be -1, or the index of a field.
pub fn form_data_from_mojom(data: &mojom::FormData) -> Option<FormData> {
    let mut out = FormData::new();
    out.set_id_attribute(text_from_mojom(&data.id_attribute));
    out.set_name_attribute(text_from_mojom(&data.name_attribute));
    out.set_name(text_from_mojom(&data.name));
    out.set_button_titles(
        data.button_titles
            .iter()
            .map(button_title_info_from_mojom)
            .collect(),
    );
    out.set_action(gurl_from_mojom(&data.action)?);
    out.set_is_action_empty(data.is_action_empty);
    out.set_renderer_id(form_renderer_id_from_mojom(&data.renderer_id));
    let child_frames = data
        .child_frames
        .iter()
        .map(frame_token_with_predecessor_from_mojom)
        .collect::<Option<Vec<_>>>()?;
    out.set_child_frames(child_frames);
    out.set_submission_event(data.submission_event);
    let fields = data
        .fields
        .iter()
        .map(form_field_data_from_mojom)
        .collect::<Option<Vec<_>>>()?;
    out.set_fields(fields);
    out.set_username_predictions(
        data.username_predictions
            .iter()
            .map(field_renderer_id_from_mojom)
            .collect(),
    );
    out.set_is_gaia_with_skip_save_password_form(data.is_gaia_with_skip_save_password_form);
    out.set_likely_contains_captcha(data.likely_contains_captcha);

    // Every child frame must name a field of this form, or -1 for none.
    let field_count = out.fields().len();
    let all_children_valid = out.child_frames().iter().all(|child| {
        child.predecessor == -1
            || usize::try_from(child.predecessor).is_ok_and(|index| index < field_count)
    });
    all_children_valid.then_some(out)
}

/// `StructTraits<FormFieldDataPredictionsDataView, FormFieldDataPredictions>`.
/// The ranks are 32 bit in the Mojo message: a larger rank is truncated, as the
/// C++ implicit conversion does.
pub fn form_field_data_predictions_to_mojom(
    r: &FormFieldDataPredictions,
) -> mojom::FormFieldDataPredictions {
    mojom::FormFieldDataPredictions {
        host_form_signature: r.host_form_signature.clone(),
        host_form_structural_signature: r.host_form_structural_signature.clone(),
        signature: r.signature.clone(),
        heuristic_type: r.heuristic_type.clone(),
        pwm_ml_type: r.pwm_ml_type.clone(),
        server_type: r.server_type.clone(),
        html_type: r.html_type.clone(),
        overall_type: r.overall_type.clone(),
        attribute_types: r.attribute_types.clone(),
        format_string: r.format_string.clone(),
        parseable_name: r.parseable_name.clone(),
        section: r.section.clone(),
        rank: r.rank as u32,
        rank_in_signature_group: r.rank_in_signature_group as u32,
        rank_in_host_form: r.rank_in_host_form as u32,
        rank_in_host_form_signature_group: r.rank_in_host_form_signature_group as u32,
        did_trigger_javascript_autofill: r.did_trigger_javascript_autofill,
    }
}

/// `StructTraits<FormFieldDataPredictionsDataView, FormFieldDataPredictions>::Read`.
pub fn form_field_data_predictions_from_mojom(
    data: &mojom::FormFieldDataPredictions,
) -> FormFieldDataPredictions {
    FormFieldDataPredictions {
        host_form_signature: data.host_form_signature.clone(),
        host_form_structural_signature: data.host_form_structural_signature.clone(),
        signature: data.signature.clone(),
        heuristic_type: data.heuristic_type.clone(),
        pwm_ml_type: data.pwm_ml_type.clone(),
        server_type: data.server_type.clone(),
        html_type: data.html_type.clone(),
        overall_type: data.overall_type.clone(),
        attribute_types: data.attribute_types.clone(),
        format_string: data.format_string.clone(),
        parseable_name: data.parseable_name.clone(),
        section: data.section.clone(),
        rank: data.rank as usize,
        rank_in_signature_group: data.rank_in_signature_group as usize,
        rank_in_host_form: data.rank_in_host_form as usize,
        rank_in_host_form_signature_group: data.rank_in_host_form_signature_group as usize,
        did_trigger_javascript_autofill: data.did_trigger_javascript_autofill,
    }
}

/// `StructTraits<FormDataPredictionsDataView, FormDataPredictions>`.
pub fn form_data_predictions_to_mojom(r: &FormDataPredictions) -> mojom::FormDataPredictions {
    mojom::FormDataPredictions {
        data: form_data_to_mojom(&r.data),
        signature: r.signature.clone(),
        alternative_signature: r.alternative_signature.clone(),
        structural_form_signature: r.structural_form_signature.clone(),
        fields: r
            .fields
            .iter()
            .map(form_field_data_predictions_to_mojom)
            .collect(),
    }
}

/// `StructTraits<FormDataPredictionsDataView, FormDataPredictions>::Read`.
pub fn form_data_predictions_from_mojom(
    data: &mojom::FormDataPredictions,
) -> Option<FormDataPredictions> {
    Some(FormDataPredictions {
        data: form_data_from_mojom(&data.data)?,
        signature: data.signature.clone(),
        alternative_signature: data.alternative_signature.clone(),
        structural_form_signature: data.structural_form_signature.clone(),
        fields: data
            .fields
            .iter()
            .map(form_field_data_predictions_from_mojom)
            .collect(),
    })
}

// ---------------------------------------------------------------------------
// Passwords.
// ---------------------------------------------------------------------------

/// `StructTraits<PasswordAndMetadataDataView, PasswordAndMetadata>`.
///
/// # Panics
/// If the credential is a grouped affiliation. The C++ `CHECK` does the same:
/// grouped credentials are stripped before they cross Mojo IPC.
pub fn password_and_metadata_to_mojom(r: &PasswordAndMetadata) -> mojom::PasswordAndMetadata {
    assert!(
        !r.is_grouped_affiliation,
        "Grouped credentials must be stripped before they are sent over Mojo"
    );
    mojom::PasswordAndMetadata {
        username_value: text_to_mojom(&r.username_value),
        password_value: text_to_mojom(&r.password_value),
        realm: r.realm.clone(),
        uses_account_store: r.uses_account_store,
    }
}

/// `StructTraits<PasswordAndMetadataDataView, PasswordAndMetadata>::Read`. The
/// backup password and the grouped-affiliation flag are not sent, and keep
/// their defaults.
pub fn password_and_metadata_from_mojom(data: &mojom::PasswordAndMetadata) -> PasswordAndMetadata {
    PasswordAndMetadata {
        username_value: text_from_mojom(&data.username_value),
        password_value: text_from_mojom(&data.password_value),
        realm: data.realm.clone(),
        uses_account_store: data.uses_account_store,
        ..PasswordAndMetadata::default()
    }
}

/// `StructTraits<PasswordFormFillDataDataView, PasswordFormFillData>`.
///
/// # Panics
/// If a credential is a grouped affiliation (see
/// [`password_and_metadata_to_mojom`]).
pub fn password_form_fill_data_to_mojom(r: &PasswordFormFillData) -> mojom::PasswordFormFillData {
    mojom::PasswordFormFillData {
        form_renderer_id: form_renderer_id_to_mojom(&r.form_renderer_id),
        url: gurl_to_mojom(&r.url),
        username_element_renderer_id: field_renderer_id_to_mojom(&r.username_element_renderer_id),
        password_element_renderer_id: field_renderer_id_to_mojom(&r.password_element_renderer_id),
        preferred_login: password_and_metadata_to_mojom(&r.preferred_login),
        additional_logins: r
            .additional_logins
            .iter()
            .map(password_and_metadata_to_mojom)
            .collect(),
        wait_for_username: r.wait_for_username,
        suggestion_banned_fields: r
            .suggestion_banned_fields
            .iter()
            .map(field_renderer_id_to_mojom)
            .collect(),
        has_omitted_credentials: r.has_omitted_credentials,
    }
}

/// `StructTraits<PasswordFormFillDataDataView, PasswordFormFillData>::Read`.
pub fn password_form_fill_data_from_mojom(
    data: &mojom::PasswordFormFillData,
) -> Option<PasswordFormFillData> {
    let url = gurl_from_mojom(&data.url)?;
    let preferred_login = password_and_metadata_from_mojom(&data.preferred_login);
    Some(PasswordFormFillData {
        form_renderer_id: form_renderer_id_from_mojom(&data.form_renderer_id),
        url,
        username_element_renderer_id: field_renderer_id_from_mojom(
            &data.username_element_renderer_id,
        ),
        password_element_renderer_id: field_renderer_id_from_mojom(
            &data.password_element_renderer_id,
        ),
        preferred_login,
        additional_logins: data
            .additional_logins
            .iter()
            .map(password_and_metadata_from_mojom)
            .collect(),
        wait_for_username: data.wait_for_username,
        suggestion_banned_fields: data
            .suggestion_banned_fields
            .iter()
            .map(field_renderer_id_from_mojom)
            .collect(),
        has_omitted_credentials: data.has_omitted_credentials,
    })
}

/// `StructTraits<PasswordFormGenerationDataDataView, PasswordFormGenerationData>`.
pub fn password_form_generation_data_to_mojom(
    r: &PasswordFormGenerationData,
) -> mojom::PasswordFormGenerationData {
    mojom::PasswordFormGenerationData {
        new_password_renderer_id: field_renderer_id_to_mojom(&r.new_password_renderer_id),
        confirmation_password_renderer_id: field_renderer_id_to_mojom(
            &r.confirmation_password_renderer_id,
        ),
    }
}

/// `StructTraits<PasswordFormGenerationDataDataView, PasswordFormGenerationData>::Read`.
pub fn password_form_generation_data_from_mojom(
    data: &mojom::PasswordFormGenerationData,
) -> PasswordFormGenerationData {
    PasswordFormGenerationData {
        new_password_renderer_id: field_renderer_id_from_mojom(&data.new_password_renderer_id),
        confirmation_password_renderer_id: field_renderer_id_from_mojom(
            &data.confirmation_password_renderer_id,
        ),
    }
}

/// `StructTraits<PasswordGenerationUIDataDataView, password_generation::PasswordGenerationUIData>`.
pub fn password_generation_ui_data_to_mojom(
    r: &PasswordGenerationUIData,
) -> mojom::PasswordGenerationUIData {
    mojom::PasswordGenerationUIData {
        bounds: rect_to_mojom(&r.bounds),
        max_length: r.max_length,
        generation_element: text_to_mojom(&r.generation_element),
        generation_element_id: field_renderer_id_to_mojom(&r.generation_element_id),
        is_generation_element_password_type: r.is_generation_element_password_type,
        text_direction: r.text_direction,
        form_data: form_data_to_mojom(&r.form_data),
        generation_rejected: r.generation_rejected,
    }
}

/// `StructTraits<PasswordGenerationUIDataDataView, password_generation::PasswordGenerationUIData>::Read`.
pub fn password_generation_ui_data_from_mojom(
    data: &mojom::PasswordGenerationUIData,
) -> Option<PasswordGenerationUIData> {
    Some(PasswordGenerationUIData {
        bounds: rect_from_mojom(&data.bounds),
        max_length: data.max_length,
        generation_element: text_from_mojom(&data.generation_element),
        generation_element_id: field_renderer_id_from_mojom(&data.generation_element_id),
        is_generation_element_password_type: data.is_generation_element_password_type,
        text_direction: data.text_direction,
        form_data: form_data_from_mojom(&data.form_data)?,
        generation_rejected: data.generation_rejected,
    })
}

/// `StructTraits<TriggeringFieldDataView, TriggeringField>`. Only the renderer
/// id of the element is sent.
pub fn triggering_field_to_mojom(r: &TriggeringField) -> mojom::TriggeringField {
    mojom::TriggeringField {
        element_id: field_renderer_id_to_mojom(&r.element_id.renderer_id),
        trigger_source: r.trigger_source,
        text_direction: r.text_direction,
        typed_username: text_to_mojom(&r.typed_username),
        show_webauthn_credentials: r.show_webauthn_credentials,
        show_identity_credentials: r.show_identity_credentials,
        bounds: rect_to_mojom(&r.bounds),
    }
}

/// `StructTraits<TriggeringFieldDataView, TriggeringField>::Read`. Every value
/// is read without a check, so the read always succeeds.
pub fn triggering_field_from_mojom(data: &mojom::TriggeringField) -> TriggeringField {
    TriggeringField {
        element_id: global_field_id_from_renderer_id(field_renderer_id_from_mojom(
            &data.element_id,
        )),
        trigger_source: data.trigger_source,
        text_direction: data.text_direction,
        typed_username: text_from_mojom(&data.typed_username),
        show_webauthn_credentials: data.show_webauthn_credentials,
        show_identity_credentials: data.show_identity_credentials,
        bounds: rect_from_mojom(&data.bounds),
    }
}

/// `StructTraits<PasswordSuggestionRequestDataView, PasswordSuggestionRequest>`.
pub fn password_suggestion_request_to_mojom(
    r: &PasswordSuggestionRequest,
) -> mojom::PasswordSuggestionRequest {
    mojom::PasswordSuggestionRequest {
        field: triggering_field_to_mojom(&r.field),
        form_data: form_data_to_mojom(&r.form_data),
        username_field_id: field_renderer_id_to_mojom(&r.username_field_id.renderer_id),
        password_field_id: field_renderer_id_to_mojom(&r.password_field_id.renderer_id),
    }
}

/// `StructTraits<PasswordSuggestionRequestDataView, PasswordSuggestionRequest>::Read`.
pub fn password_suggestion_request_from_mojom(
    data: &mojom::PasswordSuggestionRequest,
) -> Option<PasswordSuggestionRequest> {
    Some(PasswordSuggestionRequest {
        field: triggering_field_from_mojom(&data.field),
        form_data: form_data_from_mojom(&data.form_data)?,
        username_field_id: global_field_id_from_renderer_id(field_renderer_id_from_mojom(
            &data.username_field_id,
        )),
        password_field_id: global_field_id_from_renderer_id(field_renderer_id_from_mojom(
            &data.password_field_id,
        )),
    })
}

/// `StructTraits<ParsingResultDataView, ParsingResult>`.
pub fn parsing_result_to_mojom(r: &ParsingResult) -> mojom::ParsingResult {
    mojom::ParsingResult {
        username_renderer_id: field_renderer_id_to_mojom(&r.username_renderer_id),
        password_renderer_id: field_renderer_id_to_mojom(&r.password_renderer_id),
        new_password_renderer_id: field_renderer_id_to_mojom(&r.new_password_renderer_id),
        confirm_password_renderer_id: field_renderer_id_to_mojom(&r.confirm_password_renderer_id),
    }
}

/// `StructTraits<ParsingResultDataView, ParsingResult>::Read`. Always succeeds.
pub fn parsing_result_from_mojom(data: &mojom::ParsingResult) -> ParsingResult {
    ParsingResult {
        username_renderer_id: field_renderer_id_from_mojom(&data.username_renderer_id),
        password_renderer_id: field_renderer_id_from_mojom(&data.password_renderer_id),
        new_password_renderer_id: field_renderer_id_from_mojom(&data.new_password_renderer_id),
        confirm_password_renderer_id: field_renderer_id_from_mojom(
            &data.confirm_password_renderer_id,
        ),
    }
}

#[cfg(test)]
#[path = "autofill_types_mojom_traits_tests.rs"]
mod tests;
