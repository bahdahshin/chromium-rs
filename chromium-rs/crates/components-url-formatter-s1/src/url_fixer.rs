// Copyright 2012 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/url_formatter/url_fixer.{h,cc}` for the Linux side.
//!
//! The file system, the file URL formatting and the registry lookup are not
//! ported here. They are the [`FixupEnv`] trait, which the caller implements.

use chromium_base::escape::unescape_rule;
use chromium_base::escape::unescape_url_component;
use url_4::component::Component;
use url_4::url_constants::{
    ABOUT_SCHEME, FILE_SCHEME, FILE_SYSTEM_SCHEME, HTTP_SCHEME, STANDARD_SCHEME_SEPARATOR,
};
use url_parse_s1::url_parse::{
    extract_scheme, is_authority_terminator, parse_file_system_url, parse_standard_url, Parsed,
    ParserMode,
};
use url_parse_s1::{gurl, parse_file_url, Url, GURL};
use url_s2::url_util::is_standard_scheme;

const CHROME_UI_SCHEME: &str = "chrome";
const DEVTOOLS_SCHEME: &str = "devtools";
const CHROME_UI_DEFAULT_HOST: &str = "version";
const VIEW_SOURCE_SCHEME: &str = "view-source";
const MAX_FIXUP_URL_DEPTH: usize = 16;

/// The parts of the platform that the fixup needs.
///
/// The C++ code calls `base::` file functions, `net::FilePathToFileURL`,
/// `url_formatter::FormatUrl` and the registry-controlled-domain lookup. Those
/// are the methods here.
pub trait FixupEnv {
    /// `base::PathService::Get(base::DIR_HOME)`. `None` if it fails.
    fn home_directory(&self) -> Option<String>;

    /// `home_directory_override`: the home directory used instead of
    /// [`FixupEnv::home_directory`] when set.
    fn home_directory_override(&self) -> Option<String> {
        None
    }

    /// `base::MakeAbsoluteFilePath`. A relative `path` is resolved against
    /// `base_dir`, which is the current directory when `None`. Returns `None`
    /// on failure, and `Some("")` is treated as failure too.
    fn make_absolute_file_path(&self, base_dir: Option<&str>, path: &str) -> Option<String>;

    /// `base::PathExists`.
    fn path_exists(&self, path: &str) -> bool;

    /// `net::FilePathToFileURL` followed by `url_formatter::FormatUrl` with
    /// `kFormatUrlOmitUsernamePassword` and `UnescapeRule::NORMAL`. Returns the
    /// spec of the result, or `None` if the file URL is not valid.
    fn file_path_to_url(&self, path: &str) -> Option<String>;

    /// `net::registry_controlled_domains::HostHasRegistryControlledDomain` with
    /// `EXCLUDE_UNKNOWN_REGISTRIES` and `EXCLUDE_PRIVATE_REGISTRIES`.
    fn host_has_registry_controlled_domain(&self, host: &str) -> bool;
}

/// `url::Component` from a byte range of `text`. Returns the default component
/// (invalid) if it is not valid.
fn component_str<'a>(text: &'a str, part: &Component) -> &'a str {
    if !part.is_valid() {
        return "";
    }
    let begin = usize::try_from(part.begin).unwrap_or(0);
    let len = usize::try_from(part.len).unwrap_or(0);
    text.get(begin..begin.saturating_add(len)).unwrap_or("")
}

/// `GURL(std::string)`: the bytes are used as the spec, which may not be valid
/// UTF-8.
fn gurl_from_bytes(bytes: &[u8]) -> GURL {
    GURL::from_bytes(&Url::default(), bytes)
}

/// `base::TrimWhitespace` with `TRIM_ALL` on a string. Trims Unicode
/// whitespace from both ends.
fn trim_all_whitespace(text: &str) -> &str {
    text.trim_matches(char::is_whitespace)
}

/// `base::IsUnicodeWhitespace`. The `char::is_whitespace` set is the same as
/// the one in `base::IsUnicodeWhitespace`.
fn is_unicode_whitespace(c: char) -> bool {
    c.is_whitespace()
}

/// The number of UTF-16 code units in `text`.
fn utf16_len(text: &str) -> usize {
    text.encode_utf16().count()
}

