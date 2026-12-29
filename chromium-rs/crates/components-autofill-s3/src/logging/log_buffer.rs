// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/core/common/logging/log_buffer.h` and `.cc`.
//!
//! A `LogBuffer` builds a small tree of HTML-like nodes for the Autofill
//! internals page. The C++ streams tags, attributes and text into it with
//! `operator<<`. Here the same steps are methods that return `&mut Self`, so
//! they can be chained.
//!
//! Each node is a [`Dict`]: `type` is `element`, `text` or `fragment`, `value`
//! is the tag name or the text, `children` (optional) is a list of nodes, and
//! `attributes` (optional) is a dictionary of attribute names to values.

use chromium_base::value::{Dict, Value};
use url_s2::gurl::GURL;
use url_s2::url_util::UrlFunctions;

use super::log_macros::LoggerTraits;

/// The stack of values being constructed. Each item is a node, see the module
/// documentation. The last item is the node being constructed. Once it is
/// closed with [`LogBuffer::ctag`], it is popped from the stack and attached as
/// a child of the node below it. Only the first item is a `fragment`, and it
/// is never closed.
#[derive(Clone, Debug, PartialEq)]
pub struct LogBuffer {
    buffer: Vec<Dict>,
    active: bool,
}

impl Default for LogBuffer {
    fn default() -> Self {
        Self::new()
    }
}

impl LogBuffer {
    /// An active buffer, `LogBuffer()` in C++.
    pub fn new() -> Self {
        Self::with_active(true)
    }

    /// `LogBuffer(IsActive)`. An inactive buffer ignores everything written to
    /// it, and [`LogBuffer::retrieve_result`] returns `None`.
    pub fn with_active(active: bool) -> Self {
        let buffer = if active {
            vec![create_empty_fragment()]
        } else {
            Vec::new()
        };
        Self { buffer, active }
    }

    /// Returns the contents of the buffer if any and empties it.
    ///
    /// Tags that are not closed yet are closed first. A fragment with a single
    /// child gives that child. The result is `None` if there is nothing to
    /// return.
    pub fn retrieve_result(&mut self) -> Option<Dict> {
        // The buffer should always start with a fragment, so there is always
        // something to return once it is empty of open tags.
        while self.buffer.len() > 1 {
            self.ctag();
        }
        let first = self.buffer.first_mut()?;
        let children = match first.get_mut("children") {
            Some(Value::List(children)) => children,
            _ => return None,
        };
        if children.is_empty() {
            return None;
        }
        if children.len() == 1 {
            // Like the C++, the child is moved out and its slot keeps an empty
            // dictionary.
            let child = children.first_mut()?;
            return match std::mem::replace(child, Value::Dict(Dict::new())) {
                Value::Dict(dict) => Some(dict),
                _ => None,
            };
        }
        // The fragment is replaced by a new empty one, and returned.
        Some(std::mem::replace(first, create_empty_fragment()))
    }

    /// Returns whether an active WebUI is listening. If false, the buffer may
    /// not do any logging.
    pub fn active(&self) -> bool {
        self.active
    }

    /// `operator<<(LogBuffer&, Tag&&)`: opens an element with the given name.
    pub fn tag(&mut self, name: &str) -> &mut Self {
        if !self.active {
            return self;
        }
        let mut dict = Dict::new();
        dict.insert("type".to_string(), Value::from("element"));
        dict.insert("value".to_string(), Value::from(name));
        self.buffer.push(dict);
        self
    }

    /// `operator<<(LogBuffer&, CTag&&)`: closes the element that is open last.
    /// The first item, the fragment, is never closed.
    pub fn ctag(&mut self) -> &mut Self {
        if !self.active {
            return self;
        }
        if self.buffer.len() <= 1 {
            return self;
        }
        if let Some(node_to_add) = self.buffer.pop() {
            append_child_to_last_node(&mut self.buffer, node_to_add);
        }
        self
    }

