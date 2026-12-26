// Copyright 2013 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/core/common/form_data.h` and `.cc`.
//!
//! [`FormData`] is one form as the renderer reports it: its fields, its URL and
//! its action. Serialization writes the pickle of version 8, and reads the
//! pickles of versions 1 to 8.

use crate::form_field_data::{
    deserialize_form_field_data, print_origin, print_u16, print_with_indentation as print_field,
    serialize_form_field_data, write_form_field_data_to_log, Exclusion, FormFieldData, U16String,
};
use chromium_base::pickle::{Pickle, PickleIterator};
use chromium_mojom::components::autofill::core::common::mojom::autofill_types::{
    ButtonTitleType, SubmissionIndicatorEvent,
};
use components_autofill_s2::dense_set::DenseSet;
use components_autofill_s3::logging::log_buffer::LogBuffer;
use components_autofill_s3::unique_ids::{
    FieldGlobalId, FieldRendererId, FormGlobalId, FormRendererId, FrameToken, LocalFrameToken,
    RemoteFrameToken,
};
use url_s2::gurl::GURL;
use url_s2::url_util::UrlFunctions;
use url_s3::origin::Origin;

/// `ButtonTitleInfo`: the text of a button and what kind of button it is.
pub type ButtonTitleInfo = (U16String, ButtonTitleType);

/// `ButtonTitleList`.
pub type ButtonTitleList = Vec<ButtonTitleInfo>;

/// `FormVersion`: `base::IdTypeU64<FormVersionMarker>`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FormVersion(u64);

impl FormVersion {
    /// `IdType(value)`.
    pub const fn new(value: u64) -> Self {
        Self(value)
    }

    /// `value()`.
    pub const fn value(self) -> u64 {
        self.0
    }
}

/// `kFormDataPickleVersion`.
const FORM_DATA_PICKLE_VERSION: i32 = 8;

/// `FrameTokenWithPredecessor`: a frame of a form, and the index of the frame
/// before it, or -1.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FrameTokenWithPredecessor {
    pub token: FrameToken,
    pub predecessor: i32,
}

impl Default for FrameTokenWithPredecessor {
    /// The C++ `FrameToken` holds an empty remote token by default, and the
    /// predecessor is -1.
    fn default() -> Self {
        Self {
            token: FrameToken::Remote(RemoteFrameToken::empty()),
            predecessor: -1,
        }
    }
}

/// `FormData`.
#[derive(Clone, Debug)]
pub struct FormData {
    host_frame: LocalFrameToken,
    renderer_id: FormRendererId,
    child_frames: Vec<FrameTokenWithPredecessor>,
    fields: Vec<FormFieldData>,
    id_attribute: U16String,
    name_attribute: U16String,
    name: U16String,
    button_titles: ButtonTitleList,
    url: GURL,
    full_url: GURL,
    action: GURL,
    is_action_empty: bool,
    main_frame_origin: Origin,
    submission_event: SubmissionIndicatorEvent,
    username_predictions: Vec<FieldRendererId>,
    is_gaia_with_skip_save_password_form: bool,
    likely_contains_captcha: bool,
    version: FormVersion,
}

impl Default for FormData {
    fn default() -> Self {
        Self {
            host_frame: LocalFrameToken::default(),
            renderer_id: FormRendererId::default(),
            child_frames: Vec::new(),
            fields: Vec::new(),
            id_attribute: Vec::new(),
            name_attribute: Vec::new(),
            name: Vec::new(),
            button_titles: Vec::new(),
            url: GURL::empty_gurl().clone(),
            full_url: GURL::empty_gurl().clone(),
            action: GURL::empty_gurl().clone(),
            is_action_empty: false,
            main_frame_origin: Origin::default(),
            submission_event: SubmissionIndicatorEvent::NONE,
            username_predictions: Vec::new(),
            is_gaia_with_skip_save_password_form: false,
            likely_contains_captcha: false,
            version: FormVersion::default(),
        }
    }
}

/// `operator==` of `FormData`. The C++ defines it only for unit tests, as
/// `IdenticalAndEquivalentDomElements` with no exclusions.
impl PartialEq for FormData {
    fn eq(&self, other: &Self) -> bool {
        FormData::identical_and_equivalent_dom_elements(self, other, DenseSet::default())
    }
}

impl FormData {
    /// `FormData::FormData()`.
    pub fn new() -> Self {
        Self::default()
    }

