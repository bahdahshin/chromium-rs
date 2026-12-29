// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `url/third_party/mozilla/url_parse.h` and `url_parse.cc`: finds the parts of
//! a URL. Nothing is checked or changed here.
//!
//! The C++ templates and their overloads for `char` and `char16_t` are generic
//! functions here. `Component`, `Parsed` and `ParsePort` are in earlier crates,
//! and are exported again. An index outside the text reads as no character,
//! where C++ stops the program.

use url_4::component::Component;
use url_4::url_parse_internal::{
    count_consecutive_slashes, count_consecutive_slashes_or_backslashes, should_trim_from_url,
    trim_url, UrlUnit,
};
use url_s1::canon_internal::CanonChar;
pub use url_s1::parsed::{parse_port, ComponentExt, Parsed, PORT_INVALID, PORT_UNSPECIFIED};
use url_s2::url_util::{compare_scheme_component, is_standard};

/// `ParserMode`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ParserMode {
    SpecialUrl,
    NonSpecialUrl,
}

/// `Parsed::ComponentType`.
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

fn to_i32(n: usize) -> i32 {
    i32::try_from(n).unwrap_or(i32::MAX)
}

/// `Component::CheckedEnd`: the end of a component that is valid.
fn checked_end(component: &Component) -> usize {
    usize::try_from(component.end()).unwrap_or(0)
}

/// `Component::OffsetBy`.
fn offset_by(component: &mut Component, offset: usize) {
    component.begin = component.begin.saturating_add(to_i32(offset));
}

/// `MakeRange`: from `begin` up to `end`. Empty if `end` is before `begin`,
/// where C++ stops the program.
pub fn make_range(begin: usize, end: usize) -> Component {
    Component::new(to_i32(begin), to_i32(end.saturating_sub(begin)))
}

fn range(begin: i32, end: i32) -> Component {
    Component::new(begin, end.saturating_sub(begin).max(0))
}

/// The character at `i`.
fn at<T: UrlUnit>(spec: &[T], i: i32) -> Option<u32> {
    let unit = spec.get(usize::try_from(i).ok()?)?;
    Some(unit.code())
}

fn is<T: UrlUnit>(spec: &[T], i: i32, c: u8) -> bool {
    at(spec, i) == Some(u32::from(c))
}

fn is_slash_or_backslash_at<T: UrlUnit>(spec: &[T], i: i32) -> bool {
    is(spec, i, b'/') || is(spec, i, b'\\')
}

/// `IsAuthorityTerminator`.
pub fn is_authority_terminator<T: UrlUnit>(ch: T, mode: ParserMode) -> bool {
    match u8::try_from(ch.code()) {
        Ok(b'/' | b'?' | b'#') => true,
        Ok(b'\\') => mode == ParserMode::SpecialUrl,
        _ => false,
    }
}

fn find_next_authority_terminator<T: UrlUnit>(spec: &[T], start: usize, mode: ParserMode) -> usize {
    let rest = spec.get(start..).unwrap_or(&[]);
    rest.iter()
        .position(|&ch| is_authority_terminator(ch, mode))
        .map_or(spec.len(), |i| start + i)
}

/// `ParseUserInfo`: the user name and password.
fn parse_user_info<T: UrlUnit>(spec: &[T], user: Component) -> (Component, Component) {
    match (user.begin..user.end()).find(|&i| is(spec, i, b':')) {
        Some(colon) => (range(user.begin, colon), range(colon + 1, user.end())),
        None => (user, Component::default()),
    }
}

/// `ParseServerInfo`: the host and port.
fn parse_server_info<T: UrlUnit>(spec: &[T], server: Component) -> (Component, Component) {
    if server.len == 0 {
        return (Component::default(), Component::default());
    }
    // A host that starts with "[" and has no "]" is taken as a whole.
    let mut ipv6_terminator = if is(spec, server.begin, b'[') {
        server.end()
    } else {
        -1
    };
    let mut colon = -1;
    for i in server.begin..server.end() {
        if is(spec, i, b']') {
            ipv6_terminator = i;
        } else if is(spec, i, b':') {
            colon = i;
        }
    }
    if colon > ipv6_terminator {
        let mut host = range(server.begin, colon);
        if host.len == 0 {
            host.reset();
        }
        (host, range(colon + 1, server.end()))
    } else {
        (server, Component::default())
    }
}

