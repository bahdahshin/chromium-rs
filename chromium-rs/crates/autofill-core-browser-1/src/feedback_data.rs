// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `autofill_feedback_data.{h,cc}`.
//!
//! The C++ code reads an `AutofillManager`, its `FormStructure`s and their
//! `AutofillField`s. Those types are outside this slice, so they are traits
//! here. The C++ code also reads the autofill clock; here it is passed in.

use chromium_base::time::{Clock, Time, TimeDelta};
use chromium_base::value::{Dict, List, Value};

/// Time limit within which the last autofill event counts as related to the
/// feedback report.
const AUTOFILL_EVENT_TIME_LIMIT: TimeDelta = TimeDelta::from_minutes(3);

/// `FillDataType`, from `metrics/log_event.h`, which is outside this slice.
/// The variants are the ones the C++ switch names.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FillDataType {
    Undefined,
    AutofillProfile,
    CreditCard,
    SingleFieldFillerAutocomplete,
    SingleFieldFillerIban,
    SingleFieldFillerPromoCode,
    AutofillAi,
    SingleFieldFillerLoyaltyCard,
    OneTimePasswordValue,
}

/// The fill events of a field that the report reads. These are the
/// `TriggerFillFieldLogEvent`s from `metrics/log_event.h`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TriggerFillEvent {
    pub timestamp: Time,
    pub data_type: FillDataType,
    pub associated_country_code: String,
}

/// The `AutofillField` data that the report reads.
pub trait FieldView {
    fn field_signature(&self) -> u32;
    fn host_form_signature(&self) -> u64;
    fn id_attribute(&self) -> String;
    fn name_attribute(&self) -> String;
    fn autocomplete_attribute(&self) -> String;
    fn label(&self) -> String;
    fn placeholder(&self) -> String;
    /// `FieldToString()` of each type in `Type().GetTypes()`, in set order.
    fn field_type_names(&self) -> Vec<String>;
    /// `FieldTypeToStringView(heuristic_type())`.
    fn heuristic_type_name(&self) -> String;
    /// `FieldTypeToStringView(server_type())`.
    fn server_type_name(&self) -> String;
    /// `PredictionSource() == kServerOverride`.
    fn is_server_override(&self) -> bool;
    /// `FieldTypeToStringView(html_type())`.
    fn html_type_name(&self) -> String;
    /// `section().ToString()`.
    fn section_name(&self) -> String;
    fn rank(&self) -> usize;
    fn rank_in_signature_group(&self) -> usize;
    fn rank_in_host_form(&self) -> usize;
    fn rank_in_host_form_signature_group(&self) -> usize;
    fn value_is_empty(&self) -> bool;
    fn is_focusable(&self) -> bool;
    fn is_visible(&self) -> bool;
    /// The trigger fill events of the field, in the order they were logged.
    fn trigger_fill_events(&self) -> Vec<TriggerFillEvent>;
}

/// The `FormStructure` data that the report reads.
pub trait FormView {
    type Field: FieldView;

    fn form_signature(&self) -> u64;
    fn renderer_id(&self) -> u32;
    /// `global_id().frame_token.ToString()`.
    fn host_frame(&self) -> String;
    /// `url::Origin::Create(source_url()).Serialize()`. The caller serializes
    /// the origin.
    fn source_url_origin(&self) -> String;
    /// `main_frame_origin().Serialize()`. The caller serializes the origin.
    fn main_frame_origin(&self) -> String;
    fn id_attribute(&self) -> String;
    fn name_attribute(&self) -> String;
    fn fields(&self) -> Vec<&Self::Field>;
}

/// The `AutofillManager` data that the report reads.
pub trait AutofillManagerView {
    type Form: FormView;

    /// `ForEachCachedForm()`. Calls `callback` for each cached form in order.
    fn for_each_cached_form(&self, callback: &mut dyn FnMut(&Self::Form));
}

/// The name of a `FillDataType`, as it appears in the report.
pub fn fill_data_type_str(data_type: FillDataType) -> &'static str {
    match data_type {
        FillDataType::Undefined => "Undefined",
        FillDataType::AutofillProfile => "AutofillProfile",
        FillDataType::CreditCard => "CreditCard",
        FillDataType::SingleFieldFillerAutocomplete => "SingleFieldFillerAutocomplete",
        FillDataType::SingleFieldFillerIban => "SingleFieldFillerIban",
        FillDataType::SingleFieldFillerPromoCode => "SingleFieldFillerPromoCode",
        FillDataType::AutofillAi => "AutofillAi",
        FillDataType::SingleFieldFillerLoyaltyCard => "SingleFieldFillerLoyaltyCard",
        FillDataType::OneTimePasswordValue => "OneTimePasswordValue",
    }
}

