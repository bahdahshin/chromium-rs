// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ttc/core/search_input_policy.cc`.

use chromium_proto::components::optimization_guide::proto::features::common_quality_data::{
    AXRole, ContentAttributeType, ContentAttributes, ContentNode, FormControlType,
};

/// The parts of `ttc::ResolvedApcNode` (declared in `apc_node_resolver.h`) that
/// this file reads. That header is not in any crate yet, so the fields are
/// taken here.
#[derive(Clone, Copy, Debug)]
pub struct ResolvedApcNode<'a> {
    /// The node of the `AnnotatedPageContent` snapshot.
    pub node: &'a ContentNode,
    /// Whether the node is inside a disabled subtree.
    pub in_disabled_subtree: bool,
    /// The search container that the node belongs to, if any.
    pub search_container: Option<&'a ContentNode>,
}

/// The form control types that count as a text field.
const TEXT_FIELD_TYPES: [FormControlType; 14] = [
    FormControlType::FORM_CONTROL_TYPE_CONTENT_EDITABLE,
    FormControlType::FORM_CONTROL_TYPE_INPUT_DATE,
    FormControlType::FORM_CONTROL_TYPE_INPUT_DATETIME_LOCAL,
    FormControlType::FORM_CONTROL_TYPE_INPUT_EMAIL,
    FormControlType::FORM_CONTROL_TYPE_INPUT_MONTH,
    FormControlType::FORM_CONTROL_TYPE_INPUT_NUMBER,
    FormControlType::FORM_CONTROL_TYPE_INPUT_PASSWORD,
    FormControlType::FORM_CONTROL_TYPE_INPUT_SEARCH,
    FormControlType::FORM_CONTROL_TYPE_INPUT_TELEPHONE,
    FormControlType::FORM_CONTROL_TYPE_INPUT_TEXT,
    FormControlType::FORM_CONTROL_TYPE_INPUT_TIME,
    FormControlType::FORM_CONTROL_TYPE_INPUT_URL,
    FormControlType::FORM_CONTROL_TYPE_INPUT_WEEK,
    FormControlType::FORM_CONTROL_TYPE_TEXT_AREA,
];

fn is_text_field(form_control_type: FormControlType) -> bool {
    TEXT_FIELD_TYPES.contains(&form_control_type)
}

/// Counts the text fields of `node` in the same document, stopping at `limit`.
/// Subtrees of iframes are not counted.
fn count_same_document_text_fields(node: &ContentNode, limit: i32) -> i32 {
    if limit <= 0 {
        return 0;
    }
    let attrs = node.content_attributes();
    if attrs.attribute_type() == ContentAttributeType::CONTENT_ATTRIBUTE_IFRAME {
        return 0;
    }
    let mut count = 0;
    if attrs.attribute_type() == ContentAttributeType::CONTENT_ATTRIBUTE_FORM_CONTROL
        && attrs.has_form_control_data()
        && is_text_field(attrs.form_control_data().form_control_type())
    {
        count = 1;
        if count >= limit {
            return count;
        }
    }
    for child in &node.children_nodes {
        count += count_same_document_text_fields(child, limit - count);
        if count >= limit {
            return count;
        }
    }
    count
}

