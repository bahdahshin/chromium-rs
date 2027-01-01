// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `chrome/browser/ui/webui/ai_overlay_dialog/markdown_builder.{h,cc}`: the
//! `ttc::MarkdownBuilder` class, which converts an
//! `optimization_guide::proto::AnnotatedPageContent` into markdown.

use std::collections::{HashMap, HashSet};

use chromium_proto::components::optimization_guide::proto::features::common_quality_data::{
    AnnotatedPageContent, AnnotatedRole, ContentAttributeType, ContentAttributes, ContentNode,
    FormControlType, ImageInfo, RedactionDecision, TableRowType, TextInfo, TextSize, VideoData,
};
use url_s2::gurl::GURL;

/// `base::PersistentHash`: SuperFastHash from `base/third_party/superfasthash`.
/// The value must not change, since it is meant to be stored.
fn persistent_hash(data: &[u8]) -> u32 {
    fn get16(bytes: &[u8], at: usize) -> u32 {
        let lo = u32::from(bytes.get(at).copied().unwrap_or(0));
        let hi = u32::from(bytes.get(at + 1).copied().unwrap_or(0));
        (hi << 8).wrapping_add(lo)
    }
    if data.is_empty() {
        return 0;
    }
    let len = data.len();
    let mut hash = len as u32;
    let rem = len & 3;
    let blocks = len >> 2;
    for block in 0..blocks {
        let at = block * 4;
        hash = hash.wrapping_add(get16(data, at));
        let tmp = (get16(data, at + 2) << 11) ^ hash;
        hash = (hash << 16) ^ tmp;
        hash = hash.wrapping_add(hash >> 11);
    }
    // The end cases read the bytes after the last full block.
    let tail = blocks * 4;
    let byte = |i: usize| data.get(tail + i).copied().unwrap_or(0);
    match rem {
        3 => {
            hash = hash.wrapping_add(get16(data, tail));
            hash ^= hash << 16;
            // The byte is signed, as in the C code.
            hash ^= (i32::from(byte(2) as i8) as u32) << 18;
            hash = hash.wrapping_add(hash >> 11);
        }
        2 => {
            hash = hash.wrapping_add(get16(data, tail));
            hash ^= hash << 11;
            hash = hash.wrapping_add(hash >> 17);
        }
        1 => {
            hash = hash.wrapping_add(i32::from(byte(0) as i8) as u32);
            hash ^= hash << 10;
            hash = hash.wrapping_add(hash >> 1);
        }
        _ => {}
    }
    // Force avalanching of the final 127 bits.
    hash ^= hash << 3;
    hash = hash.wrapping_add(hash >> 5);
    hash ^= hash << 4;
    hash = hash.wrapping_add(hash >> 17);
    hash ^= hash << 25;
    hash = hash.wrapping_add(hash >> 6);
    hash
}

/// `base::CollapseWhitespaceASCII(text, trim_sequences_with_line_breaks)`.
///
/// Whitespace is the six ASCII characters of `base::kWhitespaceASCII`. A run of
/// whitespace becomes one space, and leading and trailing runs are removed. With
/// `trim_sequences_with_line_breaks`, a run that contains CR or LF is removed
/// entirely. Only ASCII is changed, so the text stays valid UTF-8.
fn collapse_whitespace_ascii(text: &str, trim_sequences_with_line_breaks: bool) -> String {
    let is_whitespace = |c: char| matches!(c, '\t' | '\n' | '\x0B' | '\x0C' | '\r' | ' ');
    let mut result: Vec<char> = Vec::with_capacity(text.len());
    // Pretend that we are already in a trimmed run, so that leading whitespace is
    // dropped.
    let mut in_whitespace = true;
    let mut already_trimmed = true;
    for c in text.chars() {
        if is_whitespace(c) {
            if !in_whitespace {
                // Reduce all whitespace runs to a single space.
                in_whitespace = true;
                result.push(' ');
            }
            if trim_sequences_with_line_breaks && !already_trimmed && (c == '\n' || c == '\r') {
                // A run that contains CR or LF is eliminated entirely.
                already_trimmed = true;
                result.pop();
            }
        } else {
            // Other characters are copied across.
            in_whitespace = false;
            already_trimmed = false;
            result.push(c);
        }
    }
    if in_whitespace && !already_trimmed {
        // Trailing whitespace is eliminated.
        result.pop();
    }
    result.into_iter().collect()
}