/// `UTF8ComponentToUTF16Component`: converts a component's byte range in
/// `text_utf8` to a range of UTF-16 code units.
fn utf8_component_to_utf16_component(text_utf8: &str, component_utf8: &Component) -> Component {
    if !component_utf8.is_valid() {
        return Component::default();
    }
    let begin = usize::try_from(component_utf8.begin).unwrap_or(0);
    let before = text_utf8.get(..begin).unwrap_or("");
    let component = component_str(text_utf8, component_utf8);
    Component::new(
        i32::try_from(utf16_len(before)).unwrap_or(i32::MAX),
        i32::try_from(utf16_len(component)).unwrap_or(i32::MAX),
    )
}

/// `UTF8PartsToUTF16Parts`.
fn utf8_parts_to_utf16_parts(text_utf8: &str, parts_utf8: &Parsed, parts: &mut Parsed) {
    if text_utf8.is_ascii() {
        *parts = parts_utf8.clone();
        return;
    }
    let convert = |c: &Component| utf8_component_to_utf16_component(text_utf8, c);
    parts.scheme = convert(&parts_utf8.scheme);
    parts.username = convert(&parts_utf8.username);
    parts.password = convert(&parts_utf8.password);
    parts.host = convert(&parts_utf8.host);
    parts.port = convert(&parts_utf8.port);
    parts.path = convert(&parts_utf8.path);
    parts.query = convert(&parts_utf8.query);
    parts.r#ref = convert(&parts_utf8.r#ref);
}

/// `FixupHomedir` for POSIX. Expands a leading `~`.
fn fixup_homedir(env: &dyn FixupEnv, text: &str) -> String {
    let bytes = text.as_bytes();
    if text.len() == 1 || bytes.get(1) == Some(&b'/') {
        let home = match env.home_directory_override() {
            Some(home) => home,
            None => env.home_directory().unwrap_or_default(),
        };
        // If $HOME is undefined, leave the input as it is.
        if home.is_empty() {
            return text.to_owned();
        }
        // Append requires a relative path, so cut all the preceding '/'.
        let rest = text.get(1..).unwrap_or("").trim_start_matches('/');
        if rest.is_empty() {
            return home;
        }
        return if home.ends_with('/') {
            format!("{home}{rest}")
        } else {
            format!("{home}/{rest}")
        };
    }
    // This is a path like ~foobar/baz: expand to user foobar's home directory.
    // The C++ code uses getpwent() on other systems, which is a blocking call,
    // so this uses the usual layout instead.
    let home_root = if cfg!(any(target_os = "macos", target_os = "ios")) {
        "/Users/"
    } else {
        "/home/"
    };
    format!("{home_root}{}", text.get(1..).unwrap_or(""))
}

/// `PrepareStringForFileOps` for POSIX: trims the whitespace of `text`.
fn prepare_string_for_file_ops(text: &str) -> &str {
    trim_all_whitespace(text)
}

/// `ValidPathForFile`: the absolute path of `text`, if it exists.
fn valid_path_for_file(env: &dyn FixupEnv, base_dir: Option<&str>, text: &str) -> Option<String> {
    let file_path = env.make_absolute_file_path(base_dir, text)?;
    if file_path.is_empty() || !env.path_exists(&file_path) {
        return None;
    }
    Some(file_path)
}

/// `FixupPath` for POSIX: a file URL for `text` if it looks like a file name,
/// else `text` unchanged. Only the file URL is checked, not the file.
fn fixup_path(env: &dyn FixupEnv, text: &str) -> String {
    let mut filename = prepare_string_for_file_ops(text).to_owned();
    if filename.starts_with('~') {
        filename = fixup_homedir(env, &filename);
    }
    // Here, the input looks like a file.
    match env.file_path_to_url(&filename) {
        Some(url) => url,
        // Invalid file URL: return the input.
        None => text.to_owned(),
    }
}

