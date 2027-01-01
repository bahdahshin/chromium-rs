// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `markdown_builder_unittest.cc`, and tests of the helpers.

use chromium_proto::components::optimization_guide::proto::features::common_quality_data::{
    AnchorData, AnnotatedPageContent, ContentAttributeType, ContentAttributes,
    ContentAttributes_ContentDataOneof, ContentNode, FormControlData, FormControlType,
    RedactionDecision, TextInfo, TextSize, TextStyle,
};
use url_parse_s1::gurl;
use url_s2::gurl::GURL;

use super::*;

/// Adds a child of `parent` with the attribute type `attribute_type`.
fn add_child(parent: &mut ContentNode, attribute_type: ContentAttributeType) -> &mut ContentNode {
    parent.children_nodes.push(ContentNode {
        content_attributes: Some(ContentAttributes {
            attribute_type: Some(attribute_type),
            ..Default::default()
        }),
        ..Default::default()
    });
    parent
        .children_nodes
        .last_mut()
        .expect("a child was just pushed")
}

/// Sets the content data of `node`.
fn set_content_data(node: &mut ContentNode, data: ContentAttributes_ContentDataOneof) {
    node.content_attributes
        .get_or_insert_with(ContentAttributes::default)
        .content_data = Some(data);
}

/// Sets the form control data of `node`.
fn set_form_control(node: &mut ContentNode, control: FormControlData) {
    set_content_data(
        node,
        ContentAttributes_ContentDataOneof::FormControlData(control),
    );
}

fn add_text_node<'a>(parent: &'a mut ContentNode, text: &str) -> &'a mut ContentNode {
    add_text_node_with_style(parent, text, TextSize::TEXT_SIZE_M_DEFAULT, false)
}

fn add_text_node_with_style<'a>(
    parent: &'a mut ContentNode,
    text: &str,
    text_size: TextSize,
    has_emphasis: bool,
) -> &'a mut ContentNode {
    let child = add_child(parent, ContentAttributeType::CONTENT_ATTRIBUTE_TEXT);
    set_content_data(
        child,
        ContentAttributes_ContentDataOneof::TextData(TextInfo {
            text_content: Some(text.to_string()),
            text_style: Some(TextStyle {
                text_size: Some(text_size),
                has_emphasis: Some(has_emphasis),
                ..Default::default()
            }),
            ..Default::default()
        }),
    );
    child
}

/// A page whose root node is of the type ROOT.
fn page_with_root() -> AnnotatedPageContent {
    let mut page_content = AnnotatedPageContent::default();
    let root = ContentNode {
        content_attributes: Some(ContentAttributes {
            attribute_type: Some(ContentAttributeType::CONTENT_ATTRIBUTE_ROOT),
            ..Default::default()
        }),
        ..Default::default()
    };
    page_content.root_node = Some(root);
    page_content
}

fn root_mut(page_content: &mut AnnotatedPageContent) -> &mut ContentNode {
    page_content
        .root_node
        .get_or_insert_with(ContentNode::default)
}

fn build(page_content: &AnnotatedPageContent, page_url: GURL) -> String {
    MarkdownBuilder::new(page_content, page_url).build()
}

#[test]
fn anchor_different_host() {
    let mut page_content = page_with_root();
    let root = root_mut(&mut page_content);
    let anchor = add_child(root, ContentAttributeType::CONTENT_ATTRIBUTE_ANCHOR);
    set_content_data(
        anchor,
        ContentAttributes_ContentDataOneof::AnchorData(AnchorData {
            url: Some("https://example.com/some/path".to_string()),
            ..Default::default()
        }),
    );
    add_text_node(anchor, "Go to Example");

    // PersistentHash("https://example.com/some/path") % 10000.
    assert_eq!(
        build(&page_content, gurl("https://google.com/home")),
        "[Go to Example (example.com)]{#27}"
    );
}

#[test]
fn anchor_same_host() {
    let mut page_content = page_with_root();
    let root = root_mut(&mut page_content);
    let anchor = add_child(root, ContentAttributeType::CONTENT_ATTRIBUTE_ANCHOR);
    set_content_data(
        anchor,
        ContentAttributes_ContentDataOneof::AnchorData(AnchorData {
            url: Some("https://google.com/some/path".to_string()),
            ..Default::default()
        }),
    );
    add_text_node(anchor, "Go to Google Path");

    // PersistentHash("https://google.com/some/path") % 10000.
    assert_eq!(
        build(&page_content, gurl("https://google.com/home")),
        "[Go to Google Path]{#4612}"
    );
}

#[test]
fn anchor_with_url() {
    let mut page_content = page_with_root();
    let root = root_mut(&mut page_content);
    let anchor = add_child(root, ContentAttributeType::CONTENT_ATTRIBUTE_ANCHOR);
    set_content_data(
        anchor,
        ContentAttributes_ContentDataOneof::AnchorData(AnchorData {
            url: Some("https://example.com/".to_string()),
            ..Default::default()
        }),
    );
    add_text_node(anchor, "Click here");

    // PersistentHash("https://example.com/") % 10000.
    assert_eq!(
        build(&page_content, gurl("https://google.com/home")),
        "[Click here (example.com)]{#1148}"
    );
}

