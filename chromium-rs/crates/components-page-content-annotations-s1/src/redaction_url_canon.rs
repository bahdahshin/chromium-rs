// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/feedback/redaction_tool/url_canon.h`, the copy of the
//! URL canonicalization types in `redaction_internal`.
//!
//! The C++ output classes own a buffer whose size is its capacity. Here the
//! buffer is a `Vec<T>` of that size, and `length()` is the number of units
//! written. The C++ `CanonOutputT` is abstract and `RawCanonOutputT` supplies the
//! resize, so they are one struct here, and the raw output derefs to it.
//!
//! Past the capacity of the buffer, [`CanonOutputT::at`] returns `None`, and
//! [`CanonOutputT::set`] ignores the write.

use crate::redaction_url_parse::{Component, Parsed};
use std::ops::{Deref, DerefMut};

/// `CanonOutputT<T>`: a growable buffer of units with a current length.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CanonOutputT<T> {
    buffer: Vec<T>,
    cur_len: usize,
}

/// `CanonOutput`: `char` output, which is bytes.
pub type CanonOutput = CanonOutputT<u8>;
/// `CanonOutputW`: `char16_t` output.
pub type CanonOutputW = CanonOutputT<u16>;

impl<T: Copy + Default> CanonOutputT<T> {
    /// `Resize(sz)`: the buffer gets `sz` units. The units that were written are
    /// kept, up to `sz` of them.
    pub fn resize(&mut self, sz: usize) {
        let copy_len = self.cur_len.min(sz).min(self.buffer.len());
        let mut new_buffer = vec![T::default(); sz];
        for (dst, src) in new_buffer.iter_mut().zip(self.buffer.iter()).take(copy_len) {
            *dst = *src;
        }
        self.buffer = new_buffer;
    }

    /// `at(offset)`: the unit at `offset`, or `None` past the capacity.
    pub fn at(&self, offset: usize) -> Option<T> {
        self.buffer.get(offset).copied()
    }

    /// `set(offset, ch)`: writes the unit at `offset`. A write past the capacity
    /// does nothing.
    pub fn set(&mut self, offset: usize, ch: T) {
        if let Some(slot) = self.buffer.get_mut(offset) {
            *slot = ch;
        }
    }

    /// `length()`: the number of units written.
    pub fn length(&self) -> usize {
        self.cur_len
    }

    /// `capacity()`: the size of the buffer.
    pub fn capacity(&self) -> usize {
        self.buffer.len()
    }

    /// `data()`: the whole buffer, up to its capacity.
    pub fn data(&self) -> &[T] {
        &self.buffer
    }

    /// `data()` for writing: the whole buffer, up to its capacity.
    pub fn data_mut(&mut self) -> &mut [T] {
        &mut self.buffer
    }

    /// `set_length(new_len)`: sets the number of units written. The C++ does not
    /// check it against the capacity.
    pub fn set_length(&mut self, new_len: usize) {
        self.cur_len = new_len;
    }

    /// `push_back(ch)`: appends one unit, growing the buffer when it is full.
    pub fn push_back(&mut self, ch: T) {
        if self.cur_len < self.buffer.len() {
            self.set(self.cur_len, ch);
            self.cur_len += 1;
            return;
        }
        if !self.grow(1) {
            return;
        }
        self.set(self.cur_len, ch);
        self.cur_len += 1;
    }

    /// `Append(str, str_len)`: appends `str`, growing the buffer when needed.
    pub fn append(&mut self, str: &[T]) {
        let str_len = str.len();
        let free = self.buffer.len().saturating_sub(self.cur_len);
        if str_len > free && !self.grow(str_len - free) {
            return;
        }
        let end = self.cur_len.saturating_add(str_len);
        if let Some(destination) = self.buffer.get_mut(self.cur_len..end) {
            destination.copy_from_slice(str);
        }
        self.cur_len = end;
    }

    /// `Grow(min_additional)`: doubles the buffer until it has room for
    /// `min_additional` more units. Returns false when it would reach 2^30 units.
    fn grow(&mut self, min_additional: usize) -> bool {
        const MIN_BUFFER_LEN: usize = 16;
        let mut new_len = if self.buffer.is_empty() {
            MIN_BUFFER_LEN
        } else {
            self.buffer.len()
        };
        loop {
            if new_len >= (1 << 30) {
                // Prevent overflow below.
                return false;
            }
            new_len *= 2;
            if new_len >= self.buffer.len().saturating_add(min_additional) {
                break;
            }
        }
        self.resize(new_len);
        true
    }
}