/// `base::NumberToString()`, as used for the report's numbers.
fn number<N: ToString>(n: N) -> Value {
    Value::String(n.to_string())
}

fn text(s: String) -> Value {
    Value::String(s)
}

fn build_field_data_logs<F: FieldView>(field: &F) -> Dict {
    let mut field_data = Dict::new();
    field_data.insert("fieldSignature".into(), number(field.field_signature()));
    field_data.insert(
        "hostFormSignature".into(),
        number(field.host_form_signature()),
    );
    field_data.insert("idAttribute".into(), text(field.id_attribute()));
    field_data.insert(
        "parseableNameAttribute".into(),
        text(field.name_attribute()),
    );
    field_data.insert(
        "autocompleteAttribute".into(),
        text(field.autocomplete_attribute()),
    );
    field_data.insert("labelAttribute".into(), text(field.label()));
    field_data.insert("placeholderAttribute".into(), text(field.placeholder()));
    let field_types: List = field.field_type_names().into_iter().map(text).collect();
    field_data.insert("fieldTypes".into(), Value::List(field_types));
    field_data.insert("heuristicType".into(), text(field.heuristic_type_name()));
    field_data.insert("serverType".into(), text(field.server_type_name()));
    field_data.insert(
        "serverTypeIsOverride".into(),
        Value::Bool(field.is_server_override()),
    );
    field_data.insert("htmlType".into(), text(field.html_type_name()));
    field_data.insert("section".into(), text(field.section_name()));
    field_data.insert("rank".into(), number(field.rank()));
    field_data.insert(
        "rankInSignatureGroup".into(),
        number(field.rank_in_signature_group()),
    );
    field_data.insert("rankInHostForm".into(), number(field.rank_in_host_form()));
    field_data.insert(
        "rankInHostFormSignatureGroup".into(),
        number(field.rank_in_host_form_signature_group()),
    );
    field_data.insert("isEmpty".into(), Value::Bool(field.value_is_empty()));
    field_data.insert("isFocusable".into(), Value::Bool(field.is_focusable()));
    field_data.insert("isVisible".into(), Value::Bool(field.is_visible()));
    field_data
}

fn build_form_data<F: FormView>(form: &F) -> Dict {
    let mut form_data = Dict::new();
    form_data.insert("formSignature".into(), number(form.form_signature()));
    form_data.insert("rendererId".into(), number(form.renderer_id()));
    form_data.insert("hostFrame".into(), text(form.host_frame()));
    form_data.insert("sourceUrl".into(), text(form.source_url_origin()));
    form_data.insert("mainFrameUrl".into(), text(form.main_frame_origin()));
    form_data.insert("idAttribute".into(), text(form.id_attribute()));
    form_data.insert("nameAttribute".into(), text(form.name_attribute()));
    let fields: List = form
        .fields()
        .into_iter()
        .map(|field| Value::Dict(build_field_data_logs(field)))
        .collect();
    form_data.insert("fields".into(), Value::List(fields));
    form_data
}

/// Returns the last autofill event if it happened within the time limit.
/// Otherwise returns an empty dict.
fn build_last_autofill_event_logs<M: AutofillManagerView>(manager: &M, clock: &impl Clock) -> Dict {
    let mut dict = Dict::new();

    let mut data_type = FillDataType::Undefined;
    let mut associated_country = String::new();
    let mut last_autofill_event_timestamp = Time::default();
    let mut had_trigger_event = false;
    manager.for_each_cached_form(&mut |form| {
        for field in form.fields() {
            for event in field.trigger_fill_events() {
                had_trigger_event = true;
                if event.timestamp > last_autofill_event_timestamp {
                    last_autofill_event_timestamp = event.timestamp;
                    data_type = event.data_type;
                    associated_country = event.associated_country_code;
                }
            }
        }
    });
    // Only include the last autofill event if it happened less than the time
    // limit ago.
    if had_trigger_event
        && (clock.now() - last_autofill_event_timestamp) <= AUTOFILL_EVENT_TIME_LIMIT
    {
        dict.insert("type".into(), text(fill_data_type_str(data_type).into()));
        dict.insert("associatedCountry".into(), text(associated_country));
    }
    dict
}