fn is_section_header(node: &ContentNode) -> bool {
    node.content_attributes()
        .annotated_roles
        .iter()
        .any(|role| {
            matches!(
                *role,
                AnnotatedRole::ANNOTATED_ROLE_HEADER
                    | AnnotatedRole::ANNOTATED_ROLE_NAV
                    | AnnotatedRole::ANNOTATED_ROLE_SEARCH
                    | AnnotatedRole::ANNOTATED_ROLE_MAIN
                    | AnnotatedRole::ANNOTATED_ROLE_ARTICLE
                    | AnnotatedRole::ANNOTATED_ROLE_SECTION
                    | AnnotatedRole::ANNOTATED_ROLE_ASIDE
                    | AnnotatedRole::ANNOTATED_ROLE_FOOTER
            )
        })
}

fn get_emphasis_syntax(text_info: &TextInfo) -> String {
    let mut emph_count = 0;
    if text_info.text_style().has_emphasis() {
        emph_count += 1;
    }
    match text_info.text_style().text_size() {
        TextSize::TEXT_SIZE_L => emph_count += 1,
        TextSize::TEXT_SIZE_XL => emph_count += 2,
        _ => {}
    }
    if emph_count == 0 {
        return String::new();
    }
    "*".repeat(emph_count)
}

fn get_heading_prefix_for_text_size(text_size: TextSize) -> &'static str {
    match text_size {
        TextSize::TEXT_SIZE_XS => "#####",
        TextSize::TEXT_SIZE_S => "####",
        TextSize::TEXT_SIZE_L => "##",
        TextSize::TEXT_SIZE_XL => "#",
        _ => "###",
    }
}

fn get_heading_prefix(children: &[ContentNode]) -> &'static str {
    for child in children {
        if child.content_attributes().attribute_type()
            == ContentAttributeType::CONTENT_ATTRIBUTE_TEXT
        {
            return get_heading_prefix_for_text_size(
                child
                    .content_attributes()
                    .text_data()
                    .text_style()
                    .text_size(),
            );
        }
    }
    ""
}

fn get_number_of_cells_in_row(node: &ContentNode) -> usize {
    node.children_nodes
        .iter()
        .filter(|child| {
            child.content_attributes().attribute_type()
                == ContentAttributeType::CONTENT_ATTRIBUTE_TABLE_CELL
        })
        .count()
}

fn is_password_field_with_no_redaction_info(node: &ContentNode) -> bool {
    node.content_attributes().attribute_type()
        == ContentAttributeType::CONTENT_ATTRIBUTE_FORM_CONTROL
        && node
            .content_attributes()
            .form_control_data()
            .form_control_type()
            == FormControlType::FORM_CONTROL_TYPE_INPUT_PASSWORD
        && !node
            .content_attributes()
            .form_control_data()
            .has_redaction_decision()
}

fn is_password_input(node: &ContentNode) -> bool {
    (node.content_attributes().attribute_type()
        == ContentAttributeType::CONTENT_ATTRIBUTE_FORM_CONTROL
        && node
            .content_attributes()
            .form_control_data()
            .redaction_decision()
            == RedactionDecision::REDACTION_DECISION_REDACTED_HAS_BEEN_PASSWORD)
        || is_password_field_with_no_redaction_info(node)
}

fn is_credit_card_form_control(node: &ContentNode) -> bool {
    node.content_attributes().attribute_type()
        == ContentAttributeType::CONTENT_ATTRIBUTE_FORM_CONTROL
        && node
            .content_attributes()
            .form_control_data()
            .redaction_decision()
            == RedactionDecision::REDACTION_DECISION_REDACTED_IS_SENSITIVE_PAYMENT_FIELD
}

