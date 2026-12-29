// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Types and declarations from `url/url_canon.h`.
//!
//! This holds the canonicalizer output buffer, the charset converter trait,
//! the canonicalization modes, the host information record, and the
//! `Replacements` type that the `Replace*` functions take. The
//! canonicalizers that use them are in the other modules of this crate.
//! The functions that `url_canon.h` declares and that are defined in
//! other `.cc` files are not here.

use url_4::component::Component;

use crate::parsed::component_len;
use crate::parsed::offset_of;
use crate::parsed::ComponentExt;
use crate::parsed::Parsed;

pub use url_4::scheme_registry::SchemeType;

/// How the canonicalizer treats the URL: `CanonMode` in C++.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CanonMode {
    /// A special URL, such as `https://host/path`.
    SpecialUrl,
    /// A non-special URL, such as `about:blank` or `git://host/path`.
    NonSpecialUrl,
    /// A `file:` URL. It allows spaces and is otherwise like a special URL.
    FileUrl,
}

/// The canonicalizer output buffer: `CanonOutputT<T>` in C++.
///
/// It holds `cur_len` characters of a buffer whose length is the capacity. It
/// grows when a character does not fit. Use [`CanonOutput`] for narrow
/// characters, and [`CanonOutputW`] for UTF-16.
#[derive(Clone, Debug)]
pub struct CanonOutputT<T> {
    buffer: Vec<T>,
    cur_len: usize,
}

/// `CanonOutput`: the narrow (8-bit) output buffer.
pub type CanonOutput = CanonOutputT<u8>;

/// `CanonOutputW`: the wide (UTF-16) output buffer.
pub type CanonOutputW = CanonOutputT<u16>;

impl<T: Copy + Default> Default for CanonOutputT<T> {
    fn default() -> Self {
        Self {
            buffer: Vec::new(),
            cur_len: 0,
        }
    }
}

impl<T: Copy + Default> CanonOutputT<T> {
    /// An empty output with no capacity, as `CanonOutputT()` is.
    pub fn new() -> Self {
        Self::default()
    }

    /// `RawCanonOutputT(fixed_capacity)`: an empty output with `capacity`
    /// characters ready to write, as the fixed buffer of the C++ class is.
    pub fn new_raw(capacity: usize) -> Self {
        Self {
            buffer: vec![T::default(); capacity],
            cur_len: 0,
        }
    }

    /// Changes the capacity to `sz`, keeping the characters already written.
    /// The C++ class does this through a virtual function.
    pub fn resize(&mut self, sz: usize) {
        let keep = self.cur_len.min(sz);
        let mut new_buffer = vec![T::default(); sz];
        if let (Some(dst), Some(src)) = (new_buffer.get_mut(..keep), self.buffer.get(..keep)) {
            dst.copy_from_slice(src);
        }
        self.buffer = new_buffer;
    }

    /// The character at `offset`, or `None` when it is past the end. The C++
    /// version requires the offset to be in range.
    pub fn at(&self, offset: usize) -> Option<T> {
        self.view().get(offset).copied()
    }

    /// The number of characters written.
    pub fn length(&self) -> usize {
        self.cur_len
    }

    /// The number of characters that can be written without growing.
    pub fn capacity(&self) -> usize {
        self.buffer.len()
    }

    /// The characters written so far.
    pub fn view(&self) -> &[T] {
        self.buffer.get(..self.cur_len).unwrap_or(&[])
    }

    /// The whole buffer, including the part that is not written yet. The C++
    /// version returns a raw pointer, which is not NUL-terminated.
    pub fn data(&self) -> &[T] {
        &self.buffer
    }

    /// Shortens the output to `new_len`. Used to back up over characters that
    /// are not wanted. The new length is kept within the capacity, where the
    /// C++ version requires it.
    pub fn set_length(&mut self, new_len: usize) {
        self.cur_len = new_len.min(self.buffer.len());
    }

    /// Appends one character, growing the buffer when it is full.
    pub fn push_back(&mut self, ch: T) {
        if self.cur_len >= self.buffer.len() && !self.grow(1) {
            return;
        }
        if let Some(slot) = self.buffer.get_mut(self.cur_len) {
            *slot = ch;
            self.cur_len += 1;
        }
    }

    /// Appends `str`, growing the buffer when needed. Nothing is appended if the
    /// buffer cannot grow.
    pub fn append(&mut self, str: &[T]) {
        let room = self.buffer.len() - self.cur_len;
        if str.len() > room && !self.grow(str.len() - room) {
            return;
        }
        let end = self.cur_len + str.len();
        if let Some(dst) = self.buffer.get_mut(self.cur_len..end) {
            dst.copy_from_slice(str);
            self.cur_len = end;
        }
    }

