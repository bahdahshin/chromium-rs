// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/omnibox/browser/fusebox_action_mojo_utils.{h,cc}`.
//!
//! The C++ function returns a Mojo pointer. This port returns the Mojo struct
//! by value. Mojo enums that are not known to this build are left unset, where
//! C++ either keeps the unknown value (`preferred_inventory`) or asserts
//! (`preselected_input_source`, `searchbox_override`, `searchbox_tutorial`).

use chromium_mojom::components::omnibox::browser::fusebox_action::{
    FuseboxAction, InputSource, QueryActionOverride, SearchboxOverride, SearchboxTutorial,
    SuggestInventory,
};
use chromium_proto::third_party::omnibox_proto::suggest_template_info::SuggestTemplateInfo_FuseboxAction;

/// `fusebox_action::SyncFuseboxActionProtoToMojo(proto)`: converts the Fusebox
/// action of a suggest template to its Mojo form. Fields that are not set in
/// `proto` stay unset in the result, except the query action override, which is
/// `kPaste` when it is unset or unknown.
pub fn sync_fusebox_action_proto_to_mojo(
    proto: &SuggestTemplateInfo_FuseboxAction,
) -> FuseboxAction {
    // Unset and unknown values keep the Mojo default, kPaste, which opens the
    // composebox with the query as Chrome already did for unset values.
    let mut mojo_action = FuseboxAction {
        query_action_override: QueryActionOverride::kPaste,
        ..Default::default()
    };

    if let Some(tool) = proto.preselected_tool {
        mojo_action.preselected_tool = Some(tool.0);
    }
    if let Some(inventory) = proto.preferred_inventory {
        mojo_action.preferred_inventory = SuggestInventory::from_i32(inventory.0);
    }
    if let Some(model) = proto.preselected_model {
        mojo_action.preselected_model = Some(model.0);
    }
    if let Some(source) = proto.preselected_input_source {
        mojo_action.preselected_input_source = InputSource::from_i32(source.0);
    }
    if let Some(query_action) = proto.query_action_override {
        if let Some(value) = QueryActionOverride::from_i32(query_action.0) {
            mojo_action.query_action_override = value;
        }
    }
    if let Some(searchbox) = proto.searchbox_override {
        mojo_action.searchbox_override = SearchboxOverride::from_i32(searchbox.0);
    }
    if let Some(tutorial) = proto.searchbox_tutorial {
        mojo_action.searchbox_tutorial = SearchboxTutorial::from_i32(tutorial.0);
    }

    mojo_action
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_proto::third_party::omnibox_proto::input_source::InputSource as ProtoInputSource;
    use chromium_proto::third_party::omnibox_proto::model_mode::ModelMode;
    use chromium_proto::third_party::omnibox_proto::searchbox_tutorial::SearchboxTutorial as ProtoSearchboxTutorial;
    use chromium_proto::third_party::omnibox_proto::suggest_inventory::SuggestInventory as ProtoSuggestInventory;
    use chromium_proto::third_party::omnibox_proto::suggest_template_info::SuggestTemplateInfo_FuseboxAction_QueryActionOverride as ProtoQueryActionOverride;
    use chromium_proto::third_party::omnibox_proto::suggest_template_info::SuggestTemplateInfo_FuseboxAction_SearchboxOverride as ProtoSearchboxOverride;
    use chromium_proto::third_party::omnibox_proto::tool_mode::ToolMode;
    use chromium_proto::wire::Message as _;

    #[test]
    fn converts_all_proto_fields_to_mojo() {
        let proto = SuggestTemplateInfo_FuseboxAction {
            preselected_tool: Some(ToolMode::TOOL_MODE_CANVAS),
            preferred_inventory: Some(ProtoSuggestInventory(0)),
            preselected_model: Some(ModelMode::MODEL_MODE_GEMINI_PRO),
            preselected_input_source: Some(ProtoInputSource(1)),
            query_action_override: Some(ProtoQueryActionOverride(1)),
            searchbox_override: Some(ProtoSearchboxOverride(2)),
            searchbox_tutorial: Some(ProtoSearchboxTutorial(1)),
            ..Default::default()
        };
        let mojo_action = sync_fusebox_action_proto_to_mojo(&proto);
        assert_eq!(mojo_action.preselected_tool, Some(2));
        assert_eq!(
            mojo_action.preferred_inventory,
            Some(SuggestInventory::kDefault)
        );
        assert_eq!(mojo_action.preselected_model, Some(2));
        assert_eq!(
            mojo_action.preselected_input_source,
            Some(InputSource::kInputSourceGallery)
        );
        assert_eq!(
            mojo_action.query_action_override,
            QueryActionOverride::kPaste
        );
        assert_eq!(
            mojo_action.searchbox_override,
            Some(SearchboxOverride::kComposebox)
        );
        assert_eq!(
            mojo_action.searchbox_tutorial,
            Some(SearchboxTutorial::kGlowPlusButton)
        );
    }

    #[test]
    fn missing_proto_fields_stay_null() {
        let mojo_action =
            sync_fusebox_action_proto_to_mojo(&SuggestTemplateInfo_FuseboxAction::default());
        assert_eq!(mojo_action.preselected_tool, None);
        assert_eq!(mojo_action.preferred_inventory, None);
        assert_eq!(mojo_action.preselected_model, None);
        assert_eq!(mojo_action.preselected_input_source, None);
        assert_eq!(mojo_action.searchbox_override, None);
        assert_eq!(mojo_action.searchbox_tutorial, None);
    }

    #[test]
    fn missing_query_action_override_is_paste() {
        let mojo_action =
            sync_fusebox_action_proto_to_mojo(&SuggestTemplateInfo_FuseboxAction::default());
        assert_eq!(
            mojo_action.query_action_override,
            QueryActionOverride::kPaste
        );
    }

    #[test]
    fn unknown_query_action_override_is_paste() {
        // Field 5 (query_action_override) with an out-of-range varint value. proto2
        // keeps unknown enum values out of the typed field.
        let proto = SuggestTemplateInfo_FuseboxAction::decode(&[0x28, 0x63])
            .expect("the bytes are a valid message");
        assert!(!proto.has_query_action_override());
        let mojo_action = sync_fusebox_action_proto_to_mojo(&proto);
        assert_eq!(
            mojo_action.query_action_override,
            QueryActionOverride::kPaste
        );
    }

    #[test]
    fn maps_input_source_values_to_mojo() {
        let cases = [
            (0, InputSource::kInputSourceUnspecified),
            (1, InputSource::kInputSourceGallery),
            (2, InputSource::kInputSourceCamera),
            (3, InputSource::kInputSourceFilePicker),
            (4, InputSource::kInputSourceDrive),
            (5, InputSource::kInputSourceTabPicker),
            (6, InputSource::kInputSourceVoice),
        ];
        for (proto_value, mojo_value) in cases {
            let proto = SuggestTemplateInfo_FuseboxAction {
                preselected_input_source: Some(ProtoInputSource(proto_value)),
                ..Default::default()
            };
            let mojo_action = sync_fusebox_action_proto_to_mojo(&proto);
            assert_eq!(mojo_action.preselected_input_source, Some(mojo_value));
        }
    }

    #[test]
    fn maps_suggest_inventory_values_to_mojo() {
        let cases = [
            (0, SuggestInventory::kDefault),
            (1, SuggestInventory::kTravel),
            (2, SuggestInventory::kAimTakeover),
            (3, SuggestInventory::kImageGenTakeover),
            (4, SuggestInventory::kConversationStarters),
            (5, SuggestInventory::kAiHpCreateChip),
            (6, SuggestInventory::kAiHpGetItDoneChip),
            (7, SuggestInventory::kAiHpSimplifyChip),
            (8, SuggestInventory::kAiHpIfl),
            (9, SuggestInventory::kAiHpReservations),
            (10, SuggestInventory::kBrainstorm),
            (11, SuggestInventory::kHelpMeLearn),
            (12, SuggestInventory::kWriteOrEdit),
            (13, SuggestInventory::kAddFile),
            (14, SuggestInventory::kAddTab),
            (15, SuggestInventory::kAimImages),
            (16, SuggestInventory::kImageGenSeasonalPromo),
        ];
        for (proto_value, mojo_value) in cases {
            let proto = SuggestTemplateInfo_FuseboxAction {
                preferred_inventory: Some(ProtoSuggestInventory(proto_value)),
                ..Default::default()
            };
            let mojo_action = sync_fusebox_action_proto_to_mojo(&proto);
            assert_eq!(mojo_action.preferred_inventory, Some(mojo_value));
        }
    }

    #[test]
    fn maps_query_action_override_values_to_mojo() {
        let cases = [
            (0, QueryActionOverride::kDefault),
            (1, QueryActionOverride::kPaste),
            (2, QueryActionOverride::kHint),
        ];
        for (proto_value, mojo_value) in cases {
            let proto = SuggestTemplateInfo_FuseboxAction {
                query_action_override: Some(ProtoQueryActionOverride(proto_value)),
                ..Default::default()
            };
            let mojo_action = sync_fusebox_action_proto_to_mojo(&proto);
            assert_eq!(mojo_action.query_action_override, mojo_value);
        }
    }

    #[test]
    fn maps_searchbox_override_values_to_mojo() {
        let cases = [
            (0, SearchboxOverride::kUnspecified),
            (1, SearchboxOverride::kRealbox),
            (2, SearchboxOverride::kComposebox),
        ];
        for (proto_value, mojo_value) in cases {
            let proto = SuggestTemplateInfo_FuseboxAction {
                searchbox_override: Some(ProtoSearchboxOverride(proto_value)),
                ..Default::default()
            };
            let mojo_action = sync_fusebox_action_proto_to_mojo(&proto);
            assert_eq!(mojo_action.searchbox_override, Some(mojo_value));
        }
    }

    #[test]
    fn maps_searchbox_tutorial_values_to_mojo() {
        let cases = [
            (0, SearchboxTutorial::kUnspecified),
            (1, SearchboxTutorial::kGlowPlusButton),
        ];
        for (proto_value, mojo_value) in cases {
            let proto = SuggestTemplateInfo_FuseboxAction {
                searchbox_tutorial: Some(ProtoSearchboxTutorial(proto_value)),
                ..Default::default()
            };
            let mojo_action = sync_fusebox_action_proto_to_mojo(&proto);
            assert_eq!(mojo_action.searchbox_tutorial, Some(mojo_value));
        }
    }

    /// `mojom::PrintTo(action, os)` of `fusebox_action_mojo_test_utils.cc`: the
    /// debug text of a `FuseboxAction`. Each enum is printed as its number, and
    /// each unset field as `null`.
    fn print_to(action: &FuseboxAction) -> String {
        fn field(name: &str, value: Option<i32>) -> String {
            match value {
                Some(value) => format!("  {name}: {value},\n"),
                None => format!("  {name}: null,\n"),
            }
        }

        let mut out = String::from("FuseboxAction{\n");
        out += &field("preselected_tool", action.preselected_tool);
        out += &field(
            "preferred_inventory",
            action.preferred_inventory.map(|value| value as i32),
        );
        out += &field("preselected_model", action.preselected_model);
        out += &field(
            "query_action_override",
            Some(action.query_action_override as i32),
        );
        out += &field(
            "preselected_input_source",
            action.preselected_input_source.map(|value| value as i32),
        );
        out += &field(
            "searchbox_override",
            action.searchbox_override.map(|value| value as i32),
        );
        out += &field(
            "searchbox_tutorial",
            action.searchbox_tutorial.map(|value| value as i32),
        );
        out.push('}');
        out
    }

    #[test]
    fn debug_print_fuseboxaction() {
        let action = FuseboxAction {
            preselected_tool: Some(ToolMode::TOOL_MODE_CANVAS.0),
            preferred_inventory: Some(SuggestInventory::kDefault),
            searchbox_override: Some(SearchboxOverride::kComposebox),
            ..Default::default()
        };
        assert_eq!(
            print_to(&action),
            "FuseboxAction{\n\
             \x20 preselected_tool: 2,\n\
             \x20 preferred_inventory: 0,\n\
             \x20 preselected_model: null,\n\
             \x20 query_action_override: 1,\n\
             \x20 preselected_input_source: null,\n\
             \x20 searchbox_override: 2,\n\
             \x20 searchbox_tutorial: null,\n\
             }"
        );
    }
}
