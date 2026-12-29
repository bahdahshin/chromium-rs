// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of the substitution module.

use super::*;
use chromium_mojom::services::on_device_model::public::mojom::on_device_model::{
    Input, InputPiece, ToolCall,
};
use chromium_proto::components::optimization_guide::proto::descriptors::Value as ProtoValue;
use chromium_proto::components::optimization_guide::proto::descriptors::{
    ProtoDescriptor, Value_TypeOneof,
};
use components_optimization_guide_s2::multimodal_message::MultimodalMessage;
use components_optimization_guide_s2::on_device_model_execution_proto_status::ProtoStatus;
use services_on_device_model_s1::chrome_ml_audio_buffer::AudioBuffer;
use third_party_api::skia::ImageInfo;

use super::fake_proto::{FakeProto, Kind};

/// `base::test::TestMessage`: a message with one optional string `test`.
#[derive(Clone, Debug, Default, PartialEq)]
struct TestMessage {
    test: Option<String>,
}

const TEST_FIELD_TAG: i32 = 1;

impl MultimodalProto for TestMessage {
    fn type_name(&self) -> &str {
        "base.test.TestMessage"
    }

    fn new_empty(&self) -> Self {
        Self::default()
    }

    fn check_type_and_merge_from(&mut self, other: &Self) {
        if other.test.is_some() {
            self.test = other.test.clone();
        }
    }

    fn proto_value(&self, proto_field: &ProtoField) -> Option<ProtoValue> {
        let [descriptor] = proto_field.proto_descriptors.as_slice() else {
            return None;
        };
        if descriptor.tag_number != TEST_FIELD_TAG {
            return None;
        }
        let text = self.test.clone()?;
        Some(ProtoValue {
            r#type: Some(Value_TypeOneof::StringValue(text)),
            ..Default::default()
        })
    }

    fn proto_message(&self, _tag: i32) -> Option<&Self> {
        None
    }

    fn proto_mutable_message(&mut self, _tag: i32) -> Option<&mut Self> {
        None
    }

    fn proto_repeated_size(&self, _tag: i32) -> usize {
        0
    }

    fn proto_repeated_message(&self, _tag: i32, _offset: usize) -> Option<&Self> {
        None
    }

    fn proto_mutable_repeated_message(&mut self, _tag: i32, _offset: usize) -> Option<&mut Self> {
        None
    }

    fn add_proto_message(&mut self, _tag: i32) -> usize {
        0
    }

    fn set_proto_field(&mut self, tag: i32, value: &str) -> ProtoStatus {
        if tag != TEST_FIELD_TAG {
            return ProtoStatus::Error;
        }
        self.test = Some(value.to_owned());
        ProtoStatus::Ok
    }
}

/// A field path of one tag.
fn field(tag: i32) -> ProtoField {
    ProtoField {
        proto_descriptors: vec![ProtoDescriptor {
            tag_number: tag,
            unknown_fields: Vec::new(),
        }],
        unknown_fields: Vec::new(),
    }
}

fn raw_arg(text: &str) -> StringArg {
    StringArg {
        arg: Some(StringArg_ArgOneof::RawString(text.to_owned())),
        conditions: None,
        unknown_fields: Vec::new(),
    }
}

fn control_arg(token: ControlToken) -> StringArg {
    StringArg {
        arg: Some(StringArg_ArgOneof::ControlToken(token)),
        conditions: None,
        unknown_fields: Vec::new(),
    }
}

fn one_candidate(candidate: StringArg) -> StringSubstitution {
    StringSubstitution {
        candidates: vec![candidate],
        unknown_fields: Vec::new(),
    }
}

fn template(text: &str, substitutions: Vec<StringSubstitution>) -> SubstitutedString {
    SubstitutedString {
        string_template: text.to_owned(),
        substitutions,
        ..Default::default()
    }
}