#[test]
fn escape_link_identifiers_in_body_text() {
    let mut page_content = page_with_root();
    let root = root_mut(&mut page_content);
    let paragraph = add_child(root, ContentAttributeType::CONTENT_ATTRIBUTE_PARAGRAPH);
    add_text_node(
        paragraph,
        "This is a body text containing a spoofed tag: {#1234} and another {#abc}.",
    );

    assert_eq!(
        build(&page_content, GURL::default()),
        "This is a body text containing a spoofed tag: \\{#1234\\} and another {#abc}."
    );
}

#[test]
fn form_controls() {
    let mut page_content = page_with_root();
    let root = root_mut(&mut page_content);

    // Checkbox checked.
    let checkbox1 = add_child(root, ContentAttributeType::CONTENT_ATTRIBUTE_FORM_CONTROL);
    set_form_control(
        checkbox1,
        FormControlData {
            form_control_type: Some(FormControlType::FORM_CONTROL_TYPE_INPUT_CHECKBOX),
            is_checked: Some(true),
            ..Default::default()
        },
    );

    // Checkbox unchecked and required.
    let checkbox2 = add_child(root, ContentAttributeType::CONTENT_ATTRIBUTE_FORM_CONTROL);
    set_form_control(
        checkbox2,
        FormControlData {
            form_control_type: Some(FormControlType::FORM_CONTROL_TYPE_INPUT_CHECKBOX),
            is_checked: Some(false),
            is_required: Some(true),
            ..Default::default()
        },
    );

    // Radio checked.
    let radio1 = add_child(root, ContentAttributeType::CONTENT_ATTRIBUTE_FORM_CONTROL);
    set_form_control(
        radio1,
        FormControlData {
            form_control_type: Some(FormControlType::FORM_CONTROL_TYPE_INPUT_RADIO),
            is_checked: Some(true),
            ..Default::default()
        },
    );

    // Button.
    let button = add_child(root, ContentAttributeType::CONTENT_ATTRIBUTE_FORM_CONTROL);
    set_form_control(
        button,
        FormControlData {
            form_control_type: Some(FormControlType::FORM_CONTROL_TYPE_BUTTON_BUTTON),
            ..Default::default()
        },
    );
    add_text_node(button, "Submit");

    // Select.
    let select = add_child(root, ContentAttributeType::CONTENT_ATTRIBUTE_FORM_CONTROL);
    set_form_control(
        select,
        FormControlData {
            form_control_type: Some(FormControlType::FORM_CONTROL_TYPE_SELECT_ONE),
            ..Default::default()
        },
    );
    add_text_node(select, "Option 1");

    assert_eq!(
        build(&page_content, GURL::default()),
        "[x] [ ]* (x) [Submit]\n{(Option 1)}"
    );
}

#[test]
fn ordered_list() {
    let mut page_content = page_with_root();
    let root = root_mut(&mut page_content);
    let list = add_child(root, ContentAttributeType::CONTENT_ATTRIBUTE_ORDERED_LIST);
    let item1 = add_child(list, ContentAttributeType::CONTENT_ATTRIBUTE_LIST_ITEM);
    add_text_node(item1, "First Item");
    let item2 = add_child(list, ContentAttributeType::CONTENT_ATTRIBUTE_LIST_ITEM);
    add_text_node(item2, "Second Item");

    assert_eq!(
        build(&page_content, GURL::default()),
        "1. First Item\n2. Second Item"
    );
}

#[test]
fn heading_prefixes() {
    let mut page_content = page_with_root();
    let root = root_mut(&mut page_content);
    let headings = [
        (TextSize::TEXT_SIZE_XL, "Heading 1"),
        (TextSize::TEXT_SIZE_L, "Heading 2"),
        (TextSize::TEXT_SIZE_M_DEFAULT, "Heading 3"),
        (TextSize::TEXT_SIZE_S, "Heading 4"),
        (TextSize::TEXT_SIZE_XS, "Heading 5"),
    ];
    for (text_size, text) in headings {
        let heading = add_child(root, ContentAttributeType::CONTENT_ATTRIBUTE_HEADING);
        add_text_node_with_style(heading, text, text_size, false);
    }

    assert_eq!(
        build(&page_content, GURL::default()),
        "# Heading 1\n## Heading 2\n### Heading 3\n#### Heading 4\n##### Heading 5"
    );
}