    /// Makes room for `estimated_size` characters, with a few more for escapes.
    pub fn reserve_size_if_needed(&mut self, estimated_size: usize) {
        if estimated_size > self.buffer.len() {
            self.resize(estimated_size.saturating_add(8));
        }
    }

    /// Inserts `str` at `pos`. This copies the text after `pos`, so it is slow.
    /// A `pos` past the end does nothing, where the C++ version DCHECKs.
    pub fn insert(&mut self, pos: usize, str: &[T]) {
        if pos > self.cur_len {
            return;
        }
        let copy: Vec<T> = self.view().get(pos..).unwrap_or(&[]).to_vec();
        self.set_length(pos);
        self.append(str);
        self.append(&copy);
    }

    /// The whole buffer, for writing to directly.
    pub fn span(&mut self) -> &mut [T] {
        self.buffer.as_mut_slice()
    }

    /// Grows the buffer so that it can hold `min_additional` more characters.
    /// Returns false when the buffer would be too big.
    pub fn grow(&mut self, min_additional: usize) -> bool {
        const MIN_BUFFER_LEN: usize = 16;
        let buffer_len = self.buffer.len();
        let mut new_len = if buffer_len == 0 {
            MIN_BUFFER_LEN
        } else {
            buffer_len
        };
        let wanted = buffer_len.saturating_add(min_additional);
        loop {
            if new_len >= (1 << 30) {
                return false; // Prevent overflow below.
            }
            new_len *= 2;
            if new_len >= wanted {
                break;
            }
        }
        self.resize(new_len);
        true
    }
}

/// Converts query strings into a custom encoding. An embedder can supply an
/// implementation to use its own character set library.
///
/// The converter must not fail. For a character it cannot represent it writes
/// the HTML entity for it, escaped, as the C++ comment describes.
pub trait CharsetConverter {
    /// Converts `input` from UTF-16 into the converter's output format, and
    /// appends the result to `output`.
    fn convert_from_utf16(&mut self, input: &[u16], output: &mut CanonOutput);
}

/// What the host canonicalizer found: `CanonHostInfo` in C++.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CanonHostInfo {
    /// How the input was classified.
    pub family: Family,
    /// For an IPv4 address, the number of non-empty dot-separated components.
    pub num_ipv4_components: i32,
    /// Where the host is in the canonical output.
    pub out_host: Component,
    /// The parsed IP address, in network order. Only the first
    /// [`CanonHostInfo::address_length`] bytes are used.
    pub address: [u8; 16],
}

/// The class of the host. See `CanonHostInfo::Family` in C++.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Family {
    /// Does not look like an IP address, so it is a host name.
    #[default]
    Neutral,
    /// Almost an IP address, but not canonicalized. It must not be used.
    Broken,
    /// A canonical IPv4 address.
    Ipv4,
    /// A canonical IPv6 address.
    Ipv6,
}

impl CanonHostInfo {
    /// True for an IPv4 or IPv6 address.
    pub fn is_ip_address(&self) -> bool {
        matches!(self.family, Family::Ipv4 | Family::Ipv6)
    }

    /// The number of bytes of `address` in use: 4, 16, or 0.
    pub fn address_length(&self) -> usize {
        match self.family {
            Family::Ipv4 => 4,
            Family::Ipv6 => 16,
            _ => 0,
        }
    }
}

/// The text that each component of a URL is replaced with: `UrlComponentSource`
/// in C++. `None` means the component is not overridden.
#[derive(Clone, Copy, Debug, Default)]
pub struct UrlComponentSource<'a, T> {
    pub scheme: Option<&'a [T]>,
    pub username: Option<&'a [T]>,
    pub password: Option<&'a [T]>,
    pub host: Option<&'a [T]>,
    pub port: Option<&'a [T]>,
    pub path: Option<&'a [T]>,
    pub query: Option<&'a [T]>,
    pub r#ref: Option<&'a [T]>,
}

impl<'a, T> UrlComponentSource<'a, T> {
    /// Every component reads from `default_value`.
    pub fn new(default_value: &'a [T]) -> Self {
        Self {
            scheme: Some(default_value),
            username: Some(default_value),
            password: Some(default_value),
            host: Some(default_value),
            port: Some(default_value),
            path: Some(default_value),
            query: Some(default_value),
            r#ref: Some(default_value),
        }
    }
}