/// The bitmap conversion of the tests, which no test reaches.
fn no_bitmaps(_bitmap: &Bitmap) -> BitmapWithArbitraryBpp {
    BitmapWithArbitraryBpp::default()
}

fn resolve(request: &TestMessage, subs: &[SubstitutedString]) -> Option<SubstitutionResult> {
    create_substitutions(
        MultimodalMessageReadView::without_overlay(request),
        subs,
        &no_bitmaps,
    )
}

#[test]
fn raw_string() {
    let subs = vec![template(
        "hello this is a %%%s%%",
        vec![one_candidate(raw_arg("test"))],
    )];
    let request = TestMessage {
        test: Some("some test".to_owned()),
    };
    let result = resolve(&request, &subs);

    let result = result.expect("the substitution is valid");
    assert_eq!(result.to_string_for_display(), "hello this is a %test%");
    assert!(!result.should_ignore_input_context);
}

#[test]
fn control_tokens() {
    let subs = vec![template(
        "%s%s%s%s",
        vec![
            one_candidate(control_arg(ControlToken::CONTROL_TOKEN_SYSTEM)),
            one_candidate(control_arg(ControlToken::CONTROL_TOKEN_MODEL)),
            one_candidate(control_arg(ControlToken::CONTROL_TOKEN_USER)),
            one_candidate(control_arg(ControlToken::CONTROL_TOKEN_END)),
        ],
    )];
    let request = TestMessage {
        test: Some("some test".to_owned()),
    };
    let result = resolve(&request, &subs);

    let result = result.expect("the substitution is valid");
    assert_eq!(result.to_string_for_display(), "<system><model><user><end>");
    assert!(!result.should_ignore_input_context);
}

#[test]
fn bad_template() {
    // A trailing '%' is not a valid token.
    let subs = vec![template(
        "hello this is a %s%",
        vec![one_candidate(raw_arg("test"))],
    )];
    let request = TestMessage {
        test: Some("some test".to_owned()),
    };
    assert!(resolve(&request, &subs).is_none());
}

#[test]
fn proto_field_of_the_test_message() {
    let subs = vec![SubstitutedString {
        should_ignore_input_context: true,
        ..template(
            "hello this is a test: %s %s",
            vec![
                one_candidate(StringArg {
                    arg: Some(StringArg_ArgOneof::ProtoField(field(TEST_FIELD_TAG))),
                    conditions: None,
                    unknown_fields: Vec::new(),
                }),
                one_candidate(raw_arg("inner type")),
            ],
        )
    }];
    let request = TestMessage {
        test: Some("nested".to_owned()),
    };
    let result = resolve(&request, &subs).expect("the substitution is valid");
    assert_eq!(
        result.to_string_for_display(),
        "hello this is a test: nested inner type"
    );
    assert!(result.should_ignore_input_context);
}

#[test]
fn bad_proto_field_of_test_message() {
    // The field is not set in the message, so the proto field is invalid.
    let subs = vec![template(
        "hello this is a test: %s",
        vec![one_candidate(StringArg {
            arg: Some(StringArg_ArgOneof::ProtoField(field(TEST_FIELD_TAG))),
            conditions: None,
            unknown_fields: Vec::new(),
        })],
    )];
    let request = TestMessage::default();
    assert!(resolve(&request, &subs).is_none());
}

#[test]
fn set_proto_field_round_trip() {
    let mut message = TestMessage::default();
    assert_eq!(
        message.set_proto_field(TEST_FIELD_TAG, "x"),
        ProtoStatus::Ok
    );
    assert_eq!(message.set_proto_field(99, "y"), ProtoStatus::Error);
    assert_eq!(message.test.as_deref(), Some("x"));
}

#[test]
fn placeholders_of_all_tokens() {
    assert_eq!(placeholder_for_token(Token::kSystem), "<system>");
    assert_eq!(placeholder_for_token(Token::kThought), "<thought>");
}