/// `AddDesiredTLD`: appends `desired_tld` unless the domain has a known TLD.
/// Also prepends "www." unless it is already there.
fn add_desired_tld(env: &dyn FixupEnv, desired_tld: &str, domain: &mut String) {
    if desired_tld.is_empty() || domain.is_empty() {
        return;
    }
    // Abort if there is already a known TLD. An invalid host such as
    // "999999999999" may become valid with a TLD, so it is still changed.
    // Unknown registries are excluded so that "mail.yahoo" becomes
    // "www.mail.yahoo.com" when the user adds a TLD.
    if env.host_has_registry_controlled_domain(domain) {
        return;
    }
    // Add the suffix at the end of the domain.
    if !domain.ends_with('.') {
        domain.push('.');
    }
    domain.push_str(desired_tld);
    // If the domain does not begin with "www.", add it.
    if !domain.starts_with("www.") {
        domain.insert_str(0, "www.");
    }
}

fn fixup_username(text: &str, part: &Component, url: &mut String) {
    if !part.is_valid() {
        return;
    }
    // The username is not fixed up. The '@' is appended by the caller, since
    // the password may follow.
    url.push_str(component_str(text, part));
}

fn fixup_password(text: &str, part: &Component, url: &mut String) {
    if !part.is_valid() {
        return;
    }
    url.push(':');
    url.push_str(component_str(text, part));
}

fn fixup_port(text: &str, part: &Component, url: &mut String) {
    if part.is_empty() {
        return;
    }
    url.push(':');
    url.push_str(component_str(text, part));
}

fn fixup_path_component(text: &str, part: &Component, url: &mut String) {
    if part.is_empty() {
        // There is always a path.
        url.push('/');
        return;
    }
    url.push_str(component_str(text, part));
}

fn fixup_query(text: &str, part: &Component, url: &mut String) {
    if !part.is_valid() {
        return;
    }
    url.push('?');
    url.push_str(component_str(text, part));
}

fn fixup_ref(text: &str, part: &Component, url: &mut String) {
    if !part.is_valid() {
        return;
    }
    url.push('#');
    url.push_str(component_str(text, part));
}

/// `HasPort`: whether the text after the scheme is a port number.
fn has_port(original_text: &str, scheme_component: &Component) -> bool {
    let bytes = original_text.as_bytes();
    let port_start = usize::try_from(scheme_component.end().saturating_add(1)).unwrap_or(0);
    let mut port_end = port_start;
    while port_end < bytes.len()
        && !is_authority_terminator(bytes[port_end], ParserMode::SpecialUrl)
    {
        port_end += 1;
    }
    let Some(port_piece) = bytes.get(port_start..port_end) else {
        return false;
    };
    if port_piece.is_empty() {
        return false;
    }
    // Only ASCII digits are accepted: `StringToInt` would accept a leading '+'.
    if !port_piece.iter().all(u8::is_ascii_digit) {
        return false;
    }
    // A port must be at most 65535. A number too big for an int is not a
    // port.
    let Some(port_number) = std::str::from_utf8(port_piece)
        .ok()
        .and_then(|digits| digits.parse::<i32>().ok())
    else {
        return false;
    };
    port_number <= 65535
}

/// `CanonicalizeScheme` for an ASCII scheme: the lowercase scheme, if it is
/// valid. A valid scheme starts with a letter and continues with letters,
/// digits, '+', '-' or '.'.
fn canonicalize_ascii_scheme(scheme: &str) -> Option<String> {
    let mut chars = scheme.chars();
    let first = chars.next()?;
    if !first.is_ascii_alphabetic() {
        return None;
    }
    if !chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.')) {
        return None;
    }
    Some(scheme.to_ascii_lowercase())
}

/// `GetValidScheme`: extracts a valid scheme from the beginning of `text`. On
/// success `scheme_component` is the range of the scheme, and `canon_scheme`
/// its canonical form.
fn get_valid_scheme(
    text: &str,
    scheme_component: &mut Component,
    canon_scheme: &mut String,
) -> bool {
    canon_scheme.clear();
    // Find everything up to the first ':'.
    if !extract_scheme(text.as_bytes(), scheme_component) {
        return false;
    }
    // Make sure the scheme only has valid characters, and make it lowercase.
    // This also rejects IPv6 literals such as "[::1]".
    let Some(raw_scheme) = component_str_checked(text, scheme_component) else {
        return false;
    };
    let Some(canon) = canonicalize_ascii_scheme(raw_scheme) else {
        return false;
    };
    *canon_scheme = canon;
    // A scheme with a '.' is not a scheme: "www.example.com:/" is a host.
    if canon_scheme.contains('.') {
        return false;
    }
    // A scheme that is a port number, such as "www:123/", is a host.
    if has_port(text, scheme_component) {
        return false;
    }
    true
}