    /// `FormData::IdenticalAndEquivalentDomElements`: whether the two forms
    /// have the same DOM elements, with the exclusions applied. The main
    /// frame origin and the version do not depend on the DOM, so they are
    /// not compared.
    pub fn identical_and_equivalent_dom_elements(
        a: &FormData,
        b: &FormData,
        exclusions: DenseSet<Exclusion>,
    ) -> bool {
        // As optimization, compare the form and field IDs first.
        a.host_frame == b.host_frame
            && a.renderer_id == b.renderer_id
            && a.fields.len() == b.fields.len()
            && a.fields
                .iter()
                .zip(&b.fields)
                .all(|(f, g)| f.global_id() == g.global_id())
            // Now compare the other members.
            && a.child_frames == b.child_frames
            && a.id_attribute == b.id_attribute
            && a.name_attribute == b.name_attribute
            && a.name == b.name
            && a.button_titles == b.button_titles
            && a.url == b.url
            && a.full_url == b.full_url
            && a.action == b.action
            && a.is_action_empty == b.is_action_empty
            && a.submission_event == b.submission_event
            && a.username_predictions == b.username_predictions
            && a.is_gaia_with_skip_save_password_form == b.is_gaia_with_skip_save_password_form
            && a.likely_contains_captcha == b.likely_contains_captcha
            && a.fields.iter().zip(&b.fields).all(|(f, g)| {
                FormFieldData::identical_and_equivalent_dom_elements(f, g, exclusions.clone())
            })
    }

    /// `FormData::global_id()`.
    pub fn global_id(&self) -> FormGlobalId {
        FormGlobalId {
            frame_token: self.host_frame(),
            renderer_id: self.renderer_id(),
        }
    }

    /// `FormData::FindFieldByGlobalId`: the first field with this id.
    pub fn find_field_by_global_id(&self, global_id: &FieldGlobalId) -> Option<&FormFieldData> {
        self.fields
            .iter()
            .find(|field| field.global_id() == *global_id)
    }

    pub fn id_attribute(&self) -> &[u16] {
        &self.id_attribute
    }
    pub fn set_id_attribute(&mut self, id_attribute: U16String) {
        self.id_attribute = id_attribute;
    }
    pub fn name_attribute(&self) -> &[u16] {
        &self.name_attribute
    }
    pub fn set_name_attribute(&mut self, name_attribute: U16String) {
        self.name_attribute = name_attribute;
    }
    pub fn name(&self) -> &[u16] {
        &self.name
    }
    pub fn set_name(&mut self, name: U16String) {
        self.name = name;
    }
    pub fn button_titles(&self) -> &ButtonTitleList {
        &self.button_titles
    }
    pub fn set_button_titles(&mut self, button_titles: ButtonTitleList) {
        self.button_titles = button_titles;
    }
    pub fn url(&self) -> &GURL {
        &self.url
    }
    pub fn set_url(&mut self, url: GURL) {
        self.url = url;
    }
    pub fn full_url(&self) -> &GURL {
        &self.full_url
    }
    pub fn set_full_url(&mut self, full_url: GURL) {
        self.full_url = full_url;
    }
    pub fn action(&self) -> &GURL {
        &self.action
    }
    pub fn set_action(&mut self, action: GURL) {
        self.action = action;
    }
    pub fn is_action_empty(&self) -> bool {
        self.is_action_empty
    }
    pub fn set_is_action_empty(&mut self, is_action_empty: bool) {
        self.is_action_empty = is_action_empty;
    }
    pub fn main_frame_origin(&self) -> &Origin {
        &self.main_frame_origin
    }
    pub fn set_main_frame_origin(&mut self, main_frame_origin: Origin) {
        self.main_frame_origin = main_frame_origin;
    }
    pub fn host_frame(&self) -> LocalFrameToken {
        self.host_frame
    }
    pub fn set_host_frame(&mut self, host_frame: LocalFrameToken) {
        self.host_frame = host_frame;
    }
    pub fn renderer_id(&self) -> FormRendererId {
        self.renderer_id
    }
    pub fn set_renderer_id(&mut self, renderer_id: FormRendererId) {
        self.renderer_id = renderer_id;
    }
    pub fn version(&self) -> FormVersion {
        self.version
    }
    pub fn set_version(&mut self, version: FormVersion) {
        self.version = version;
    }
    pub fn child_frames(&self) -> &[FrameTokenWithPredecessor] {
        &self.child_frames
    }
    pub fn set_child_frames(&mut self, child_frames: Vec<FrameTokenWithPredecessor>) {
        self.child_frames = child_frames;
    }
    pub fn submission_event(&self) -> SubmissionIndicatorEvent {
        self.submission_event
    }
    pub fn set_submission_event(&mut self, submission_event: SubmissionIndicatorEvent) {
        self.submission_event = submission_event;
    }
    pub fn fields(&self) -> &[FormFieldData] {
        &self.fields
    }
    pub fn set_fields(&mut self, new_fields: Vec<FormFieldData>) {
        self.fields = new_fields;
    }
    /// `ExtractFields`: takes the fields out, and leaves none.
    #[must_use]
    pub fn extract_fields(&mut self) -> Vec<FormFieldData> {
        std::mem::take(&mut self.fields)
    }
    /// `mutable_fields(MutableFieldsPassKey)`. In C++ only `FormDataAndroid`
    /// and `internal::FormForest` may call it. The port does not enforce that.
    pub fn mutable_fields(&mut self) -> &mut Vec<FormFieldData> {
        &mut self.fields
    }
    pub fn username_predictions(&self) -> &[FieldRendererId] {
        &self.username_predictions
    }
    pub fn set_username_predictions(&mut self, username_predictions: Vec<FieldRendererId>) {
        self.username_predictions = username_predictions;
    }
    pub fn is_gaia_with_skip_save_password_form(&self) -> bool {
        self.is_gaia_with_skip_save_password_form
    }
    pub fn set_is_gaia_with_skip_save_password_form(&mut self, value: bool) {
        self.is_gaia_with_skip_save_password_form = value;
    }
    pub fn likely_contains_captcha(&self) -> bool {
        self.likely_contains_captcha
    }
    pub fn set_likely_contains_captcha(&mut self, value: bool) {
        self.likely_contains_captcha = value;
    }
}