/// Replacements for the components of a URL: `Replacements<CHAR>` in C++.
///
/// `T` is `u8` for UTF-8 text and `u16` for UTF-16 text. The text of each
/// replacement lives as long as `'a`.
#[derive(Clone, Debug, Default)]
pub struct Replacements<'a, T> {
    sources: UrlComponentSource<'a, T>,
    components: Parsed,
}

impl<'a, T: Copy + Default> Replacements<'a, T> {
    /// Replacements that start from `spec`, whose components are `parsed`.
    pub fn new(spec: &'a [T], parsed: &Parsed) -> Self {
        Self {
            sources: UrlComponentSource::new(spec),
            components: parsed.clone(),
        }
    }

    /// The text of the replacements, for each component.
    pub fn sources(&self) -> &UrlComponentSource<'a, T> {
        &self.sources
    }

    /// The components of the replacements.
    pub fn components(&self) -> &Parsed {
        &self.components
    }

    /// `Placeholder()`: an empty text that marks a cleared component.
    fn placeholder() -> &'a [T] {
        &[]
    }

    /// `SetSchemeUnchanged`: the scheme is taken from the base URL again.
    pub fn set_scheme_unchanged(&mut self) {
        self.sources.scheme = None;
        self.components.scheme = Component::default();
    }

    /// `SpecUntilHostOrEmpty`: the text up to the end of the host, or nothing
    /// when there is no host.
    pub fn spec_until_host_or_empty(&self) -> &'a [T] {
        let source = self.sources.host.unwrap_or(&[]);
        let end = if self.components.host.is_valid() {
            usize::try_from(self.components.host.end()).unwrap_or(0)
        } else {
            0
        };
        source.get(..end).unwrap_or(source)
    }

    /// `SetScheme`: the override text is `s`, and its component is `comp`.
    pub fn set_scheme(&mut self, s: &'a [T], comp: Component) {
        self.sources.scheme = Some(s);
        self.components.scheme = comp;
    }

    /// `SetSchemeStr`: the override is all of `s`.
    pub fn set_scheme_str(&mut self, s: &'a [T]) {
        self.set_scheme(s, Component::new(0, component_len(s.len())));
    }

    /// `ClearScheme`: the component is removed, but still overridden.
    pub fn clear_scheme(&mut self) {
        self.sources.scheme = Some(Self::placeholder());
        self.components.scheme = Component::default();
    }

    /// `MaybeScheme`: the overridden text, or `None` when it is not present.
    pub fn maybe_scheme(&self) -> Option<&'a [T]> {
        self.components
            .scheme
            .maybe_as_view_on(self.sources.scheme.unwrap_or(&[]))
    }

    /// `IsSchemeOverridden`: true when `set_scheme` or `clear_scheme` was called.
    pub fn is_scheme_overridden(&self) -> bool {
        self.sources.scheme.is_some()
    }

    /// `SetUsername`: the override text is `s`, and its component is `comp`.
    pub fn set_username(&mut self, s: &'a [T], comp: Component) {
        self.sources.username = Some(s);
        self.components.username = comp;
    }

    /// `SetUsernameStr`: the override is all of `s`.
    pub fn set_username_str(&mut self, s: &'a [T]) {
        self.set_username(s, Component::new(0, component_len(s.len())));
    }

    /// `ClearUsername`: the component is removed, but still overridden.
    pub fn clear_username(&mut self) {
        self.sources.username = Some(Self::placeholder());
        self.components.username = Component::default();
    }

    /// `MaybeUsername`: the overridden text, or `None` when it is not present.
    pub fn maybe_username(&self) -> Option<&'a [T]> {
        self.components
            .username
            .maybe_as_view_on(self.sources.username.unwrap_or(&[]))
    }

    /// `IsUsernameOverridden`: true when `set_username` or `clear_username` was called.
    pub fn is_username_overridden(&self) -> bool {
        self.sources.username.is_some()
    }

    /// `SetPassword`: the override text is `s`, and its component is `comp`.
    pub fn set_password(&mut self, s: &'a [T], comp: Component) {
        self.sources.password = Some(s);
        self.components.password = comp;
    }

    /// `SetPasswordStr`: the override is all of `s`.
    pub fn set_password_str(&mut self, s: &'a [T]) {
        self.set_password(s, Component::new(0, component_len(s.len())));
    }

    /// `ClearPassword`: the component is removed, but still overridden.
    pub fn clear_password(&mut self) {
        self.sources.password = Some(Self::placeholder());
        self.components.password = Component::default();
    }

    /// `MaybePassword`: the overridden text, or `None` when it is not present.
    pub fn maybe_password(&self) -> Option<&'a [T]> {
        self.components
            .password
            .maybe_as_view_on(self.sources.password.unwrap_or(&[]))
    }

    /// `IsPasswordOverridden`: true when `set_password` or `clear_password` was called.
    pub fn is_password_overridden(&self) -> bool {
        self.sources.password.is_some()
    }

    /// `SetHost`: the override text is `s`, and its component is `comp`.
    pub fn set_host(&mut self, s: &'a [T], comp: Component) {
        self.sources.host = Some(s);
        self.components.host = comp;
    }

    /// `SetHostStr`: the override is all of `s`.
    pub fn set_host_str(&mut self, s: &'a [T]) {
        self.set_host(s, Component::new(0, component_len(s.len())));
    }

    /// `ClearHost`: the component is removed, but still overridden.
    pub fn clear_host(&mut self) {
        self.sources.host = Some(Self::placeholder());
        self.components.host = Component::default();
    }

    /// `MaybeHost`: the overridden text, or `None` when it is not present.
    pub fn maybe_host(&self) -> Option<&'a [T]> {
        self.components
            .host
            .maybe_as_view_on(self.sources.host.unwrap_or(&[]))
    }

    /// `IsHostOverridden`: true when `set_host` or `clear_host` was called.
    pub fn is_host_overridden(&self) -> bool {
        self.sources.host.is_some()
    }

    /// `SetPort`: the override text is `s`, and its component is `comp`.
    pub fn set_port(&mut self, s: &'a [T], comp: Component) {
        self.sources.port = Some(s);
        self.components.port = comp;
    }

    /// `SetPortStr`: the override is all of `s`.
    pub fn set_port_str(&mut self, s: &'a [T]) {
        self.set_port(s, Component::new(0, component_len(s.len())));
    }

    /// `ClearPort`: the component is removed, but still overridden.
    pub fn clear_port(&mut self) {
        self.sources.port = Some(Self::placeholder());
        self.components.port = Component::default();
    }

    /// `MaybePort`: the overridden text, or `None` when it is not present.
    pub fn maybe_port(&self) -> Option<&'a [T]> {
        self.components
            .port
            .maybe_as_view_on(self.sources.port.unwrap_or(&[]))
    }

    /// `IsPortOverridden`: true when `set_port` or `clear_port` was called.
    pub fn is_port_overridden(&self) -> bool {
        self.sources.port.is_some()
    }

    /// `SetPath`: the override text is `s`, and its component is `comp`.
    pub fn set_path(&mut self, s: &'a [T], comp: Component) {
        self.sources.path = Some(s);
        self.components.path = comp;
    }

    /// `SetPathStr`: the override is all of `s`.
    pub fn set_path_str(&mut self, s: &'a [T]) {
        self.set_path(s, Component::new(0, component_len(s.len())));
    }

    /// `ClearPath`: the component is removed, but still overridden.
    pub fn clear_path(&mut self) {
        self.sources.path = Some(Self::placeholder());
        self.components.path = Component::default();
    }

    /// `MaybePath`: the overridden text, or `None` when it is not present.
    pub fn maybe_path(&self) -> Option<&'a [T]> {
        self.components
            .path
            .maybe_as_view_on(self.sources.path.unwrap_or(&[]))
    }

    /// `IsPathOverridden`: true when `set_path` or `clear_path` was called.
    pub fn is_path_overridden(&self) -> bool {
        self.sources.path.is_some()
    }

    /// `SetQuery`: the override text is `s`, and its component is `comp`.
    pub fn set_query(&mut self, s: &'a [T], comp: Component) {
        self.sources.query = Some(s);
        self.components.query = comp;
    }

    /// `SetQueryStr`: the override is all of `s`.
    pub fn set_query_str(&mut self, s: &'a [T]) {
        self.set_query(s, Component::new(0, component_len(s.len())));
    }

    /// `ClearQuery`: the component is removed, but still overridden.
    pub fn clear_query(&mut self) {
        self.sources.query = Some(Self::placeholder());
        self.components.query = Component::default();
    }

    /// `MaybeQuery`: the overridden text, or `None` when it is not present.
    pub fn maybe_query(&self) -> Option<&'a [T]> {
        self.components
            .query
            .maybe_as_view_on(self.sources.query.unwrap_or(&[]))
    }

    /// `IsQueryOverridden`: true when `set_query` or `clear_query` was called.
    pub fn is_query_overridden(&self) -> bool {
        self.sources.query.is_some()
    }

    /// `SetRef`: the override text is `s`, and its component is `comp`.
    pub fn set_ref(&mut self, s: &'a [T], comp: Component) {
        self.sources.r#ref = Some(s);
        self.components.r#ref = comp;
    }

    /// `SetRefStr`: the override is all of `s`.
    pub fn set_ref_str(&mut self, s: &'a [T]) {
        self.set_ref(s, Component::new(0, component_len(s.len())));
    }

    /// `ClearRef`: the component is removed, but still overridden.
    pub fn clear_ref(&mut self) {
        self.sources.r#ref = Some(Self::placeholder());
        self.components.r#ref = Component::default();
    }

    /// `MaybeRef`: the overridden text, or `None` when it is not present.
    pub fn maybe_ref(&self) -> Option<&'a [T]> {
        self.components
            .r#ref
            .maybe_as_view_on(self.sources.r#ref.unwrap_or(&[]))
    }

    /// `IsRefOverridden`: true when `set_ref` or `clear_ref` was called.
    pub fn is_ref_overridden(&self) -> bool {
        self.sources.r#ref.is_some()
    }
}

