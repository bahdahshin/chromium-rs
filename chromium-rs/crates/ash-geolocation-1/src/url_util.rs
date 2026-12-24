// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Small URL helpers in place of the parts of `GURL` that this slice uses.
//!
//! The URLs here are the service URLs of the geolocation API. They are kept
//! as strings. These helpers split off the query and fragment, replace the
//! query, and give the origin, as `GURL` does for such URLs.

/// Splits a URL into the part before `#` and the fragment, which keeps its `#`.
fn split_fragment(url: &str) -> (&str, &str) {
    match url.find('#') {
        Some(index) => (
            url.get(..index).unwrap_or(url),
            url.get(index..).unwrap_or(""),
        ),
        None => (url, ""),
    }
}

/// True if the URL has a `?` before any fragment, even an empty query.
pub fn has_query(url: &str) -> bool {
    split_fragment(url).0.contains('?')
}

/// The query, without the `?` and the fragment. Empty if there is none.
pub fn get_query(url: &str) -> &str {
    let (before, _) = split_fragment(url);
    match before.split_once('?') {
        Some((_, query)) => query,
        None => "",
    }
}

/// Replaces the query and keeps the fragment, as `GURL::ReplaceComponents`
/// with `SetQueryStr`.
pub fn with_query(url: &str, query: &str) -> String {
    let (before, fragment) = split_fragment(url);
    let base = match before.split_once('?') {
        Some((base, _)) => base,
        None => before,
    };
    format!("{base}?{query}{fragment}")
}

/// The origin of a URL with a trailing slash, such as `https://localhost/`.
///
/// Returns an empty string when the URL has no scheme or no host, as an
/// invalid `GURL` gives an empty origin. The scheme and host are lowercased,
/// and the default port of the scheme is left out.
pub fn origin_spec(url: &str) -> String {
    let Some((scheme, rest)) = url.split_once("://") else {
        return String::new();
    };
    let authority_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let authority = rest.get(..authority_end).unwrap_or("");
    // Drop any user information.
    let host_and_port = authority.rsplit('@').next().unwrap_or("");
    let (host, port) = match host_and_port.split_once(':') {
        Some((host, port)) => (host, Some(port)),
        None => (host_and_port, None),
    };
    let scheme = scheme.to_ascii_lowercase();
    if host.is_empty() || scheme.is_empty() {
        return String::new();
    }
    let default_port = match scheme.as_str() {
        "http" | "ws" => Some("80"),
        "https" | "wss" => Some("443"),
        _ => None,
    };
    let port_suffix = match port {
        Some(port) if !port.is_empty() && Some(port) != default_port => format!(":{port}"),
        _ => String::new(),
    };
    format!("{scheme}://{}{port_suffix}/", host.to_ascii_lowercase())
}

/// Escapes a value for use in a query string.
///
/// ASCII letters, digits and `-_.!~*'()` stay as they are. A space becomes `+`
/// when `use_plus` is set. Every other byte becomes `%XX` in upper case. The
/// API keys of this service only contain unreserved characters, so the set
/// used here is enough for them.
pub fn escape_query_param_value(text: &str, use_plus: bool) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || b"-_.!~*'()".contains(&byte) {
            out.push(char::from(byte));
        } else if byte == b' ' && use_plus {
            out.push('+');
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn query_and_fragment() {
        assert!(has_query("https://localhost/a?"));
        assert!(!has_query("https://localhost/a"));
        assert!(!has_query("https://localhost/a#x?y"));
        assert_eq!("", get_query("https://localhost/a?"));
        assert_eq!("k=1&j=2", get_query("https://localhost/a?k=1&j=2#frag"));
        assert_eq!("", get_query("https://localhost/a"));
    }

    #[test]
    fn with_query_keeps_fragment() {
        assert_eq!(
            "https://localhost/a?new#frag",
            with_query("https://localhost/a?old#frag", "new")
        );
        assert_eq!(
            "https://localhost/a?new",
            with_query("https://localhost/a", "new")
        );
    }

    #[test]
    fn origin_of_urls() {
        assert_eq!("https://localhost/", origin_spec("https://localhost/geo?x"));
        assert_eq!(
            "https://localhost/",
            origin_spec("https://LocalHost:443/geo")
        );
        assert_eq!("http://a.b:8080/", origin_spec("http://a.b:8080/x"));
        assert_eq!("https://a.b/", origin_spec("https://user:pw@a.b/x"));
        assert_eq!("", origin_spec("not a url"));
    }

    #[test]
    fn escapes_unreserved_and_others() {
        assert_eq!(
            "abcXYZ019-_.!~*'()",
            escape_query_param_value("abcXYZ019-_.!~*'()", true)
        );
        assert_eq!("a+b%2Fc", escape_query_param_value("a b/c", true));
        assert_eq!("a%20b", escape_query_param_value("a b", false));
    }
}
