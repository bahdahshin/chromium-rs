// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/segmentation_platform/internal/metadata/feature_query.{h,cc}`.

use chromium_proto::components::segmentation_platform::public::proto::model_metadata::CustomInput_FillPolicy;
use components_segmentation_platform_s1::internal::metadata::metadata_writer::{
    features::DefaultValue, CustomInput, SqlFeature, UMAFeature,
};

/// `kZeroDefaultValue`: the default value of a feature that has one tensor.
pub const ZERO_DEFAULT_VALUE: [f32; 1] = [0.0];

/// `FeatureQuery`: a feature of the metadata, which is either a UMA feature, a
/// SQL feature or a custom input. Only one of them is set.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FeatureQuery {
    pub uma_feature: Option<UMAFeature>,
    pub sql_feature: Option<SqlFeature>,
    pub custom_input: Option<CustomInput>,
}

impl FeatureQuery {
    /// `FeatureQuery::FromUMAFeature`.
    pub const fn from_uma_feature(uma_feature: UMAFeature) -> Self {
        Self {
            uma_feature: Some(uma_feature),
            sql_feature: None,
            custom_input: None,
        }
    }

    /// `FeatureQuery::FromSqlFeature`.
    pub const fn from_sql_feature(sql_feature: SqlFeature) -> Self {
        Self {
            uma_feature: None,
            sql_feature: Some(sql_feature),
            custom_input: None,
        }
    }

    /// `FeatureQuery::FromCustomInput`.
    pub const fn from_custom_input(custom_input: CustomInput) -> Self {
        Self {
            uma_feature: None,
            sql_feature: None,
            custom_input: Some(custom_input),
        }
    }
}

/// `CreateFeatureQueryFromCustomInputName`: a custom input query that is filled
/// from the input context, for the input `input_name`.
pub const fn create_feature_query_from_custom_input_name(input_name: &'static str) -> FeatureQuery {
    FeatureQuery::from_custom_input(CustomInput {
        tensor_length: 1,
        fill_policy: CustomInput_FillPolicy::FILL_FROM_INPUT_CONTEXT,
        default_value: DefaultValue::NotSet,
        name: Some(input_name),
        args: &[],
    })
}

/// `DEFINE_UMA_FEATURE_LATEST`: defines the `FeatureQuery` `$var` of the latest
/// value of a histogram over 28 days, with a default of zero.
#[macro_export]
macro_rules! define_uma_feature_latest {
    ($vis:vis $var_name:ident, $uma_name:expr) => {
        $vis const $var_name: $crate::internal::metadata::feature_query::FeatureQuery =
            $crate::internal::metadata::feature_query::FeatureQuery::from_uma_feature(
                components_segmentation_platform_s1::internal::metadata::metadata_writer::UMAFeature::from_value_histogram(
                    $uma_name,
                    28,
                    chromium_proto::components::segmentation_platform::public::proto::aggregation::Aggregation::LATEST_OR_DEFAULT,
                    &$crate::internal::metadata::feature_query::ZERO_DEFAULT_VALUE,
                ),
            );
    };
}

/// `DEFINE_UMA_FEATURE_COUNT`: defines the `FeatureQuery` `$var_name` of the
/// number of values of a histogram over `$days` days.
#[macro_export]
macro_rules! define_uma_feature_count {
    ($vis:vis $var_name:ident, $uma_name:expr, $days:expr) => {
        $vis const $var_name: $crate::internal::metadata::feature_query::FeatureQuery =
            $crate::internal::metadata::feature_query::FeatureQuery::from_uma_feature(
                components_segmentation_platform_s1::internal::metadata::metadata_writer::UMAFeature::from_value_histogram(
                    $uma_name,
                    $days,
                    chromium_proto::components::segmentation_platform::public::proto::aggregation::Aggregation::COUNT,
                    &[],
                ),
            );
    };
}

/// `DEFINE_UMA_FEATURE_ENUM_COUNT`: defines the `FeatureQuery` `$var_name` of
/// the counts of the enum values `$enum_ids` of a histogram over `$days` days.
/// The C++ `enum_size` is the length of `$enum_ids` here.
#[macro_export]
macro_rules! define_uma_feature_enum_count {
    ($vis:vis $var_name:ident, $uma_name:expr, $enum_ids:expr, $days:expr) => {
        $vis const $var_name: $crate::internal::metadata::feature_query::FeatureQuery =
            $crate::internal::metadata::feature_query::FeatureQuery::from_uma_feature(
                components_segmentation_platform_s1::internal::metadata::metadata_writer::UMAFeature::from_enum_histogram(
                    $uma_name,
                    $days,
                    $enum_ids,
                ),
            );
    };
}

/// `DEFINE_UMA_FEATURE_SUM`: defines the `FeatureQuery` `$var_name` of the sum
/// of the values of a histogram over `$days` days.
#[macro_export]
macro_rules! define_uma_feature_sum {
    ($vis:vis $var_name:ident, $uma_name:expr, $days:expr) => {
        $vis const $var_name: $crate::internal::metadata::feature_query::FeatureQuery =
            $crate::internal::metadata::feature_query::FeatureQuery::from_uma_feature(
                components_segmentation_platform_s1::internal::metadata::metadata_writer::UMAFeature::from_value_histogram(
                    $uma_name,
                    $days,
                    chromium_proto::components::segmentation_platform::public::proto::aggregation::Aggregation::SUM,
                    &[],
                ),
            );
    };
}

/// `DEFINE_INPUT_CONTEXT`: defines the `FeatureQuery` `$var_name` of a custom
/// input that is filled from the input context under `$input_name`.
#[macro_export]
macro_rules! define_input_context {
    ($vis:vis $var_name:ident, $input_name:expr) => {
        $vis const $var_name: $crate::internal::metadata::feature_query::FeatureQuery =
            $crate::internal::metadata::feature_query::FeatureQuery::from_custom_input(
                components_segmentation_platform_s1::internal::metadata::metadata_writer::CustomInput {
                    tensor_length: 1,
                    fill_policy: chromium_proto::components::segmentation_platform::public::proto::model_metadata::CustomInput_FillPolicy::FILL_FROM_INPUT_CONTEXT,
                    default_value: components_segmentation_platform_s1::internal::metadata::metadata_writer::DefaultValue::NotSet,
                    name: Some($input_name),
                    args: &[("name", $input_name)],
                },
            );
    };
}
