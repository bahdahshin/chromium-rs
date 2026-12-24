// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! A substring of a URL, given as a start offset and a length.
//!
//! This mirrors `url::Component` from `url/third_party/mozilla/url_parse.h`.
//! That header is not part of this crate. This type is plain data that the
//! URL helpers here need, so it is written out again.

/// A range inside a URL string. A negative `len` means the component is
/// absent (invalid), and `Component::default()` is such an absent component.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Component {
    pub begin: i32,
    pub len: i32,
}

impl Default for Component {
    /// Same as the C++ default constructor: begin 0, length -1 (invalid).
    fn default() -> Self {
        Self { begin: 0, len: -1 }
    }
}

impl Component {
    pub const fn new(begin: i32, len: i32) -> Self {
        Self { begin, len }
    }

    /// The first offset after the component. Uses wrapping addition, because
    /// the C++ `int` addition here can only overflow on invalid input.
    pub fn end(&self) -> i32 {
        self.begin.wrapping_add(self.len)
    }

    /// True when the length is given. Valid components may be empty.
    pub fn is_valid(&self) -> bool {
        self.len >= 0
    }

    /// True when the length is zero or the component is invalid.
    pub fn is_empty(&self) -> bool {
        self.len <= 0
    }

    pub fn is_nonempty(&self) -> bool {
        self.len > 0
    }

    /// Returns the text this component covers in `spec`.
    ///
    /// The C++ version calls `substr` and is undefined when the range is out
    /// of bounds. This returns `None` in that case instead.
    pub fn as_view_on<'a, T>(&self, spec: &'a [T]) -> Option<&'a [T]> {
        let begin = usize::try_from(self.begin).ok()?;
        let len = usize::try_from(self.len).ok()?;
        let end = begin.checked_add(len)?;
        spec.get(begin..end)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_is_invalid_and_empty() {
        let c = Component::default();
        assert_eq!(Component::new(0, -1), c);
        assert!(!c.is_valid());
        assert!(c.is_empty());
        assert!(!c.is_nonempty());
    }

    #[test]
    fn valid_empty_component() {
        let c = Component::new(3, 0);
        assert!(c.is_valid());
        assert!(c.is_empty());
        assert_eq!(3, c.end());
    }

    #[test]
    fn view_is_none_when_out_of_range() {
        let spec = b"abc";
        assert_eq!(Some(&b"bc"[..]), Component::new(1, 2).as_view_on(spec));
        assert_eq!(None, Component::new(2, 2).as_view_on(spec));
        assert_eq!(None, Component::default().as_view_on(spec));
    }
}