/// `ParseAuthority`: the user name, password, host and port in `auth`.
pub fn parse_authority<T: UrlUnit>(
    spec: &[T],
    auth: &Component,
    mode: ParserMode,
) -> [Component; 4] {
    let none = Component::default();
    if auth.len <= 0 {
        // A URL that is not special can have an empty host.
        let host = match mode {
            ParserMode::SpecialUrl => none,
            ParserMode::NonSpecialUrl => Component::new(auth.begin, 0),
        };
        return [none, none, host, none];
    }
    // The last "@" ends the user information.
    let (username, password, server) =
        match (auth.begin..auth.end()).rev().find(|&i| is(spec, i, b'@')) {
            Some(i) => {
                let (username, password) = parse_user_info(spec, range(auth.begin, i));
                (username, password, range(i + 1, auth.end()))
            }
            None => (none, none, *auth),
        };
    let (host, port) = parse_server_info(spec, server);
    [username, password, host, port]
}

/// `ParsePathInternal`: the path, query and reference in `path`.
pub fn parse_path_internal<T: UrlUnit>(spec: &[T], path: &Component) -> [Component; 3] {
    let find = |end: i32, c: u8| (path.begin..end).find(|&i| is(spec, i, c));
    let mut end = path.end();
    let mut fragment = Component::default();
    if let Some(i) = find(end, b'#') {
        fragment = range(i + 1, end);
        end = i;
    }
    let mut query = Component::default();
    if let Some(i) = find(end, b'?') {
        query = range(i + 1, end);
        end = i;
    }
    let file = if end > path.begin {
        range(path.begin, end)
    } else {
        Component::default()
    };
    [file, query, fragment]
}

