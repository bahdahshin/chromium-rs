// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/feedback/redaction_tool/url_parse.h`, the copy of the URL
//! parser types in `redaction_internal`.
//!
//! The copy has no `url_parse.cc` in the source tree. Its `Length()`,
//! `CountCharactersBefore()` and `GetContent()` are ported from
//! `url/third_party/mozilla/url_parse.cc`, which has the same logic for the
//! fields of this copy. The copy and the original differ in that the original
//! also has `has_opaque_path`, which is not in this copy and is not used here.

/// `redaction_internal::Component`: an offset and a length in a string. A length
/// of -1 means that the component is not given.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Component {
    /// Byte offset in the string of this component.
    pub begin: i32,
    /// Will be -1 if the component is unspecified.
    pub len: i32,
}

impl Default for Component {
    fn default() -> Self {
        Self { begin: 0, len: -1 }
    }
}

impl Component {
    /// `Component(int b, int l)`: the normal constructor, with an offset and a length.
    pub fn new(begin: i32, len: i32) -> Self {
        Self { begin, len }
    }

    /// `end()`: the offset after the last byte. This wraps on overflow.
    pub fn end(&self) -> i32 {
        self.begin.wrapping_add(self.len)
    }

    /// `is_valid()`: the length is given. Valid components may be empty, to
    /// record that they exist.
    pub fn is_valid(&self) -> bool {
        self.len >= 0
    }

    /// `is_empty()`: the length is zero, or the component is invalid.
    pub fn is_empty(&self) -> bool {
        self.len <= 0
    }

    /// `is_nonempty()`.
    pub fn is_nonempty(&self) -> bool {
        self.len > 0
    }

    /// `reset()`: the component is unspecified again.
    pub fn reset(&mut self) {
        self.begin = 0;
        self.len = -1;
    }
}

/// `redaction_internal::Parsed::ComponentType`. The order of the variants is the
/// order of the C++ enum, which `CountCharactersBefore()` compares.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum ComponentType {
    Scheme,
    Username,
    Password,
    Host,
    Port,
    Path,
    Query,
    Ref,
}

/// `redaction_internal::Parsed`: the components of a parsed URL, and the parsed
/// inner URL of a nested URL (`filesystem:` and similar), which this struct owns.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Parsed {
    pub scheme: Component,
    pub username: Component,
    pub password: Component,
    pub host: Component,
    pub port: Component,
    pub path: Component,
    pub query: Component,
    pub ref_: Component,
    /// `potentially_dangling_markup`: true if the source contained a raw `<`
    /// and whitespace was removed during parsing.
    pub potentially_dangling_markup: bool,
    inner_parsed: Option<Box<Parsed>>,
}

impl Parsed {
    /// `Length()`: the length of the URL, which is the end of the last component.
    pub fn length(&self) -> i32 {
        if self.ref_.is_valid() {
            return self.ref_.end();
        }
        self.count_characters_before(ComponentType::Ref, false)
    }

    /// `CountCharactersBefore()`: the number of characters before `component_type`,
    /// or where it would be if it existed. `include_delimiter` counts the `:`,
    /// `?` or `#` in front of the port, query and ref when they exist. The
    /// offsets are added and subtracted with wrapping arithmetic.
    pub fn count_characters_before(
        &self,
        component_type: ComponentType,
        include_delimiter: bool,
    ) -> i32 {
        use ComponentType::*;
        if component_type == Scheme {
            return self.scheme.begin;
        }

        // There will be some characters after the scheme like "://" and we do not
        // know how many. Search forwards for the next thing until we find one.
        let mut cur = 0;
        if self.scheme.is_valid() {
            // Advance over the ':' at the end of the scheme.
            cur = self.scheme.end().wrapping_add(1);
        }

        if self.username.is_valid() {
            if component_type <= Username {
                return self.username.begin;
            }
            // Advance over the '@' or ':' at the end.
            cur = self.username.end().wrapping_add(1);
        }

        if self.password.is_valid() {
            if component_type <= Password {
                return self.password.begin;
            }
            // Advance over the '@' at the end.
            cur = self.password.end().wrapping_add(1);
        }

        if self.host.is_valid() {
            if component_type <= Host {
                return self.host.begin;
            }
            cur = self.host.end();
        }

        if self.port.is_valid() {
            if component_type < Port || (component_type == Port && include_delimiter) {
                // Back over the delimiter.
                return self.port.begin.wrapping_sub(1);
            }
            if component_type == Port {
                // The delimiter is not counted.
                return self.port.begin;
            }
            cur = self.port.end();
        }

        if self.path.is_valid() {
            if component_type <= Path {
                return self.path.begin;
            }
            cur = self.path.end();
        }

        if self.query.is_valid() {
            if component_type < Query || (component_type == Query && include_delimiter) {
                // Back over the delimiter.
                return self.query.begin.wrapping_sub(1);
            }
            if component_type == Query {
                // The delimiter is not counted.
                return self.query.begin;
            }
            cur = self.query.end();
        }

        if self.ref_.is_valid() {
            if component_type == Ref && !include_delimiter {
                return self.ref_.begin;
            }
            // The component that was wanted is before the ref and was not found,
            // so the beginning of the ref is known. The delimiter is not counted.
            return self.ref_.begin.wrapping_sub(1);
        }

        cur
    }

