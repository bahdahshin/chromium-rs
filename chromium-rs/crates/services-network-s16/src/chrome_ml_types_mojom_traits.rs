// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of services/on_device_model/public/cpp/chrome_ml_types_mojom_traits.{h,cc}.
//!
//! The three `EnumTraits` specialisations, between the `ml` enums of
//! `services-device-s1` and the mojom enums. The mojom enums are closed in
//! Rust, so the matches are exhaustive. The C++ `NOTREACHED()` after each
//! switch is therefore not needed.

use chromium_mojom::services::on_device_model::public::mojom::on_device_model::Token as MojomToken;
use chromium_mojom::services::on_device_model::public::mojom::on_device_model_service::{
    ModelBackendType as MojomModelBackendType, ModelPerformanceHint as MojomModelPerformanceHint,
};
use services_device_s1::chrome_ml_types::{ModelBackendType, ModelPerformanceHint, Token};

/// `EnumTraits<on_device_model::mojom::Token, ml::Token>`.
pub struct TokenTraits;

impl TokenTraits {
    pub fn to_mojom(input: Token) -> MojomToken {
        match input {
            Token::System => MojomToken::kSystem,
            Token::Model => MojomToken::kModel,
            Token::User => MojomToken::kUser,
            Token::End => MojomToken::kEnd,
            Token::ToolCall => MojomToken::kToolCall,
            Token::ToolResponse => MojomToken::kToolResponse,
            Token::Thought => MojomToken::kThought,
        }
    }

    pub fn from_mojom(input: MojomToken) -> Token {
        match input {
            MojomToken::kSystem => Token::System,
            MojomToken::kModel => Token::Model,
            MojomToken::kUser => Token::User,
            MojomToken::kEnd => Token::End,
            MojomToken::kToolCall => Token::ToolCall,
            MojomToken::kToolResponse => Token::ToolResponse,
            MojomToken::kThought => Token::Thought,
        }
    }
}

/// `EnumTraits<on_device_model::mojom::ModelBackendType, ml::ModelBackendType>`.
pub struct ModelBackendTypeTraits;

impl ModelBackendTypeTraits {
    pub fn to_mojom(input: ModelBackendType) -> MojomModelBackendType {
        match input {
            ModelBackendType::GpuBackend => MojomModelBackendType::kGpu,
            ModelBackendType::ApuBackend => MojomModelBackendType::kApu,
            ModelBackendType::CpuBackend => MojomModelBackendType::kCpu,
        }
    }

    pub fn from_mojom(input: MojomModelBackendType) -> ModelBackendType {
        match input {
            MojomModelBackendType::kGpu => ModelBackendType::GpuBackend,
            MojomModelBackendType::kApu => ModelBackendType::ApuBackend,
            MojomModelBackendType::kCpu => ModelBackendType::CpuBackend,
        }
    }
}

/// `EnumTraits<on_device_model::mojom::ModelPerformanceHint,
/// ml::ModelPerformanceHint>`.
pub struct ModelPerformanceHintTraits;

impl ModelPerformanceHintTraits {
    pub fn to_mojom(input: ModelPerformanceHint) -> MojomModelPerformanceHint {
        match input {
            ModelPerformanceHint::HighestQuality => MojomModelPerformanceHint::kHighestQuality,
            ModelPerformanceHint::FastestInference => MojomModelPerformanceHint::kFastestInference,
        }
    }

    pub fn from_mojom(input: MojomModelPerformanceHint) -> ModelPerformanceHint {
        match input {
            MojomModelPerformanceHint::kHighestQuality => ModelPerformanceHint::HighestQuality,
            MojomModelPerformanceHint::kFastestInference => ModelPerformanceHint::FastestInference,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn token_round_trips() {
        let all = [
            Token::System,
            Token::Model,
            Token::User,
            Token::End,
            Token::ToolCall,
            Token::ToolResponse,
            Token::Thought,
        ];
        for token in all {
            assert_eq!(TokenTraits::from_mojom(TokenTraits::to_mojom(token)), token);
        }
        assert_eq!(TokenTraits::to_mojom(Token::Thought), MojomToken::kThought);
    }

    #[test]
    fn backend_type_round_trips() {
        let all = [
            ModelBackendType::GpuBackend,
            ModelBackendType::ApuBackend,
            ModelBackendType::CpuBackend,
        ];
        for backend in all {
            assert_eq!(
                ModelBackendTypeTraits::from_mojom(ModelBackendTypeTraits::to_mojom(backend)),
                backend
            );
        }
        assert_eq!(
            ModelBackendTypeTraits::to_mojom(ModelBackendType::ApuBackend),
            MojomModelBackendType::kApu
        );
    }

    #[test]
    fn performance_hint_round_trips() {
        let all = [
            ModelPerformanceHint::HighestQuality,
            ModelPerformanceHint::FastestInference,
        ];
        for hint in all {
            assert_eq!(
                ModelPerformanceHintTraits::from_mojom(ModelPerformanceHintTraits::to_mojom(hint)),
                hint
            );
        }
    }
}