/// `FormHasNonEmptyPasswordField`: whether a password field has a value or
/// user input.
pub fn form_has_non_empty_password_field(form: &FormData) -> bool {
    form.fields().iter().any(|field| {
        field.is_password_input_element()
            && (!field.value().is_empty() || !field.user_input().is_empty())
    })
}

/// `internal::PrintWithIndentation` for a form. `operator<<` uses indentation 0
/// and the title `FormData`.
pub fn print_with_indentation(form: &FormData, indentation: usize, title: &str) -> String {
    let space = " ".repeat(indentation);
    let mut out = String::new();
    out.push_str(&space);
    out.push('{');
    if !title.is_empty() {
        out.push_str(&format!(" /*{title}*/"));
    }
    out.push('\n');
    // `operator<<` exists for FormGlobalId, so `PrintWrapper` quotes it.
    out.push_str(&format!("{space}  global_id: \"{}\",\n", form.global_id()));
    out.push_str(&format!("{space}  name: {},\n", print_u16(form.name())));
    out.push_str(&format!(
        "{space}  url: \"{}\",\n",
        String::from_utf8_lossy(form.url().spec())
    ));
    out.push_str(&format!(
        "{space}  main_frame_origin: {},\n",
        print_origin(form.main_frame_origin())
    ));
    out.push_str(&format!(
        "{space}  fields: [ /*length {}*/\n",
        form.fields().len()
    ));
    for (i, field) in form.fields().iter().enumerate() {
        out.push_str(&print_field(
            field,
            indentation + 4,
            &format!("FormFieldData index {i}"),
        ));
        out.push_str(",\n");
    }
    out.push_str(&format!("{space}  ]\n"));
    out.push_str(&format!("{space}}}"));
    out
}

/// `operator<<(std::ostream&, const FormData&)`.
pub fn print_form_data(form: &FormData) -> String {
    print_with_indentation(form, 0, "FormData")
}

/// `SerializeFormFieldDataVector`.
fn serialize_form_field_data_vector(fields: &[FormFieldData], pickle: &mut Pickle) {
    pickle.write_int(fields.len() as i32);
    for field in fields {
        serialize_form_field_data(field, pickle);
    }
}

/// `DeserializeFormFieldDataVector`: a count, then that many fields. A
/// negative count reads no fields.
fn deserialize_form_field_data_vector(
    iter: &mut PickleIterator<'_>,
    fields: &mut Vec<FormFieldData>,
) -> bool {
    let Some(size) = iter.read_int() else {
        return false;
    };
    for _ in 0..size.max(0) {
        let mut temp = FormFieldData::default();
        if !deserialize_form_field_data(iter, &mut temp) {
            return false;
        }
        fields.push(temp);
    }
    true
}

/// `SerializeFormData`: writes the form with pickle version 8.
pub fn serialize_form_data(form_data: &FormData, pickle: &mut Pickle) {
    pickle.write_int(FORM_DATA_PICKLE_VERSION);
    pickle.write_string16(form_data.name());
    pickle.write_string(form_data.url().spec());
    pickle.write_string(form_data.action().spec());
    serialize_form_field_data_vector(form_data.fields(), pickle);
    pickle.write_string(form_data.main_frame_origin().serialize());
}