    /// `LogBuffer << CTag{name}`: the name is not used, and only exists for
    /// readability in C++. See [`LogBuffer::ctag`].
    pub fn ctag_named(&mut self, _opt_name: &str) -> &mut Self {
        self.ctag()
    }

    /// `operator<<(LogBuffer&, Attrib&&)`: sets an attribute on the open
    /// element. The C++ requires that the last item is an element.
    pub fn attrib(&mut self, name: &str, value: &str) -> &mut Self {
        if !self.active {
            return self;
        }
        let Some(node) = self.buffer.last_mut() else {
            return self;
        };
        debug_assert!(is_element(node));
        if let Some(Value::Dict(attributes)) = node.get_mut("attributes") {
            attributes.insert(name.to_string(), Value::from(value));
        } else {
            let mut dict = Dict::new();
            dict.insert(name.to_string(), Value::from(value));
            node.insert("attributes".to_string(), Value::Dict(dict));
        }
        self
    }

    /// `operator<<(LogBuffer&, Br&&)`: an empty `br` element.
    pub fn br(&mut self) -> &mut Self {
        self.tag("br").ctag()
    }

    /// `operator<<(LogBuffer&, std::string_view)`: a text node. The text is
    /// not HTML escaped, because the rest of the framework escapes it. Empty
    /// text writes nothing. Text that follows a text node in the same element
    /// is added to that node.
    pub fn text(&mut self, text: &str) -> &mut Self {
        if !self.active {
            return self;
        }
        if text.is_empty() {
            return self;
        }
        if try_coalesce_string(&mut self.buffer, text) {
            return self;
        }
        let mut node_to_add = Dict::new();
        node_to_add.insert("type".to_string(), Value::from("text"));
        node_to_add.insert("value".to_string(), Value::from(text));
        append_child_to_last_node(&mut self.buffer, node_to_add);
        self
    }

    /// `operator<<(LogBuffer&, std::u16string_view)`: as [`LogBuffer::text`],
    /// with the UTF-16 text converted to UTF-8. Unpaired surrogates become
    /// U+FFFD.
    pub fn text_utf16(&mut self, text: &[u16]) -> &mut Self {
        self.text(&String::from_utf16_lossy(text))
    }

    /// `operator<<` for any integer or floating point number: the number as
    /// text. Integers are written as in C++. Floats use Rust's shortest form,
    /// which may differ from `base::NumberToString` in the exponent notation.
    pub fn number<T: std::fmt::Display>(&mut self, number: T) -> &mut Self {
        self.text(&number.to_string())
    }

    /// `operator<<(LogBuffer&, LogBuffer&&)`: appends the contents of `buffer`.
    /// The children of a fragment are added one by one, so that the fragment
    /// itself does not show.
    pub fn append(&mut self, buffer: LogBuffer) -> &mut Self {
        if !self.active {
            return self;
        }
        let mut buffer = buffer;
        let Some(node_to_add) = buffer.retrieve_result() else {
            return self;
        };
        if is_fragment(&node_to_add) {
            if let Some(Value::List(children)) = node_to_add.get("children").cloned() {
                for child in children {
                    if let Value::Dict(child) = child {
                        append_child_to_last_node(&mut self.buffer, child);
                    }
                }
            }
            return self;
        }
        append_child_to_last_node(&mut self.buffer, node_to_add);
        self
    }

    /// `operator<<(LogBuffer&, const GURL&)`: the origin of the URL, or
    /// `Invalid URL` if the URL is not valid. The C++ shows the origin without
    /// the path, query and credentials.
    pub fn url<D: UrlFunctions>(&mut self, url: &GURL, deps: &D) -> &mut Self {
        if !self.active {
            return self;
        }
        if !url.is_valid() {
            return self.text("Invalid URL");
        }
        let origin = url.deprecated_get_origin_as_url(deps);
        self.text(&String::from_utf8_lossy(origin.spec()))
    }