/// `component_str`, but `None` if the range is not valid.
fn component_str_checked<'a>(text: &'a str, part: &Component) -> Option<&'a str> {
    if !part.is_valid() {
        return None;
    }
    let begin = usize::try_from(part.begin).ok()?;
    let len = usize::try_from(part.len).ok()?;
    text.get(begin..begin.checked_add(len)?)
}

/// `OffsetComponent`: moves a component by `offset`. It becomes invalid if
/// the result starts before the text.
pub fn offset_component(offset: i32, part: &mut Component) {
    if part.is_valid() {
        part.begin = part.begin.wrapping_add(offset);
        // The part was not in the original text.
        if part.begin < 0 {
            *part = Component::default();
        }
    }
}

/// `IsEquivalentScheme`: "about" and "chrome" are the same scheme here.
pub fn is_equivalent_scheme(scheme1: &str, scheme2: &str) -> bool {
    scheme1 == scheme2
        || (scheme1 == ABOUT_SCHEME && scheme2 == CHROME_UI_SCHEME)
        || (scheme1 == CHROME_UI_SCHEME && scheme2 == ABOUT_SCHEME)
}

/// `FixupHost`: strips extra dots from `domain` and appends `desired_tld` if
/// needed. The result is appended to `url`.
pub fn fixup_host(env: &dyn FixupEnv, domain: &str, desired_tld: &str, url: &mut String) {
    // Make the domain valid. Strip all leading dots and all but one trailing
    // dot. A domain of only dots is left as it is.
    let mut domain = domain.to_owned();
    if let Some(first_nondot) = domain.find(|c| c != '.') {
        domain.drain(..first_nondot);
        if let Some(last_nondot) = domain.rfind(|c| c != '.') {
            // Keep one dot after the last non-dot character.
            let end = last_nondot
                + domain[last_nondot..]
                    .chars()
                    .next()
                    .map_or(1, char::len_utf8);
            let keep = end + 1;
            if keep < domain.len() {
                domain.truncate(keep);
            }
        }
    }
    // Add any user-specified TLD, if applicable.
    add_desired_tld(env, desired_tld, &mut domain);
    url.push_str(&domain);
}

/// `SegmentURL` for UTF-8 text. Returns the scheme. `parts` gets the
/// components, as byte offsets into the text.
///
/// The text is not changed, unlike the C++ code, which may replace a ';'
/// after a valid scheme with ':'. That replacement is only visible in the
/// returned parts, through the components.
pub fn segment_url(text: &str, parts: &mut Parsed) -> String {
    let mut mutable_text = text.to_owned();
    segment_url_internal(&mut mutable_text, parts)
}

/// `SegmentURL` for UTF-16 text. Returns the scheme. The components of
/// `parts` are offsets in UTF-16 code units.
pub fn segment_url_utf16(text: &[u16], parts: &mut Parsed) -> Vec<u16> {
    let text_utf8 = String::from_utf16_lossy(text);
    let mut parts_utf8 = Parsed::default();
    let scheme_utf8 = segment_url(&text_utf8, &mut parts_utf8);
    utf8_parts_to_utf16_parts(&text_utf8, &parts_utf8, parts);
    scheme_utf8.encode_utf16().collect()
}