/// The output of `prepare_utf16_override_component`: converts one UTF-16
/// override to UTF-8 at the end of `utf8_buffer`, and records its component.
fn prepare_utf16_override_component(
    should_override: bool,
    override_source: Option<&[u16]>,
    utf8_buffer: &mut CanonOutput,
    dest_component: &mut Component,
) -> bool {
    let mut success = true;
    if should_override {
        match override_source {
            None => {
                // A component that is not valid means delete, so keep that.
                *dest_component = Component::default();
            }
            Some(source) => {
                dest_component.begin = offset_of(utf8_buffer.length());
                success = crate::canon_internal::convert_utf16_to_utf8(source, utf8_buffer);
                dest_component.len = offset_of(utf8_buffer.length()) - dest_component.begin;
            }
        }
    }
    success
}

/// Lends a converter for one call, so that it can be used again afterwards.
/// The converter is an `Option` of a trait object, which cannot be shortened
/// in place, so the reference is reborrowed through a coercion.
pub(crate) fn reborrow_converter<'a>(
    converter: &'a mut Option<&mut dyn CharsetConverter>,
) -> Option<&'a mut dyn CharsetConverter> {
    converter
        .as_mut()
        .map(|c| -> &'a mut dyn CharsetConverter { &mut **c })
}

/// `SetupOverrideComponents`: the replacements of `repl` take effect on top of
/// the base URL `base`, whose components are `base_parsed`.
pub(crate) fn setup_override_components<'a>(
    repl: &Replacements<'a, u8>,
    base: &'a [u8],
    base_parsed: &Parsed,
) -> Replacements<'a, u8> {
    let mut overridden = Replacements::new(base, base_parsed);
    if let Some(source) = repl.sources.scheme {
        overridden.sources.scheme = Some(source);
        overridden.components.scheme = repl.components.scheme;
    }
    if let Some(source) = repl.sources.username {
        overridden.sources.username = Some(source);
        overridden.components.username = repl.components.username;
    }
    if let Some(source) = repl.sources.password {
        overridden.sources.password = Some(source);
        overridden.components.password = repl.components.password;
    }
    if let Some(source) = repl.sources.host {
        overridden.sources.host = Some(source);
        overridden.components.host = repl.components.host;
    }
    if let Some(source) = repl.sources.port {
        overridden.sources.port = Some(source);
        overridden.components.port = repl.components.port;
    }
    if let Some(source) = repl.sources.path {
        overridden.sources.path = Some(source);
        overridden.components.path = repl.components.path;
    }
    if let Some(source) = repl.sources.query {
        overridden.sources.query = Some(source);
        overridden.components.query = repl.components.query;
    }
    if let Some(source) = repl.sources.r#ref {
        overridden.sources.r#ref = Some(source);
        overridden.components.r#ref = repl.components.r#ref;
    }
    overridden
}