    /// `operator<<(LogBuffer&, const std::vector<T>&)`: writes `[`, the items
    /// separated by `, `, and `]`. `write_item` writes one item.
    pub fn vector<T>(
        &mut self,
        values: &[T],
        mut write_item: impl FnMut(&mut LogBuffer, &T),
    ) -> &mut Self {
        self.text("[");
        for (i, value) in values.iter().enumerate() {
            if i > 0 {
                self.text(", ");
            }
            write_item(self, value);
        }
        self.text("]")
    }

    /// `operator<<(LogBuffer&, Tr&&)`: opens a `tr` element that closes when
    /// the returned row buffer is dropped.
    pub fn tr(&mut self) -> LogTableRowBuffer<'_> {
        LogTableRowBuffer::new(self)
    }
}

impl LoggerTraits for LogBuffer {
    fn active(&self) -> bool {
        self.active()
    }

    fn stream_mut(&mut self) -> Option<&mut LogBuffer> {
        Some(self)
    }
}

impl LoggerTraits for Option<&mut LogBuffer> {
    fn active(&self) -> bool {
        self.as_ref().is_some_and(|buffer| buffer.active())
    }

    fn stream_mut(&mut self) -> Option<&mut LogBuffer> {
        self.as_deref_mut()
    }
}

/// `LogTableRowBuffer`: a `tr` element that is open. Each cell is a `td`
/// element with the written value. The `tr` closes when the row buffer is
/// dropped.
pub struct LogTableRowBuffer<'a> {
    parent: Option<&'a mut LogBuffer>,
}

impl<'a> LogTableRowBuffer<'a> {
    fn new(parent: &'a mut LogBuffer) -> Self {
        parent.tag("tr");
        Self {
            parent: Some(parent),
        }
    }

    /// `operator<<(LogTableRowBuffer&&, T&&)`: writes one cell. `write` writes
    /// the value of the cell into the buffer.
    pub fn cell(&mut self, write: impl FnOnce(&mut LogBuffer)) -> &mut Self {
        if let Some(parent) = self.parent.as_deref_mut() {
            parent.tag("td");
            write(parent);
            parent.ctag();
        }
        self
    }

    /// A cell with text, see [`LogTableRowBuffer::cell`].
    pub fn cell_text(&mut self, text: &str) -> &mut Self {
        self.cell(|buffer| {
            buffer.text(text);
        })
    }

    /// `operator<<(LogTableRowBuffer&&, Attrib&&)`: sets an attribute on the
    /// `tr` element.
    pub fn attrib(&mut self, name: &str, value: &str) -> &mut Self {
        if let Some(parent) = self.parent.as_deref_mut() {
            parent.attrib(name, value);
        }
        self
    }

    /// `operator<<(LogTableRowBuffer&&, SetParentTagContainsPII&&)`: marks the
    /// `tr` element as containing personal data.
    pub fn set_parent_tag_contains_pii(&mut self) -> &mut Self {
        self.attrib("data-pii", "true")
    }
}

impl Drop for LogTableRowBuffer<'_> {
    fn drop(&mut self) {
        if let Some(parent) = self.parent.take() {
            parent.ctag();
        }
    }
}

/// `HighlightValue(std::string_view, std::string_view)`: the text with the
/// first occurrence of `needle` in bold. An empty needle, or one that is not
/// found, gives the text unchanged.
pub fn highlight_value(haystack: &str, needle: &str) -> LogBuffer {
    let mut buffer = LogBuffer::new();
    match haystack.find(needle) {
        Some(pos) if !needle.is_empty() => {
            let before = haystack.get(..pos).unwrap_or("");
            let after = haystack.get(pos + needle.len()..).unwrap_or("");
            buffer.text(before);
            buffer.tag("b").text(needle).ctag_named("b");
            buffer.text(after);
        }
        _ => {
            buffer.text(haystack);
        }
    }
    buffer
}

