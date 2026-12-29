// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/on_device_model/ml/chrome_ml_types.h`.

use services_on_device_model_s1::chrome_ml_audio_buffer::AudioBuffer;
use third_party_api::skia::Bitmap;

use crate::chrome_ml_tool_types::{ToolCall, ToolDeclaration, ToolResponse};

/// `ml::kMinTopK`.
pub const MIN_TOP_K: u32 = 1;
/// `ml::kMinTemperature`.
pub const MIN_TEMPERATURE: f32 = 0.0;

/// `ml::Token`: the markers of a prompt.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Token {
    /// Prefix for system text.
    System,
    /// Prefix for model text.
    Model,
    /// Prefix for user text.
    User,
    /// Ends a system, model or user section.
    End,
    /// Prefix for a tool call, which the model requests.
    ToolCall,
    /// Prefix for a tool response, which holds the results of a tool.
    ToolResponse,
    /// Prefix for model thought or reasoning text.
    Thought,
}

/// `ml::InputPiece`: one piece of the input of a model, as a `std::variant`.
#[derive(Clone, Debug, PartialEq)]
pub enum InputPiece {
    Token(Token),
    Text(String),
    /// `SkBitmap`.
    Bitmap(Bitmap),
    Audio(AudioBuffer),
    ToolDeclaration(ToolDeclaration),
    ToolCall(ToolCall),
    ToolResponse(ToolResponse),
    Bool(bool),
}

/// `ml::ModelPerformanceHint`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ModelPerformanceHint {
    HighestQuality,
    FastestInference,
}

/// `ml::ModelBackendType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ModelBackendType {
    /// The default WebGPU backend.
    GpuBackend,
    /// The APU accelerator. It is only on devices with an APU, and needs
    /// special APU model files.
    ApuBackend,
    /// The CPU backend.
    CpuBackend,
}
