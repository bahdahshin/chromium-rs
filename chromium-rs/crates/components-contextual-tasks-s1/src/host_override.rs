// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/contextual_tasks/public/host_override.h` and `.cc`.

use net_base_s1::url_util::parse_host_and_port;
use url_parse_s1::Url;
use url_s1::url_canon::Replacements;
use url_s2::gurl::GURL;
use url_s3::url_canon_ip::ipv6_address_to_number;

/// A host override used to route embedded page requests in Contextual Tasks.
///
/// `FromString`, `ToString`, `Matches` and `ApplyToUrl` are the methods of the
/// C++ struct with the same names.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HostOverride {
    pub host: String,
    pub port: Option<u16>,
}

/// Returns `host` in brackets if it is an IPv6 literal that has none yet.
fn format_host(host: &str) -> String {
    if host.contains(':') && !host.is_empty() && !host.starts_with('[') {
        format!("[{host}]")
    } else {
        host.to_string()
    }
}

impl HostOverride {
    /// Parses `<host>[:<port>]`, a full URL, or a bare IPv6 address.
    pub fn from_string(str: &str) -> Option<HostOverride> {
        if str.is_empty() {
            return None;
        }

        // Check for unbracketed IPv6 literal (e.g. "::1").
        if str.contains(':') && !str.starts_with('[') {
            let bracketed = format!("[{str}]");
            let mut tmp_ipv6 = [0u8; 16];
            if ipv6_address_to_number(bracketed.as_bytes(), &mut tmp_ipv6) {
                return Some(HostOverride {
                    host: str.to_string(),
                    port: None,
                });
            }
        }

        let url = GURL::from_bytes(&Url::default(), str.as_bytes());
        if url.is_valid() && url.has_host() {
            let port = if url.has_port() {
                Some(url.effective_int_port(&Url::default()) as u16)
            } else {
                None
            };
            return Some(HostOverride {
                host: bytes_to_string(url.host_no_brackets_piece())?,
                port,
            });
        }

        let (parsed_host, parsed_port) = parse_host_and_port(str)?;

        if parsed_host.is_empty() {
            return None;
        }

        let port = if parsed_port != -1 {
            Some(parsed_port as u16)
        } else {
            None
        };

        Some(HostOverride {
            host: parsed_host,
            port,
        })
    }

    /// Formats as `host` or `host:port`. An IPv6 host is in brackets.
    pub fn to_string_form(&self) -> String {
        let formatted_host = format_host(&self.host);
        match self.port {
            Some(port) => format!("{formatted_host}:{port}"),
            None => formatted_host,
        }
    }

    /// Whether the host and the port of `url` match this override.
    pub fn matches(&self, url: &GURL) -> bool {
        let deps = Url::default();
        if !self.host.as_bytes().eq_ignore_ascii_case(url.host())
            && !self
                .host
                .as_bytes()
                .eq_ignore_ascii_case(url.host_no_brackets_piece())
        {
            return false;
        }
        match self.port {
            Some(port) => url.effective_int_port(&deps) == i32::from(port),
            None => !url.has_port(),
        }
    }

    /// `url` with its host and port replaced by this override.
    pub fn apply_to_url(&self, url: &GURL) -> GURL {
        let mut replacements: Replacements<'_, u8> = Replacements::default();
        let formatted_host = format_host(&self.host);
        replacements.set_host_str(formatted_host.as_bytes());
        let port_str;
        if let Some(port) = self.port {
            port_str = port.to_string();
            replacements.set_port_str(port_str.as_bytes());
        } else if url.has_port() {
            replacements.clear_port();
        }
        url.replace_components(&Url::default(), &replacements)
    }
}