#[test]
fn redaction_sensitive_data() {
    let mut page_content = page_with_root();
    let root = root_mut(&mut page_content);

    // Password input, redacted as a password.
    let pw1 = add_child(root, ContentAttributeType::CONTENT_ATTRIBUTE_FORM_CONTROL);
    set_form_control(
        pw1,
        FormControlData {
            redaction_decision: Some(
                RedactionDecision::REDACTION_DECISION_REDACTED_HAS_BEEN_PASSWORD,
            ),
            ..Default::default()
        },
    );

    // Password input with no redaction information.
    let pw2 = add_child(root, ContentAttributeType::CONTENT_ATTRIBUTE_FORM_CONTROL);
    set_form_control(
        pw2,
        FormControlData {
            form_control_type: Some(FormControlType::FORM_CONTROL_TYPE_INPUT_PASSWORD),
            ..Default::default()
        },
    );

    // Credit card data.
    let cc = add_child(root, ContentAttributeType::CONTENT_ATTRIBUTE_FORM_CONTROL);
    set_form_control(
        cc,
        FormControlData {
            redaction_decision: Some(
                RedactionDecision::REDACTION_DECISION_REDACTED_IS_SENSITIVE_PAYMENT_FIELD,
            ),
            ..Default::default()
        },
    );

    assert_eq!(
        build(&page_content, GURL::default()),
        "___<redacted password>\n___<redacted password>\n___<redacted credit card data>"
    );
}

#[test]
fn iframe_formatting() {
    let mut page_content = page_with_root();
    let root = root_mut(&mut page_content);
    let iframe = add_child(root, ContentAttributeType::CONTENT_ATTRIBUTE_IFRAME);
    add_text_node(iframe, "Content Inside Iframe");

    assert_eq!(
        build(&page_content, GURL::default()),
        "---\nContent Inside Iframe\n---"
    );
}

#[test]
fn emphasis_suppression() {
    let mut page_content = page_with_root();
    let root = root_mut(&mut page_content);

    // Text with emphasis is formatted.
    let paragraph = add_child(root, ContentAttributeType::CONTENT_ATTRIBUTE_PARAGRAPH);
    add_text_node_with_style(
        paragraph,
        "Emphasized Text",
        TextSize::TEXT_SIZE_M_DEFAULT,
        true,
    );

    // Emphasis in a heading is not formatted.
    let heading = add_child(root, ContentAttributeType::CONTENT_ATTRIBUTE_HEADING);
    add_text_node_with_style(heading, "Heading Emphasis", TextSize::TEXT_SIZE_L, true);

    // Emphasis in an anchor is not formatted.
    let anchor = add_child(root, ContentAttributeType::CONTENT_ATTRIBUTE_ANCHOR);
    add_text_node_with_style(anchor, "Link Emphasis", TextSize::TEXT_SIZE_M_DEFAULT, true);

    assert_eq!(
        build(&page_content, GURL::default()),
        "*Emphasized Text*\n## Heading Emphasis\n[Link Emphasis]"
    );
}

#[test]
fn persistent_hash_matches_super_fast_hash() {
    // Values of the reference SuperFastHash, modulo 10000 in the comments.
    assert_eq!(persistent_hash(b""), 0);
    assert_eq!(
        persistent_hash(b"https://example.com/some/path"),
        2_061_330_027
    );
    assert_eq!(
        persistent_hash(b"https://google.com/some/path"),
        2_907_644_612
    );
    assert_eq!(persistent_hash(b"https://example.com/"), 4_228_941_148);
    assert_eq!(persistent_hash(b"https://example.com/a"), 3_555_636_099);
    assert_eq!(persistent_hash(b"https://google.com/x"), 2_677_717_836);
}

#[test]
fn collapse_whitespace_ascii_cases() {
    assert_eq!(collapse_whitespace_ascii("  a \t b  ", false), "a b");
    assert_eq!(collapse_whitespace_ascii("a\n  b", false), "a b");
    assert_eq!(collapse_whitespace_ascii("a \n b", true), "ab");
    assert_eq!(collapse_whitespace_ascii("a \n b", false), "a b");
    assert_eq!(collapse_whitespace_ascii("\x0B\x0C", true), "");
    assert_eq!(collapse_whitespace_ascii("", true), "");
}

#[test]
fn escape_link_identifiers_cases() {
    assert_eq!(escape_link_identifiers("{#1}"), "\\{#1\\}");
    assert_eq!(escape_link_identifiers("{#}"), "{#}");
    assert_eq!(escape_link_identifiers("{#12x}"), "{#12x}");
    assert_eq!(escape_link_identifiers("é{#7}"), "é\\{#7\\}");
}

#[test]
fn generate_url_hashes_skips_nodes_without_attributes() {
    let mut page_content = page_with_root();
    let root = root_mut(&mut page_content);
    // A node without attributes is not walked, so its anchor is not hashed.
    root.children_nodes.push(ContentNode::default());
    root.children_nodes[0].children_nodes.push(ContentNode {
        content_attributes: Some(ContentAttributes {
            attribute_type: Some(ContentAttributeType::CONTENT_ATTRIBUTE_ANCHOR),
            content_data: Some(ContentAttributes_ContentDataOneof::AnchorData(AnchorData {
                url: Some("https://example.com/".to_string()),
                ..Default::default()
            })),
            ..Default::default()
        }),
        ..Default::default()
    });
    assert!(MarkdownBuilder::generate_url_hashes(&page_content).is_empty());
}