fn should_redact_node(node: &ContentNode) -> bool {
    is_password_input(node) || is_credit_card_form_control(node)
}

/// Escapes `{#123}` so that it is not read as a link identifier.
fn escape_link_identifiers(input: &str) -> String {
    let chars: Vec<char> = input.chars().collect();
    let mut result = String::with_capacity(input.len());
    let mut i = 0;
    while let Some(&c) = chars.get(i) {
        if c == '{' && chars.get(i + 1) == Some(&'#') {
            let mut j = i + 2;
            while chars.get(j).is_some_and(char::is_ascii_digit) {
                j += 1;
            }
            if j > i + 2 && chars.get(j) == Some(&'}') {
                result.push_str("\\{#");
                if let Some(digits) = chars.get(i + 2..j) {
                    result.extend(digits.iter());
                }
                result.push_str("\\}");
                i = j + 1;
                continue;
            }
        }
        result.push(c);
        i += 1;
    }
    result
}

fn walk_for_hashes(
    node: &ContentNode,
    url_to_hash: &mut HashMap<String, i32>,
    used_hashes: &mut HashSet<i32>,
) {
    if !node.has_content_attributes() {
        return;
    }
    let attributes = node.content_attributes();
    if attributes.attribute_type() == ContentAttributeType::CONTENT_ATTRIBUTE_ANCHOR
        && attributes.anchor_data().has_url()
    {
        let url = attributes.anchor_data().url();
        if !url_to_hash.contains_key(url) {
            let mut hash = (persistent_hash(url.as_bytes()) % 10000) as i32;
            while used_hashes.contains(&hash) {
                hash = (hash + 1) % 10000;
            }
            url_to_hash.insert(url.to_string(), hash);
            used_hashes.insert(hash);
        }
    }
    for child in &node.children_nodes {
        walk_for_hashes(child, url_to_hash, used_hashes);
    }
}

/// The text of a host as it is written in a markdown link. The canonical host
/// of a `GURL` is ASCII, so the text is the same as the bytes.
fn host_text(host: &[u8]) -> Option<&str> {
    std::str::from_utf8(host).ok()
}

/// Converts `AnnotatedPageContent` into markdown, as `ttc::MarkdownBuilder`.
pub struct MarkdownBuilder<'a> {
    page_content: &'a AnnotatedPageContent,
    walk_state: WalkState,
    page_url: GURL,
    url_to_hash: HashMap<String, i32>,
}

#[derive(Default)]
struct WalkState {
    lines: Vec<String>,
    ordered_list_item_index: i32,
}

impl WalkState {
    fn new() -> Self {
        Self {
            lines: Vec::new(),
            ordered_list_item_index: 1,
        }
    }

    /// `walk_state_.lines.back() += text`. The lines are never empty where this
    /// is called, since `set_up_line` adds the first one.
    fn append_to_last(&mut self, text: &str) {
        if let Some(last) = self.lines.last_mut() {
            last.push_str(text);
        }
    }
}

impl<'a> MarkdownBuilder<'a> {
    /// Returns a builder for `page_content`, whose links are shown relative to
    /// `page_url`.
    pub fn new(page_content: &'a AnnotatedPageContent, page_url: GURL) -> Self {
        Self {
            page_content,
            walk_state: WalkState::new(),
            page_url,
            url_to_hash: HashMap::new(),
        }
    }

    /// Gives each distinct anchor URL a short number, which is unique within the
    /// page content. The number is not in use by another URL.
    pub fn generate_url_hashes(page_content: &AnnotatedPageContent) -> HashMap<String, i32> {
        let mut url_to_hash = HashMap::new();
        let mut used_hashes = HashSet::new();
        walk_for_hashes(page_content.root_node(), &mut url_to_hash, &mut used_hashes);
        url_to_hash
    }