/// `RawCanonOutputT<T, fixed_capacity>`: an output whose first buffer has the
/// fixed capacity `N`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RawCanonOutputT<T, const N: usize = 1024>(CanonOutputT<T>);

impl<T: Copy + Default, const N: usize> RawCanonOutputT<T, N> {
    /// `RawCanonOutputT()`: an empty output with a buffer of `N` units.
    pub fn new() -> Self {
        Self(CanonOutputT {
            buffer: vec![T::default(); N],
            cur_len: 0,
        })
    }
}

impl<T: Copy + Default, const N: usize> Default for RawCanonOutputT<T, N> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T, const N: usize> Deref for RawCanonOutputT<T, N> {
    type Target = CanonOutputT<T>;

    fn deref(&self) -> &CanonOutputT<T> {
        &self.0
    }
}

impl<T, const N: usize> DerefMut for RawCanonOutputT<T, N> {
    fn deref_mut(&mut self) -> &mut CanonOutputT<T> {
        &mut self.0
    }
}

/// `RawCanonOutput<fixed_capacity>`: `char` output.
pub type RawCanonOutput<const N: usize> = RawCanonOutputT<u8, N>;
/// `RawCanonOutputW<fixed_capacity>`: `char16_t` output.
pub type RawCanonOutputW<const N: usize> = RawCanonOutputT<u16, N>;

/// `CharsetConverter`: converts UTF-16 text to the output charset.
pub trait CharsetConverter {
    /// `ConvertFromUTF16()`.
    fn convert_from_utf16(&self, input: &[u16], output: &mut CanonOutput);
}

/// `SchemeType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SchemeType {
    SchemeWithHostPortAndUserInformation,
    SchemeWithHostAndPort,
    SchemeWithHost,
    SchemeWithoutAuthority,
}

/// `CanonHostInfo`: the result of canonicalizing a host.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CanonHostInfo {
    pub family: Family,
    pub num_ipv4_components: i32,
    pub out_host: Component,
    pub address: [u8; 16],
}

/// `CanonHostInfo::Family`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Family {
    /// Doesn't resemble an IP address.
    Neutral,
    /// Almost an IP, but was not canonicalized.
    Broken,
    /// Successfully canonicalized as an IPv4 address.
    Ipv4,
    /// Successfully canonicalized as an IPv6 address.
    Ipv6,
}

impl Default for CanonHostInfo {
    fn default() -> Self {
        Self {
            family: Family::Neutral,
            num_ipv4_components: 0,
            out_host: Component::default(),
            address: [0; 16],
        }
    }
}

impl CanonHostInfo {
    /// `IsIPAddress()`.
    pub fn is_ip_address(&self) -> bool {
        self.family == Family::Ipv4 || self.family == Family::Ipv6
    }

    /// `AddressLength()`: 4 for IPv4, 16 for IPv6, and 0 otherwise.
    pub fn address_length(&self) -> i32 {
        match self.family {
            Family::Ipv4 => 4,
            Family::Ipv6 => 16,
            _ => 0,
        }
    }
}

/// `URLComponentSource<CHAR>`: the text that each component comes from. `None`
/// is the C++ `nullptr`, and an empty slice is the placeholder that clears a
/// component.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct URLComponentSource<'a, C> {
    pub scheme: Option<&'a [C]>,
    pub username: Option<&'a [C]>,
    pub password: Option<&'a [C]>,
    pub host: Option<&'a [C]>,
    pub port: Option<&'a [C]>,
    pub path: Option<&'a [C]>,
    pub query: Option<&'a [C]>,
    pub ref_: Option<&'a [C]>,
}

impl<'a, C> URLComponentSource<'a, C> {
    /// `URLComponentSource()`: every component is `nullptr`.
    pub fn new() -> Self {
        Self {
            scheme: None,
            username: None,
            password: None,
            host: None,
            port: None,
            path: None,
            query: None,
            ref_: None,
        }
    }

