// Copyright 2012 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/dns/dns_hosts.{h,cc}`.

use std::collections::HashMap;
use std::path::PathBuf;

use net_base_s1::ip_address::IPAddress;
use net_base_s1::url_util::{canonicalize_host, is_canonicalized_host_compliant};
use net_base_s2::address_family::AddressFamily;
use third_party_api::icu::Idna;
use url_s1::url_canon::{CanonHostInfo, Family};

/// `DnsHostsKey`: a hostname and the address family it is mapped for.
pub type DnsHostsKey = (String, AddressFamily);

/// `DnsHosts`. The first address for a key wins.
pub type DnsHosts = HashMap<DnsHostsKey, IPAddress>;

/// Comma handling in the hosts file, which differs by OS.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ParseHostsCommaMode {
    /// Comma is treated as part of a hostname:
    /// `127.0.0.1 foo,bar` parses as `foo,bar` mapping to `127.0.0.1`.
    CommaIsToken,
    /// Comma is treated as a hostname separator:
    /// `127.0.0.1 foo,bar` parses as `foo` and `bar` both mapping to
    /// `127.0.0.1`.
    CommaIsWhitespace,
}

/// `std::string::npos`.
const NPOS: usize = usize::MAX;

/// `find_first_of` of `std::string_view`, from `pos`. `NPOS` if none.
fn find_first_of(text: &[u8], pos: usize, chars: &[u8]) -> usize {
    if pos >= text.len() {
        return NPOS;
    }
    text[pos..]
        .iter()
        .position(|b| chars.contains(b))
        .map_or(NPOS, |i| pos + i)
}

/// `find_first_not_of` of `std::string_view`, from `pos`. `NPOS` if none.
fn find_first_not_of(text: &[u8], pos: usize, chars: &[u8]) -> usize {
    if pos >= text.len() {
        return NPOS;
    }
    text[pos..]
        .iter()
        .position(|b| !chars.contains(b))
        .map_or(NPOS, |i| pos + i)
}

/// `HostsParser`: returns one token (IP or hostname) at a time. It does not
/// copy the text.
struct HostsParser<'a> {
    text: &'a [u8],
    end: usize,
    pos: usize,
    token: &'a [u8],
    token_is_ip: bool,
    comma_mode: ParseHostsCommaMode,
}

impl<'a> HostsParser<'a> {
    fn new(text: &'a [u8], comma_mode: ParseHostsCommaMode) -> Self {
        Self {
            text,
            end: text.len(),
            pos: 0,
            token: &[],
            token_is_ip: false,
            comma_mode,
        }
    }

    /// Advances to the next token. Returns whether another token was
    /// available. `token_is_ip` and `token` tell the type and text of it.
    fn advance(&mut self) -> bool {
        let mut next_is_ip = self.pos == 0;
        while self.pos < self.end && self.pos != NPOS {
            match self.text[self.pos] {
                b' ' | b'\t' => self.skip_whitespace(),
                b'\r' | b'\n' => {
                    next_is_ip = true;
                    self.pos += 1;
                }
                b'#' => self.skip_rest_of_line(),
                b',' if self.comma_mode == ParseHostsCommaMode::CommaIsWhitespace => {
                    self.skip_whitespace();
                }
                _ => {
                    let token_start = self.pos;
                    self.skip_token();
                    let token_end = if self.pos == NPOS { self.end } else { self.pos };
                    self.token = &self.text[token_start..token_end];
                    self.token_is_ip = next_is_ip;
                    return true;
                }
            }
        }
        false
    }

    /// Fast-forwards the parser to the next line. Should be called if an IP
    /// address does not parse, to avoid tokenizing hostnames that are ignored.
    fn skip_rest_of_line(&mut self) {
        self.pos = find_first_of(self.text, self.pos, b"\n");
    }

    fn skip_token(&mut self) {
        self.pos = match self.comma_mode {
            ParseHostsCommaMode::CommaIsToken => find_first_of(self.text, self.pos, b" \t\n\r#"),
            ParseHostsCommaMode::CommaIsWhitespace => {
                find_first_of(self.text, self.pos, b" ,\t\n\r#")
            }
        };
    }

