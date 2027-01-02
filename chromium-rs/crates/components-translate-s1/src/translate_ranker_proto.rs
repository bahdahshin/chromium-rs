// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The messages of `components/translate/core/browser/ranker_model.proto` and
//! `translate_ranker_model.proto`.
//!
//! The generated code of these files is not in `chromium-proto`, so the messages
//! are written here by hand, in the form of the generated code. The field
//! numbers and the types are those of the `.proto` files.

#![allow(non_camel_case_types)]

use std::collections::BTreeMap;
use std::sync::LazyLock;

use chromium_proto::wire::{self, Message};

/// `translate::RankerModelMetadata`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RankerModelMetadata {
    pub source: Option<String>,
    pub last_modified_sec: Option<i64>,
    pub cache_duration_sec: Option<i64>,
    /// Fields that this version does not know, as they were read.
    pub unknown_fields: Vec<u8>,
}

impl RankerModelMetadata {
    /// The source, or the empty string if it is not set.
    pub fn source(&self) -> &str {
        self.source.as_deref().unwrap_or("")
    }

    pub fn last_modified_sec(&self) -> i64 {
        self.last_modified_sec.unwrap_or(0)
    }

    pub fn cache_duration_sec(&self) -> i64 {
        self.cache_duration_sec.unwrap_or(0)
    }
}

impl Message for RankerModelMetadata {
    fn merge_field(
        &mut self,
        number: u32,
        wire: u8,
        r: &mut wire::Reader<'_>,
    ) -> Result<bool, wire::Error> {
        match number {
            3 => wire::get_opt::<wire::Str>(&mut self.source, 3, wire, r, &mut self.unknown_fields),
            4 => wire::get_opt::<wire::Int64>(
                &mut self.last_modified_sec,
                4,
                wire,
                r,
                &mut self.unknown_fields,
            ),
            5 => wire::get_opt::<wire::Int64>(
                &mut self.cache_duration_sec,
                5,
                wire,
                r,
                &mut self.unknown_fields,
            ),
            _ => Ok(false),
        }
    }
    fn unknown_mut(&mut self) -> &mut Vec<u8> {
        &mut self.unknown_fields
    }
    fn encode_to(&self, w: &mut Vec<u8>) {
        wire::put_opt::<wire::Str>(w, 3, &self.source);
        wire::put_opt::<wire::Int64>(w, 4, &self.last_modified_sec);
        wire::put_opt::<wire::Int64>(w, 5, &self.cache_duration_sec);
        w.extend_from_slice(&self.unknown_fields);
    }
    fn default_instance() -> &'static Self {
        static DEFAULT: LazyLock<RankerModelMetadata> =
            LazyLock::new(<RankerModelMetadata as Default>::default);
        &DEFAULT
    }
}

/// `translate::TranslateRankerModel_TranslateLogisticRegressionModel`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TranslateRankerModel_TranslateLogisticRegressionModel {
    pub threshold: Option<f32>,
    pub bias: Option<f32>,
    pub accept_ratio_weight: Option<f32>,
    pub decline_ratio_weight: Option<f32>,
    pub ignore_ratio_weight: Option<f32>,
    pub accept_count_weight: Option<f32>,
    pub decline_count_weight: Option<f32>,
    pub ignore_count_weight: Option<f32>,
    pub source_language_weight: BTreeMap<String, f32>,
    pub target_language_weight: BTreeMap<String, f32>,
    pub country_weight: BTreeMap<String, f32>,
    pub locale_weight: BTreeMap<String, f32>,
    /// Fields that this version does not know, as they were read.
    pub unknown_fields: Vec<u8>,
}