    /// `GetContent()`: everything after the scheme's colon, as one component. It
    /// is unspecified when it is empty, as in the C++ standard URL parser.
    pub fn get_content(&self) -> Component {
        let begin = self.count_characters_before(ComponentType::Username, false);
        let len = self.length().wrapping_sub(begin);
        if len != 0 {
            Component::new(begin, len)
        } else {
            Component::default()
        }
    }

    /// `inner_parsed()`: the parsed inner URL, if there is one.
    pub fn inner_parsed(&self) -> Option<&Parsed> {
        self.inner_parsed.as_deref()
    }

    /// `set_inner_parsed()`: stores a copy of `inner_parsed`, in the existing
    /// copy when there is one.
    pub fn set_inner_parsed(&mut self, inner_parsed: &Parsed) {
        match &mut self.inner_parsed {
            Some(existing) => **existing = inner_parsed.clone(),
            None => self.inner_parsed = Some(Box::new(inner_parsed.clone())),
        }
    }

    /// `clear_inner_parsed()`.
    pub fn clear_inner_parsed(&mut self) {
        self.inner_parsed = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_component_is_unspecified() {
        let component = Component::default();
        assert_eq!(Component::new(0, -1), component);
        assert!(!component.is_valid());
        assert!(component.is_empty());
        assert!(!component.is_nonempty());
    }

    #[test]
    fn component_predicates() {
        let empty = Component::new(5, 0);
        assert!(empty.is_valid());
        assert!(empty.is_empty());
        assert!(!empty.is_nonempty());
        let text = Component::new(5, 3);
        assert_eq!(8, text.end());
        assert!(text.is_valid());
        assert!(!text.is_empty());
        assert!(text.is_nonempty());
    }

    #[test]
    fn reset_makes_the_component_unspecified() {
        let mut component = Component::new(7, 4);
        component.reset();
        assert_eq!(Component::default(), component);
    }

    #[test]
    fn inner_parsed_is_owned_and_copied() {
        let mut outer = Parsed::default();
        assert!(outer.inner_parsed().is_none());

        let mut inner = Parsed {
            host: Component::new(1, 2),
            ..Parsed::default()
        };
        outer.set_inner_parsed(&inner);
        assert_eq!(Some(&inner), outer.inner_parsed());

        // A second set replaces the stored copy.
        inner.host = Component::new(3, 4);
        outer.set_inner_parsed(&inner);
        assert_eq!(Some(&inner), outer.inner_parsed());

        // The clone of the outer copies the inner copy too.
        let copy = outer.clone();
        assert_eq!(Some(&inner), copy.inner_parsed());

        outer.clear_inner_parsed();
        assert!(outer.inner_parsed().is_none());
        assert!(copy.inner_parsed().is_some());
    }

    /// The components of `http://foo:80/?query`, as in the example of the header.
    fn example() -> Parsed {
        Parsed {
            scheme: Component::new(0, 4),
            host: Component::new(7, 3),
            port: Component::new(11, 2),
            path: Component::new(13, 1),
            query: Component::new(15, 5),
            ..Parsed::default()
        }
    }

    #[test]
    fn count_characters_before_matches_the_header_example() {
        let parsed = example();
        assert_eq!(
            0,
            parsed.count_characters_before(ComponentType::Scheme, false)
        );
        // Without a username, the code of `url_parse.cc` answers with the offset of
        // the host, as `type <= HOST` holds. The header's comment gives 5 here.
        assert_eq!(
            7,
            parsed.count_characters_before(ComponentType::Username, false)
        );
        assert_eq!(
            7,
            parsed.count_characters_before(ComponentType::Host, false)
        );
        assert_eq!(
            10,
            parsed.count_characters_before(ComponentType::Port, true)
        );
        assert_eq!(
            11,
            parsed.count_characters_before(ComponentType::Port, false)
        );
        assert_eq!(
            13,
            parsed.count_characters_before(ComponentType::Path, false)
        );
        assert_eq!(
            14,
            parsed.count_characters_before(ComponentType::Query, true)
        );
        assert_eq!(
            15,
            parsed.count_characters_before(ComponentType::Query, false)
        );
        assert_eq!(
            20,
            parsed.count_characters_before(ComponentType::Ref, false)
        );
    }

    #[test]
    fn length_and_content_of_the_example() {
        let parsed = example();
        assert_eq!(20, parsed.length());
        // The content starts where the username would be, which is the host's
        // offset here, and runs to the end: "foo:80/?query".
        assert_eq!(Component::new(7, 13), parsed.get_content());
    }

    #[test]
    fn a_ref_ends_the_length_and_a_ref_delimiter_is_counted_only_when_asked() {
        let mut parsed = example();
        parsed.ref_ = Component::new(21, 3);
        assert_eq!(24, parsed.length());
        // The '#' delimiter is at 20, and the ref text starts at 21.
        assert_eq!(20, parsed.count_characters_before(ComponentType::Ref, true));
        assert_eq!(
            21,
            parsed.count_characters_before(ComponentType::Ref, false)
        );
    }

    #[test]
    fn an_empty_parsed_has_no_content() {
        let parsed = Parsed::default();
        assert_eq!(0, parsed.length());
        assert_eq!(Component::default(), parsed.get_content());
        assert!(!parsed.potentially_dangling_markup);
    }
}