    fn skip_whitespace(&mut self) {
        self.pos = match self.comma_mode {
            ParseHostsCommaMode::CommaIsToken => find_first_not_of(self.text, self.pos, b" \t"),
            ParseHostsCommaMode::CommaIsWhitespace => {
                find_first_not_of(self.text, self.pos, b" ,\t")
            }
        };
    }
}

/// `ParseHostsWithCommaMode`: parses `contents` (as read from /etc/hosts or
/// equivalent) into `dns_hosts`. Invalid lines are ignored.
///
/// A hostname that is not valid UTF-8 is skipped. This port cannot canonicalize
/// it.
fn parse_hosts_with_comma_mode(
    idna: &dyn Idna,
    contents: &[u8],
    dns_hosts: &mut DnsHosts,
    comma_mode: ParseHostsCommaMode,
) {
    let mut ip_text: &[u8] = &[];
    let mut ip = IPAddress::default();
    let mut family = AddressFamily::Ipv4;
    let mut parser = HostsParser::new(contents, comma_mode);
    while parser.advance() {
        if parser.token_is_ip {
            let new_ip_text = parser.token;
            // Some ad-blocking hosts files contain thousands of entries pointing
            // to the same address. Do not parse the same IP text again.
            if new_ip_text != ip_text {
                let mut new_ip = IPAddress::default();
                let Ok(token_str) = std::str::from_utf8(parser.token) else {
                    parser.skip_rest_of_line();
                    continue;
                };
                if new_ip.assign_from_ip_literal(token_str) {
                    ip_text = new_ip_text;
                    ip = new_ip;
                    family = if ip.is_ipv4() {
                        AddressFamily::Ipv4
                    } else {
                        AddressFamily::Ipv6
                    };
                } else {
                    parser.skip_rest_of_line();
                }
            }
        } else {
            let Ok(host) = std::str::from_utf8(parser.token) else {
                continue;
            };
            let mut canonicalization_info = CanonHostInfo::default();
            let canonicalized_host = canonicalize_host(idna, host, &mut canonicalization_info);
            // Skip if the token is invalid for host canonicalization, or if it
            // canonicalizes as an IP address.
            if canonicalization_info.family != Family::Neutral {
                continue;
            }
            let key: DnsHostsKey = (canonicalized_host, family);
            if !is_canonicalized_host_compliant(&key.0) {
                continue;
            }
            let mapped_ip = dns_hosts.entry(key).or_default();
            if mapped_ip.empty() {
                *mapped_ip = ip;
            }
            // Otherwise ignore this entry: the first hit counts.
        }
    }
}

/// `ParseHostsWithCommaModeForTesting`.
pub fn parse_hosts_with_comma_mode_for_testing(
    idna: &dyn Idna,
    contents: &[u8],
    dns_hosts: &mut DnsHosts,
    comma_mode: ParseHostsCommaMode,
) {
    parse_hosts_with_comma_mode(idna, contents, dns_hosts, comma_mode);
}

/// `ParseHosts`: parses with the comma mode of the OS. Linux allows commas in
/// hostnames.
pub fn parse_hosts(idna: &dyn Idna, contents: &[u8], dns_hosts: &mut DnsHosts) {
    parse_hosts_with_comma_mode(idna, contents, dns_hosts, ParseHostsCommaMode::CommaIsToken);
}

/// `DnsHostsParser`: a test-injectable HOSTS parser.
pub trait DnsHostsParser {
    /// Parses HOSTS and stores the results in `dns_hosts`. Returns false if
    /// the HOSTS could not be read.
    fn parse_hosts(&self, idna: &dyn Idna, hosts: &mut DnsHosts) -> bool;
}

/// `DnsHostsFileParser`: reads HOSTS from a given file.
#[derive(Clone, Debug)]
pub struct DnsHostsFileParser {
    hosts_file_path: PathBuf,
}

/// `kMaxHostsSize`: HOSTS files larger than this are rejected.
const MAX_HOSTS_SIZE: u64 = 1 << 25;

