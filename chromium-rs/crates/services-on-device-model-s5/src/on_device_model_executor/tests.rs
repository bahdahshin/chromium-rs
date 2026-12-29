// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of the helpers of `on_device_model_executor.cc`. The C++ has no unit
//! test file for this code. The expected values come from reading the C++.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use chromium_base::feature::FeatureList;
use chromium_base::time::TimeDelta;
use chromium_mojom::services::on_device_model::public::mojom::on_device_model as odmm;
use services_device_s1::chrome_ml_api::{
    ChromeMLGenerateOutput, ChromeMLGenerateStatus, ChromeMLToolCall,
};
use services_on_device_model_s4::sequenced_task_runner::SequencedTaskRunner;

use super::session::{convert_callback_to_fn, WeakFactory};
use super::{
    calculate_tokens_per_second, get_audio_cpu_num_threads, get_model_response_prefix,
    parse_tool_calls, schedule,
};
use services_webnn_s1::on_device_model_features::ON_DEVICE_MODEL_AUDIO_CPU_THREADS;

/// A runner that runs each task at once, on the calling thread.
struct InlineRunner;

impl SequencedTaskRunner for InlineRunner {
    fn runs_tasks_in_current_sequence(&self) -> bool {
        true
    }

    fn post_task(&self, task: Box<dyn FnOnce()>) {
        task();
    }
}

fn tool_call_output(arguments_json: &str) -> ChromeMLGenerateOutput {
    ChromeMLGenerateOutput {
        status: ChromeMLGenerateStatus::InProgress,
        text: None,
        thought: None,
        tool_calls: vec![ChromeMLToolCall {
            call_id: "call-1".to_owned(),
            name: "lookup".to_owned(),
            arguments_json: arguments_json.to_owned(),
        }],
        tokens_decoded: 0,
    }
}

#[test]
fn model_response_prefix_needs_a_model_token_before_a_text_piece() {
    let model_then_text = vec![
        odmm::InputPiece::Token(odmm::Token::kModel),
        odmm::InputPiece::Text("hello".to_owned()),
    ];
    assert_eq!(
        get_model_response_prefix(&model_then_text),
        Some("hello".to_owned())
    );

    let user_then_text = vec![
        odmm::InputPiece::Token(odmm::Token::kUser),
        odmm::InputPiece::Text("hello".to_owned()),
    ];
    assert_eq!(get_model_response_prefix(&user_then_text), None);

    let model_then_token = vec![
        odmm::InputPiece::Token(odmm::Token::kModel),
        odmm::InputPiece::Token(odmm::Token::kUser),
    ];
    assert_eq!(get_model_response_prefix(&model_then_token), None);

    let single = vec![odmm::InputPiece::Text("hello".to_owned())];
    assert_eq!(get_model_response_prefix(&single), None);
}

#[test]
fn tokens_per_second_is_float_arithmetic_truncated_to_an_int() {
    // 1024 / 2^20 is exact in binary, and 976.5625 truncates to 976.
    assert_eq!(
        calculate_tokens_per_second(1024, TimeDelta::from_micros(1_048_576)),
        976
    );
    assert_eq!(calculate_tokens_per_second(5, TimeDelta::ZERO), 0);
    assert_eq!(
        calculate_tokens_per_second(5, TimeDelta::from_micros(-1)),
        0
    );
}

#[test]
fn audio_cpu_threads_need_the_feature_and_are_clamped() {
    let mut features = FeatureList::default();
    features.set_param(&ON_DEVICE_MODEL_AUDIO_CPU_THREADS, "num_threads", "40");
    // The feature is off by default, so the backend default (0) is kept.
    assert_eq!(get_audio_cpu_num_threads(&features), 0);

    features.set_enabled(&ON_DEVICE_MODEL_AUDIO_CPU_THREADS, true);
    assert_eq!(get_audio_cpu_num_threads(&features), 16);

    features.set_param(&ON_DEVICE_MODEL_AUDIO_CPU_THREADS, "num_threads", "-3");
    assert_eq!(get_audio_cpu_num_threads(&features), 0);

    features.set_param(&ON_DEVICE_MODEL_AUDIO_CPU_THREADS, "num_threads", "4");
    assert_eq!(get_audio_cpu_num_threads(&features), 4);
}

#[test]
fn tool_call_arguments_must_be_a_json_object() {
    let calls = parse_tool_calls(&tool_call_output(r#"{"city": "Paris"}"#))
        .expect("an object is valid arguments");
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].call_id, "call-1");
    assert_eq!(calls[0].name, "lookup");

    assert!(parse_tool_calls(&tool_call_output("[1, 2]")).is_none());
    assert!(parse_tool_calls(&tool_call_output("{not json")).is_none());
}

#[test]
fn invalidated_weak_pointers_stop_and_new_ones_work() {
    let value = Rc::new(RefCell::new(5_i32));
    let mut factory = WeakFactory::new(Rc::downgrade(&value));
    let old = factory.get();
    assert!(old.upgrade().is_some());

    factory.invalidate();
    assert!(old.upgrade().is_none());

    let new = factory.get();
    assert!(new.upgrade().is_some());
    drop(value);
    assert!(new.upgrade().is_none());
}

#[test]
fn a_converted_callback_runs_once_with_the_first_value() {
    let total = Rc::new(Cell::new(0_u32));
    let sink = Rc::clone(&total);
    let callback: Box<dyn FnOnce(u32)> = Box::new(move |value| sink.set(sink.get() + value));
    let function = convert_callback_to_fn(callback, Rc::new(InlineRunner));
    function(3);
    function(4);
    assert_eq!(total.get(), 3);
}

#[test]
fn schedule_runs_the_task_when_no_executor_is_registered() {
    let ran = Rc::new(Cell::new(false));
    let flag = Rc::clone(&ran);
    schedule(usize::MAX, Rc::new(move || flag.set(true)));
    assert!(ran.get());
}