fn set_path<T: UrlUnit>(spec: &[T], path: Component, parsed: &mut Parsed) {
    [parsed.path, parsed.query, parsed.r#ref] = parse_path_internal(spec, &path);
}

/// `ExtractScheme`. Leaves `scheme` as it is if there is none.
pub fn extract_scheme<T: UrlUnit>(url: &[T], scheme: &mut Component) -> bool {
    let Some(begin) = url.iter().position(|&ch| !should_trim_from_url(ch)) else {
        return false;
    };
    let colon = url.iter().position(|&ch| ch.code() == u32::from(b':'));
    if let Some(colon) = colon {
        *scheme = make_range(begin, colon);
    }
    colon.is_some()
}

/// `ParseAfterSpecialScheme`: `after_scheme` is the position after the colon.
pub fn parse_after_special_scheme<T: UrlUnit>(
    spec: &[T],
    after_scheme: usize,
    parsed: &mut Parsed,
) {
    let slashes = count_consecutive_slashes_or_backslashes(spec, after_scheme);
    let start = after_scheme + slashes;
    let end_auth = find_next_authority_terminator(spec, start, ParserMode::SpecialUrl);
    let authority = make_range(start.min(end_auth), end_auth);
    [parsed.username, parsed.password, parsed.host, parsed.port] =
        parse_authority(spec, &authority, ParserMode::SpecialUrl);
    set_path(spec, make_range(end_auth, spec.len()), parsed);
}

/// `ParseAfterNonSpecialScheme`.
pub fn parse_after_non_special_scheme<T: UrlUnit>(
    spec: &[T],
    after_scheme: usize,
    parsed: &mut Parsed,
) {
    let slashes = count_consecutive_slashes(spec, after_scheme);
    parsed.has_opaque_path = slashes == 0;
    let mut path = after_scheme;
    let mut authority = [Component::default(); 4];
    if slashes >= 2 {
        let start = after_scheme + 2;
        path = find_next_authority_terminator(spec, start, ParserMode::NonSpecialUrl);
        authority = parse_authority(spec, &make_range(start, path), ParserMode::NonSpecialUrl);
    }
    [parsed.username, parsed.password, parsed.host, parsed.port] = authority;
    set_path(spec, make_range(path, spec.len()), parsed);
}

/// `ParseStandardUrl`: a URL with an authority, such as `http:`.
pub fn parse_standard_url<T: UrlUnit>(url: &[T]) -> Parsed {
    let (begin, end) = trim_url(url, true);
    let url = url.get(..end).unwrap_or(url);
    let mut parsed = Parsed::default();
    let after_scheme = if extract_scheme(url, &mut parsed.scheme) {
        checked_end(&parsed.scheme) + 1
    } else {
        begin
    };
    parse_after_special_scheme(url, after_scheme, &mut parsed);
    parsed
}

/// `ParseNonSpecialUrl`.
pub fn parse_non_special_url<T: UrlUnit>(url: &[T]) -> Parsed {
    parse_non_special_url_internal(url, true)
}

/// `ParseNonSpecialUrlInternal`.
pub fn parse_non_special_url_internal<T: UrlUnit>(url: &[T], trim_path_end: bool) -> Parsed {
    let (_, end) = trim_url(url, trim_path_end);
    let url = url.get(..end).unwrap_or(url);
    let mut parsed = Parsed::default();
    let after_scheme = if extract_scheme(url, &mut parsed.scheme) {
        checked_end(&parsed.scheme) + 1
    } else {
        0
    };
    parse_after_non_special_scheme(url, after_scheme, &mut parsed);
    parsed
}

/// `ParseFileSystemUrl`: a URL inside a `filesystem:` URL.
pub fn parse_file_system_url<T: CanonChar>(url: &[T]) -> Parsed {
    let (begin, end) = trim_url(url, true);
    let mut parsed = Parsed::default();
    if begin == end {
        return parsed;
    }
    let part = |from: usize| url.get(from..end).unwrap_or(&[]);
    if !extract_scheme(part(begin), &mut parsed.scheme) {
        return Parsed::default();
    }
    offset_by(&mut parsed.scheme, begin);
    let inner_start = checked_end(&parsed.scheme) + 1;
    if inner_start == end {
        return parsed;
    }
    let inner_url = part(inner_start);
    let mut inner_scheme = Component::default();
    if !extract_scheme(inner_url, &mut inner_scheme) {
        return parsed;
    }
    offset_by(&mut inner_scheme, inner_start);
    if checked_end(&inner_scheme) + 1 == end {
        return parsed;
    }
    let mut inner = if compare_scheme_component(url, &inner_scheme, "file") {
        crate::parse_file_url(inner_url)
    } else if compare_scheme_component(url, &inner_scheme, "filesystem") {
        return parsed;
    } else if is_standard(inner_scheme.as_view_on(url)) {
        parse_standard_url(inner_url)
    } else {
        return parsed;
    };
    for component in [
        &mut inner.scheme,
        &mut inner.username,
        &mut inner.password,
        &mut inner.host,
        &mut inner.port,
        &mut inner.query,
        &mut inner.r#ref,
        &mut inner.path,
    ] {
        offset_by(component, inner_start);
    }
    // The query and reference belong to the outer URL.
    parsed.query = std::mem::take(&mut inner.query);
    parsed.r#ref = std::mem::take(&mut inner.r#ref);
    let start = inner.path.begin;
    if inner.scheme.is_valid()
        && inner.path.is_valid()
        && inner.inner_parsed().is_none()
        && is_slash_or_backslash_at(url, start)
    {
        // The inner path is only its first part, such as "/temporary".
        let end = to_i32(end);
        let inner_end = (start + 1..end)
            .find(|&i| is_slash_or_backslash_at(url, i))
            .unwrap_or(end.max(start + 1));
        let len = inner_end - start;
        parsed.path = Component::new(inner_end, inner.path.len - len);
        inner.path.len = len;
    }
    parsed.set_inner_parsed(inner);
    parsed
}

/// `ParsePathUrl`: a scheme and an opaque path, such as `javascript:`.
pub fn parse_path_url<T: UrlUnit>(url: &[T], trim_path_end: bool) -> Parsed {
    let (begin, end) = trim_url(url, trim_path_end);
    let mut parsed = Parsed::default();
    if begin == end {
        return parsed;
    }
    let mut path_begin = begin;
    if extract_scheme(url.get(begin..end).unwrap_or(&[]), &mut parsed.scheme) {
        offset_by(&mut parsed.scheme, begin);
        path_begin = checked_end(&parsed.scheme) + 1;
    }
    if path_begin != end {
        set_path(url, make_range(path_begin, end), &mut parsed);
    }
    parsed
}

/// `ParseMailtoUrl`: a scheme, a path and a query.
pub fn parse_mailto_url<T: UrlUnit>(url: &[T]) -> Parsed {
    let (begin, end) = trim_url(url, true);
    let mut parsed = Parsed::default();
    if begin == end {
        return parsed;
    }
    let mut path_begin = begin;
    let mut path_end = end;
    if extract_scheme(url.get(begin..end).unwrap_or(&[]), &mut parsed.scheme) {
        offset_by(&mut parsed.scheme, begin);
        path_begin = checked_end(&parsed.scheme) + 1;
    }
    let path = url.get(path_begin..path_end).unwrap_or(&[]);
    if let Some(i) = path.iter().position(|ch| ch.code() == u32::from(b'?')) {
        parsed.query = make_range(path_begin + i + 1, path_end);
        path_end = path_begin + i;
    }
    if path_begin != path_end {
        parsed.path = make_range(path_begin, path_end);
    }
    parsed
}

/// `ExtractFileName`: the last part of `path`, without parameters after a ";".
pub fn extract_file_name<T: UrlUnit>(spec: &[T], path: &Component) -> Component {
    if path.is_empty() {
        return Component::default();
    }
    let mut end = path.end();
    for i in (path.begin..path.end()).rev() {
        if is(spec, i, b';') {
            end = i;
        } else if is_slash_or_backslash_at(spec, i) {
            return range(i + 1, end);
        }
    }
    range(path.begin, end)
}

/// `ExtractQueryKeyValue`: takes the first key and value from `query`. `None`
/// if it is empty.
pub fn extract_query_key_value<T: UrlUnit>(
    spec: &[T],
    query: &mut Component,
) -> Option<(Component, Component)> {
    if !query.is_nonempty() {
        return None;
    }
    let end = query.end();
    let find =
        |from: i32, stop: &dyn Fn(i32) -> bool| (from..end).find(|&i| stop(i)).unwrap_or(end);
    let cur = find(query.begin, &|i| is(spec, i, b'&') || is(spec, i, b'='));
    let key = range(query.begin, cur);
    let start = cur + i32::from(cur < end && is(spec, cur, b'='));
    let cur = find(start, &|i| is(spec, i, b'&'));
    let value = range(start, cur);
    *query = range(cur + i32::from(cur < end), end);
    Some((key, value))
}

/// `Parsed::Length`.
pub fn length(parsed: &Parsed) -> i32 {
    if parsed.r#ref.is_valid() {
        return parsed.r#ref.end();
    }
    count_characters_before(parsed, ComponentType::Ref, false)
}