impl DnsHostsFileParser {
    pub fn new(hosts_file_path: PathBuf) -> Self {
        Self { hosts_file_path }
    }
}

impl DnsHostsParser for DnsHostsFileParser {
    fn parse_hosts(&self, idna: &dyn Idna, dns_hosts: &mut DnsHosts) -> bool {
        dns_hosts.clear();
        // A missing file indicates an empty HOSTS.
        if !self.hosts_file_path.exists() {
            return true;
        }
        let Ok(metadata) = std::fs::metadata(&self.hosts_file_path) else {
            return false;
        };
        if metadata.len() > MAX_HOSTS_SIZE {
            return false;
        }
        let Ok(contents) = std::fs::read(&self.hosts_file_path) else {
            return false;
        };
        parse_hosts(idna, &contents, dns_hosts);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An `Idna` that converts nothing. The tests use only ASCII hostnames.
    struct NoIdna;

    impl Idna for NoIdna {
        fn to_ascii(&self, _host: &[u16]) -> Option<Vec<u16>> {
            None
        }
    }

    fn ip(literal: &str) -> IPAddress {
        let mut ip = IPAddress::default();
        assert!(ip.assign_from_ip_literal(literal));
        ip
    }

    fn entry(host: &str, family: AddressFamily, literal: &str) -> (DnsHostsKey, IPAddress) {
        let expected_len = if family == AddressFamily::Ipv4 { 4 } else { 16 };
        let address = ip(literal);
        assert_eq!(address.size(), expected_len);
        ((host.to_string(), family), address)
    }

    fn parse_with(contents: &str, mode: ParseHostsCommaMode) -> DnsHosts {
        let mut hosts = DnsHosts::new();
        parse_hosts_with_comma_mode_for_testing(&NoIdna, contents.as_bytes(), &mut hosts, mode);
        hosts
    }

    #[test]
    fn parse_hosts_comma_is_token() {
        // The hostname "comma1,comma2" is not valid, so nothing is stored.
        let hosts = parse_with("127.0.0.1 comma1,comma2", ParseHostsCommaMode::CommaIsToken);
        assert_eq!(hosts.len(), 0);
    }

    #[test]
    fn parse_hosts_comma_is_whitespace() {
        let hosts = parse_with(
            "127.0.0.1 comma1,comma2",
            ParseHostsCommaMode::CommaIsWhitespace,
        );
        let expected: DnsHosts = [
            entry("comma1", AddressFamily::Ipv4, "127.0.0.1"),
            entry("comma2", AddressFamily::Ipv4, "127.0.0.1"),
        ]
        .into_iter()
        .collect();
        assert_eq!(expected, hosts);
    }

    #[test]
    fn parse_hosts_comma_mode_by_platform() {
        // Linux: commas are part of hostnames.
        let mut hosts = DnsHosts::new();
        parse_hosts(&NoIdna, b"127.0.0.1 comma1,comma2", &mut hosts);
        assert_eq!(hosts.len(), 0);
    }

    #[test]
    fn parse_hosts_without_idn_line() {
        // `ParseHosts` of dns_hosts_unittest.cc, without the line
        // "127.0.0.5 fóó.test" and its entry, which need IDNA.
        let contents = concat!(
            "127.0.0.1       localhost # standard\n",
            "\n",
            "1.0.0.1 localhost # ignored, first hit above\n",
            "fe00::x example company # ignored, malformed IPv6\n",
            "1.0.0.300 company # ignored, malformed IPv4\n",
            "1.0.0.1 # ignored, missing hostname\n",
            "1.0.0.1\t CoMpANy # normalized to 'company' \n",
            "::1\tlocalhost ip6-localhost ip6-loopback # comment # within a comment\n",
            "\t fe00::0 ip6-localnet\r\n",
            "2048::2 example\n",
            "2048::1 company example # ignored for 'example' \n",
            "127.0.0.1 cache1\n",
            "127.0.0.1 cache2 # should reuse parsed IP\n",
            "256.0.0.0 cache3 # bogus IP should not clear parsed IP cache\n",
            "127.0.0.1 cache4 # should still be reused\n",
            "127.0.0.2 cache5\n",
            "127.0.0.3 .foo # entries with leading dot are ignored\n",
            "127.0.0.3 . # just a dot is ignored\n",
            "127.0.0.4 bar. # trailing dot is allowed, for now\n",
            "gibberish\n",
            "127.0.0.6 127.0.0.1 # ignore IP host\n",
            "2048::3 [::1] # ignore IP host",
        );
        let expected: DnsHosts = [
            entry("localhost", AddressFamily::Ipv4, "127.0.0.1"),
            entry("company", AddressFamily::Ipv4, "1.0.0.1"),
            entry("localhost", AddressFamily::Ipv6, "::1"),
            entry("ip6-localhost", AddressFamily::Ipv6, "::1"),
            entry("ip6-loopback", AddressFamily::Ipv6, "::1"),
            entry("ip6-localnet", AddressFamily::Ipv6, "fe00::0"),
            entry("company", AddressFamily::Ipv6, "2048::1"),
            entry("example", AddressFamily::Ipv6, "2048::2"),
            entry("cache1", AddressFamily::Ipv4, "127.0.0.1"),
            entry("cache2", AddressFamily::Ipv4, "127.0.0.1"),
            entry("cache4", AddressFamily::Ipv4, "127.0.0.1"),
            entry("cache5", AddressFamily::Ipv4, "127.0.0.2"),
            entry("bar.", AddressFamily::Ipv4, "127.0.0.4"),
        ]
        .into_iter()
        .collect();
        let hosts = parse_with(contents, ParseHostsCommaMode::CommaIsToken);
        assert_eq!(expected, hosts);
    }

    #[test]
    fn hosts_parser_empty() {
        let mut hosts = DnsHosts::new();
        parse_hosts(&NoIdna, b"", &mut hosts);
        assert_eq!(hosts.len(), 0);
    }

    #[test]
    fn hosts_parser_only_whitespace() {
        let mut hosts = DnsHosts::new();
        parse_hosts(&NoIdna, b" ", &mut hosts);
        assert_eq!(hosts.len(), 0);
    }

    #[test]
    fn hosts_parser_ends_with_nothing() {
        let mut hosts = DnsHosts::new();
        parse_hosts(&NoIdna, b"127.0.0.1 localhost", &mut hosts);
        assert_eq!(hosts.len(), 1);
    }

    #[test]
    fn hosts_parser_ends_with_whitespace() {
        let mut hosts = DnsHosts::new();
        parse_hosts(&NoIdna, b"127.0.0.1 localhost ", &mut hosts);
        assert_eq!(hosts.len(), 1);
    }

    #[test]
    fn hosts_parser_ends_with_comment() {
        let mut hosts = DnsHosts::new();
        parse_hosts(&NoIdna, b"127.0.0.1 localhost # comment", &mut hosts);
        assert_eq!(hosts.len(), 1);
    }

    #[test]
    fn hosts_parser_ends_with_newline() {
        let mut hosts = DnsHosts::new();
        parse_hosts(&NoIdna, b"127.0.0.1 localhost\n", &mut hosts);
        assert_eq!(hosts.len(), 1);
    }

    #[test]
    fn hosts_parser_ends_with_two_newlines() {
        let mut hosts = DnsHosts::new();
        parse_hosts(&NoIdna, b"127.0.0.1 localhost\n\n", &mut hosts);
        assert_eq!(hosts.len(), 1);
    }

    #[test]
    fn hosts_parser_ends_with_newline_and_whitespace() {
        let mut hosts = DnsHosts::new();
        parse_hosts(&NoIdna, b"127.0.0.1 localhost\n ", &mut hosts);
        assert_eq!(hosts.len(), 1);
    }

    #[test]
    fn hosts_parser_ends_with_newline_and_token() {
        let mut hosts = DnsHosts::new();
        parse_hosts(&NoIdna, b"127.0.0.1 localhost\ntoken", &mut hosts);
        assert_eq!(hosts.len(), 1);
    }
}