#[test]
fn text_pieces_are_joined() {
    let input = Input {
        pieces: vec![
            InputPiece::Text("a".to_owned()),
            InputPiece::Token(Token::kUser),
            InputPiece::Text("b".to_owned()),
        ],
    };
    assert_eq!(on_device_input_to_string(&input), "a<user>b");
}

// The tests below port the `SubstitutionTest` and `ExampleProtoSubstitutionTest`
// cases of `substitution_unittest.cc`. Each keeps the C++ name, in snake case.
// The request messages are `FakeProto`s with the field numbers of the feature
// configs (see `fake_proto`).

const ROLE_SYSTEM: i32 = 1;
const ROLE_ASSISTANT: i32 = 2;
const ROLE_USER: i32 = 3;

/// `ProtoField({tags...})`.
fn path(tags: &[i32]) -> ProtoField {
    ProtoField {
        proto_descriptors: tags
            .iter()
            .map(|tag| ProtoDescriptor {
                tag_number: *tag,
                unknown_fields: Vec::new(),
            })
            .collect(),
        unknown_fields: Vec::new(),
    }
}

/// `StrProto()`.
fn str_value(text: &str) -> ProtoValue {
    ProtoValue {
        r#type: Some(Value_TypeOneof::StringValue(text.to_owned())),
        ..Default::default()
    }
}

/// `Int32Proto()`.
fn int32_value(number: i32) -> ProtoValue {
    ProtoValue {
        r#type: Some(Value_TypeOneof::Int32Value(number)),
        ..Default::default()
    }
}

/// `Condition(field, op, value)`.
fn condition(tags: &[i32], operator_type: OperatorType, value: ProtoValue) -> Condition {
    Condition {
        proto_field: Some(path(tags)),
        operator_type,
        value: Some(value),
        unknown_fields: Vec::new(),
    }
}

/// `ConditionList(type, conditions)`.
fn condition_list(
    condition_evaluation_type: ConditionEvaluationType,
    conditions: Vec<Condition>,
) -> ConditionList {
    ConditionList {
        condition_evaluation_type,
        conditions,
        unknown_fields: Vec::new(),
    }
}

/// `EnumCaseConditionList()`: an OR of one equality on an int32 field.
fn enum_case_list(tags: &[i32], value: i32) -> ConditionList {
    condition_list(
        ConditionEvaluationType::CONDITION_EVALUATION_TYPE_OR,
        vec![condition(
            tags,
            OperatorType::OPERATOR_TYPE_EQUAL_TO,
            int32_value(value),
        )],
    )
}

/// `EnumCase(field, value, arg)`: the argument, if the field is equal to value.
fn enum_case(tags: &[i32], value: i32, arg: StringArg) -> StringArg {
    with_conditions(
        arg,
        condition_list(
            ConditionEvaluationType::CONDITION_EVALUATION_TYPE_AND,
            vec![condition(
                tags,
                OperatorType::OPERATOR_TYPE_EQUAL_TO,
                int32_value(value),
            )],
        ),
    )
}

fn with_conditions(mut arg: StringArg, conditions: ConditionList) -> StringArg {
    arg.conditions = Some(conditions);
    arg
}

/// `StringArg(ProtoField)`.
fn proto_arg(tags: &[i32]) -> StringArg {
    StringArg {
        arg: Some(StringArg_ArgOneof::ProtoField(path(tags))),
        conditions: None,
        unknown_fields: Vec::new(),
    }
}

/// `RangeExprArg(ProtoField, expr)`.
fn range_arg(tags: &[i32], expr: SubstitutedString) -> StringArg {
    StringArg {
        arg: Some(StringArg_ArgOneof::RangeExpr(Box::new(RangeExpr {
            proto_field: Some(path(tags)),
            expr: Some(Box::new(expr)),
            unknown_fields: Vec::new(),
        }))),
        conditions: None,
        unknown_fields: Vec::new(),
    }
}

