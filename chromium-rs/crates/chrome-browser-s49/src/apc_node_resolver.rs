// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ttc/core/apc_node_resolver.{h,cc}`.
//!
//! Looks up a DOM node of an actionable `AnnotatedPageContent` snapshot by its
//! document identifier and DOM node id.
//!
//! The C++ `raw_ref` and `raw_ptr` members borrow from the snapshot. The port
//! uses plain references with the lifetime of the snapshot, which expresses the
//! same rule that the snapshot must outlive the result.

use chromium_proto::components::optimization_guide::proto::features::common_quality_data::{
    AnnotatedPageContent, AnnotatedPageContentMode, AnnotatedRole, ContentAttributeType,
    ContentAttributes, ContentNode, InteractionDisabledReason,
};

/// Result of looking up a target DOM node in an `AnnotatedPageContent` tree.
/// `node` borrows from the source `AnnotatedPageContent`.
#[derive(Clone, Copy, Debug)]
pub struct ResolvedApcNode<'a> {
    /// The resolved node.
    pub node: &'a ContentNode,
    /// True if an ancestor `<iframe>` carries an inheritable interaction-disabled
    /// reason (`pointer-events: none`, `aria-hidden`, or `aria-disabled`).
    pub in_disabled_subtree: bool,
    /// Nearest same-document ancestor search container (`<search>` or
    /// `role="search"`), or `None` if none. Resets when crossing an `<iframe>`
    /// boundary.
    pub search_container: Option<&'a ContentNode>,
}

/// `HasInheritableIframeDisabledReason(attrs)`.
fn has_inheritable_iframe_disabled_reason(attrs: &ContentAttributes) -> bool {
    attrs
        .interaction_info()
        .interaction_disabled_reasons
        .iter()
        .any(|reason| {
            matches!(
                *reason,
                InteractionDisabledReason::INTERACTION_DISABLED_REASON_POINTER_EVENTS_NONE
                    | InteractionDisabledReason::INTERACTION_DISABLED_REASON_ARIA_HIDDEN
                    | InteractionDisabledReason::INTERACTION_DISABLED_REASON_ARIA_DISABLED
            )
        })
}

/// `FindTargetNodeRecursive(...)`.
fn find_target_node_recursive<'a>(
    current_node: &'a ContentNode,
    current_doc_id: &str,
    target_document_identifier: &str,
    target_dom_node_id: i32,
    in_disabled_subtree: bool,
    enclosing_search_container: Option<&'a ContentNode>,
) -> Option<ResolvedApcNode<'a>> {
    let attrs = current_node.content_attributes();

    if attrs.common_ancestor_dom_node_id() == target_dom_node_id
        && current_doc_id == target_document_identifier
    {
        return Some(ResolvedApcNode {
            node: current_node,
            in_disabled_subtree,
            search_container: enclosing_search_container,
        });
    }

    let mut doc_id = current_doc_id;
    let mut child_in_disabled_subtree = in_disabled_subtree;
    let mut child_search_container = if attrs
        .annotated_roles
        .contains(&AnnotatedRole::ANNOTATED_ROLE_SEARCH)
    {
        Some(current_node)
    } else {
        enclosing_search_container
    };

    if attrs.attribute_type() == ContentAttributeType::CONTENT_ATTRIBUTE_IFRAME {
        doc_id = attrs
            .iframe_data()
            .frame_data()
            .document_identifier()
            .serialized_token();
        if doc_id.is_empty() {
            // Never recurse into a redacted or unidentified iframe subtree under the
            // parent's document identifier.
            return None;
        }
        child_in_disabled_subtree =
            in_disabled_subtree || has_inheritable_iframe_disabled_reason(attrs);
        child_search_container = None;
    }

    current_node.children_nodes.iter().find_map(|child| {
        find_target_node_recursive(
            child,
            doc_id,
            target_document_identifier,
            target_dom_node_id,
            child_in_disabled_subtree,
            child_search_container,
        )
    })
}