/// `Parsed::CountCharactersBefore`: where a component starts, or would start.
pub fn count_characters_before(
    parsed: &Parsed,
    component: ComponentType,
    include_delimiter: bool,
) -> i32 {
    use ComponentType::*;
    if component == Scheme {
        return parsed.scheme.begin;
    }
    let mut cur = 0;
    if parsed.scheme.is_valid() {
        cur = parsed.scheme.end() + 1;
    }
    if parsed.username.is_valid() {
        if component <= Username {
            return parsed.username.begin;
        }
        cur = parsed.username.end() + 1;
    }
    if parsed.password.is_valid() {
        if component <= Password {
            return parsed.password.begin;
        }
        cur = parsed.password.end() + 1;
    }
    if parsed.host.is_valid() {
        if component <= Host {
            return parsed.host.begin;
        }
        cur = parsed.host.end();
    }
    if parsed.port.is_valid() {
        if component < Port || (component == Port && include_delimiter) {
            return parsed.port.begin - 1;
        }
        if component == Port {
            return parsed.port.begin;
        }
        cur = parsed.port.end();
    }
    if parsed.path.is_valid() {
        if component <= Path {
            return parsed.path.begin;
        }
        cur = parsed.path.end();
    }
    if parsed.query.is_valid() {
        if component < Query || (component == Query && include_delimiter) {
            return parsed.query.begin - 1;
        }
        if component == Query {
            return parsed.query.begin;
        }
        cur = parsed.query.end();
    }
    if parsed.r#ref.is_valid() {
        if component == Ref && !include_delimiter {
            return parsed.r#ref.begin;
        }
        return parsed.r#ref.begin - 1;
    }
    cur
}

/// `Parsed::GetContent`: everything after the scheme.
pub fn get_content(parsed: &Parsed) -> Component {
    let begin = count_characters_before(parsed, ComponentType::Username, false);
    match length(parsed) - begin {
        0 => Component::default(),
        len => Component::new(begin, len),
    }
}