/// `base::DictValue::Merge()`. Dicts under the same key are merged
/// recursively. Other values in `src` replace the values in `dst`.
fn merge_into(dst: &mut Dict, src: Dict) {
    for (key, value) in src {
        match dst.get_mut(&key) {
            Some(Value::Dict(existing)) if matches!(value, Value::Dict(_)) => {
                if let Value::Dict(incoming) = value {
                    merge_into(existing, incoming);
                }
            }
            _ => {
                dst.insert(key, value);
            }
        }
    }
}

/// Builds the autofill feedback report. It contains the cached forms, the
/// last autofill event (if it happened within three minutes of `clock.now()`),
/// and the `extra_logs`, which are merged into the report.
pub fn fetch_autofill_feedback_data<M: AutofillManagerView>(
    manager: &M,
    clock: &impl Clock,
    extra_logs: Dict,
) -> Dict {
    let mut dict = Dict::new();

    let mut form_structures: List = Vec::new();
    manager.for_each_cached_form(&mut |form| {
        form_structures.push(Value::Dict(build_form_data(form)));
    });
    dict.insert("formStructures".into(), Value::List(form_structures));

    let last_autofill_event_data = build_last_autofill_event_logs(manager, clock);
    if !last_autofill_event_data.is_empty() {
        dict.insert(
            "lastAutofillEvent".into(),
            Value::Dict(last_autofill_event_data),
        );
    }

    if !extra_logs.is_empty() {
        merge_into(&mut dict, extra_logs);
    }
    dict
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::time::TestClock;

    // The expected report from autofill_feedback_data_unittest.cc.
    const EXPECTED_FEEDBACK_JSON: &str = r#"{
   "formStructures": [ {
      "formSignature": "15183533776559422799",
      "hostFrame": "AAAAAAAAAAAAAAABBBBBBBBBBBBBBBBC",
      "idAttribute": "",
      "mainFrameUrl": "https://example.test",
      "nameAttribute": "",
      "rendererId": "11",
      "sourceUrl": "https://example.com",
      "fields": [ {
         "autocompleteAttribute": "cc-given-name",
         "fieldSignature": "1969735877",
         "fieldTypes": [ "NAME_FIRST" ],
         "heuristicType": "CREDIT_CARD_NAME_FIRST",
         "hostFormSignature": "0",
         "htmlType": "HTML_TYPE_CREDIT_CARD_NAME_FIRST",
         "idAttribute": "",
         "isEmpty": true,
         "isFocusable": true,
         "isVisible": true,
         "labelAttribute": "Credit card first name",
         "parseableNameAttribute": "",
         "placeholderAttribute": "",
         "rank": "0",
         "rankInHostForm": "0",
         "rankInHostFormSignatureGroup": "0",
         "rankInSignatureGroup": "0",
         "section": "cc_name_first_0_11",
         "serverType": "NO_SERVER_DATA",
         "serverTypeIsOverride": false
      }, {
         "autocompleteAttribute": "cc-family-name",
         "fieldSignature": "3826793033",
         "fieldTypes": [ "NAME_LAST" ],
         "heuristicType": "CREDIT_CARD_NAME_LAST",
         "hostFormSignature": "0",
         "htmlType": "HTML_TYPE_CREDIT_CARD_NAME_LAST",
         "idAttribute": "",
         "isEmpty": true,
         "isFocusable": true,
         "isVisible": true,
         "labelAttribute": "Credit card last name",
         "parseableNameAttribute": "",
         "placeholderAttribute": "",
         "rank": "1",
         "rankInHostForm": "1",
         "rankInHostFormSignatureGroup": "0",
         "rankInSignatureGroup": "0",
         "section": "cc_name_first_0_11",
         "serverType": "NO_SERVER_DATA",
         "serverTypeIsOverride": false
      }, {
         "autocompleteAttribute": "",
         "fieldSignature": "1029417091",
         "fieldTypes": [ "EMAIL_ADDRESS" ],
         "heuristicType": "EMAIL_ADDRESS",
         "hostFormSignature": "0",
         "htmlType": "HTML_TYPE_UNSPECIFIED",
         "idAttribute": "",
         "isEmpty": true,
         "isFocusable": true,
         "isVisible": true,
         "labelAttribute": "E-mail address",
         "parseableNameAttribute": "",
         "placeholderAttribute": "",
         "rank": "2",
         "rankInHostForm": "2",
         "rankInHostFormSignatureGroup": "0",
         "rankInSignatureGroup": "0",
         "section": "cc_name_first_0_11",
         "serverType": "NO_SERVER_DATA",
         "serverTypeIsOverride": false
      } ]
   } ]
}"#;

    #[derive(Clone)]
    struct FakeField {
        signature: u32,
        autocomplete: &'static str,
        type_name: &'static str,
        heuristic: &'static str,
        html: &'static str,
        label: &'static str,
        rank: usize,
        events: Vec<TriggerFillEvent>,
    }

    impl FieldView for FakeField {
        fn field_signature(&self) -> u32 {
            self.signature
        }
        fn host_form_signature(&self) -> u64 {
            0
        }
        fn id_attribute(&self) -> String {
            String::new()
        }
        fn name_attribute(&self) -> String {
            String::new()
        }
        fn autocomplete_attribute(&self) -> String {
            self.autocomplete.to_string()
        }
        fn label(&self) -> String {
            self.label.to_string()
        }
        fn placeholder(&self) -> String {
            String::new()
        }
        fn field_type_names(&self) -> Vec<String> {
            vec![self.type_name.to_string()]
        }
        fn heuristic_type_name(&self) -> String {
            self.heuristic.to_string()
        }
        fn server_type_name(&self) -> String {
            "NO_SERVER_DATA".to_string()
        }
        fn is_server_override(&self) -> bool {
            false
        }
        fn html_type_name(&self) -> String {
            self.html.to_string()
        }
        fn section_name(&self) -> String {
            "cc_name_first_0_11".to_string()
        }
        fn rank(&self) -> usize {
            self.rank
        }
        fn rank_in_signature_group(&self) -> usize {
            0
        }
        fn rank_in_host_form(&self) -> usize {
            self.rank
        }
        fn rank_in_host_form_signature_group(&self) -> usize {
            0
        }
        fn value_is_empty(&self) -> bool {
            true
        }
        fn is_focusable(&self) -> bool {
            true
        }
        fn is_visible(&self) -> bool {
            true
        }
        fn trigger_fill_events(&self) -> Vec<TriggerFillEvent> {
            self.events.clone()
        }
    }

    struct FakeForm {
        fields: Vec<FakeField>,
    }

    impl FormView for FakeForm {
        type Field = FakeField;

        fn form_signature(&self) -> u64 {
            15_183_533_776_559_422_799
        }
        fn renderer_id(&self) -> u32 {
            11
        }
        fn host_frame(&self) -> String {
            "AAAAAAAAAAAAAAABBBBBBBBBBBBBBBBC".to_string()
        }
        fn source_url_origin(&self) -> String {
            "https://example.com".to_string()
        }
        fn main_frame_origin(&self) -> String {
            "https://example.test".to_string()
        }
        fn id_attribute(&self) -> String {
            String::new()
        }
        fn name_attribute(&self) -> String {
            String::new()
        }
        fn fields(&self) -> Vec<&FakeField> {
            self.fields.iter().collect()
        }
    }

    struct FakeManager {
        forms: Vec<FakeForm>,
    }

    impl AutofillManagerView for FakeManager {
        type Form = FakeForm;

        fn for_each_cached_form(&self, callback: &mut dyn FnMut(&FakeForm)) {
            for form in &self.forms {
                callback(form);
            }
        }
    }

    fn credit_card_form(events: Vec<TriggerFillEvent>) -> FakeForm {
        let plain = |signature, autocomplete, type_name, heuristic, html, label, rank| FakeField {
            signature,
            autocomplete,
            type_name,
            heuristic,
            html,
            label,
            rank,
            events: Vec::new(),
        };
        let mut first = plain(
            1_969_735_877,
            "cc-given-name",
            "NAME_FIRST",
            "CREDIT_CARD_NAME_FIRST",
            "HTML_TYPE_CREDIT_CARD_NAME_FIRST",
            "Credit card first name",
            0,
        );
        first.events = events;
        FakeForm {
            fields: vec![
                first,
                plain(
                    3_826_793_033,
                    "cc-family-name",
                    "NAME_LAST",
                    "CREDIT_CARD_NAME_LAST",
                    "HTML_TYPE_CREDIT_CARD_NAME_LAST",
                    "Credit card last name",
                    1,
                ),
                plain(
                    1_029_417_091,
                    "",
                    "EMAIL_ADDRESS",
                    "EMAIL_ADDRESS",
                    "HTML_TYPE_UNSPECIFIED",
                    "E-mail address",
                    2,
                ),
            ],
        }
    }

    fn expected_report() -> Dict {
        match Value::from_json(EXPECTED_FEEDBACK_JSON) {
            Some(Value::Dict(dict)) => dict,
            other => panic!("the expected JSON is not a dict: {other:?}"),
        }
    }

    fn iban_event(timestamp: Time, data_type: FillDataType, country: &str) -> TriggerFillEvent {
        TriggerFillEvent {
            timestamp,
            data_type,
            associated_country_code: country.to_string(),
        }
    }

    #[test]
    fn creates_complete_report() {
        let manager = FakeManager {
            forms: vec![credit_card_form(Vec::new())],
        };
        let clock = TestClock::default();
        assert_eq!(
            fetch_autofill_feedback_data(&manager, &clock, Dict::new()),
            expected_report()
        );
    }

    #[test]
    fn includes_last_autofill_event_log_entry() {
        let clock = TestClock::default();
        let manager = FakeManager {
            forms: vec![credit_card_form(vec![iban_event(
                clock.now(),
                FillDataType::SingleFieldFillerIban,
                "",
            )])],
        };
        let mut expected = expected_report();
        let mut last_event = Dict::new();
        last_event.insert("associatedCountry".into(), Value::String(String::new()));
        last_event.insert("type".into(), Value::String("SingleFieldFillerIban".into()));
        expected.insert("lastAutofillEvent".into(), Value::Dict(last_event));
        assert_eq!(
            fetch_autofill_feedback_data(&manager, &clock, Dict::new()),
            expected
        );
    }

    #[test]
    fn does_not_include_last_autofill_event_if_it_exceeds_time_limit() {
        let clock = TestClock::default();
        let manager = FakeManager {
            forms: vec![credit_card_form(vec![iban_event(
                clock.now(),
                FillDataType::SingleFieldFillerIban,
                "",
            )])],
        };
        // Four minutes later, the event is older than the three-minute limit.
        clock.advance(TimeDelta::from_minutes(4));
        assert_eq!(
            fetch_autofill_feedback_data(&manager, &clock, Dict::new()),
            expected_report()
        );
    }

    #[test]
    fn includes_extra_logs() {
        let manager = FakeManager {
            forms: vec![credit_card_form(Vec::new())],
        };
        let clock = TestClock::default();
        let mut extra_logs = Dict::new();
        extra_logs.insert("triggerFormSignature".into(), Value::String("123".into()));
        extra_logs.insert("triggerFieldSignature".into(), Value::String("456".into()));

        let mut expected = expected_report();
        for (key, value) in extra_logs.clone() {
            expected.insert(key, value);
        }
        assert_eq!(
            fetch_autofill_feedback_data(&manager, &clock, extra_logs),
            expected
        );
    }

    #[test]
    fn last_autofill_event_is_the_latest_one() {
        let clock = TestClock::default();
        let earlier = clock.now();
        clock.advance(TimeDelta::from_secs(1));
        let later = clock.now();
        let manager = FakeManager {
            forms: vec![credit_card_form(vec![
                iban_event(later, FillDataType::AutofillAi, "US"),
                iban_event(earlier, FillDataType::SingleFieldFillerIban, "BR"),
            ])],
        };
        let report = fetch_autofill_feedback_data(&manager, &clock, Dict::new());
        let Some(Value::Dict(last_event)) = report.get("lastAutofillEvent") else {
            panic!("no lastAutofillEvent in {report:?}");
        };
        assert_eq!(
            last_event.get("type"),
            Some(&Value::String("AutofillAi".into()))
        );
        assert_eq!(
            last_event.get("associatedCountry"),
            Some(&Value::String("US".into()))
        );
    }

    #[test]
    fn extra_logs_merge_nested_dicts_recursively() {
        let mut dst = Dict::new();
        let mut inner = Dict::new();
        inner.insert("a".into(), Value::Int(1));
        dst.insert("nested".into(), Value::Dict(inner));

        let mut inner_src = Dict::new();
        inner_src.insert("b".into(), Value::Int(2));
        let mut src = Dict::new();
        src.insert("nested".into(), Value::Dict(inner_src));
        src.insert("flat".into(), Value::Bool(true));

        merge_into(&mut dst, src);

        let mut expected_inner = Dict::new();
        expected_inner.insert("a".into(), Value::Int(1));
        expected_inner.insert("b".into(), Value::Int(2));
        assert_eq!(dst.get("nested"), Some(&Value::Dict(expected_inner)));
        assert_eq!(dst.get("flat"), Some(&Value::Bool(true)));
    }

    #[test]
    fn fill_data_type_names() {
        assert_eq!(fill_data_type_str(FillDataType::Undefined), "Undefined");
        assert_eq!(
            fill_data_type_str(FillDataType::SingleFieldFillerLoyaltyCard),
            "SingleFieldFillerLoyaltyCard"
        );
        assert_eq!(
            fill_data_type_str(FillDataType::OneTimePasswordValue),
            "OneTimePasswordValue"
        );
    }
}
