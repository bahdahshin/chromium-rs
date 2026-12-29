// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/optimization_guide/core/model_execution/substitution.h`
//! and `.cc`.
//!
//! [`create_substitutions`] resolves the `SubstitutedString` expressions of a
//! config against a multimodal request, and makes the model input from the
//! results.
//!
//! Two things come from outside this file. A bitmap is turned into its mojom
//! form by the caller, as the `SkBitmap` typemap does in C++; the caller passes
//! that conversion as `bitmap_to_mojom`. The audio of a request is an
//! [`AudioBuffer`]. `DumpWithoutCrashing()` is not ported: where C++ reports an
//! unexpected condition to crash reporting, the Rust gives the same result
//! without the report.

use chromium_base::value::{Dict, Value};
use chromium_mojom::services::on_device_model::public::mojom::on_device_model::{
    AudioData, Input, InputPiece, Token,
};
use chromium_mojom::skia::public::mojom::bitmap::BitmapWithArbitraryBpp;
use chromium_proto::components::optimization_guide::proto::descriptors::ProtoField;
use chromium_proto::components::optimization_guide::proto::substitution::{
    Condition, ConditionEvaluationType, ConditionList, ControlToken, IndexExpr, MediaField,
    OperatorType, RangeExpr, StringArg, StringArg_ArgOneof, StringSubstitution, SubstitutedString,
};
use components_optimization_guide_s2::multimodal_message::{
    MultimodalMessageReadView, MultimodalProto, MultimodalType,
};
use components_optimization_guide_s4::on_device_model_execution_proto_value_utils::{
    are_values_equal, get_string_from_value,
};
use services_on_device_model_s1::chrome_ml_audio_buffer::AudioBuffer;
use third_party_api::skia::Bitmap;

/// `SubstitutionResult`: the model input made from the substitutions, and
/// whether the input context of the session should be ignored.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SubstitutionResult {
    /// The input of the model.
    pub input: Input,
    /// Whether a substitution asked for the input context to be ignored.
    pub should_ignore_input_context: bool,
}

impl SubstitutionResult {
    /// `SubstitutionResult::ToString()`.
    pub fn to_string_for_display(&self) -> String {
        on_device_input_to_string(&self.input)
    }
}

/// The result of a condition. `Stop` means a field is still pending.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ConditionResult {
    False,
    True,
    Stop,
}

fn as_result(value: bool) -> ConditionResult {
    if value {
        ConditionResult::True
    } else {
        ConditionResult::False
    }
}

/// A context for resolving substitution expressions.
struct ResolutionContext<'a, M> {
    /// The message that the expressions are resolved against.
    view: MultimodalMessageReadView<'a, M, AudioBuffer>,
    /// 0-based index of the message in the repeated field that contains it.
    /// 0 for the top level message.
    offset: i32,
}

// `ResolutionContext` is copied where C++ copies it, which is only a view and
// an integer.
impl<M> Clone for ResolutionContext<'_, M> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<M> Copy for ResolutionContext<'_, M> {}

/// `EvaluateCondition()`: whether `condition` applies based on the message.
fn evaluate_condition<M: MultimodalProto>(
    ctx: ResolutionContext<'_, M>,
    condition: &Condition,
) -> ConditionResult {
    if ctx.view.is_pending(condition.proto_field()) {
        return ConditionResult::Stop;
    }
    let Some(proto_value) = ctx.view.get_value(condition.proto_field()) else {
        return as_result(false);
    };

    if condition.operator_type == OperatorType::OPERATOR_TYPE_EQUAL_TO {
        as_result(are_values_equal(&proto_value, condition.value()))
    } else if condition.operator_type == OperatorType::OPERATOR_TYPE_NOT_EQUAL_TO {
        as_result(!are_values_equal(&proto_value, condition.value()))
    } else {
        // An unknown operator does not apply.
        as_result(false)
    }
}

/// `AndConditions()`.
fn and_conditions<M: MultimodalProto>(
    ctx: ResolutionContext<'_, M>,
    conditions: &[Condition],
) -> ConditionResult {
    for condition in conditions {
        let result = evaluate_condition(ctx, condition);
        if result != ConditionResult::True {
            return result;
        }
    }
    ConditionResult::True
}

