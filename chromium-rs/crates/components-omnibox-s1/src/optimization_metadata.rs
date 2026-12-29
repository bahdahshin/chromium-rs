// Copyright 2020 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/optimization_guide/core/hints/optimization_metadata.h`
//! and `.cc`.
//!
//! `ParsedMetadata<T>()` uses `ParsedAnyMetadata<T>()` from
//! `optimization_guide_util.h`. That function is ported in
//! `components-optimization-guide-s6`, where it needs the trait
//! `MessageTypeName`, which can only be implemented for a type of the same
//! crate. The proto types are in another crate, so [`ProtoTypeName`] is the
//! trait of this crate, and [`parsed_any_metadata`] does the same check.
//!
//! Differences from the C++:
//! - The `ParsedMetadata` template takes the trait [`ProtoTypeName`] instead of
//!   `std::is_convertible_v<T*, MessageLite*>`.

use chromium_base::strings::trim_ascii_whitespace;
use chromium_proto::components::optimization_guide::proto::common_types::Any;
use chromium_proto::components::optimization_guide::proto::loading_predictor_metadata::LoadingPredictorMetadata;
use chromium_proto::wire::Message;

/// A protocol buffer message with the full name it has in C++ `GetTypeName()`.
pub trait ProtoTypeName: Message {
    /// `GetTypeName()`, for example `optimization_guide.proto.LoadingPredictorMetadata`.
    fn type_name() -> &'static str;
}

impl ProtoTypeName for LoadingPredictorMetadata {
    fn type_name() -> &'static str {
        "optimization_guide.proto.LoadingPredictorMetadata"
    }
}

/// The last part of a name, split on `.` and `/`, as the C++ `base::SplitString`
/// with `TRIM_WHITESPACE` and `SPLIT_WANT_NONEMPTY` gives it.
fn last_name_part(name: &str) -> Option<&str> {
    name.split(['.', '/'])
        .map(trim_ascii_whitespace)
        .rfind(|part| !part.is_empty())
}

/// `ParsedAnyMetadata<T>(const proto::Any&)`: the message of `any_metadata` if
/// its type is `T` and its value parses as `T`. The types are compared by the
/// last part of their names.
pub fn parsed_any_metadata<T: ProtoTypeName>(any_metadata: &Any) -> Option<T> {
    // Verify type is the same. The Any type URL should be wrapped as
    // "type.googleapis.com/com.foo.Name".
    let any_type_name = last_name_part(any_metadata.type_url())?;
    let type_name = last_name_part(T::type_name())?;
    if type_name != any_type_name {
        return None;
    }
    // Return metadata if parseable.
    T::decode(any_metadata.value()).ok()
}

/// `OptimizationMetadata`: the metadata that could be attached to an
/// optimization provided by the Optimization Guide.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct OptimizationMetadata {
    /// Metadata applicable to the optimization type. Optimization types that are
    /// not specifically specified below have their metadata in this field.
    any_metadata: Option<Any>,
    /// Only applicable for the LOADING_PREDICTOR optimization type.
    loading_predictor_metadata: Option<LoadingPredictorMetadata>,
}

impl OptimizationMetadata {
    /// `ParsedMetadata<T>()`: validates that the metadata stored in
    /// `any_metadata` is of type `T` and parseable as `T`.
    pub fn parsed_metadata<T: ProtoTypeName>(&self) -> Option<T> {
        let any_metadata = self.any_metadata.as_ref()?;
        parsed_any_metadata::<T>(any_metadata)
    }

    /// `any_metadata()`.
    pub fn any_metadata(&self) -> Option<&Any> {
        self.any_metadata.as_ref()
    }

    /// `set_any_metadata(const proto::Any&)`.
    pub fn set_any_metadata(&mut self, any_metadata: Any) {
        self.any_metadata = Some(any_metadata);
    }

    /// `loading_predictor_metadata()`.
    pub fn loading_predictor_metadata(&self) -> Option<&LoadingPredictorMetadata> {
        self.loading_predictor_metadata.as_ref()
    }

    /// `set_loading_predictor_metadata(const proto::LoadingPredictorMetadata&)`.
    pub fn set_loading_predictor_metadata(
        &mut self,
        loading_predictor_metadata: LoadingPredictorMetadata,
    ) {
        self.loading_predictor_metadata = Some(loading_predictor_metadata);
    }