/// `SegmentURLInternal`. `text` may be changed: a ';' after a valid scheme is
/// replaced with ':'.
fn segment_url_internal(text: &mut String, parts: &mut Parsed) -> String {
    *parts = Parsed::default();
    let trimmed = trim_all_whitespace(text).to_owned();
    if trimmed.is_empty() {
        // Nothing to segment.
        return String::new();
    }

    let mut scheme = String::new();
    if trimmed.starts_with(['/', '~']) {
        scheme = FILE_SCHEME.to_owned();
    }

    // Otherwise, look carefully at the text.
    if scheme.is_empty() && !get_valid_scheme(text, &mut parts.scheme, &mut scheme) {
        // Try again with a ';' changed to ':'. Keep the change only if the
        // result is a standard, "about", "chrome" or "file" scheme.
        let mut found_scheme = false;
        if let Some(semicolon) = text.find(';').filter(|&i| i != 0) {
            text.replace_range(semicolon..semicolon + 1, ":");
            if get_valid_scheme(text, &mut parts.scheme, &mut scheme)
                && (is_standard_scheme(scheme.as_bytes())
                    || scheme == ABOUT_SCHEME
                    || scheme == CHROME_UI_SCHEME
                    || scheme == FILE_SCHEME)
            {
                found_scheme = true;
            } else {
                text.replace_range(semicolon..semicolon + 1, ";");
            }
        }
        if !found_scheme {
            // The scheme cannot be determined, so default to http.
            parts.scheme = Component::default();
            scheme = HTTP_SCHEME.to_owned();
        }
    }

    // Handle about, chrome and devtools here. Other non-standard schemes are
    // returned as they are.
    if scheme != ABOUT_SCHEME
        && scheme != CHROME_UI_SCHEME
        && scheme != DEVTOOLS_SCHEME
        && !is_standard_scheme(scheme.as_bytes())
    {
        return scheme;
    }
    if scheme == FILE_SCHEME {
        *parts = parse_file_url(text.as_bytes());
        return scheme;
    }
    if scheme == FILE_SYSTEM_SCHEME {
        *parts = parse_file_system_url(text.as_bytes());
        return scheme;
    }
    if parts.scheme.is_valid() {
        *parts = parse_standard_url(text.as_bytes());
        return scheme;
    }

    // A scheme is needed for parse_standard_url. Find the first non-whitespace
    // character.
    let first_nonwhite = text
        .char_indices()
        .find(|&(_, c)| !is_unicode_whitespace(c))
        .map_or(text.len(), |(i, _)| i);

    // Insert the scheme. A leading colon was meant as the scheme separator, so
    // it is used as it is.
    let mut inserted_text = scheme.clone();
    if text.as_bytes().get(first_nonwhite) != Some(&b':') {
        inserted_text.push_str(STANDARD_SCHEME_SEPARATOR);
    }
    let text_to_parse = format!(
        "{}{}{}",
        text.get(..first_nonwhite).unwrap_or(""),
        inserted_text,
        text.get(first_nonwhite..).unwrap_or("")
    );
    *parts = parse_standard_url(text_to_parse.as_bytes());

    // Offset the parse results to match the original text.
    let offset = -i32::try_from(inserted_text.len()).unwrap_or(i32::MAX);
    for component in [
        &mut parts.scheme,
        &mut parts.username,
        &mut parts.password,
        &mut parts.host,
        &mut parts.port,
        &mut parts.path,
        &mut parts.query,
        &mut parts.r#ref,
    ] {
        offset_component(offset, component);
    }
    scheme
}