/// `OrConditions()`.
fn or_conditions<M: MultimodalProto>(
    ctx: ResolutionContext<'_, M>,
    conditions: &[Condition],
) -> ConditionResult {
    for condition in conditions {
        let result = evaluate_condition(ctx, condition);
        if result != ConditionResult::False {
            return result;
        }
    }
    ConditionResult::False
}

/// `DoConditionsApply()`: whether `conditions` apply based on the message.
fn do_conditions_apply<M: MultimodalProto>(
    ctx: ResolutionContext<'_, M>,
    conditions: &ConditionList,
) -> ConditionResult {
    if conditions.conditions.is_empty() {
        return ConditionResult::True;
    }

    if conditions.condition_evaluation_type == ConditionEvaluationType::CONDITION_EVALUATION_TYPE_OR
    {
        or_conditions(ctx, &conditions.conditions)
    } else if conditions.condition_evaluation_type
        == ConditionEvaluationType::CONDITION_EVALUATION_TYPE_AND
    {
        and_conditions(ctx, &conditions.conditions)
    } else {
        // An unknown evaluation type does not apply.
        ConditionResult::False
    }
}

/// The error of a resolution step. `Stop` ends the substitutions early, and
/// `Failed` makes the whole input invalid.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Error {
    Ok,
    /// The config is not valid over this input.
    Failed,
    /// Terminate early due to a pending field.
    Stop,
}

/// `InputBuilder`: resolves the expressions of a config, appending their text
/// and tokens to the input.
struct InputBuilder<'b> {
    out: Input,
    should_ignore_input_context: bool,
    bitmap_to_mojom: &'b dyn Fn(&Bitmap) -> BitmapWithArbitraryBpp,
}

impl<'b> InputBuilder<'b> {
    fn new(bitmap_to_mojom: &'b dyn Fn(&Bitmap) -> BitmapWithArbitraryBpp) -> Self {
        Self {
            out: Input::default(),
            should_ignore_input_context: false,
            bitmap_to_mojom,
        }
    }

    fn result(self) -> SubstitutionResult {
        SubstitutionResult {
            input: self.out,
            should_ignore_input_context: self.should_ignore_input_context,
        }
    }

    fn add_token(&mut self, token: Token) {
        self.out.pieces.push(InputPiece::Token(token));
    }

    fn add_string(&mut self, text: &str) {
        if !text.is_empty() {
            self.out.pieces.push(InputPiece::Text(text.to_owned()));
        }
    }

    /// `ResolveProtoField()`.
    fn resolve_proto_field<M: MultimodalProto>(
        &mut self,
        ctx: ResolutionContext<'_, M>,
        field: &ProtoField,
    ) -> Error {
        if ctx.view.is_pending(field) {
            return Error::Stop;
        }
        let Some(value) = ctx.view.get_value(field) else {
            // "Invalid proto field of <type name>"
            return Error::Failed;
        };
        self.add_string(&get_string_from_value(&value));
        Error::Ok
    }

    /// `ResolveRangeExpr()`: resolves `expr` for each element of the repeated
    /// field.
    fn resolve_range_expr<M: MultimodalProto>(
        &mut self,
        ctx: ResolutionContext<'_, M>,
        expr: &RangeExpr,
    ) -> Error {
        if ctx.view.is_pending(expr.proto_field()) {
            return Error::Stop;
        }
        let Some(repeated) = ctx.view.get_repeated(expr.proto_field()) else {
            return Error::Failed;
        };
        let repeated_size = repeated.size();
        for i in 0..repeated_size {
            let Ok(index) = i32::try_from(i) else {
                return Error::Failed;
            };
            let element_ctx = ResolutionContext {
                view: repeated.get(i),
                offset: index,
            };
            let error = self.resolve_substituted_string(element_ctx, expr.expr());
            if error != Error::Ok {
                return error;
            }
        }
        if repeated.is_incomplete() {
            return Error::Stop;
        }
        Error::Ok
    }

    /// `ResolveIndexExpr()`: the index of the message, plus one when the
    /// expression is 1-based.
    fn resolve_index_expr<M>(&mut self, ctx: ResolutionContext<'_, M>, expr: &IndexExpr) -> Error {
        let index = ctx.offset.wrapping_add(i32::from(expr.one_based));
        self.add_string(&index.to_string());
        Error::Ok
    }

