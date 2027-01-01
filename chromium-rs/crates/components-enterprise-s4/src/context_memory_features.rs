// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/personal_context/core/context_memory_features.h` and `.cc`.

use chromium_proto::components::personal_context::proto::context_memory_service::ContextMemoryFeature;

/// `personal_context::GetStringNameForContextMemoryFeature`.
///
/// The names must stay in sync with the ContextMemoryFeature variant in
/// personal_context/histograms.xml. The sentinel values and any value that
/// the proto does not define give `""`.
pub fn get_string_name_for_context_memory_feature(feature: ContextMemoryFeature) -> &'static str {
    match feature {
        ContextMemoryFeature::CONTEXT_MEMORY_FEATURE_AMBIENT_AUTOFILL => "AmbientAutofill",
        ContextMemoryFeature::CONTEXT_MEMORY_FEATURE_UNSPECIFIED => "Unspecified",
        ContextMemoryFeature::CONTEXT_MEMORY_FEATURE_AUTO_TODOS => "AutoTodos",
        ContextMemoryFeature::CONTEXT_MEMORY_FEATURE_SMART_SEARCH => "SmartSearch",
        ContextMemoryFeature::CONTEXT_MEMORY_FEATURE_KNOWLEDGE_VAULT => "KnowledgeVault",
        ContextMemoryFeature::CONTEXT_MEMORY_FEATURE_PROJECT_RESUME => "ProjectResume",
        _ => "",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_of_known_features() {
        assert_eq!(
            get_string_name_for_context_memory_feature(
                ContextMemoryFeature::CONTEXT_MEMORY_FEATURE_AMBIENT_AUTOFILL
            ),
            "AmbientAutofill"
        );
        assert_eq!(
            get_string_name_for_context_memory_feature(
                ContextMemoryFeature::CONTEXT_MEMORY_FEATURE_UNSPECIFIED
            ),
            "Unspecified"
        );
        assert_eq!(
            get_string_name_for_context_memory_feature(
                ContextMemoryFeature::CONTEXT_MEMORY_FEATURE_PROJECT_RESUME
            ),
            "ProjectResume"
        );
    }

    #[test]
    fn sentinel_values_give_empty_name() {
        assert_eq!(
            get_string_name_for_context_memory_feature(ContextMemoryFeature(-1)),
            ""
        );
        assert_eq!(
            get_string_name_for_context_memory_feature(ContextMemoryFeature(i32::MAX)),
            ""
        );
    }
}