/// `IndexExprArg(one_based)`.
fn index_arg(one_based: bool) -> StringArg {
    StringArg {
        arg: Some(StringArg_ArgOneof::IndexExpr(IndexExpr {
            one_based,
            unknown_fields: Vec::new(),
        })),
        conditions: None,
        unknown_fields: Vec::new(),
    }
}

/// `MediaFieldArg(tags)`.
fn media_arg(tags: &[i32]) -> StringArg {
    StringArg {
        arg: Some(StringArg_ArgOneof::MediaField(MediaField {
            proto_field: Some(path(tags)),
            unknown_fields: Vec::new(),
        })),
        conditions: None,
        unknown_fields: Vec::new(),
    }
}

/// `Candidates({...})`.
fn candidates(candidates: Vec<StringArg>) -> StringSubstitution {
    StringSubstitution {
        candidates,
        unknown_fields: Vec::new(),
    }
}

/// `Always(arg)`.
fn always(arg: StringArg) -> StringSubstitution {
    candidates(vec![arg])
}

/// `Just(sub)`.
fn just(sub: StringSubstitution) -> SubstitutedString {
    template("%s", vec![sub])
}

/// `ConditionCheckExpr(name, conditions)`.
fn condition_check_expr(name: &str, conditions: ConditionList) -> SubstitutedString {
    template(
        "Cond: %s %s ",
        vec![
            one_candidate(raw_arg(name)),
            candidates(vec![
                with_conditions(raw_arg("matched"), conditions),
                raw_arg("not_matched"),
            ]),
        ],
    )
}

/// `RolePrompt(role, content)`.
fn role_prompt(role: i32, content: &str) -> FakeProto {
    FakeProto::new(Kind::PromptApiPrompt)
        .with_int32(&[1], role)
        .with_string(&[2], content)
}

/// `ResolvePromptApiPrompt()`.
fn resolve_prompt_api_prompt() -> SubstitutedString {
    template(
        "%s%s%s",
        vec![
            candidates(vec![
                with_conditions(
                    control_arg(ControlToken::CONTROL_TOKEN_SYSTEM),
                    enum_case_list(&[1], ROLE_SYSTEM),
                ),
                with_conditions(
                    control_arg(ControlToken::CONTROL_TOKEN_USER),
                    enum_case_list(&[1], ROLE_USER),
                ),
                control_arg(ControlToken::CONTROL_TOKEN_MODEL),
            ]),
            always(proto_arg(&[2])),
            always(control_arg(ControlToken::CONTROL_TOKEN_END)),
        ],
    )
}

/// `PromptApiConfig()`.
fn prompt_api_config() -> Vec<SubstitutedString> {
    vec![template(
        "%s%s%s%s",
        vec![
            always(range_arg(&[1], resolve_prompt_api_prompt())),
            always(range_arg(&[2], resolve_prompt_api_prompt())),
            always(range_arg(&[3], resolve_prompt_api_prompt())),
            always(control_arg(ControlToken::CONTROL_TOKEN_MODEL)),
        ],
    )]
}

/// `CreateSubstitutions()` over a message without an overlay.
fn resolve_fake(request: &FakeProto, subs: &[SubstitutedString]) -> Option<SubstitutionResult> {
    create_substitutions(
        MultimodalMessageReadView::without_overlay(request),
        subs,
        &no_bitmaps,
    )
}

/// `PassagesExpr(expr)`: "Tabs: E,E," for an `expr` of "E".
fn passages_expr(expr: StringSubstitution) -> SubstitutedString {
    template(
        "Tabs: %s",
        vec![always(range_arg(&[2], template("%s,", vec![expr])))],
    )
}

/// `TwoPassageRequest()`.
fn two_passage_request() -> FakeProto {
    FakeProto::new(Kind::HistoryAnswer)
        .with_repeated(
            2,
            FakeProto::new(Kind::Passage)
                .with_string(&[1], "tabA")
                .with_string(&[3], "10"),
        )
        .with_repeated(
            2,
            FakeProto::new(Kind::Passage)
                .with_string(&[1], "tabB")
                .with_string(&[3], "20"),
        )
}