    /// `ResolveControlToken()`.
    fn resolve_control_token<M>(
        &mut self,
        _ctx: ResolutionContext<'_, M>,
        token: ControlToken,
    ) -> Error {
        match token {
            ControlToken::CONTROL_TOKEN_SYSTEM => self.add_token(Token::kSystem),
            ControlToken::CONTROL_TOKEN_MODEL => self.add_token(Token::kModel),
            ControlToken::CONTROL_TOKEN_USER => self.add_token(Token::kUser),
            ControlToken::CONTROL_TOKEN_END => self.add_token(Token::kEnd),
            _ => return Error::Failed,
        }
        Error::Ok
    }

    /// `ResolveMediaField()`.
    fn resolve_media_field<M: MultimodalProto>(
        &mut self,
        ctx: ResolutionContext<'_, M>,
        field: &MediaField,
    ) -> Error {
        let proto_field = field.proto_field();
        if ctx.view.is_pending(proto_field) {
            return Error::Stop;
        }
        match ctx.view.get_multimodal_type(proto_field) {
            MultimodalType::Audio => {
                let Some(audio) = ctx.view.get_audio(proto_field) else {
                    return Error::Failed;
                };
                // The values are stored in the positions of the arguments that
                // the C++ passes to the mojom `AudioData`: the sample rate, the
                // channel count, the frame count and the data.
                self.out.pieces.push(InputPiece::Audio(AudioData {
                    channel_count: audio.sample_rate_hz,
                    sample_rate: audio.num_channels,
                    frame_count: audio.num_frames,
                    data: audio.data.clone(),
                }));
                Error::Ok
            }
            MultimodalType::Image => {
                let Some(image) = ctx.view.get_image(proto_field) else {
                    return Error::Failed;
                };
                let bitmap = (self.bitmap_to_mojom)(image);
                self.out.pieces.push(InputPiece::Bitmap(bitmap));
                Error::Ok
            }
            MultimodalType::None => Error::Ok,
        }
    }

    /// `ResolveStringArg()`.
    fn resolve_string_arg<M: MultimodalProto>(
        &mut self,
        ctx: ResolutionContext<'_, M>,
        candidate: &StringArg,
    ) -> Error {
        match &candidate.arg {
            Some(StringArg_ArgOneof::RawString(text)) => {
                self.add_string(text);
                Error::Ok
            }
            Some(StringArg_ArgOneof::ProtoField(field)) => self.resolve_proto_field(ctx, field),
            Some(StringArg_ArgOneof::RangeExpr(expr)) => self.resolve_range_expr(ctx, expr),
            Some(StringArg_ArgOneof::IndexExpr(expr)) => self.resolve_index_expr(ctx, expr),
            Some(StringArg_ArgOneof::ControlToken(token)) => {
                self.resolve_control_token(ctx, *token)
            }
            Some(StringArg_ArgOneof::MediaField(field)) => self.resolve_media_field(ctx, field),
            None => Error::Failed,
        }
    }

    /// `ResolveSubstitution()`: the first candidate whose conditions apply.
    fn resolve_substitution<M: MultimodalProto>(
        &mut self,
        ctx: ResolutionContext<'_, M>,
        arg: &StringSubstitution,
    ) -> Error {
        for candidate in &arg.candidates {
            match do_conditions_apply(ctx, candidate.conditions()) {
                ConditionResult::False => continue,
                ConditionResult::Stop => return Error::Stop,
                ConditionResult::True => return self.resolve_string_arg(ctx, candidate),
            }
        }
        Error::Ok
    }

    /// `ResolveSubstitutedString()`: fills in the template of `substitution`.
    fn resolve_substituted_string<M: MultimodalProto>(
        &mut self,
        ctx: ResolutionContext<'_, M>,
        substitution: &SubstitutedString,
    ) -> Error {
        match do_conditions_apply(ctx, substitution.conditions()) {
            ConditionResult::False => return Error::Ok,
            ConditionResult::Stop => return Error::Stop,
            ConditionResult::True => {}
        }

        if substitution.should_ignore_input_context {
            self.should_ignore_input_context = true;
        }

        let templ = substitution.string_template.as_str();
        let mut substitution_idx: usize = 0;
        let mut template_idx: usize = 0;
        while let Some(offset) = templ.get(template_idx..).and_then(|rest| rest.find('%')) {
            let pos = template_idx + offset;
            self.add_string(templ.get(template_idx..pos).unwrap_or(""));
            let token = templ.get(pos..(pos + 2).min(templ.len())).unwrap_or("");
            template_idx = pos + 2;
            if token == "%%" {
                self.add_string("%");
                continue;
            }
            if token != "%s" {
                // Invalid token.
                return Error::Failed;
            }
            let Some(arg) = substitution.substitutions.get(substitution_idx) else {
                // Too many substitutions.
                return Error::Failed;
            };
            let error = self.resolve_substitution(ctx, arg);
            if error != Error::Ok {
                return error;
            }
            substitution_idx += 1;
        }
        self.add_string(templ.get(template_idx..).unwrap_or(""));
        if substitution_idx != substitution.substitutions.len() {
            // Missing substitutions.
            return Error::Failed;
        }
        Error::Ok
    }
}