    /// Builds and returns the markdown representation of the page content.
    pub fn build(&mut self) -> String {
        let page_content = self.page_content;
        self.url_to_hash = Self::generate_url_hashes(page_content);
        let mut parent_chain: Vec<&'a ContentNode> = Vec::new();
        self.walk_content_nodes(&mut parent_chain, page_content.root_node());
        self.join_lines()
    }

    /// Returns whether a node of this kind is a table cell. The C++ class does
    /// not use it either.
    pub fn is_table_cell(attributes: &ContentAttributes) -> bool {
        attributes.attribute_type() == ContentAttributeType::CONTENT_ATTRIBUTE_TABLE_CELL
    }

    fn walk_content_nodes(
        &mut self,
        parent_chain: &mut Vec<&'a ContentNode>,
        node: &'a ContentNode,
    ) {
        if !node.has_content_attributes() {
            return;
        }

        self.process_node_before_subtree(parent_chain, node);

        parent_chain.push(node);

        if !should_redact_node(node) {
            for child in &node.children_nodes {
                self.walk_content_nodes(parent_chain, child);
            }
        }

        parent_chain.pop();

        self.process_node_after_subtree(node);
    }

    fn process_node_before_subtree(
        &mut self,
        parent_chain: &[&'a ContentNode],
        node: &ContentNode,
    ) {
        self.set_up_line(parent_chain, node);

        self.add_markdown_before_subtree(parent_chain, node);

        let content = if is_password_input(node) {
            "<redacted password>".to_string()
        } else if is_credit_card_form_control(node) {
            "<redacted credit card data>".to_string()
        } else {
            self.get_content(parent_chain, node)
        };

        if !content.is_empty() {
            self.walk_state.append_to_last(&content);
        }
    }

    fn process_node_after_subtree(&mut self, node: &ContentNode) {
        self.add_markdown_after_subtree(node);
        self.complete_line(node);
    }

    fn add_markdown_before_subtree(
        &mut self,
        parent_chain: &[&'a ContentNode],
        node: &ContentNode,
    ) {
        let attributes = node.content_attributes();
        match attributes.attribute_type() {
            ContentAttributeType::CONTENT_ATTRIBUTE_IFRAME => {
                self.walk_state.append_to_last("---");
                self.walk_state.lines.push(String::new());
            }
            ContentAttributeType::CONTENT_ATTRIBUTE_CONTAINER => {
                if is_section_header(node) {
                    self.walk_state.append_to_last("---");
                    self.walk_state.lines.push(String::new());
                }
            }
            ContentAttributeType::CONTENT_ATTRIBUTE_ORDERED_LIST => {
                self.walk_state.ordered_list_item_index = 1;
            }
            ContentAttributeType::CONTENT_ATTRIBUTE_LIST_ITEM => {
                let prefix = self.get_list_item_prefix(parent_chain);
                self.walk_state.append_to_last(&prefix);
            }
            ContentAttributeType::CONTENT_ATTRIBUTE_TABLE_ROW => {
                self.walk_state.append_to_last("|");
            }
            ContentAttributeType::CONTENT_ATTRIBUTE_FORM_CONTROL => {
                let control = attributes.form_control_data();
                match control.form_control_type() {
                    FormControlType::FORM_CONTROL_TYPE_INPUT_CHECKBOX => {
                        self.walk_state.append_to_last(if control.is_checked() {
                            "[x]"
                        } else {
                            "[ ]"
                        });
                    }
                    FormControlType::FORM_CONTROL_TYPE_INPUT_RADIO => {
                        self.walk_state.append_to_last(if control.is_checked() {
                            "(x)"
                        } else {
                            "( )"
                        });
                    }
                    FormControlType::FORM_CONTROL_TYPE_SELECT_ONE
                    | FormControlType::FORM_CONTROL_TYPE_SELECT_MULTIPLE => {
                        self.walk_state.append_to_last("{(");
                    }
                    FormControlType::FORM_CONTROL_TYPE_BUTTON_BUTTON
                    | FormControlType::FORM_CONTROL_TYPE_BUTTON_SUBMIT
                    | FormControlType::FORM_CONTROL_TYPE_BUTTON_RESET
                    | FormControlType::FORM_CONTROL_TYPE_BUTTON_POPOVER
                    | FormControlType::FORM_CONTROL_TYPE_INPUT_BUTTON
                    | FormControlType::FORM_CONTROL_TYPE_INPUT_RESET
                    | FormControlType::FORM_CONTROL_TYPE_INPUT_SUBMIT => {
                        self.walk_state.append_to_last("[");
                    }
                    _ => self.walk_state.append_to_last("___"),
                }
            }
            ContentAttributeType::CONTENT_ATTRIBUTE_ANCHOR => {
                self.walk_state.append_to_last("[");
            }
            ContentAttributeType::CONTENT_ATTRIBUTE_HEADING => {
                let prefix = get_heading_prefix(&node.children_nodes);
                self.walk_state.append_to_last(prefix);
            }
            _ => {}
        }
    }

    fn add_markdown_after_subtree(&mut self, node: &ContentNode) {
        let attributes = node.content_attributes();
        match attributes.attribute_type() {
            ContentAttributeType::CONTENT_ATTRIBUTE_IFRAME => {
                self.walk_state.lines.push("---".to_string());
            }
            ContentAttributeType::CONTENT_ATTRIBUTE_CONTAINER => {
                if is_section_header(node) {
                    self.walk_state.lines.push("---".to_string());
                }
            }
            ContentAttributeType::CONTENT_ATTRIBUTE_TABLE_ROW => {
                if attributes.table_row_data().r#type() == TableRowType::TABLE_ROW_TYPE_HEADER {
                    let cell_count = get_number_of_cells_in_row(node);
                    let mut separator = "|".to_string();
                    for _ in 0..cell_count {
                        separator.push_str(" ----- |");
                    }
                    self.walk_state.lines.push(separator);
                }
            }
            ContentAttributeType::CONTENT_ATTRIBUTE_TABLE_CELL => {
                self.walk_state.append_to_last(" |");
            }
            ContentAttributeType::CONTENT_ATTRIBUTE_ANCHOR => {
                let mut linked = false;
                if attributes.anchor_data().has_url() {
                    let anchor_url_str = attributes.anchor_data().url();
                    let anchor_url = url_parse_s1::gurl(anchor_url_str);
                    if anchor_url.is_valid()
                        && !anchor_url.host().is_empty()
                        && self.page_url.is_valid()
                        && anchor_url.host() != self.page_url.host()
                    {
                        if let Some(host) = host_text(anchor_url.host()) {
                            self.walk_state.append_to_last(&format!(" ({host})"));
                        }
                    }
                    if let Some(hash) = self.url_to_hash.get(anchor_url_str) {
                        self.walk_state.append_to_last(&format!("]{{#{hash}}}"));
                        linked = true;
                    }
                }
                if !linked {
                    self.walk_state.append_to_last("]");
                }
            }
            ContentAttributeType::CONTENT_ATTRIBUTE_FORM_CONTROL => {
                let control = attributes.form_control_data();
                match control.form_control_type() {
                    FormControlType::FORM_CONTROL_TYPE_SELECT_ONE
                    | FormControlType::FORM_CONTROL_TYPE_SELECT_MULTIPLE => {
                        self.walk_state.append_to_last(")}");
                    }
                    FormControlType::FORM_CONTROL_TYPE_BUTTON_BUTTON
                    | FormControlType::FORM_CONTROL_TYPE_BUTTON_SUBMIT
                    | FormControlType::FORM_CONTROL_TYPE_BUTTON_RESET
                    | FormControlType::FORM_CONTROL_TYPE_BUTTON_POPOVER
                    | FormControlType::FORM_CONTROL_TYPE_INPUT_BUTTON
                    | FormControlType::FORM_CONTROL_TYPE_INPUT_RESET
                    | FormControlType::FORM_CONTROL_TYPE_INPUT_SUBMIT => {
                        self.walk_state.append_to_last("]");
                    }
                    _ => {}
                }
                if control.is_required() {
                    self.walk_state.append_to_last("*");
                }
            }
            _ => {}
        }
    }

    fn get_content(&self, parent_chain: &[&'a ContentNode], node: &ContentNode) -> String {
        let attributes = node.content_attributes();
        let mut content = match attributes.attribute_type() {
            ContentAttributeType::CONTENT_ATTRIBUTE_TABLE => {
                attributes.table_data().table_name().to_string()
            }
            ContentAttributeType::CONTENT_ATTRIBUTE_FORM => {
                attributes.form_data().form_name().to_string()
            }
            ContentAttributeType::CONTENT_ATTRIBUTE_TEXT => {
                self.format_text(attributes.text_data(), parent_chain)
            }
            ContentAttributeType::CONTENT_ATTRIBUTE_SVG_ROOT => {
                if node.children_nodes.is_empty() {
                    attributes.svg_root_data().inner_text().to_string()
                } else {
                    String::new()
                }
            }
            ContentAttributeType::CONTENT_ATTRIBUTE_IMAGE => {
                Self::format_image(attributes.image_data())
            }
            ContentAttributeType::CONTENT_ATTRIBUTE_VIDEO => {
                Self::format_video(attributes.video_data())
            }
            _ => String::new(),
        };
        if content.is_empty() && attributes.has_label() {
            content = attributes.label().to_string();
        }
        content
    }

    fn format_text(&self, text_info: &TextInfo, parent_chain: &[&'a ContentNode]) -> String {
        let text =
            escape_link_identifiers(&collapse_whitespace_ascii(text_info.text_content(), false));
        if text.is_empty() {
            return text;
        }
        if let Some(parent) = parent_chain.last() {
            let parent_attributes = parent.content_attributes();
            if Self::is_anchor(parent_attributes)
                || Self::is_form_control_in_parent_chain(parent_chain)
                || Self::is_heading(parent_attributes)
            {
                return text;
            }
        }
        let emphasis = get_emphasis_syntax(text_info);
        format!("{emphasis}{text}{emphasis}")
    }

    fn format_image(image_info: &ImageInfo) -> String {
        let caption = image_info.image_caption();
        if caption.is_empty() {
            return String::new();
        }
        format!("![{caption}]")
    }

    fn format_video(video_data: &VideoData) -> String {
        if video_data.url().is_empty() {
            return String::new();
        }
        format!("![video]({})", video_data.url())
    }

    fn get_list_item_prefix(&mut self, parent_chain: &[&'a ContentNode]) -> String {
        for list_node in parent_chain.iter().rev() {
            let attribute_type = list_node.content_attributes().attribute_type();
            if attribute_type == ContentAttributeType::CONTENT_ATTRIBUTE_ORDERED_LIST {
                let prefix = format!("{}. ", self.walk_state.ordered_list_item_index);
                self.walk_state.ordered_list_item_index += 1;
                return prefix;
            } else if attribute_type == ContentAttributeType::CONTENT_ATTRIBUTE_UNORDERED_LIST {
                return "- ".to_string();
            }
        }
        "- ".to_string()
    }

    fn add_space(&mut self) {
        if let Some(last) = self.walk_state.lines.last_mut() {
            if !last.is_empty() && !last.ends_with(' ') {
                last.push(' ');
            }
        }
    }

    fn set_up_line(&mut self, parent_chain: &[&'a ContentNode], node: &ContentNode) {
        if self.walk_state.lines.is_empty() {
            self.walk_state.lines.push(String::new());
        }
        match node.content_attributes().attribute_type() {
            ContentAttributeType::CONTENT_ATTRIBUTE_ROOT
            | ContentAttributeType::CONTENT_ATTRIBUTE_IFRAME
            | ContentAttributeType::CONTENT_ATTRIBUTE_HEADING
            | ContentAttributeType::CONTENT_ATTRIBUTE_PARAGRAPH
            | ContentAttributeType::CONTENT_ATTRIBUTE_FORM
            | ContentAttributeType::CONTENT_ATTRIBUTE_TABLE
            | ContentAttributeType::CONTENT_ATTRIBUTE_LIST_ITEM
            | ContentAttributeType::CONTENT_ATTRIBUTE_TABLE_ROW => {
                self.walk_state.lines.push(String::new());
            }
            ContentAttributeType::CONTENT_ATTRIBUTE_CONTAINER => {
                if is_section_header(node) {
                    self.walk_state.lines.push(String::new());
                }
            }
            ContentAttributeType::CONTENT_ATTRIBUTE_FORM_CONTROL
            | ContentAttributeType::CONTENT_ATTRIBUTE_ANCHOR => {
                self.add_space();
            }
            ContentAttributeType::CONTENT_ATTRIBUTE_SVG_ROOT
            | ContentAttributeType::CONTENT_ATTRIBUTE_TEXT
            | ContentAttributeType::CONTENT_ATTRIBUTE_IMAGE => {
                if let Some(parent) = parent_chain.last() {
                    if Self::is_anchor(parent.content_attributes())
                        || Self::is_form_control_in_parent_chain(parent_chain)
                    {
                        let last = self.walk_state.lines.last().map_or("", String::as_str);
                        if last.ends_with('[')
                            || last.ends_with("___")
                            || last.ends_with('(')
                            || last.ends_with('{')
                        {
                            return;
                        }
                    }
                }
                self.add_space();
            }
            _ => {}
        }
    }

    fn complete_line(&mut self, node: &ContentNode) {
        match node.content_attributes().attribute_type() {
            ContentAttributeType::CONTENT_ATTRIBUTE_ROOT
            | ContentAttributeType::CONTENT_ATTRIBUTE_IFRAME
            | ContentAttributeType::CONTENT_ATTRIBUTE_HEADING
            | ContentAttributeType::CONTENT_ATTRIBUTE_PARAGRAPH
            | ContentAttributeType::CONTENT_ATTRIBUTE_FORM
            | ContentAttributeType::CONTENT_ATTRIBUTE_TABLE
            | ContentAttributeType::CONTENT_ATTRIBUTE_LIST_ITEM
            | ContentAttributeType::CONTENT_ATTRIBUTE_TABLE_ROW => {
                self.walk_state.lines.push(String::new());
            }
            ContentAttributeType::CONTENT_ATTRIBUTE_CONTAINER => {
                if is_section_header(node) {
                    self.walk_state.lines.push(String::new());
                }
            }
            ContentAttributeType::CONTENT_ATTRIBUTE_FORM_CONTROL => {
                match node
                    .content_attributes()
                    .form_control_data()
                    .form_control_type()
                {
                    FormControlType::FORM_CONTROL_TYPE_INPUT_CHECKBOX
                    | FormControlType::FORM_CONTROL_TYPE_INPUT_RADIO => {}
                    _ => self.walk_state.lines.push(String::new()),
                }
            }
            _ => {}
        }
    }

    fn is_heading(attributes: &ContentAttributes) -> bool {
        attributes.attribute_type() == ContentAttributeType::CONTENT_ATTRIBUTE_HEADING
    }

    fn is_anchor(attributes: &ContentAttributes) -> bool {
        attributes.attribute_type() == ContentAttributeType::CONTENT_ATTRIBUTE_ANCHOR
    }

    fn is_form_control_in_parent_chain(parent_chain: &[&ContentNode]) -> bool {
        parent_chain.iter().any(|node| {
            node.content_attributes().attribute_type()
                == ContentAttributeType::CONTENT_ATTRIBUTE_FORM_CONTROL
        })
    }

    /// Joins the lines that have text. A line that is blank after its
    /// whitespace is collapsed is left out, and the others are kept as they are.
    fn join_lines(&self) -> String {
        let mut out = String::new();
        for line in &self.walk_state.lines {
            if collapse_whitespace_ascii(line, true).is_empty() {
                continue;
            }
            if !out.is_empty() {
                out.push('\n');
            }
            out.push_str(line);
        }
        out
    }
}

#[cfg(test)]
mod tests;