/// Converts the host of a canonical URL. Hosts are ASCII, so the conversion
/// cannot fail for a valid URL.
fn bytes_to_string(bytes: &[u8]) -> Option<String> {
    String::from_utf8(bytes.to_vec()).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use url_parse_s1::gurl;

    #[test]
    fn from_string_valid_no_port() {
        let o = HostOverride::from_string("localhost.corp.google.com").unwrap();
        assert_eq!("localhost.corp.google.com", o.host);
        assert_eq!(None, o.port);
    }

    #[test]
    fn from_string_valid_with_port() {
        let o = HostOverride::from_string("localhost.corp.google.com:8888").unwrap();
        assert_eq!("localhost.corp.google.com", o.host);
        assert_eq!(Some(8888), o.port);
    }

    #[test]
    fn from_string_valid_with_port_zero() {
        let o = HostOverride::from_string("localhost.corp.google.com:0").unwrap();
        assert_eq!("localhost.corp.google.com", o.host);
        assert_eq!(Some(0), o.port);
    }

    #[test]
    fn from_string_ipv6_with_port() {
        let o = HostOverride::from_string("[::1]:8888").unwrap();
        assert_eq!("::1", o.host);
        assert_eq!(Some(8888), o.port);
    }

    #[test]
    fn from_string_ipv6_no_port() {
        let o = HostOverride::from_string("[::1]").unwrap();
        assert_eq!("::1", o.host);
        assert_eq!(None, o.port);
    }

    #[test]
    fn from_string_unbracketed_ipv6() {
        let o = HostOverride::from_string("::1").unwrap();
        assert_eq!("::1", o.host);
        assert_eq!(None, o.port);
    }

    #[test]
    fn from_string_url_with_scheme() {
        let no_port = HostOverride::from_string("https://localhost.corp.google.com").unwrap();
        assert_eq!("localhost.corp.google.com", no_port.host);
        assert_eq!(None, no_port.port);

        let with_port =
            HostOverride::from_string("https://localhost.corp.google.com:8888").unwrap();
        assert_eq!("localhost.corp.google.com", with_port.host);
        assert_eq!(Some(8888), with_port.port);

        let http = HostOverride::from_string("http://localhost.corp.google.com:8080").unwrap();
        assert_eq!("localhost.corp.google.com", http.host);
        assert_eq!(Some(8080), http.port);
    }

    #[test]
    fn from_string_url_with_trailing_slash() {
        let slash = HostOverride::from_string("https://localhost.corp.google.com/").unwrap();
        assert_eq!("localhost.corp.google.com", slash.host);
        assert_eq!(None, slash.port);

        let with_path =
            HostOverride::from_string("https://localhost.corp.google.com:8888/search?q=test#hash")
                .unwrap();
        assert_eq!("localhost.corp.google.com", with_path.host);
        assert_eq!(Some(8888), with_path.port);
    }

    #[test]
    fn from_string_ipv6_url() {
        let o1 = HostOverride::from_string("https://[::1]:8888/").unwrap();
        assert_eq!("::1", o1.host);
        assert_eq!(Some(8888), o1.port);

        let o2 = HostOverride::from_string("https://[::1]/").unwrap();
        assert_eq!("::1", o2.host);
        assert_eq!(None, o2.port);
    }

    #[test]
    fn from_string_invalid_port() {
        assert!(HostOverride::from_string("localhost.corp.google.com:99999").is_none());
        assert!(HostOverride::from_string("localhost.corp.google.com:abc").is_none());
        assert!(HostOverride::from_string("localhost.corp.google.com:").is_none());
    }

    #[test]
    fn from_string_empty() {
        assert!(HostOverride::from_string("").is_none());
    }

    #[test]
    fn to_string_form() {
        let without_port = HostOverride {
            host: "localhost.corp.google.com".to_string(),
            port: None,
        };
        assert_eq!("localhost.corp.google.com", without_port.to_string_form());

        let with_port = HostOverride {
            host: "localhost.corp.google.com".to_string(),
            port: Some(8888),
        };
        assert_eq!("localhost.corp.google.com:8888", with_port.to_string_form());

        let ipv6_without_port = HostOverride {
            host: "::1".to_string(),
            port: None,
        };
        assert_eq!("[::1]", ipv6_without_port.to_string_form());

        let ipv6_with_port = HostOverride {
            host: "::1".to_string(),
            port: Some(8888),
        };
        assert_eq!("[::1]:8888", ipv6_with_port.to_string_form());
    }

    #[test]
    fn matches() {
        let without_port = HostOverride {
            host: "localhost.corp.google.com".to_string(),
            port: None,
        };
        assert!(without_port.matches(&gurl("https://localhost.corp.google.com/search?q=test")));
        assert!(!without_port.matches(&gurl(
            "https://localhost.corp.google.com:8888/search?q=test"
        )));
        assert!(!without_port.matches(&gurl("https://example.com/search?q=test")));

        let with_port = HostOverride {
            host: "localhost.corp.google.com".to_string(),
            port: Some(8888),
        };
        assert!(with_port.matches(&gurl(
            "https://localhost.corp.google.com:8888/search?q=test"
        )));
        assert!(!with_port.matches(&gurl("https://localhost.corp.google.com/search?q=test")));
        assert!(!with_port.matches(&gurl(
            "https://localhost.corp.google.com:9999/search?q=test"
        )));
        assert!(!with_port.matches(&gurl("https://example.com:8888/search?q=test")));

        // Case-insensitivity check.
        assert!(with_port.matches(&gurl(
            "https://LOCALHOST.CORP.GOOGLE.COM:8888/search?q=test"
        )));

        // IPv6 check.
        let ipv6_with_port = HostOverride {
            host: "::1".to_string(),
            port: Some(8888),
        };
        assert!(ipv6_with_port.matches(&gurl("https://[::1]:8888/search?q=test")));
        assert!(!ipv6_with_port.matches(&gurl("https://[::1]:9999/search?q=test")));
        assert!(!ipv6_with_port.matches(&gurl("https://[::1]/search?q=test")));
    }

    #[test]
    fn apply_to_url() {
        let with_port = HostOverride {
            host: "localhost.corp.google.com".to_string(),
            port: Some(8888),
        };

        // Applies host and port to a standard URL without port.
        let url1 = gurl("https://www.google.com/search?q=test#hash");
        let result1 = with_port.apply_to_url(&url1);
        assert_eq!(
            b"https://localhost.corp.google.com:8888/search?q=test#hash",
            result1.spec()
        );
        assert_eq!(b"localhost.corp.google.com", result1.host());
        assert_eq!(8888, result1.effective_int_port(&Url::default()));

        // Overrides an existing host and port.
        let url2 = gurl("https://custom.com:1234/path?param=1");
        let result2 = with_port.apply_to_url(&url2);
        assert_eq!(
            b"https://localhost.corp.google.com:8888/path?param=1",
            result2.spec()
        );
        assert_eq!(b"localhost.corp.google.com", result2.host());
        assert_eq!(8888, result2.effective_int_port(&Url::default()));

        // Clears port when override has no port.
        let without_port = HostOverride {
            host: "localhost.corp.google.com".to_string(),
            port: None,
        };
        let url3 = gurl("https://custom.com:1234/path?param=1");
        let result3 = without_port.apply_to_url(&url3);
        assert_eq!(
            b"https://localhost.corp.google.com/path?param=1",
            result3.spec()
        );
        assert_eq!(b"localhost.corp.google.com", result3.host());
        assert!(!result3.has_port());
    }

    #[test]
    fn equality_operator() {
        let a = HostOverride {
            host: "host1".to_string(),
            port: Some(8080),
        };
        let b = a.clone();
        let c = HostOverride {
            host: "host1".to_string(),
            port: Some(9090),
        };
        let d = HostOverride {
            host: "host2".to_string(),
            port: Some(8080),
        };
        assert_eq!(a, b);
        assert_ne!(a, c);
        assert_ne!(a, d);
    }
}