/// `ReadGURL`: a spec, parsed as `GURL(spec)`.
fn read_gurl<D: UrlFunctions>(deps: &D, iter: &mut PickleIterator<'_>) -> Option<GURL> {
    let spec = iter.read_string()?;
    Some(GURL::from_bytes(deps, spec))
}

/// `ReadOrigin`: a spec, parsed as `url::Origin::Create(GURL(spec))`.
fn read_origin<D: UrlFunctions>(deps: &D, iter: &mut PickleIterator<'_>) -> Option<Origin> {
    let spec = iter.read_string()?;
    Some(Origin::create(deps, &GURL::from_bytes(deps, spec)))
}

/// `DeserializeFormData`: reads a form of any version from 1 to 8. On failure
/// the form is not changed. `deps` parses the URLs.
pub fn deserialize_form_data<D: UrlFunctions>(
    deps: &D,
    iter: &mut PickleIterator<'_>,
    form_data: &mut FormData,
) -> bool {
    let Some(version) = iter.read_int() else {
        return false;
    };
    if !(1..=FORM_DATA_PICKLE_VERSION).contains(&version) {
        return false;
    }
    let mut temp_form_data = FormData::default();

    let Some(name) = iter.read_string16() else {
        return false;
    };
    temp_form_data.set_name(name);

    if version == 1 {
        // The method was removed in version 2. It is read and dropped.
        if iter.read_string16().is_none() {
            return false;
        }
    }

    {
        let Some(url) = read_gurl(deps, iter) else {
            return false;
        };
        let Some(action) = read_gurl(deps, iter) else {
            return false;
        };
        // user_submitted was removed/no longer serialized in version 4.
        if version < 4 && iter.read_bool().is_none() {
            return false;
        }
        let mut fields = Vec::new();
        if !deserialize_form_field_data_vector(iter, &mut fields) {
            return false;
        }
        temp_form_data.set_url(url);
        temp_form_data.set_action(action);
        temp_form_data.set_fields(fields);
    }

    if (3..=7).contains(&version) && iter.read_bool().is_none() {
        return false;
    }
    if (5..=6).contains(&version) && iter.read_bool().is_none() {
        return false;
    }
    if version >= 6 {
        let Some(main_frame_origin) = read_origin(deps, iter) else {
            return false;
        };
        temp_form_data.set_main_frame_origin(main_frame_origin);
    }

    *form_data = temp_form_data;
    true
}

/// `operator<<(LogBuffer&, const FormData&)`: the form as a table, with each
/// field as a row.
pub fn write_form_data_to_log<D: UrlFunctions>(buffer: &mut LogBuffer, form: &FormData, deps: &D) {
    buffer.tag("div");
    buffer.attrib("class", "form");
    buffer.tag("table");
    {
        let mut row = buffer.tr();
        row.cell_text("Form name:");
        row.cell(|b| {
            b.text_utf16(form.name());
        });
    }
    {
        let mut row = buffer.tr();
        row.cell_text("Renderer id:");
        row.cell_text(&form.global_id().renderer_id.value().to_string());
    }
    {
        let mut row = buffer.tr();
        row.cell_text("Host frame: ");
        let origin = Origin::create(deps, form.url()).serialize();
        row.cell_text(&format!(
            "{} ({})",
            form.global_id().frame_token.to_token_string(),
            String::from_utf8_lossy(&origin)
        ));
    }
    {
        let mut row = buffer.tr();
        row.cell_text("URL:");
        row.cell(|b| {
            b.url(form.url(), deps);
        });
    }
    {
        let mut row = buffer.tr();
        row.cell_text("Action:");
        row.cell(|b| {
            b.url(form.action(), deps);
        });
    }
    {
        let mut row = buffer.tr();
        row.cell_text("Is action empty:");
        row.cell_text(if form.is_action_empty() {
            "true"
        } else {
            "false"
        });
    }
    for (i, field) in form.fields().iter().enumerate() {
        buffer.tag("tr");
        buffer.tag("td");
        buffer.text("Field ");
        buffer.number(i);
        buffer.text(": ");
        buffer.ctag();
        buffer.tag("td");
        buffer.tag("table");
        write_form_field_data_to_log(buffer, field);
        buffer.ctag();
        buffer.ctag();
        buffer.ctag();
    }
    buffer.ctag();
    buffer.ctag();
}

#[cfg(test)]
mod tests;