#[test]
fn proto_field() {
    let subs = vec![SubstitutedString {
        string_template: "hello this is a test: %s %s".to_owned(),
        should_ignore_input_context: true,
        substitutions: vec![always(proto_arg(&[3, 2])), always(proto_arg(&[7, 1]))],
        ..Default::default()
    }];
    let request = FakeProto::new(Kind::Compose)
        .with_string(&[3, 2], "nested")
        .with_string(&[7, 1], "inner type");
    let result = resolve_fake(&request, &subs).expect("the substitution is valid");
    assert_eq!(
        result.to_string_for_display(),
        "hello this is a test: nested inner type"
    );
    assert!(result.should_ignore_input_context);
}

#[test]
fn bad_proto_field() {
    let subs = vec![template(
        "hello this is a test: %s",
        vec![always(proto_arg(&[10000]))],
    )];
    let request = FakeProto::new(Kind::Compose).with_string(&[3, 2], "nested");
    assert!(resolve_fake(&request, &subs).is_none());
}

#[test]
fn conditions() {
    // COMPOSE_LONGER == 2. The tone is not set, so it is 0 (unspecified).
    let request = FakeProto::new(Kind::Compose).with_int32(&[8, 3], 2);

    let length_is_2 = condition(
        &[8, 3],
        OperatorType::OPERATOR_TYPE_EQUAL_TO,
        int32_value(2),
    );
    let tone_not_1 = condition(
        &[8, 2],
        OperatorType::OPERATOR_TYPE_NOT_EQUAL_TO,
        int32_value(1),
    );
    let length_is_1 = condition(
        &[8, 3],
        OperatorType::OPERATOR_TYPE_EQUAL_TO,
        int32_value(1),
    );
    let tone_is_1 = condition(
        &[8, 2],
        OperatorType::OPERATOR_TYPE_EQUAL_TO,
        int32_value(1),
    );

    let or = ConditionEvaluationType::CONDITION_EVALUATION_TYPE_OR;
    let and = ConditionEvaluationType::CONDITION_EVALUATION_TYPE_AND;
    let dropped = SubstitutedString {
        string_template: "dropped_expr".to_owned(),
        should_ignore_input_context: true,
        conditions: Some(condition_list(and, vec![length_is_1.clone()])),
        ..Default::default()
    };
    let kept = SubstitutedString {
        string_template: "kept_expr".to_owned(),
        conditions: Some(condition_list(and, vec![length_is_2.clone()])),
        ..Default::default()
    };
    let subs = vec![
        condition_check_expr(
            "false_or_false",
            condition_list(or, vec![tone_is_1.clone(), length_is_1.clone()]),
        ),
        condition_check_expr(
            "false_or_true",
            condition_list(or, vec![tone_is_1.clone(), length_is_2.clone()]),
        ),
        condition_check_expr(
            "false_and_true",
            condition_list(and, vec![length_is_1.clone(), tone_not_1.clone()]),
        ),
        condition_check_expr(
            "true_and_true",
            condition_list(and, vec![length_is_2.clone(), tone_not_1.clone()]),
        ),
        dropped,
        kept,
    ];

    let result = resolve_fake(&request, &subs).expect("the substitution is valid");
    assert_eq!(
        result.to_string_for_display(),
        "Cond: false_or_false not_matched \
         Cond: false_or_true matched \
         Cond: false_and_true not_matched \
         Cond: true_and_true matched \
         kept_expr"
    );
    assert!(!result.should_ignore_input_context);
}

#[test]
fn repeated_raw_field() {
    let subs = vec![passages_expr(candidates(vec![raw_arg("E")]))];
    let request = two_passage_request();
    let result = resolve_fake(&request, &subs).expect("the substitution is valid");
    assert_eq!(result.to_string_for_display(), "Tabs: E,E,");
    assert!(!result.should_ignore_input_context);
}