/// `PlaceholderForToken()`: the text that stands for a control token in logs
/// and in the display.
fn placeholder_for_token(token: Token) -> String {
    match token {
        Token::kSystem => "<system>",
        Token::kModel => "<model>",
        Token::kUser => "<user>",
        Token::kEnd => "<end>",
        Token::kToolCall => "<tool-call>",
        Token::kToolResponse => "<tool-response>",
        Token::kThought => "<thought>",
    }
    .to_owned()
}

/// `WriteJsonForDisplay()`: the compact JSON of a value.
fn write_json_for_display(value: &Value) -> String {
    value.to_json()
}

/// `WriteJsonForDisplay()` of a dictionary.
fn write_dict_for_display(dict: &Dict) -> String {
    Value::Dict(dict.clone()).to_json()
}

/// `OnDeviceInputPieceToString()`.
///
/// # Panics
///
/// Panics on an unknown piece type, as the C++ `NOTREACHED()` ends the process.
fn on_device_input_piece_to_string(piece: &InputPiece) -> String {
    match piece {
        InputPiece::Text(text) => text.clone(),
        InputPiece::Token(token) => placeholder_for_token(*token),
        InputPiece::Bitmap(_) => "<image>".to_owned(),
        InputPiece::Audio(_) => "<audio>".to_owned(),
        InputPiece::ToolCall(call) => format!(
            "<tool-call id={} name={} arguments={}>",
            call.call_id,
            call.name,
            write_dict_for_display(&call.arguments)
        ),
        InputPiece::ToolResponse(response) => {
            // Tool responses include result or error for safety checking.
            let mut result = format!(
                "<tool-response id={} name={}",
                response.call_id, response.name
            );
            if let Some(value) = &response.result {
                result.push_str(" result=");
                result.push_str(&write_json_for_display(value));
            }
            if let Some(error_message) = &response.error_message {
                result.push_str(" error=\"");
                result.push_str(error_message);
                result.push('"');
            }
            result.push('>');
            result
        }
        InputPiece::ToolDeclaration(decl) => {
            // Tool declarations include description and schema for safety checking.
            format!(
                "<tool name={} description=\"{}\" schema={}>",
                decl.name,
                decl.description,
                write_dict_for_display(&decl.input_schema)
            )
        }
        InputPiece::UnknownType(_) => {
            panic!("NOTREACHED: unknown input piece type");
        }
    }
}

/// `OnDeviceInputToString()`: the text of an input, with the placeholders of
/// the tokens and media.
pub fn on_device_input_to_string(input: &Input) -> String {
    let mut result = String::new();
    for piece in &input.pieces {
        result.push_str(&on_device_input_piece_to_string(piece));
    }
    result
}

/// `CreateSubstitutions()`: resolves `config_substitutions` against `request`
/// and makes the model input from the results. A pending field stops the
/// resolution early, and the input is the part resolved so far. Returns
/// `None` if a substitution is not valid over the request.
///
/// `bitmap_to_mojom` gives the mojom form of a bitmap of the request.
pub fn create_substitutions<M: MultimodalProto>(
    request: MultimodalMessageReadView<'_, M, AudioBuffer>,
    config_substitutions: &[SubstitutedString],
    bitmap_to_mojom: &dyn Fn(&Bitmap) -> BitmapWithArbitraryBpp,
) -> Option<SubstitutionResult> {
    let mut builder = InputBuilder::new(bitmap_to_mojom);
    for substitution in config_substitutions {
        let error = builder.resolve_substituted_string(
            ResolutionContext {
                view: request,
                offset: 0,
            },
            substitution,
        );
        if error == Error::Stop {
            break;
        }
        if error != Error::Ok {
            return None;
        }
    }
    Some(builder.result())
}

#[cfg(test)]
pub(crate) mod fake_proto;
#[cfg(test)]
mod tests;