    /// `empty()`: whether `self` contains no metadata.
    pub fn empty(&self) -> bool {
        self.any_metadata.is_none() && self.loading_predictor_metadata.is_none()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_proto::components::optimization_guide::proto::loading_predictor_metadata::{
        Resource, ResourceType,
    };

    /// `AnyWrapProto()` from `optimization_guide_proto_util.h`, which is not in
    /// this crate. It gives the type URL and the serialized message.
    fn any_wrap_proto(metadata: &LoadingPredictorMetadata) -> Any {
        Any {
            type_url: Some(format!(
                "type.googleapis.com/{}",
                LoadingPredictorMetadata::type_name()
            )),
            value: Some(metadata.encode()),
            unknown_fields: Vec::new(),
        }
    }

    fn subresource_metadata() -> LoadingPredictorMetadata {
        LoadingPredictorMetadata {
            subresources: vec![Resource {
                url: Some("https://example.com/".to_owned()),
                resource_type: Some(ResourceType::RESOURCE_TYPE_CSS),
                preconnect_only: Some(true),
                unknown_fields: Vec::new(),
            }],
            unknown_fields: Vec::new(),
        }
    }

    #[test]
    fn parsed_metadata_any_metadata_not_populated_test() {
        let optimization_metadata = OptimizationMetadata::default();
        let parsed_metadata = optimization_metadata.parsed_metadata::<LoadingPredictorMetadata>();
        assert!(parsed_metadata.is_none());
    }

    #[test]
    fn parsed_metadata_no_type_url_test() {
        let any_metadata = Any {
            type_url: None,
            value: Some(subresource_metadata().encode()),
            unknown_fields: Vec::new(),
        };
        let mut optimization_metadata = OptimizationMetadata::default();
        optimization_metadata.set_any_metadata(any_metadata);
        let parsed_metadata = optimization_metadata.parsed_metadata::<LoadingPredictorMetadata>();
        assert!(parsed_metadata.is_none());
    }

    #[test]
    fn parsed_metadata_mismatched_type_test() {
        let any_metadata = Any {
            type_url: Some("type.googleapis.com/com.foo.Whatever".to_owned()),
            value: Some(subresource_metadata().encode()),
            unknown_fields: Vec::new(),
        };
        let mut optimization_metadata = OptimizationMetadata::default();
        optimization_metadata.set_any_metadata(any_metadata);
        let parsed_metadata = optimization_metadata.parsed_metadata::<LoadingPredictorMetadata>();
        assert!(parsed_metadata.is_none());
    }

    #[test]
    fn parsed_metadata_not_serializable_test() {
        let any_metadata = Any {
            type_url: Some("type.googleapis.com/com.foo.LoadingPredictorMetadata".to_owned()),
            value: Some(b"12345678garbage".to_vec()),
            unknown_fields: Vec::new(),
        };
        let mut optimization_metadata = OptimizationMetadata::default();
        optimization_metadata.set_any_metadata(any_metadata);
        let parsed_metadata = optimization_metadata.parsed_metadata::<LoadingPredictorMetadata>();
        assert!(parsed_metadata.is_none());
    }

    #[test]
    fn parsed_metadata_test() {
        let any_metadata = Any {
            type_url: Some("type.googleapis.com/com.foo.LoadingPredictorMetadata".to_owned()),
            value: Some(subresource_metadata().encode()),
            unknown_fields: Vec::new(),
        };
        let mut optimization_metadata = OptimizationMetadata::default();
        optimization_metadata.set_any_metadata(any_metadata);
        let parsed_metadata = optimization_metadata
            .parsed_metadata::<LoadingPredictorMetadata>()
            .expect("the type and the value match");
        assert_eq!(1, parsed_metadata.subresources.len());
        let parsed_subresource = &parsed_metadata.subresources[0];
        assert_eq!(
            Some("https://example.com/"),
            parsed_subresource.url.as_deref()
        );
        assert_eq!(
            Some(ResourceType::RESOURCE_TYPE_CSS),
            parsed_subresource.resource_type
        );
        assert_eq!(Some(true), parsed_subresource.preconnect_only);
    }

    #[test]
    fn set_any_metadata_for_testing_test() {
        let mut optimization_metadata = OptimizationMetadata::default();
        optimization_metadata.set_any_metadata(any_wrap_proto(&subresource_metadata()));
        let parsed_metadata = optimization_metadata
            .parsed_metadata::<LoadingPredictorMetadata>()
            .expect("the metadata was wrapped with its own type");
        assert_eq!(1, parsed_metadata.subresources.len());
        let parsed_subresource = &parsed_metadata.subresources[0];
        assert_eq!(
            Some("https://example.com/"),
            parsed_subresource.url.as_deref()
        );
        assert_eq!(
            Some(ResourceType::RESOURCE_TYPE_CSS),
            parsed_subresource.resource_type
        );
        assert_eq!(Some(true), parsed_subresource.preconnect_only);
    }

    #[test]
    fn empty_and_loading_predictor_metadata() {
        let mut optimization_metadata = OptimizationMetadata::default();
        assert!(optimization_metadata.empty());
        optimization_metadata.set_loading_predictor_metadata(subresource_metadata());
        assert!(!optimization_metadata.empty());
        assert!(optimization_metadata.loading_predictor_metadata().is_some());
    }
}