#[test]
fn repeated_proto_field() {
    let subs = vec![passages_expr(candidates(vec![proto_arg(&[1])]))];
    let request = two_passage_request();
    let result = resolve_fake(&request, &subs).expect("the substitution is valid");
    assert_eq!(result.to_string_for_display(), "Tabs: tabA,tabB,");
    assert!(!result.should_ignore_input_context);
}

#[test]
fn repeated_zero_based_index_field() {
    let subs = vec![passages_expr(candidates(vec![index_arg(false)]))];
    let request = two_passage_request();
    let result = resolve_fake(&request, &subs).expect("the substitution is valid");
    assert_eq!(result.to_string_for_display(), "Tabs: 0,1,");
    assert!(!result.should_ignore_input_context);
}

#[test]
fn repeated_one_based_index_field() {
    let subs = vec![passages_expr(candidates(vec![index_arg(true)]))];
    let request = two_passage_request();
    let result = resolve_fake(&request, &subs).expect("the substitution is valid");
    assert_eq!(result.to_string_for_display(), "Tabs: 1,2,");
    assert!(!result.should_ignore_input_context);
}

#[test]
fn repeated_condition() {
    let ten = with_conditions(
        raw_arg("Ten"),
        condition_list(
            ConditionEvaluationType::CONDITION_EVALUATION_TYPE_OR,
            vec![condition(
                &[3],
                OperatorType::OPERATOR_TYPE_EQUAL_TO,
                str_value("10"),
            )],
        ),
    );
    let subs = vec![passages_expr(candidates(vec![ten, raw_arg("NotTen")]))];
    let request = two_passage_request();
    let result = resolve_fake(&request, &subs).expect("the substitution is valid");
    assert_eq!(result.to_string_for_display(), "Tabs: Ten,NotTen,");
    assert!(!result.should_ignore_input_context);
}

#[test]
fn prompt_api_n_shot() {
    // https://github.com/explainers-by-googlers/prompt-api?tab=readme-ov-file#n-shot-prompting
    let request = FakeProto::new(Kind::PromptApi)
        .with_repeated(
            1,
            role_prompt(
                ROLE_SYSTEM,
                "Predict up to 5 emojis as a response to a comment. Output emojis, comma-separated.",
            ),
        )
        .with_repeated(1, role_prompt(ROLE_USER, "This is amazing!"))
        .with_repeated(1, role_prompt(ROLE_ASSISTANT, "❤️, ➕"))
        .with_repeated(1, role_prompt(ROLE_USER, "LGTM"))
        .with_repeated(1, role_prompt(ROLE_ASSISTANT, "👍, 🚢"))
        .with_repeated(3, role_prompt(ROLE_USER, "Back to the drawing board"));
    let result = resolve_fake(&request, &prompt_api_config()).expect("the substitution is valid");
    assert_eq!(
        result.to_string_for_display(),
        "<system>Predict up to 5 emojis as a response to a comment. Output \
         emojis, comma-separated.<end>\
         <user>This is amazing!<end>\
         <model>❤️, ➕<end>\
         <user>LGTM<end>\
         <model>👍, 🚢<end>\
         <user>Back to the drawing board<end>\
         <model>"
    );
}

