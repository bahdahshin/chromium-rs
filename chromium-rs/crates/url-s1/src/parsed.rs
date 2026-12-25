// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The parts of `url/third_party/mozilla/url_parse.h` that the ported files
//! use: the `Parsed` structure, the port constants, and `ParsePort`.
//!
//! `url_parse.h` is not part of this crate, and `url_parse.cc` is not ported.
//! The component type comes from the `url-4` crate, and the extra methods that
//! the C++ `Component` has are added here as [`ComponentExt`].

use url_4::component::Component;
use url_4::url_parse_internal::UrlUnit;

/// `PORT_UNSPECIFIED`: there is no port, or the scheme's default is used.
pub const PORT_UNSPECIFIED: i32 = -1;
/// `PORT_INVALID`: the port text is not a valid port.
pub const PORT_INVALID: i32 = -2;

/// The C++ `Component` methods that `url-4` does not have.
pub trait ComponentExt {
    /// `reset()`: makes the component invalid again, as `Component()` is.
    fn reset(&mut self);

    /// `MaybeAsViewOn`: the text the component covers in `source`, or `None`
    /// when the component is not valid or does not fit in `source`.
    fn maybe_as_view_on<'a, T>(&self, source: &'a [T]) -> Option<&'a [T]>;
}

impl ComponentExt for Component {
    fn reset(&mut self) {
        self.begin = 0;
        self.len = -1;
    }

    fn maybe_as_view_on<'a, T>(&self, source: &'a [T]) -> Option<&'a [T]> {
        if !self.is_valid() {
            return None;
        }
        self.as_view_on(source)
    }
}

/// A component offset or length from a `usize`. Values past `i32::MAX` are
/// clamped, where the C++ `checked_cast` would crash.
pub(crate) fn component_len(n: usize) -> i32 {
    i32::try_from(n).unwrap_or(i32::MAX)
}

/// The same as [`component_len`], for an output position.
pub(crate) fn offset_of(n: usize) -> i32 {
    component_len(n)
}

/// The parsed components of a URL, `url::Parsed` in C++.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Parsed {
    pub scheme: Component,
    pub username: Component,
    pub password: Component,
    pub host: Component,
    pub port: Component,
    pub path: Component,
    pub query: Component,
    pub r#ref: Component,
    /// The URL had a raw `<` and a removed newline or tab.
    pub potentially_dangling_markup: bool,
    /// The path is opaque, as in `about:blank`.
    pub has_opaque_path: bool,
    /// The inner URL of a filesystem URL, if any.
    pub(crate) inner_parsed: Option<Box<Parsed>>,
}

impl Parsed {
    /// `inner_parsed()`: the inner URL's components, if there is one.
    pub fn inner_parsed(&self) -> Option<&Parsed> {
        self.inner_parsed.as_deref()
    }

    /// `set_inner_parsed()`: stores a copy of `inner`.
    pub fn set_inner_parsed(&mut self, inner: Parsed) {
        self.inner_parsed = Some(Box::new(inner));
    }

    /// `clear_inner_parsed()`: forgets the inner URL.
    pub fn clear_inner_parsed(&mut self) {
        self.inner_parsed = None;
    }
}

/// `ParsePort`: reads the port text `component` of `spec`.
///
/// Returns [`PORT_UNSPECIFIED`] when the component is empty, [`PORT_INVALID`]
/// when it is not a number of at most five digits, or above 65535, and the
/// port number otherwise. Leading zeros are skipped first.
pub fn parse_port<T: UrlUnit>(spec: &[T], component: &Component) -> i32 {
    const MAX_DIGITS: i32 = 5;
    const ZERO: u32 = b'0' as u32;
    if component.is_empty() {
        return PORT_UNSPECIFIED;
    }
    let end = component.end();
    let unit_at = |i: i32| -> Option<u32> {
        usize::try_from(i)
            .ok()
            .and_then(|k| spec.get(k))
            .map(|unit| unit.code())
    };
    // Skip over any leading zeros.
    let mut digits_begin = end;
    for i in component.begin..end {
        match unit_at(i) {
            Some(code) if code == ZERO => {}
            Some(_) => {
                digits_begin = i;
                break;
            }
            None => return PORT_INVALID,
        }
    }
    if digits_begin == end {
        return 0; // All digits were 0, or there are none.
    }
    if end - digits_begin > MAX_DIGITS {
        return PORT_INVALID;
    }
    let mut port: i32 = 0;
    for i in digits_begin..end {
        let Some(code) = unit_at(i) else {
            return PORT_INVALID;
        };
        if !(ZERO..=b'9' as u32).contains(&code) {
            return PORT_INVALID;
        }
        port = port * 10 + (code - ZERO) as i32;
    }
    if port > 65535 {
        PORT_INVALID
    } else {
        port
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn port_of(text: &str) -> i32 {
        let bytes = text.as_bytes();
        parse_port(bytes, &Component::new(0, component_len(bytes.len())))
    }

    #[test]
    fn empty_port_is_unspecified() {
        assert_eq!(PORT_UNSPECIFIED, parse_port(b"", &Component::new(0, 0)));
        assert_eq!(PORT_UNSPECIFIED, parse_port(b"80", &Component::default()));
    }

    #[test]
    fn digits_parse_and_leading_zeros_are_skipped() {
        assert_eq!(0, port_of("0"));
        assert_eq!(0, port_of("000"));
        assert_eq!(8080, port_of("8080"));
        assert_eq!(80, port_of("00080"));
        assert_eq!(65535, port_of("65535"));
    }

    #[test]
    fn bad_ports_are_invalid() {
        assert_eq!(PORT_INVALID, port_of("65536"));
        assert_eq!(PORT_INVALID, port_of("123456"));
        assert_eq!(PORT_INVALID, port_of("8a"));
        assert_eq!(PORT_INVALID, port_of("-1"));
    }

    #[test]
    fn reset_makes_component_invalid() {
        let mut c = Component::new(4, 2);
        c.reset();
        assert_eq!(Component::default(), c);
    }
}