impl Message for TranslateRankerModel_TranslateLogisticRegressionModel {
    fn merge_field(
        &mut self,
        number: u32,
        wire: u8,
        r: &mut wire::Reader<'_>,
    ) -> Result<bool, wire::Error> {
        let unknown = &mut self.unknown_fields;
        match number {
            1 => wire::get_opt::<wire::Float>(&mut self.bias, 1, wire, r, unknown),
            2 => wire::get_opt::<wire::Float>(&mut self.accept_ratio_weight, 2, wire, r, unknown),
            3 => wire::get_opt::<wire::Float>(&mut self.decline_ratio_weight, 3, wire, r, unknown),
            4 => wire::get_opt::<wire::Float>(&mut self.ignore_ratio_weight, 4, wire, r, unknown),
            5 => wire::get_map::<wire::Str, wire::Float>(
                &mut self.source_language_weight,
                5,
                wire,
                r,
                unknown,
            ),
            6 => wire::get_map::<wire::Str, wire::Float>(
                &mut self.target_language_weight,
                6,
                wire,
                r,
                unknown,
            ),
            7 => wire::get_map::<wire::Str, wire::Float>(
                &mut self.country_weight,
                7,
                wire,
                r,
                unknown,
            ),
            8 => wire::get_map::<wire::Str, wire::Float>(
                &mut self.locale_weight,
                8,
                wire,
                r,
                unknown,
            ),
            9 => wire::get_opt::<wire::Float>(&mut self.accept_count_weight, 9, wire, r, unknown),
            10 => {
                wire::get_opt::<wire::Float>(&mut self.decline_count_weight, 10, wire, r, unknown)
            }
            11 => wire::get_opt::<wire::Float>(&mut self.ignore_count_weight, 11, wire, r, unknown),
            12 => wire::get_opt::<wire::Float>(&mut self.threshold, 12, wire, r, unknown),
            _ => Ok(false),
        }
    }
    fn unknown_mut(&mut self) -> &mut Vec<u8> {
        &mut self.unknown_fields
    }
    fn encode_to(&self, w: &mut Vec<u8>) {
        wire::put_opt::<wire::Float>(w, 1, &self.bias);
        wire::put_opt::<wire::Float>(w, 2, &self.accept_ratio_weight);
        wire::put_opt::<wire::Float>(w, 3, &self.decline_ratio_weight);
        wire::put_opt::<wire::Float>(w, 4, &self.ignore_ratio_weight);
        wire::put_map::<wire::Str, wire::Float>(w, 5, &self.source_language_weight);
        wire::put_map::<wire::Str, wire::Float>(w, 6, &self.target_language_weight);
        wire::put_map::<wire::Str, wire::Float>(w, 7, &self.country_weight);
        wire::put_map::<wire::Str, wire::Float>(w, 8, &self.locale_weight);
        wire::put_opt::<wire::Float>(w, 9, &self.accept_count_weight);
        wire::put_opt::<wire::Float>(w, 10, &self.decline_count_weight);
        wire::put_opt::<wire::Float>(w, 11, &self.ignore_count_weight);
        wire::put_opt::<wire::Float>(w, 12, &self.threshold);
        w.extend_from_slice(&self.unknown_fields);
    }
    fn default_instance() -> &'static Self {
        static DEFAULT: LazyLock<TranslateRankerModel_TranslateLogisticRegressionModel> =
            LazyLock::new(
                <TranslateRankerModel_TranslateLogisticRegressionModel as Default>::default,
            );
        &DEFAULT
    }
}

/// `translate::TranslateRankerModel`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TranslateRankerModel {
    pub version: Option<u32>,
    /// The `model_revision` oneof. Its only member is this field.
    pub translate_logistic_regression_model:
        Option<TranslateRankerModel_TranslateLogisticRegressionModel>,
    /// Fields that this version does not know, as they were read.
    pub unknown_fields: Vec<u8>,
}

impl Message for TranslateRankerModel {
    fn merge_field(
        &mut self,
        number: u32,
        wire: u8,
        r: &mut wire::Reader<'_>,
    ) -> Result<bool, wire::Error> {
        match number {
            1 => wire::get_opt::<wire::Uint32>(
                &mut self.version,
                1,
                wire,
                r,
                &mut self.unknown_fields,
            ),
            2 => wire::get_opt::<wire::Msg<TranslateRankerModel_TranslateLogisticRegressionModel>>(
                &mut self.translate_logistic_regression_model,
                2,
                wire,
                r,
                &mut self.unknown_fields,
            ),
            _ => Ok(false),
        }
    }
    fn unknown_mut(&mut self) -> &mut Vec<u8> {
        &mut self.unknown_fields
    }
    fn encode_to(&self, w: &mut Vec<u8>) {
        wire::put_opt::<wire::Uint32>(w, 1, &self.version);
        wire::put_opt::<wire::Msg<TranslateRankerModel_TranslateLogisticRegressionModel>>(
            w,
            2,
            &self.translate_logistic_regression_model,
        );
        w.extend_from_slice(&self.unknown_fields);
    }
    fn default_instance() -> &'static Self {
        static DEFAULT: LazyLock<TranslateRankerModel> =
            LazyLock::new(<TranslateRankerModel as Default>::default);
        &DEFAULT
    }
}

/// `translate::RankerModelProto`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RankerModelProto {
    pub metadata: Option<RankerModelMetadata>,
    /// The `model` oneof. Its only member is this field.
    pub translate: Option<TranslateRankerModel>,
    /// Fields that this version does not know, as they were read.
    pub unknown_fields: Vec<u8>,
}

impl Message for RankerModelProto {
    fn merge_field(
        &mut self,
        number: u32,
        wire: u8,
        r: &mut wire::Reader<'_>,
    ) -> Result<bool, wire::Error> {
        match number {
            1 => wire::get_opt::<wire::Msg<RankerModelMetadata>>(
                &mut self.metadata,
                1,
                wire,
                r,
                &mut self.unknown_fields,
            ),
            2 => wire::get_opt::<wire::Msg<TranslateRankerModel>>(
                &mut self.translate,
                2,
                wire,
                r,
                &mut self.unknown_fields,
            ),
            _ => Ok(false),
        }
    }
    fn unknown_mut(&mut self) -> &mut Vec<u8> {
        &mut self.unknown_fields
    }
    fn encode_to(&self, w: &mut Vec<u8>) {
        wire::put_opt::<wire::Msg<RankerModelMetadata>>(w, 1, &self.metadata);
        wire::put_opt::<wire::Msg<TranslateRankerModel>>(w, 2, &self.translate);
        w.extend_from_slice(&self.unknown_fields);
    }
    fn default_instance() -> &'static Self {
        static DEFAULT: LazyLock<RankerModelProto> =
            LazyLock::new(<RankerModelProto as Default>::default);
        &DEFAULT
    }
}