/// `FindTargetNodeInApc(apc, document_identifier, dom_node_id)`.
///
/// Returns `None` if `apc.mode()` is not actionable elements,
/// `document_identifier` is empty, `dom_node_id <= 0`, or no matching node exists.
pub fn find_target_node_in_apc<'a>(
    apc: &'a AnnotatedPageContent,
    document_identifier: &str,
    dom_node_id: i32,
) -> Option<ResolvedApcNode<'a>> {
    if apc.mode() != AnnotatedPageContentMode::ANNOTATED_PAGE_CONTENT_MODE_ACTIONABLE_ELEMENTS
        || document_identifier.is_empty()
        || dom_node_id <= 0
    {
        return None;
    }

    // Only inspect popup content when its opener document matches the caller's
    // `document_identifier`. The popup lookup uses the caller's identifier for both
    // the opener check and the match.
    if apc.popup_window().opener_document_id().serialized_token() == document_identifier {
        if let Some(found) = find_target_node_recursive(
            apc.popup_window().root_node(),
            document_identifier,
            document_identifier,
            dom_node_id,
            false,
            None,
        ) {
            return Some(found);
        }
    }

    let main_doc_id = apc
        .main_frame_data()
        .document_identifier()
        .serialized_token();
    if main_doc_id.is_empty() {
        return None;
    }
    find_target_node_recursive(
        apc.root_node(),
        main_doc_id,
        document_identifier,
        dom_node_id,
        false,
        None,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    use chromium_proto::components::optimization_guide::proto::features::common_quality_data::{
        ContentAttributes_ContentDataOneof, DocumentIdentifier, FormControlData, FormControlType,
        FrameData, IframeData, IframeData_DataOneof,
    };

    const MAIN_DOC_ID: &str = "main-doc-token";
    const SUBFRAME_DOC_ID: &str = "subframe-doc-token";

    fn doc_id(token: &str) -> Option<DocumentIdentifier> {
        Some(DocumentIdentifier {
            serialized_token: Some(token.to_string()),
            ..Default::default()
        })
    }

    fn make_actionable_apc() -> AnnotatedPageContent {
        let mut apc = AnnotatedPageContent {
            mode: Some(AnnotatedPageContentMode::ANNOTATED_PAGE_CONTENT_MODE_ACTIONABLE_ELEMENTS),
            ..Default::default()
        };
        apc.main_frame_data = Some(FrameData {
            document_identifier: doc_id(MAIN_DOC_ID),
            ..Default::default()
        });
        apc
    }

    fn attrs_mut(node: &mut ContentNode) -> &mut ContentAttributes {
        node.content_attributes
            .get_or_insert_with(ContentAttributes::default)
    }

    fn iframe_data_mut(attrs: &mut ContentAttributes) -> &mut IframeData {
        if !matches!(
            attrs.content_data,
            Some(ContentAttributes_ContentDataOneof::IframeData(_))
        ) {
            attrs.content_data = Some(ContentAttributes_ContentDataOneof::IframeData(
                IframeData::default(),
            ));
        }
        match &mut attrs.content_data {
            Some(ContentAttributes_ContentDataOneof::IframeData(data)) => data,
            _ => panic!("the iframe data was just set"),
        }
    }

    /// Sets the frame data of an iframe node, so that the frame has `token`.
    fn set_iframe_frame(node: &mut ContentNode, token: &str) {
        let data = iframe_data_mut(attrs_mut(node));
        data.data = Some(IframeData_DataOneof::FrameData(FrameData {
            document_identifier: doc_id(token),
            ..Default::default()
        }));
    }

    fn make_iframe(dom_node_id: i32) -> ContentNode {
        let mut node = ContentNode::default();
        let attrs = attrs_mut(&mut node);
        attrs.common_ancestor_dom_node_id = Some(dom_node_id);
        attrs.attribute_type = Some(ContentAttributeType::CONTENT_ATTRIBUTE_IFRAME);
        node
    }

    fn make_anchor(dom_node_id: i32, url: &str) -> ContentNode {
        let mut node = ContentNode::default();
        let attrs = attrs_mut(&mut node);
        attrs.common_ancestor_dom_node_id = Some(dom_node_id);
        attrs.attribute_type = Some(ContentAttributeType::CONTENT_ATTRIBUTE_ANCHOR);
        attrs.content_data = Some(
            ContentAttributes_ContentDataOneof::AnchorData(
                chromium_proto::components::optimization_guide::proto::features::common_quality_data::AnchorData {
                    url: Some(url.to_string()),
                    ..Default::default()
                },
            ),
        );
        node
    }

    fn anchor_url(node: &ContentNode) -> &str {
        match &node.content_attributes().content_data {
            Some(ContentAttributes_ContentDataOneof::AnchorData(data)) => data.url(),
            _ => panic!("the node is an anchor"),
        }
    }

    fn make_form_control(dom_node_id: i32) -> ContentNode {
        let mut node = ContentNode::default();
        let attrs = attrs_mut(&mut node);
        attrs.common_ancestor_dom_node_id = Some(dom_node_id);
        attrs.attribute_type = Some(ContentAttributeType::CONTENT_ATTRIBUTE_FORM_CONTROL);
        attrs.content_data = Some(ContentAttributes_ContentDataOneof::FormControlData(
            FormControlData {
                form_control_type: Some(FormControlType::FORM_CONTROL_TYPE_INPUT_TEXT),
                ..Default::default()
            },
        ));
        node
    }

    fn make_container(dom_node_id: i32, search: bool) -> ContentNode {
        let mut node = ContentNode::default();
        let attrs = attrs_mut(&mut node);
        attrs.common_ancestor_dom_node_id = Some(dom_node_id);
        attrs.attribute_type = Some(ContentAttributeType::CONTENT_ATTRIBUTE_CONTAINER);
        if search {
            attrs
                .annotated_roles
                .push(AnnotatedRole::ANNOTATED_ROLE_SEARCH);
        }
        node
    }

    fn push_child(parent: &mut ContentNode, child: ContentNode) -> &mut ContentNode {
        parent.children_nodes.push(child);
        let Some(last) = parent.children_nodes.last_mut() else {
            panic!("the child was just pushed");
        };
        last
    }

    #[test]
    fn rejects_non_actionable_apc_mode() {
        let mut apc = AnnotatedPageContent {
            main_frame_data: Some(FrameData {
                document_identifier: doc_id(MAIN_DOC_ID),
                ..Default::default()
            }),
            ..Default::default()
        };
        apc.root_node
            .get_or_insert_with(ContentNode::default)
            .children_nodes
            .push(make_anchor(10, "https://example.com/article"));

        assert!(find_target_node_in_apc(&apc, MAIN_DOC_ID, 10).is_none());
    }

    #[test]
    fn finds_nodes_in_main_frame_and_subframe() {
        let mut apc = make_actionable_apc();
        let root = apc.root_node.get_or_insert_with(ContentNode::default);
        root.children_nodes
            .push(make_anchor(10, "https://example.com/article"));

        let mut iframe = make_iframe(20);
        set_iframe_frame(&mut iframe, SUBFRAME_DOC_ID);
        push_child(&mut iframe, make_anchor(30, "https://example.com/pricing"));
        root.children_nodes.push(iframe);

        let main_node = find_target_node_in_apc(&apc, MAIN_DOC_ID, 10);
        let Some(main_node) = main_node else {
            panic!("the main frame node resolves");
        };
        assert!(!main_node.in_disabled_subtree);
        assert_eq!(anchor_url(main_node.node), "https://example.com/article");

        // The iframe element itself belongs to the parent document.
        assert!(find_target_node_in_apc(&apc, MAIN_DOC_ID, 20).is_some());
        assert!(find_target_node_in_apc(&apc, SUBFRAME_DOC_ID, 20).is_none());

        let child_node = find_target_node_in_apc(&apc, SUBFRAME_DOC_ID, 30);
        let Some(child_node) = child_node else {
            panic!("the subframe node resolves");
        };
        assert!(!child_node.in_disabled_subtree);
        assert_eq!(anchor_url(child_node.node), "https://example.com/pricing");

        // Node IDs are scoped to their owning document.
        assert!(find_target_node_in_apc(&apc, MAIN_DOC_ID, 30).is_none());
        assert!(find_target_node_in_apc(&apc, SUBFRAME_DOC_ID, 10).is_none());
        assert!(find_target_node_in_apc(&apc, "", 10).is_none());
        assert!(find_target_node_in_apc(&apc, MAIN_DOC_ID, 0).is_none());
        assert!(find_target_node_in_apc(&apc, MAIN_DOC_ID, -1).is_none());
    }

    #[test]
    fn does_not_descend_into_unidentified_iframe() {
        let mut apc = make_actionable_apc();
        let root = apc.root_node.get_or_insert_with(ContentNode::default);

        // An iframe without frame data has no document identifier.
        let mut iframe = make_iframe(0);
        push_child(&mut iframe, make_anchor(42, "https://example.com/hidden"));
        root.children_nodes.push(iframe);

        // A redacted iframe has no document identifier either.
        let mut redacted = make_iframe(0);
        iframe_data_mut(attrs_mut(&mut redacted)).data = Some(
            IframeData_DataOneof::RedactedFrameMetadata(Default::default()),
        );
        push_child(
            &mut redacted,
            make_anchor(43, "https://example.com/redacted"),
        );
        root.children_nodes.push(redacted);

        // An iframe with an empty token is unidentified too, and so is a nested
        // iframe under it.
        let mut empty_token = make_iframe(0);
        set_iframe_frame(&mut empty_token, "");
        let nested = push_child(&mut empty_token, make_iframe(0));
        set_iframe_frame(nested, SUBFRAME_DOC_ID);
        push_child(nested, make_anchor(44, "https://example.com/nested"));
        root.children_nodes.push(empty_token);

        assert!(find_target_node_in_apc(&apc, MAIN_DOC_ID, 42).is_none());
        assert!(find_target_node_in_apc(&apc, MAIN_DOC_ID, 43).is_none());
        assert!(find_target_node_in_apc(&apc, SUBFRAME_DOC_ID, 44).is_none());
    }

    #[test]
    fn propagates_inheritable_iframe_disabled_state() {
        let inheritable = [
            InteractionDisabledReason::INTERACTION_DISABLED_REASON_POINTER_EVENTS_NONE,
            InteractionDisabledReason::INTERACTION_DISABLED_REASON_ARIA_HIDDEN,
            InteractionDisabledReason::INTERACTION_DISABLED_REASON_ARIA_DISABLED,
        ];
        for reason in inheritable {
            let mut apc = make_actionable_apc();
            let root = apc.root_node.get_or_insert_with(ContentNode::default);
            let mut iframe = make_iframe(0);
            set_iframe_frame(&mut iframe, SUBFRAME_DOC_ID);
            attrs_mut(&mut iframe)
                .interaction_info
                .get_or_insert_with(Default::default)
                .interaction_disabled_reasons
                .push(reason);
            push_child(
                &mut iframe,
                make_anchor(30, "https://example.com/inside-disabled-iframe"),
            );
            root.children_nodes.push(iframe);

            let resolved = find_target_node_in_apc(&apc, SUBFRAME_DOC_ID, 30);
            let Some(resolved) = resolved else {
                panic!("the node resolves for {reason:?}");
            };
            assert!(resolved.in_disabled_subtree, "{reason:?}");
        }

        let non_inheritable = [
            InteractionDisabledReason::INTERACTION_DISABLED_REASON_CURSOR_NOT_ALLOWED,
            InteractionDisabledReason::INTERACTION_DISABLED_REASON_ARIA_ROLE_PRESENTATIONAL,
        ];
        for reason in non_inheritable {
            let mut apc = make_actionable_apc();
            let root = apc.root_node.get_or_insert_with(ContentNode::default);
            let mut iframe = make_iframe(0);
            set_iframe_frame(&mut iframe, SUBFRAME_DOC_ID);
            attrs_mut(&mut iframe)
                .interaction_info
                .get_or_insert_with(Default::default)
                .interaction_disabled_reasons
                .push(reason);
            push_child(
                &mut iframe,
                make_anchor(30, "https://example.com/inside-iframe"),
            );
            root.children_nodes.push(iframe);

            let resolved = find_target_node_in_apc(&apc, SUBFRAME_DOC_ID, 30);
            let Some(resolved) = resolved else {
                panic!("the node resolves for {reason:?}");
            };
            assert!(!resolved.in_disabled_subtree, "{reason:?}");
        }
    }

    #[test]
    fn enforces_popup_opener_document_id() {
        let mut apc = make_actionable_apc();
        apc.root_node
            .get_or_insert_with(ContentNode::default)
            .children_nodes
            .push(make_anchor(10, "https://example.com/main-item"));
        let popup = apc.popup_window.get_or_insert_with(Default::default);
        popup.opener_document_id = doc_id(MAIN_DOC_ID);
        popup
            .root_node
            .get_or_insert_with(ContentNode::default)
            .children_nodes
            .push(make_anchor(77, "https://example.com/popup-item"));

        let popup_node = find_target_node_in_apc(&apc, MAIN_DOC_ID, 77);
        let Some(popup_node) = popup_node else {
            panic!("the popup node resolves");
        };
        assert!(!popup_node.in_disabled_subtree);
        assert_eq!(
            anchor_url(popup_node.node),
            "https://example.com/popup-item"
        );

        // Main-frame lookup still falls through after a popup miss.
        let main_node = find_target_node_in_apc(&apc, MAIN_DOC_ID, 10);
        let Some(main_node) = main_node else {
            panic!("the main node resolves");
        };
        assert_eq!(anchor_url(main_node.node), "https://example.com/main-item");

        assert!(find_target_node_in_apc(&apc, "stale-doc-token", 77).is_none());
    }

    #[test]
    fn tracks_nearest_search_container() {
        let mut apc = make_actionable_apc();
        let root = apc.root_node.get_or_insert_with(ContentNode::default);

        let mut search_container = make_container(10, true);
        push_child(&mut search_container, make_form_control(11));
        let inner = push_child(&mut search_container, make_container(20, true));
        push_child(inner, make_form_control(21));
        let mut iframe = make_iframe(13);
        set_iframe_frame(&mut iframe, SUBFRAME_DOC_ID);
        push_child(&mut iframe, make_form_control(14));
        search_container.children_nodes.push(iframe);
        root.children_nodes.push(search_container);

        let main_root = apc.root_node.as_ref();
        let Some(main_root) = main_root else {
            panic!("the root is set");
        };
        let outer = main_root.children_nodes.first();
        let Some(outer) = outer else {
            panic!("the outer container is set");
        };

        // A node carrying ANNOTATED_ROLE_SEARCH itself does not set
        // `search_container` on itself.
        let self_search = find_target_node_in_apc(&apc, MAIN_DOC_ID, 10);
        let Some(self_search) = self_search else {
            panic!("the search container resolves");
        };
        assert!(self_search.search_container.is_none());

        // A descendant inside the outer search container points to it.
        let child = find_target_node_in_apc(&apc, MAIN_DOC_ID, 11);
        let Some(child) = child else {
            panic!("the child resolves");
        };
        assert!(child
            .search_container
            .is_some_and(|c| std::ptr::eq(c, outer)));

        // Nested search containers resolve to the nearest enclosing one.
        let inner_child = find_target_node_in_apc(&apc, MAIN_DOC_ID, 21);
        let Some(inner_child) = inner_child else {
            panic!("the inner child resolves");
        };
        let Some(inner_node) = outer
            .children_nodes
            .iter()
            .find(|n| n.content_attributes().common_ancestor_dom_node_id() == 20)
        else {
            panic!("the inner container is set");
        };
        assert!(inner_child
            .search_container
            .is_some_and(|c| std::ptr::eq(c, inner_node)));

        // The <iframe> element itself sits inside the outer document's search
        // container.
        let iframe_node = find_target_node_in_apc(&apc, MAIN_DOC_ID, 13);
        let Some(iframe_node) = iframe_node else {
            panic!("the iframe element resolves");
        };
        assert!(iframe_node
            .search_container
            .is_some_and(|c| std::ptr::eq(c, outer)));

        // Descending across an <iframe> boundary resets `search_container`.
        let iframe_child = find_target_node_in_apc(&apc, SUBFRAME_DOC_ID, 14);
        let Some(iframe_child) = iframe_child else {
            panic!("the iframe child resolves");
        };
        assert!(iframe_child.search_container.is_none());
    }
}