/// Returns whether `resolved_node` is an enabled, editable search box.
pub fn is_qualifying_search_input(resolved_node: &ResolvedApcNode<'_>) -> bool {
    let attrs: &ContentAttributes = resolved_node.node.content_attributes();
    if attrs.attribute_type() != ContentAttributeType::CONTENT_ATTRIBUTE_FORM_CONTROL
        || !attrs.has_form_control_data()
    {
        return false;
    }

    let form_control = attrs.form_control_data();
    if resolved_node.in_disabled_subtree
        || form_control.is_readonly()
        || !attrs
            .interaction_info()
            .interaction_disabled_reasons
            .is_empty()
    {
        return false;
    }

    match form_control.form_control_type() {
        FormControlType::FORM_CONTROL_TYPE_INPUT_SEARCH => return true,
        FormControlType::FORM_CONTROL_TYPE_INPUT_TEXT
        | FormControlType::FORM_CONTROL_TYPE_TEXT_AREA => {}
        _ => return false,
    }

    if attrs.aria_role() == AXRole::AX_ROLE_SEARCHBOX {
        return true;
    }
    resolved_node
        .search_container
        .is_some_and(|container| count_same_document_text_fields(container, 2) == 1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_proto::components::optimization_guide::proto::features::common_quality_data::{
        AnnotatedRole, ContentAttributes_ContentDataOneof, FormControlData,
        InteractionDisabledReason,
    };

    fn node_of_type(id: i32, attribute_type: ContentAttributeType) -> ContentNode {
        ContentNode {
            content_attributes: Some(ContentAttributes {
                common_ancestor_dom_node_id: Some(id),
                attribute_type: Some(attribute_type),
                ..Default::default()
            }),
            ..Default::default()
        }
    }

    fn make_form_control(id: i32, form_control_type: FormControlType) -> ContentNode {
        let mut node = node_of_type(id, ContentAttributeType::CONTENT_ATTRIBUTE_FORM_CONTROL);
        let attrs = attrs_mut(&mut node);
        attrs.content_data = Some(ContentAttributes_ContentDataOneof::FormControlData(
            FormControlData {
                form_control_type: Some(form_control_type),
                ..Default::default()
            },
        ));
        node
    }

    fn make_search_container() -> ContentNode {
        let mut node = node_of_type(0, ContentAttributeType::CONTENT_ATTRIBUTE_CONTAINER);
        attrs_mut(&mut node)
            .annotated_roles
            .push(AnnotatedRole::ANNOTATED_ROLE_SEARCH);
        node
    }

    fn attrs_mut(node: &mut ContentNode) -> &mut ContentAttributes {
        node.content_attributes
            .get_or_insert_with(ContentAttributes::default)
    }

    fn form_control_mut(node: &mut ContentNode) -> &mut FormControlData {
        let attrs = attrs_mut(node);
        if !matches!(
            attrs.content_data,
            Some(ContentAttributes_ContentDataOneof::FormControlData(_))
        ) {
            attrs.content_data = Some(ContentAttributes_ContentDataOneof::FormControlData(
                FormControlData::default(),
            ));
        }
        match &mut attrs.content_data {
            Some(ContentAttributes_ContentDataOneof::FormControlData(data)) => data,
            _ => panic!("form control data was just set"),
        }
    }

    fn set_role(node: &mut ContentNode, role: AXRole) {
        attrs_mut(node).aria_role = Some(role);
    }

    fn qualifies(node: &ContentNode) -> bool {
        is_qualifying_search_input(&ResolvedApcNode {
            node,
            in_disabled_subtree: false,
            search_container: None,
        })
    }

    #[test]
    fn qualifies_input_search() {
        let node = make_form_control(10, FormControlType::FORM_CONTROL_TYPE_INPUT_SEARCH);
        assert!(qualifies(&node));
    }

    #[test]
    fn qualifies_text_and_textarea_with_role_searchbox() {
        let mut text_searchbox =
            make_form_control(10, FormControlType::FORM_CONTROL_TYPE_INPUT_TEXT);
        set_role(&mut text_searchbox, AXRole::AX_ROLE_SEARCHBOX);
        assert!(qualifies(&text_searchbox));

        let mut textarea_searchbox =
            make_form_control(11, FormControlType::FORM_CONTROL_TYPE_TEXT_AREA);
        set_role(&mut textarea_searchbox, AXRole::AX_ROLE_SEARCHBOX);
        assert!(qualifies(&textarea_searchbox));
    }

    #[test]
    fn qualifies_text_and_textarea_inside_search_containers() {
        // <search><form><input type="text"><select><button type="submit">
        // <iframe><input type="text"></iframe></form></search>
        // Subframe text fields inside an <iframe> are excluded from the outer
        // document's count.
        let mut annotated_search = make_search_container();
        let input = make_form_control(10, FormControlType::FORM_CONTROL_TYPE_INPUT_TEXT);
        annotated_search.children_nodes.push(input.clone());
        annotated_search.children_nodes.push(make_form_control(
            12,
            FormControlType::FORM_CONTROL_TYPE_SELECT_ONE,
        ));
        annotated_search.children_nodes.push(make_form_control(
            13,
            FormControlType::FORM_CONTROL_TYPE_BUTTON_SUBMIT,
        ));
        let mut iframe = node_of_type(0, ContentAttributeType::CONTENT_ATTRIBUTE_IFRAME);
        iframe.children_nodes.push(make_form_control(
            14,
            FormControlType::FORM_CONTROL_TYPE_INPUT_TEXT,
        ));
        annotated_search.children_nodes.push(iframe);
        assert!(is_qualifying_search_input(&ResolvedApcNode {
            node: &input,
            in_disabled_subtree: false,
            search_container: Some(&annotated_search),
        }));

        // YouTube pattern: search container containing <textarea role="combobox">.
        let mut youtube_search = make_search_container();
        let mut textarea_combobox =
            make_form_control(11, FormControlType::FORM_CONTROL_TYPE_TEXT_AREA);
        set_role(
            &mut textarea_combobox,
            AXRole::AX_ROLE_TEXTFIELDWITHCOMBOBOX,
        );
        youtube_search
            .children_nodes
            .push(textarea_combobox.clone());
        assert!(is_qualifying_search_input(&ResolvedApcNode {
            node: &textarea_combobox,
            in_disabled_subtree: false,
            search_container: Some(&youtube_search),
        }));

        // Nested single input: search > form > div > input.
        let mut nested_search = make_search_container();
        let mut form = node_of_type(0, ContentAttributeType::CONTENT_ATTRIBUTE_FORM);
        let mut div = node_of_type(0, ContentAttributeType::CONTENT_ATTRIBUTE_CONTAINER);
        let nested_input = make_form_control(30, FormControlType::FORM_CONTROL_TYPE_INPUT_TEXT);
        div.children_nodes.push(nested_input.clone());
        form.children_nodes.push(div);
        nested_search.children_nodes.push(form);
        assert!(is_qualifying_search_input(&ResolvedApcNode {
            node: &nested_input,
            in_disabled_subtree: false,
            search_container: Some(&nested_search),
        }));
    }

    #[test]
    fn rejects_multi_field_search_containers() {
        // Direct siblings: two INPUT_TEXT controls inside one search container.
        let mut direct_multi = make_search_container();
        let direct_a = make_form_control(10, FormControlType::FORM_CONTROL_TYPE_INPUT_TEXT);
        let direct_b = make_form_control(11, FormControlType::FORM_CONTROL_TYPE_INPUT_TEXT);
        direct_multi.children_nodes.push(direct_a.clone());
        direct_multi.children_nodes.push(direct_b.clone());
        for node in [&direct_a, &direct_b] {
            assert!(!is_qualifying_search_input(&ResolvedApcNode {
                node,
                in_disabled_subtree: false,
                search_container: Some(&direct_multi),
            }));
        }

        // Nested two inputs: search > form > div > input (x2).
        let mut nested_multi = make_search_container();
        let mut form = node_of_type(0, ContentAttributeType::CONTENT_ATTRIBUTE_FORM);
        let mut div_a = node_of_type(0, ContentAttributeType::CONTENT_ATTRIBUTE_CONTAINER);
        let nested_a = make_form_control(40, FormControlType::FORM_CONTROL_TYPE_INPUT_TEXT);
        div_a.children_nodes.push(nested_a.clone());
        let mut div_b = node_of_type(0, ContentAttributeType::CONTENT_ATTRIBUTE_CONTAINER);
        let nested_b = make_form_control(41, FormControlType::FORM_CONTROL_TYPE_INPUT_TEXT);
        div_b.children_nodes.push(nested_b.clone());
        form.children_nodes.push(div_a);
        form.children_nodes.push(div_b);
        nested_multi.children_nodes.push(form);
        for node in [&nested_a, &nested_b] {
            assert!(!is_qualifying_search_input(&ResolvedApcNode {
                node,
                in_disabled_subtree: false,
                search_container: Some(&nested_multi),
            }));
        }

        // Text + date pair: INPUT_DATE counts toward the text-field limit.
        let mut text_and_date = make_search_container();
        let text_input = make_form_control(50, FormControlType::FORM_CONTROL_TYPE_INPUT_TEXT);
        text_and_date.children_nodes.push(text_input.clone());
        text_and_date.children_nodes.push(make_form_control(
            51,
            FormControlType::FORM_CONTROL_TYPE_INPUT_DATE,
        ));
        assert!(!is_qualifying_search_input(&ResolvedApcNode {
            node: &text_input,
            in_disabled_subtree: false,
            search_container: Some(&text_and_date),
        }));
    }

    #[test]
    fn rejects_plain_text_and_textarea_outside_search_container() {
        let text_input = make_form_control(10, FormControlType::FORM_CONTROL_TYPE_INPUT_TEXT);
        assert!(!qualifies(&text_input));

        let textarea = make_form_control(11, FormControlType::FORM_CONTROL_TYPE_TEXT_AREA);
        assert!(!qualifies(&textarea));

        let mut combobox_textarea =
            make_form_control(12, FormControlType::FORM_CONTROL_TYPE_TEXT_AREA);
        set_role(
            &mut combobox_textarea,
            AXRole::AX_ROLE_TEXTFIELDWITHCOMBOBOX,
        );
        assert!(!qualifies(&combobox_textarea));
    }

    #[test]
    fn rejects_non_text_form_controls_even_with_search_signals() {
        let mut email_with_role =
            make_form_control(10, FormControlType::FORM_CONTROL_TYPE_INPUT_EMAIL);
        set_role(&mut email_with_role, AXRole::AX_ROLE_SEARCHBOX);
        assert!(!qualifies(&email_with_role));

        let mut search_container = make_search_container();
        let email_in_container =
            make_form_control(11, FormControlType::FORM_CONTROL_TYPE_INPUT_EMAIL);
        search_container
            .children_nodes
            .push(email_in_container.clone());
        assert!(!is_qualifying_search_input(&ResolvedApcNode {
            node: &email_in_container,
            in_disabled_subtree: false,
            search_container: Some(&search_container),
        }));
    }

    #[test]
    fn rejects_non_form_control_and_missing_form_control_data() {
        let mut container = node_of_type(10, ContentAttributeType::CONTENT_ATTRIBUTE_CONTAINER);
        set_role(&mut container, AXRole::AX_ROLE_SEARCHBOX);
        assert!(!qualifies(&container));

        let mut anchor = node_of_type(11, ContentAttributeType::CONTENT_ATTRIBUTE_ANCHOR);
        set_role(&mut anchor, AXRole::AX_ROLE_SEARCHBOX);
        assert!(!qualifies(&anchor));

        let mut missing_data =
            node_of_type(12, ContentAttributeType::CONTENT_ATTRIBUTE_FORM_CONTROL);
        set_role(&mut missing_data, AXRole::AX_ROLE_SEARCHBOX);
        assert!(!qualifies(&missing_data));
    }

    #[test]
    fn rejects_readonly_and_disabled_controls() {
        let mut readonly_search =
            make_form_control(10, FormControlType::FORM_CONTROL_TYPE_INPUT_SEARCH);
        form_control_mut(&mut readonly_search).is_readonly = Some(true);
        assert!(!qualifies(&readonly_search));

        let mut search_container = make_search_container();
        let mut readonly_textarea =
            make_form_control(11, FormControlType::FORM_CONTROL_TYPE_TEXT_AREA);
        form_control_mut(&mut readonly_textarea).is_readonly = Some(true);
        search_container
            .children_nodes
            .push(readonly_textarea.clone());
        assert!(!is_qualifying_search_input(&ResolvedApcNode {
            node: &readonly_textarea,
            in_disabled_subtree: false,
            search_container: Some(&search_container),
        }));

        let mut reason_disabled =
            make_form_control(13, FormControlType::FORM_CONTROL_TYPE_INPUT_SEARCH);
        attrs_mut(&mut reason_disabled)
            .interaction_info
            .get_or_insert_with(Default::default)
            .interaction_disabled_reasons
            .push(InteractionDisabledReason::INTERACTION_DISABLED_REASON_DISABLED);
        assert!(!qualifies(&reason_disabled));

        let mut aria_disabled =
            make_form_control(14, FormControlType::FORM_CONTROL_TYPE_INPUT_SEARCH);
        attrs_mut(&mut aria_disabled)
            .interaction_info
            .get_or_insert_with(Default::default)
            .interaction_disabled_reasons
            .push(InteractionDisabledReason::INTERACTION_DISABLED_REASON_ARIA_DISABLED);
        assert!(!qualifies(&aria_disabled));

        let iframe_disabled_search =
            make_form_control(15, FormControlType::FORM_CONTROL_TYPE_INPUT_SEARCH);
        assert!(!is_qualifying_search_input(&ResolvedApcNode {
            node: &iframe_disabled_search,
            in_disabled_subtree: true,
            search_container: None,
        }));
    }
}