/// `HighlightValue(std::u16string_view, std::u16string_view)`, see
/// [`highlight_value`].
pub fn highlight_value_utf16(haystack: &[u16], needle: &[u16]) -> LogBuffer {
    let mut buffer = LogBuffer::new();
    match find_subslice(haystack, needle) {
        Some(pos) if !needle.is_empty() => {
            let before = haystack.get(..pos).unwrap_or(&[]);
            let after = haystack.get(pos + needle.len()..).unwrap_or(&[]);
            buffer.text_utf16(before);
            buffer.tag("b").text_utf16(needle).ctag_named("b");
            buffer.text_utf16(after);
        }
        _ => {
            buffer.text_utf16(haystack);
        }
    }
    buffer
}

fn find_subslice(haystack: &[u16], needle: &[u16]) -> Option<usize> {
    if needle.is_empty() {
        return None;
    }
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}

fn create_empty_fragment() -> Dict {
    let mut dict = Dict::new();
    dict.insert("type".to_string(), Value::from("fragment"));
    dict
}

fn node_type(node: &Dict) -> Option<&str> {
    match node.get("type") {
        Some(Value::String(text)) => Some(text.as_str()),
        _ => None,
    }
}

fn is_element(node: &Dict) -> bool {
    node_type(node) == Some("element")
}

fn is_text_node(node: &Dict) -> bool {
    node_type(node) == Some("text")
}

fn is_fragment(node: &Dict) -> bool {
    node_type(node) == Some("fragment")
}

/// Adds `new_child` to the children of the last node of `buffer`. If the
/// buffer is empty, `new_child` becomes the only item.
fn append_child_to_last_node(buffer: &mut Vec<Dict>, new_child: Dict) {
    let Some(parent) = buffer.last_mut() else {
        buffer.push(new_child);
        return;
    };
    // Elements and fragments can have children, but text nodes cannot.
    debug_assert!(!is_text_node(parent));
    if let Some(Value::List(children)) = parent.get_mut("children") {
        children.push(Value::Dict(new_child));
        return;
    }
    parent.insert(
        "children".to_string(),
        Value::List(vec![Value::Dict(new_child)]),
    );
}