#[test]
fn prompt_api_persistence() {
    // https://github.com/explainers-by-googlers/prompt-api#session-persistence-and-cloning
    let request = FakeProto::new(Kind::PromptApi)
        .with_repeated(
            1,
            role_prompt(
                ROLE_SYSTEM,
                "You are a friendly, helpful assistant specialized in clothing choices.",
            ),
        )
        .with_repeated(
            2,
            role_prompt(
                ROLE_USER,
                "What should I wear today? It's sunny and I'm unsure between a t-shirt and a polo.",
            ),
        )
        .with_repeated(2, role_prompt(ROLE_ASSISTANT, "Wear the t-shirt!"))
        .with_repeated(
            3,
            role_prompt(
                ROLE_USER,
                "That sounds great, but oh no, it's actually going to rain! New advice??",
            ),
        );
    let result = resolve_fake(&request, &prompt_api_config()).expect("the substitution is valid");
    assert_eq!(
        result.to_string_for_display(),
        "<system>You are a friendly, helpful assistant specialized in \
         clothing choices.<end>\
         <user>What should I wear today? It's sunny and I'm unsure between \
         a t-shirt and a polo.<end>\
         <model>Wear the t-shirt!<end>\
         <user>That sounds great, but oh no, it's actually going to rain! \
         New advice??<end>\
         <model>"
    );
}

/// `MediaSubstitutionConfig()`: the media of `nested1`.
fn media_substitution_config() -> Vec<SubstitutedString> {
    vec![template("%s", vec![always(media_arg(&[4, 4]))])]
}

/// `CreateBlackSkBitmap(width, height)`: a bitmap with no pixels set.
fn bitmap(width: i32, height: i32) -> Bitmap {
    Bitmap::new(ImageInfo::n32_premul(width, height)).expect("a bitmap of the test size")
}

fn example_request() -> MultimodalMessage<FakeProto, AudioBuffer> {
    MultimodalMessage::from_initial_message(&FakeProto::new(Kind::ExampleRequest))
}

#[test]
fn image() {
    let mut request = example_request();
    request
        .edit()
        .get_mutable_message(4)
        .set_image(4, bitmap(1, 1));
    let result = create_substitutions(request.read(), &media_substitution_config(), &no_bitmaps)
        .expect("the substitution is valid");
    assert_eq!(result.to_string_for_display(), "<image>");
}

#[test]
fn audio() {
    let mut request = example_request();
    request.edit().get_mutable_message(4).set_audio(
        4,
        AudioBuffer {
            sample_rate_hz: 60,
            num_channels: 1,
            num_frames: 1,
            data: Vec::new(),
        },
    );
    let result = create_substitutions(request.read(), &media_substitution_config(), &no_bitmaps)
        .expect("the substitution is valid");
    assert_eq!(result.to_string_for_display(), "<audio>");
}

#[test]
fn excludes_empty_pieces() {
    // We should not omit pieces for empty strings, so that empty outputs
    // can be filtered.
    let subs = vec![template(
        "%s%s%s",
        vec![
            // An empty range.
            always(range_arg(&[6], template("item", Vec::new()))),
            // An empty string field.
            always(proto_arg(&[2])),
            // An empty raw string.
            one_candidate(raw_arg("")),
        ],
    )];
    let request = example_request();
    let result = create_substitutions(request.read(), &subs, &no_bitmaps)
        .expect("the substitution is valid");
    assert_eq!(result.to_string_for_display(), "");
    assert_eq!(result.input.pieces.len(), 0);
}

/// `BlockCheck(sub)`: "waiting" and "complete" around `sub`.
fn block_check(sub: StringSubstitution) -> Vec<SubstitutedString> {
    vec![template(
        "%s for...%s...%s",
        vec![
            one_candidate(raw_arg("waiting")),
            sub,
            one_candidate(raw_arg("complete")),
        ],
    )]
}

/// `BlockCheckRepeatedSubstitution()`.
fn block_check_repeated_substitution() -> Vec<SubstitutedString> {
    block_check(always(range_arg(&[6], just(always(proto_arg(&[2]))))))
}

/// `RepeatedMessage()`: three elements "A", "B" and "C".
fn repeated_message() -> MultimodalMessage<FakeProto, AudioBuffer> {
    let mut message = example_request();
    for text in ["A", "B", "C"] {
        message
            .edit()
            .mutable_repeated_field(6)
            .add()
            .set_string(2, text);
    }
    message
}