    /// `URLComponentSource(default_value)`: every component comes from `default_value`.
    pub fn with_default_value(default_value: &'a [C]) -> Self {
        Self {
            scheme: Some(default_value),
            username: Some(default_value),
            password: Some(default_value),
            host: Some(default_value),
            port: Some(default_value),
            path: Some(default_value),
            query: Some(default_value),
            ref_: Some(default_value),
        }
    }
}

/// `Replacements<CHAR>`: the components that replace those of a URL, with the
/// text they come from.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Replacements<'a, C> {
    sources: URLComponentSource<'a, C>,
    components: Parsed,
}

impl<'a, C> Replacements<'a, C> {
    /// The placeholder that a cleared component points to: an empty text that is
    /// still set.
    fn placeholder() -> Option<&'a [C]> {
        Some(&[])
    }

    /// `SetScheme(s, comp)`.
    pub fn set_scheme(&mut self, s: Option<&'a [C]>, comp: Component) {
        self.sources.scheme = s;
        self.components.scheme = comp;
    }

    /// `IsSchemeOverridden()`.
    pub fn is_scheme_overridden(&self) -> bool {
        self.sources.scheme.is_some()
    }

    /// `SetUsername(s, comp)`.
    pub fn set_username(&mut self, s: Option<&'a [C]>, comp: Component) {
        self.sources.username = s;
        self.components.username = comp;
    }

    /// `ClearUsername()`.
    pub fn clear_username(&mut self) {
        self.sources.username = Self::placeholder();
        self.components.username = Component::default();
    }

    /// `IsUsernameOverridden()`.
    pub fn is_username_overridden(&self) -> bool {
        self.sources.username.is_some()
    }

    /// `SetPassword(s, comp)`.
    pub fn set_password(&mut self, s: Option<&'a [C]>, comp: Component) {
        self.sources.password = s;
        self.components.password = comp;
    }

    /// `ClearPassword()`.
    pub fn clear_password(&mut self) {
        self.sources.password = Self::placeholder();
        self.components.password = Component::default();
    }

    /// `IsPasswordOverridden()`.
    pub fn is_password_overridden(&self) -> bool {
        self.sources.password.is_some()
    }

    /// `SetHost(s, comp)`.
    pub fn set_host(&mut self, s: Option<&'a [C]>, comp: Component) {
        self.sources.host = s;
        self.components.host = comp;
    }

    /// `ClearHost()`.
    pub fn clear_host(&mut self) {
        self.sources.host = Self::placeholder();
        self.components.host = Component::default();
    }

    /// `IsHostOverridden()`.
    pub fn is_host_overridden(&self) -> bool {
        self.sources.host.is_some()
    }

    /// `SetPort(s, comp)`.
    pub fn set_port(&mut self, s: Option<&'a [C]>, comp: Component) {
        self.sources.port = s;
        self.components.port = comp;
    }

    /// `ClearPort()`.
    pub fn clear_port(&mut self) {
        self.sources.port = Self::placeholder();
        self.components.port = Component::default();
    }

    /// `IsPortOverridden()`.
    pub fn is_port_overridden(&self) -> bool {
        self.sources.port.is_some()
    }

    /// `SetPath(s, comp)`.
    pub fn set_path(&mut self, s: Option<&'a [C]>, comp: Component) {
        self.sources.path = s;
        self.components.path = comp;
    }

    /// `ClearPath()`.
    pub fn clear_path(&mut self) {
        self.sources.path = Self::placeholder();
        self.components.path = Component::default();
    }

    /// `IsPathOverridden()`.
    pub fn is_path_overridden(&self) -> bool {
        self.sources.path.is_some()
    }

    /// `SetQuery(s, comp)`.
    pub fn set_query(&mut self, s: Option<&'a [C]>, comp: Component) {
        self.sources.query = s;
        self.components.query = comp;
    }

    /// `ClearQuery()`.
    pub fn clear_query(&mut self) {
        self.sources.query = Self::placeholder();
        self.components.query = Component::default();
    }

    /// `IsQueryOverridden()`.
    pub fn is_query_overridden(&self) -> bool {
        self.sources.query.is_some()
    }

    /// `SetRef(s, comp)`.
    pub fn set_ref(&mut self, s: Option<&'a [C]>, comp: Component) {
        self.sources.ref_ = s;
        self.components.ref_ = comp;
    }

    /// `ClearRef()`.
    pub fn clear_ref(&mut self) {
        self.sources.ref_ = Self::placeholder();
        self.components.ref_ = Component::default();
    }

    /// `IsRefOverridden()`.
    pub fn is_ref_overridden(&self) -> bool {
        self.sources.ref_.is_some()
    }

    /// `sources()`.
    pub fn sources(&self) -> &URLComponentSource<'a, C> {
        &self.sources
    }

    /// `components()`.
    pub fn components(&self) -> &Parsed {
        &self.components
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn push_back_grows_from_sixteen_and_keeps_the_units() {
        let mut output = CanonOutput::default();
        assert_eq!(0, output.capacity());
        for value in 0..20u8 {
            output.push_back(value);
        }
        assert_eq!(20, output.length());
        assert_eq!(32, output.capacity());
        for value in 0..20u8 {
            assert_eq!(Some(value), output.at(usize::from(value)));
        }
    }

    #[test]
    fn append_copies_and_grows_as_needed() {
        let mut output = CanonOutputW::default();
        output.append(&[1, 2, 3]);
        assert_eq!(3, output.length());
        // The first growth doubles the minimum of 16 once more, as the C++ does.
        assert_eq!(32, output.capacity());
        let long: Vec<u16> = (0..40).collect();
        output.append(&long);
        assert_eq!(43, output.length());
        assert_eq!(64, output.capacity());
        assert_eq!(Some(1), output.at(0));
        assert_eq!(Some(3), output.at(2));
        assert_eq!(Some(0), output.at(3));
        assert_eq!(Some(39), output.at(42));
    }

    #[test]
    fn raw_output_starts_with_its_fixed_capacity() {
        let mut output = RawCanonOutput::<8>::new();
        assert_eq!(8, output.capacity());
        assert_eq!(0, output.length());
        output.append(b"hello");
        output.resize(4);
        assert_eq!(4, output.capacity());
        assert_eq!(b"hell", output.data());
        output.set(0, b'j');
        output.set(100, b'x');
        assert_eq!(None, output.at(100));
        assert_eq!(Some(b'j'), output.at(0));
    }

    #[test]
    fn set_length_and_data() {
        let mut output = RawCanonOutputW::<4>::default();
        output.data_mut().copy_from_slice(&[9, 8, 7, 6]);
        output.set_length(2);
        assert_eq!(2, output.length());
        assert_eq!(&[9, 8, 7, 6], output.data());
    }

    #[test]
    fn host_info_address_length() {
        let mut info = CanonHostInfo::default();
        assert!(!info.is_ip_address());
        assert_eq!(0, info.address_length());
        info.family = Family::Ipv4;
        assert!(info.is_ip_address());
        assert_eq!(4, info.address_length());
        info.family = Family::Ipv6;
        assert_eq!(16, info.address_length());
        info.family = Family::Broken;
        assert!(!info.is_ip_address());
        assert_eq!(0, info.address_length());
    }

    #[test]
    fn replacements_track_which_components_are_overridden() {
        let mut replacements = Replacements::<u8>::default();
        assert!(!replacements.is_host_overridden());
        replacements.set_host(Some(b"example.com"), Component::new(0, 11));
        assert!(replacements.is_host_overridden());
        assert_eq!(Some(&b"example.com"[..]), replacements.sources().host);
        assert_eq!(Component::new(0, 11), replacements.components().host);

        // A cleared component is overridden by an empty text.
        replacements.clear_host();
        assert!(replacements.is_host_overridden());
        assert_eq!(Some(&[][..]), replacements.sources().host);
        assert_eq!(Component::default(), replacements.components().host);

        replacements.set_username(None, Component::default());
        assert!(!replacements.is_username_overridden());
        replacements.clear_username();
        assert!(replacements.is_username_overridden());
        assert!(!replacements.is_scheme_overridden());
        assert!(!replacements.is_ref_overridden());
    }

    #[test]
    fn url_component_source_constructors() {
        let empty: URLComponentSource<'_, u8> = URLComponentSource::new();
        assert_eq!(None, empty.scheme);
        assert_eq!(None, empty.ref_);
        let filled = URLComponentSource::with_default_value(b"x");
        assert_eq!(Some(&b"x"[..]), filled.scheme);
        assert_eq!(Some(&b"x"[..]), filled.ref_);
    }
}