/// `SetupUtf16OverrideComponents`: like [`setup_override_components`], for
/// UTF-16 replacements. Their text is converted to UTF-8 into `utf8_buffer`
/// first. Returns false when some text could not be converted cleanly.
pub(crate) fn setup_utf16_override_components<'a>(
    repl: &Replacements<'_, u16>,
    utf8_buffer: &'a mut CanonOutput,
    base: &'a [u8],
    base_parsed: &Parsed,
) -> (bool, Replacements<'a, u8>) {
    let mut overridden = Replacements::new(base, base_parsed);
    let mut success = true;
    success &= prepare_utf16_override_component(
        repl.is_scheme_overridden(),
        repl.maybe_scheme(),
        utf8_buffer,
        &mut overridden.components.scheme,
    );
    success &= prepare_utf16_override_component(
        repl.is_username_overridden(),
        repl.maybe_username(),
        utf8_buffer,
        &mut overridden.components.username,
    );
    success &= prepare_utf16_override_component(
        repl.is_password_overridden(),
        repl.maybe_password(),
        utf8_buffer,
        &mut overridden.components.password,
    );
    success &= prepare_utf16_override_component(
        repl.is_host_overridden(),
        repl.maybe_host(),
        utf8_buffer,
        &mut overridden.components.host,
    );
    success &= prepare_utf16_override_component(
        repl.is_port_overridden(),
        repl.maybe_port(),
        utf8_buffer,
        &mut overridden.components.port,
    );
    success &= prepare_utf16_override_component(
        repl.is_path_overridden(),
        repl.maybe_path(),
        utf8_buffer,
        &mut overridden.components.path,
    );
    success &= prepare_utf16_override_component(
        repl.is_query_overridden(),
        repl.maybe_query(),
        utf8_buffer,
        &mut overridden.components.query,
    );
    success &= prepare_utf16_override_component(
        repl.is_ref_overridden(),
        repl.maybe_ref(),
        utf8_buffer,
        &mut overridden.components.r#ref,
    );
    // The buffer is final now, so its text can be borrowed.
    let shared: &'a CanonOutput = utf8_buffer;
    if repl.is_scheme_overridden() {
        overridden.sources.scheme = Some(shared.view());
    }
    if repl.is_username_overridden() {
        overridden.sources.username = Some(shared.view());
    }
    if repl.is_password_overridden() {
        overridden.sources.password = Some(shared.view());
    }
    if repl.is_host_overridden() {
        overridden.sources.host = Some(shared.view());
    }
    if repl.is_port_overridden() {
        overridden.sources.port = Some(shared.view());
    }
    if repl.is_path_overridden() {
        overridden.sources.path = Some(shared.view());
    }
    if repl.is_query_overridden() {
        overridden.sources.query = Some(shared.view());
    }
    if repl.is_ref_overridden() {
        overridden.sources.r#ref = Some(shared.view());
    }
    (success, overridden)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn output_grows_and_keeps_text() {
        let mut out = CanonOutput::new();
        assert_eq!(0, out.capacity());
        for c in b"abcdefghijklmnopqrstuvwxyz" {
            out.push_back(*c);
        }
        assert_eq!(b"abcdefghijklmnopqrstuvwxyz", out.view());
        assert!(out.capacity() >= 26);
    }

    #[test]
    fn set_length_backs_up() {
        let mut out = CanonOutput::new_raw(8);
        out.append(b"abcdef");
        out.set_length(2);
        assert_eq!(b"ab", out.view());
        assert_eq!(Some(b'b'), out.at(1));
        assert_eq!(None, out.at(2));
    }

    #[test]
    fn insert_puts_text_in_the_middle() {
        let mut out = CanonOutput::new();
        out.append(b"ad");
        out.insert(1, b"bc");
        assert_eq!(b"abcd", out.view());
    }

    #[test]
    fn reserve_adds_room_for_escapes() {
        let mut out = CanonOutput::new();
        out.reserve_size_if_needed(10);
        assert_eq!(18, out.capacity());
    }

    #[test]
    fn host_info_address_length() {
        let mut info = CanonHostInfo::default();
        assert_eq!(0, info.address_length());
        assert!(!info.is_ip_address());
        info.family = Family::Ipv6;
        assert_eq!(16, info.address_length());
        assert!(info.is_ip_address());
    }

    #[test]
    fn replacements_track_overrides() {
        let base = b"http://a/b";
        let parsed = Parsed::default();
        let mut repl: Replacements<'_, u8> = Replacements::new(&base[..], &parsed);
        assert!(repl.is_path_overridden());
        repl.clear_path();
        assert!(repl.is_path_overridden());
        assert_eq!(None, repl.maybe_path());
        repl.set_query_str(&b"x=1"[..]);
        assert_eq!(Some(&b"x=1"[..]), repl.maybe_query());
    }
}