/// `FixupURLInternal`.
fn fixup_url_internal(env: &dyn FixupEnv, text: &str, desired_tld: &str, depth: usize) -> GURL {
    if depth > MAX_FIXUP_URL_DEPTH {
        // Give up and fail.
        return GURL::default();
    }
    let mut trimmed = trim_all_whitespace(text).to_owned();
    if trimmed.is_empty() {
        // Nothing here.
        return GURL::default();
    }

    // Segment the URL.
    let mut parts = Parsed::default();
    let scheme = segment_url_internal(&mut trimmed, &mut parts);

    // For view-source: URLs, strip "view-source:", fix up the rest, and put it
    // back. This handles "view-source:google.com".
    if scheme == VIEW_SOURCE_SCHEME {
        // Reject "view-source:view-source:..." to avoid deep recursion.
        let double = "view-source:view-source:";
        let starts_with_double = text
            .get(..double.len())
            .is_some_and(|prefix| prefix.eq_ignore_ascii_case(double));
        if !starts_with_double {
            let rest = trimmed.get(scheme.len() + 1..).unwrap_or("");
            let inner = fixup_url_internal(env, rest, desired_tld, depth + 1);
            let mut bytes = b"view-source:".to_vec();
            bytes.extend_from_slice(inner.possibly_invalid_spec());
            return gurl_from_bytes(&bytes);
        }
    }

    // File URLs are handled separately.
    if scheme == FILE_SCHEME {
        return if parts.scheme.is_valid() {
            gurl(text)
        } else {
            gurl(&fixup_path(env, text))
        };
    }

    // Filesystem URLs are handled separately.
    if scheme == FILE_SYSTEM_SCHEME {
        return if parts
            .inner_parsed()
            .is_some_and(|inner| inner.scheme.is_valid())
        {
            gurl(text)
        } else {
            GURL::default()
        };
    }

    // about:blank and about:srcdoc are special in the code, so they do not
    // become chrome: URLs.
    if scheme.eq_ignore_ascii_case(ABOUT_SCHEME) {
        let about_url = gurl(&trimmed.to_ascii_lowercase());
        if about_url.is_about_blank() || about_url.is_about_srcdoc() {
            return about_url;
        }
    }

    // For some schemes with known layouts, rebuild the URL.
    let chrome_url = scheme == ABOUT_SCHEME || scheme == CHROME_UI_SCHEME;
    let devtools_url = scheme == DEVTOOLS_SCHEME;
    if chrome_url || devtools_url || is_standard_scheme(scheme.as_bytes()) {
        // Replace about: with chrome:.
        let mut url = if scheme == ABOUT_SCHEME {
            CHROME_UI_SCHEME.to_owned()
        } else {
            scheme.clone()
        };
        url.push_str(STANDARD_SCHEME_SEPARATOR);
        // The '@' is added here, since it separates the user information from
        // the host.
        if parts.username.is_valid() {
            fixup_username(&trimmed, &parts.username, &mut url);
            fixup_password(&trimmed, &parts.password, &mut url);
            url.push('@');
        }
        if parts.host.is_valid() {
            fixup_host(
                env,
                component_str(&trimmed, &parts.host),
                desired_tld,
                &mut url,
            );
        }
        if chrome_url && !parts.host.is_valid() {
            url.push_str(CHROME_UI_DEFAULT_HOST);
        }
        fixup_port(&trimmed, &parts.port, &mut url);
        fixup_path_component(&trimmed, &parts.path, &mut url);
        fixup_query(&trimmed, &parts.query, &mut url);
        fixup_ref(&trimmed, &parts.r#ref, &mut url);
        return gurl(&url);
    }

    // In the worst case, insert a scheme if the URL has none.
    if !parts.scheme.is_valid() {
        let mut fixed = scheme.clone();
        fixed.push_str(STANDARD_SCHEME_SEPARATOR);
        trimmed.insert_str(0, &fixed);
    }
    gurl(&trimmed)
}

/// `FixupURL`: fixes up `text` as a URL. `desired_tld`, if not empty, is
/// added to a host that has no known TLD.
pub fn fixup_url(env: &dyn FixupEnv, text: &str, desired_tld: &str) -> GURL {
    fixup_url_internal(env, text, desired_tld, 0)
}

/// `FixupRelativeFile`: like [`fixup_url`], but a relative file name is
/// resolved against `base_dir` first. An empty `base_dir` means the current
/// directory. Falls back to [`fixup_url`].
pub fn fixup_relative_file(env: &dyn FixupEnv, base_dir: &str, text: &str) -> GURL {
    let base = if base_dir.is_empty() {
        None
    } else {
        Some(base_dir)
    };

    // Allow extra whitespace.
    let trimmed = prepare_string_for_file_ops(text);

    // A definite non-file URL is not a file path.
    let mut is_file = true;
    let as_gurl = gurl(trimmed);
    if as_gurl.is_valid() && as_gurl.is_standard() {
        is_file = false;
    }

    let mut full_path: Option<String> = None;
    if is_file {
        full_path = valid_path_for_file(env, base, trimmed);
        if full_path.is_none() {
            // Not a path as entered. Try it unescaped, since the user may have
            // escaped things.
            let unescaped = unescape_url_component(
                trimmed.as_bytes(),
                unescape_rule::SPACES
                    | unescape_rule::PATH_SEPARATORS
                    | unescape_rule::URL_SPECIAL_CHARS_EXCEPT_PATH_SEPARATORS,
            );
            full_path = String::from_utf8(unescaped)
                .ok()
                .and_then(|unescaped| valid_path_for_file(env, base, &unescaped));
            is_file = full_path.is_some();
        }
    }

    if let (true, Some(path)) = (is_file, full_path) {
        if let Some(url) = env.file_path_to_url(&path) {
            return gurl(&url);
        }
        // Invalid files fall through to the regular fixup.
    }

    // Fall back on the regular fixup for this input.
    fixup_url(env, text, "")
}