#[test]
fn block_on_pending_field() {
    let subs = block_check(always(proto_arg(&[2])));
    let mut request = example_request();
    request.edit().mark_pending(2, true);
    let result = create_substitutions(request.read(), &subs, &no_bitmaps)
        .expect("the substitution is valid");
    assert_eq!(result.to_string_for_display(), "waiting for...");
}

#[test]
fn block_on_pending_media_field() {
    let subs = block_check(always(media_arg(&[4, 4])));
    let mut request = example_request();
    request.edit().mark_pending(4, true);
    let result = create_substitutions(request.read(), &subs, &no_bitmaps)
        .expect("the substitution is valid");
    assert_eq!(result.to_string_for_display(), "waiting for...");
}

#[test]
fn block_on_pending_field_in_condition() {
    let subs = block_check(candidates(vec![
        enum_case(&[3], 0, raw_arg("maybe_value")),
        raw_arg("fallback_value"),
    ]));
    let mut request = example_request();
    request.edit().mark_pending(3, true);
    let result = create_substitutions(request.read(), &subs, &no_bitmaps)
        .expect("the substitution is valid");
    assert_eq!(result.to_string_for_display(), "waiting for...");
}

#[test]
fn block_on_pending_repeated() {
    let subs = block_check_repeated_substitution();
    let mut request = repeated_message();
    request.edit().mark_pending(6, true);
    let result = create_substitutions(request.read(), &subs, &no_bitmaps)
        .expect("the substitution is valid");
    assert_eq!(result.to_string_for_display(), "waiting for...");
}

#[test]
fn block_on_pending_field_in_repeated() {
    let subs = block_check_repeated_substitution();
    let mut request = repeated_message();
    request
        .edit()
        .mutable_repeated_field(6)
        .get(1)
        .mark_pending(2, true);
    let result = create_substitutions(request.read(), &subs, &no_bitmaps)
        .expect("the substitution is valid");
    assert_eq!(result.to_string_for_display(), "waiting for...A");
}

#[test]
fn block_on_incomplete_repeated() {
    let subs = block_check_repeated_substitution();
    let mut request = repeated_message();
    request
        .edit()
        .mutable_repeated_field(6)
        .mark_incomplete(true);
    let result = create_substitutions(request.read(), &subs, &no_bitmaps)
        .expect("the substitution is valid");
    assert_eq!(result.to_string_for_display(), "waiting for...ABC");
}

#[test]
fn on_device_input_to_string_tool_call() {
    let mut arguments = Dict::new();
    arguments.insert("city".to_owned(), Value::String("Paris".to_owned()));
    let input = Input {
        pieces: vec![InputPiece::ToolCall(ToolCall {
            call_id: "call-1".to_owned(),
            name: "get_weather".to_owned(),
            arguments,
        })],
    };
    assert_eq!(
        on_device_input_to_string(&input),
        r#"<tool-call id=call-1 name=get_weather arguments={"city":"Paris"}>"#
    );
}

#[test]
fn merge_clears_pending_fields() {
    let subs = block_check(always(proto_arg(&[2])));
    let mut request = example_request();
    request.edit().mark_pending(2, true);

    // Before the merge, it blocks because the field is marked pending.
    let pending_result = create_substitutions(request.read(), &subs, &no_bitmaps)
        .expect("the substitution is valid");
    assert_eq!(pending_result.to_string_for_display(), "waiting for...");

    // Merge an execution proto with the string field populated.
    let execution_proto = FakeProto::new(Kind::ExampleRequest).with_string(&[2], "execution_value");
    let merged = request.merge(&execution_proto);

    // After the merge, the pending mark is cleared and the field is evaluated.
    let merged_result =
        create_substitutions(merged.read(), &subs, &no_bitmaps).expect("the substitution is valid");
    assert_eq!(
        merged_result.to_string_for_display(),
        "waiting for...execution_value...complete"
    );
}