/// If the last child of the last node is a text node, adds `text` to its value.
fn try_coalesce_string(buffer: &mut [Dict], text: &str) -> bool {
    let Some(parent) = buffer.last_mut() else {
        return false;
    };
    let Some(Value::List(children)) = parent.get_mut("children") else {
        return false;
    };
    let Some(Value::Dict(last_child)) = children.last_mut() else {
        return false;
    };
    if !is_text_node(last_child) {
        return false;
    }
    match last_child.get_mut("value") {
        Some(Value::String(old_text)) => {
            old_text.push_str(text);
            true
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::value::Value;
    use url_parse_s1::Url;

    fn json(buffer: &mut LogBuffer) -> Option<String> {
        buffer
            .retrieve_result()
            .map(|dict| Value::Dict(dict).to_json())
    }

    #[test]
    fn json_serialize_string() {
        let mut buffer = LogBuffer::new();
        buffer.text("<foo><!--\"");
        // JSON takes care of serializing the <, we don't want &lt; as that would
        // then be escaped twice.
        assert_eq!(
            json(&mut buffer).as_deref(),
            Some(r#"{"type":"text","value":"\u003Cfoo>\u003C!--\""}"#)
        );
    }

    #[test]
    fn json_serialize_string16() {
        let mut buffer = LogBuffer::new();
        let text: Vec<u16> = "<foo><!--\"".encode_utf16().collect();
        buffer.text_utf16(&text);
        assert_eq!(
            json(&mut buffer).as_deref(),
            Some(r#"{"type":"text","value":"\u003Cfoo>\u003C!--\""}"#)
        );
    }

    #[test]
    fn support_numbers() {
        let mut buffer = LogBuffer::new();
        buffer.number(42);
        assert_eq!(
            json(&mut buffer).as_deref(),
            Some(r#"{"type":"text","value":"42"}"#)
        );
    }

    #[test]
    fn sanitize_urls() {
        let mut buffer = LogBuffer::new();
        let url = url_parse_s1::gurl("https://user:pw@www.example.com:80/foo?bar=1#foo");
        buffer.url(&url, &Url::default());
        // Verify that the url gets scrubbed.
        assert_eq!(
            json(&mut buffer).as_deref(),
            Some(r#"{"type":"text","value":"https://www.example.com:80/"}"#)
        );
    }

    #[test]
    fn invalid_urls_are_written_as_text() {
        let mut buffer = LogBuffer::new();
        buffer.url(&GURL::default(), &Url::default());
        assert_eq!(
            json(&mut buffer).as_deref(),
            Some(r#"{"type":"text","value":"Invalid URL"}"#)
        );
    }

    #[test]
    fn empty() {
        let mut buffer = LogBuffer::new();
        assert!(buffer.retrieve_result().is_none());
    }

    #[test]
    fn inactive_buffers_write_nothing() {
        let mut buffer = LogBuffer::with_active(false);
        assert!(!buffer.active());
        buffer.tag("foo").text("bar").attrib("a", "b").ctag();
        assert!(buffer.retrieve_result().is_none());
    }

    #[test]
    fn unclosed_tag() {
        let mut buffer = LogBuffer::new();
        buffer.tag("foo");
        assert_eq!(
            json(&mut buffer).as_deref(),
            Some(r#"{"type":"element","value":"foo"}"#)
        );
    }

    #[test]
    fn closed_tag() {
        let mut buffer = LogBuffer::new();
        buffer.tag("foo").ctag();
        assert_eq!(
            json(&mut buffer).as_deref(),
            Some(r#"{"type":"element","value":"foo"}"#)
        );
    }

    #[test]
    fn nested_tag() {
        let mut buffer = LogBuffer::new();
        buffer.tag("foo").tag("bar").ctag().ctag();
        assert_eq!(
            json(&mut buffer).as_deref(),
            Some(concat!(
                r#"{"children":[{"type":"element","value":"bar"}],"#,
                r#""type":"element","value":"foo"}"#
            ))
        );
    }

    #[test]
    fn nested_tag_closing_too_often() {
        let mut buffer = LogBuffer::new();
        buffer.tag("foo").tag("bar").ctag().ctag().ctag();
        assert_eq!(
            json(&mut buffer).as_deref(),
            Some(concat!(
                r#"{"children":[{"type":"element","value":"bar"}],"#,
                r#""type":"element","value":"foo"}"#
            ))
        );
    }

    #[test]
    fn nested_tag_closing_not_at_all() {
        let mut buffer = LogBuffer::new();
        buffer.tag("foo").tag("bar");
        assert_eq!(
            json(&mut buffer).as_deref(),
            Some(concat!(
                r#"{"children":[{"type":"element","value":"bar"}],"#,
                r#""type":"element","value":"foo"}"#
            ))
        );
    }

    #[test]
    fn nested_tag_with_attributes() {
        let mut buffer = LogBuffer::new();
        buffer
            .tag("foo")
            .tag("bar")
            .attrib("b1", "1")
            .attrib("b2", "2")
            .ctag()
            .attrib("f1", "1");
        assert_eq!(
            json(&mut buffer).as_deref(),
            Some(concat!(
                r#"{"attributes":{"f1":"1"},"children":["#,
                r#"{"attributes":{"b1":"1","b2":"2"},"type":"element","value":"bar"}"#,
                r#"],"type":"element","value":"foo"}"#
            ))
        );
    }

    #[test]
    fn div_with_br() {
        let mut buffer = LogBuffer::new();
        buffer.tag("div").text("foo").br().text("bar").ctag();
        assert_eq!(
            json(&mut buffer).as_deref(),
            Some(concat!(
                r#"{"children":[{"type":"text","value":"foo"},"#,
                r#"{"type":"element","value":"br"},{"type":"text","value":"bar"}],"#,
                r#""type":"element","value":"div"}"#
            ))
        );
    }

    #[test]
    fn coalesce_strings() {
        let mut buffer = LogBuffer::new();
        buffer.tag("div").text("foo").text("bar");
        assert_eq!(
            json(&mut buffer).as_deref(),
            Some(concat!(
                r#"{"children":[{"type":"text","value":"foobar"}],"#,
                r#""type":"element","value":"div"}"#
            ))
        );
    }

    struct SampleObject {
        x: i32,
        y: String,
    }

    fn write_sample(buf: &mut LogBuffer, value: &SampleObject) {
        buf.tag("table");
        buf.tag("tr")
            .tag("td")
            .text("x")
            .ctag_named("td")
            .tag("td")
            .number(value.x)
            .ctag_named("td")
            .ctag_named("tr");
        buf.tag("tr")
            .tag("td")
            .text("y")
            .ctag_named("td")
            .tag("td")
            .text(&value.y)
            .ctag_named("td")
            .ctag_named("tr");
        buf.ctag_named("table");
    }

    #[test]
    fn can_stream_custom_objects() {
        let mut buffer = LogBuffer::new();
        let object = SampleObject {
            x: 42,
            y: "foobar<!--".to_string(),
        };
        write_sample(&mut buffer, &object);
        assert_eq!(
            json(&mut buffer).as_deref(),
            Some(concat!(
                r#"{"children":["#,
                r#"{"children":["#,
                r#"{"children":[{"type":"text","value":"x"}],"type":"element","value":"td"},"#,
                r#"{"children":[{"type":"text","value":"42"}],"type":"element","value":"td"}],"#,
                r#""type":"element","value":"tr"},"#,
                r#"{"children":["#,
                r#"{"children":[{"type":"text","value":"y"}],"type":"element","value":"td"},"#,
                r#"{"children":[{"type":"text","value":"foobar\u003C!--"}],"type":"element","value":"td"}],"#,
                r#""type":"element","value":"tr"}],"type":"element","value":"table"}"#
            ))
        );
    }

    #[test]
    fn log_table_row_buffer() {
        let mut expected = LogBuffer::new();
        expected.tag("table");
        expected
            .tag("tr")
            .attrib("class", "awesome")
            .tag("td")
            .text("Foo")
            .ctag_named("td")
            .tag("td")
            .text("Bar")
            .ctag_named("td")
            .ctag_named("tr");
        expected.ctag_named("table");

        let mut actual = LogBuffer::new();
        actual.tag("table");
        {
            let mut row = actual.tr();
            row.attrib("class", "awesome")
                .cell_text("Foo")
                .cell_text("Bar");
        }
        actual.ctag_named("table");
        assert_eq!(expected.retrieve_result(), actual.retrieve_result());
    }

    #[test]
    fn set_parent_tag_contains_pii_marks_the_row() {
        let mut buffer = LogBuffer::new();
        {
            let mut row = buffer.tr();
            row.set_parent_tag_contains_pii();
        }
        assert_eq!(
            json(&mut buffer).as_deref(),
            Some(r#"{"attributes":{"data-pii":"true"},"type":"element","value":"tr"}"#)
        );
    }

    #[test]
    fn create_fragment() {
        let mut buffer = LogBuffer::new();
        buffer.text("foo").br().text("bar");
        assert_eq!(
            json(&mut buffer).as_deref(),
            Some(concat!(
                r#"{"children":[{"type":"text","value":"foo"},"#,
                r#"{"type":"element","value":"br"},{"type":"text","value":"bar"}],"#,
                r#""type":"fragment"}"#
            ))
        );
    }

    #[test]
    fn append_fragment_by_inlining() {
        let mut tmp_buffer = LogBuffer::new();
        tmp_buffer.text("foo").br().text("bar");
        let mut buffer = LogBuffer::new();
        buffer.append(tmp_buffer);
        assert_eq!(
            json(&mut buffer).as_deref(),
            Some(concat!(
                r#"{"children":[{"type":"text","value":"foo"},"#,
                r#"{"type":"element","value":"br"},{"type":"text","value":"bar"}],"#,
                r#""type":"fragment"}"#
            ))
        );
    }

    #[test]
    fn append_single_element_buffer() {
        let mut tmp_buffer = LogBuffer::new();
        tmp_buffer.text("foo");
        let mut buffer = LogBuffer::new();
        buffer.append(tmp_buffer);
        assert_eq!(
            json(&mut buffer).as_deref(),
            Some(r#"{"type":"text","value":"foo"}"#)
        );
    }

    #[test]
    fn highlight() {
        let mut expected = LogBuffer::new();
        expected
            .text("foo")
            .tag("b")
            .text("bar")
            .ctag_named("b")
            .text("baz");
        let mut actual = LogBuffer::new();
        actual.append(highlight_value("foobarbaz", "bar"));
        assert_eq!(expected.retrieve_result(), actual.retrieve_result());
    }

    #[test]
    fn highlight_at_start() {
        let mut expected = LogBuffer::new();
        expected.tag("b").text("foo").ctag_named("b").text("barbaz");
        let mut actual = LogBuffer::new();
        actual.append(highlight_value("foobarbaz", "foo"));
        assert_eq!(expected.retrieve_result(), actual.retrieve_result());
    }

    #[test]
    fn highlight_at_end() {
        let mut expected = LogBuffer::new();
        expected.text("foobar").tag("b").text("baz").ctag_named("b");
        let mut actual = LogBuffer::new();
        actual.append(highlight_value("foobarbaz", "baz"));
        assert_eq!(expected.retrieve_result(), actual.retrieve_result());
    }

    #[test]
    fn highlight_empty() {
        let mut expected = LogBuffer::new();
        expected.text("foobarbaz");
        let mut actual = LogBuffer::new();
        actual.append(highlight_value("foobarbaz", ""));
        assert_eq!(expected.retrieve_result(), actual.retrieve_result());
    }

    #[test]
    fn highlight_not_found() {
        let mut expected = LogBuffer::new();
        expected.text("foobarbaz");
        let mut actual = LogBuffer::new();
        actual.append(highlight_value("foobarbaz", "notfound"));
        assert_eq!(expected.retrieve_result(), actual.retrieve_result());
    }

    #[test]
    fn highlight_empty_string() {
        let mut expected = LogBuffer::new();
        expected.text("");
        let mut actual = LogBuffer::new();
        actual.append(highlight_value("", ""));
        assert_eq!(expected.retrieve_result(), actual.retrieve_result());
    }

    #[test]
    fn vectors_are_written_as_a_bracketed_list() {
        let mut buffer = LogBuffer::new();
        buffer.vector(&[1, 2, 3], |buf, value| {
            buf.number(*value);
        });
        assert_eq!(
            json(&mut buffer).as_deref(),
            Some(r#"{"type":"text","value":"[1, 2, 3]"}"#)
        );
        let mut empty = LogBuffer::new();
        empty.vector::<i32>(&[], |_, _| {});
        assert_eq!(
            json(&mut empty).as_deref(),
            Some(r#"{"type":"text","value":"[]"}"#)
        );
    }

    #[test]
    fn highlight_utf16_matches_the_utf8_version() {
        let hay: Vec<u16> = "foobarbaz".encode_utf16().collect();
        let needle: Vec<u16> = "bar".encode_utf16().collect();
        let mut actual = LogBuffer::new();
        actual.append(highlight_value_utf16(&hay, &needle));
        let mut expected = LogBuffer::new();
        expected.append(highlight_value("foobarbaz", "bar"));
        assert_eq!(expected.retrieve_result(), actual.retrieve_result());
    }
}
