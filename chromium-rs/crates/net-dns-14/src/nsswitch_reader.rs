// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Reader to read and parse Posix nsswitch.conf files, particularly the
//! "hosts:" database entry. Ported from `net/dns/nsswitch_reader.{h,cc}`.

use chromium_base::metrics::Histograms;

/// Largest file that is handled. Chosen as seeming large enough for any
/// reasonable nsswitch.conf, and similar to the size limit for HOSTS files
/// (32 MiB). Same as the C++ `kMaxFileSize`.
pub const MAX_FILE_SIZE: usize = 1024 * 1024;

/// Histogram names. The C++ code uses `UMA_HISTOGRAM_BOOLEAN` with these names.
pub const READ_HISTOGRAM: &str = "Net.DNS.DnsConfig.Nsswitch.Read";
pub const TOO_LARGE_HISTOGRAM: &str = "Net.DNS.DnsConfig.Nsswitch.TooLarge";

/// Supplies the contents of nsswitch.conf. The caller implements this for the
/// real file system. Tests implement it with a fake.
pub trait NsswitchFile {
    /// Reads the whole file, failing if it is larger than `max_size` bytes.
    /// Returns whether the read succeeded, and the bytes that were read. This
    /// mirrors `base::ReadFileToStringWithMaxSize`.
    fn read_with_max_size(&self, max_size: usize) -> (bool, Vec<u8>);
}

/// The default file read. Mirrors `ReadNsswitch()` in the C++ file: it reads
/// the file, records the two histograms, and returns the contents, or an
/// empty result on error.
pub fn read_nsswitch(file: &dyn NsswitchFile, histograms: &Histograms) -> Vec<u8> {
    let (result, content) = file.read_with_max_size(MAX_FILE_SIZE);
    // The C++ code checks `file.size()` even when the read failed, so the
    // size check is done on what was read, not on whether the read succeeded.
    let at_max_size = content.len() == MAX_FILE_SIZE;
    histograms.record(READ_HISTOGRAM, i64::from(result || at_max_size));
    histograms.record(TOO_LARGE_HISTOGRAM, i64::from(!result && at_max_size));

    if result {
        content
    } else {
        Vec::new()
    }
}

/// Values are emitted in metrics. Entries should not be renumbered and numeric
/// values should never be reused. (See NsswitchService in
/// tools/metrics/histograms/enums.xml.)
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Service {
    Unknown = 0,
    Files = 1,
    Dns = 2,
    Mdns = 3,
    Mdns4 = 4,
    Mdns6 = 5,
    MdnsMinimal = 6,
    Mdns4Minimal = 7,
    Mdns6Minimal = 8,
    MyHostname = 9,
    Resolve = 10,
    Nis = 11,
}

impl Service {
    /// Same as `kMaxValue` in the C++ enum.
    pub const MAX_VALUE: Service = Service::Nis;

    /// The numeric value that is recorded in metrics.
    pub fn metric_value(self) -> u8 {
        self as u8
    }
}

/// Status of a service, as in `[STATUS=ACTION]`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Unknown,
    Success,
    NotFound,
    Unavailable,
    TryAgain,
}

/// Action to take for a status, as in `[STATUS=ACTION]`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Unknown,
    Return,
    Continue,
    Merge,
}

/// One `[!STATUS=ACTION]` entry.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ServiceAction {
    pub negated: bool,
    pub status: Status,
    pub action: Action,
}

/// One service from the database line, with its actions.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ServiceSpecification {
    pub service: Service,
    pub actions: Vec<ServiceAction>,
}

impl ServiceSpecification {
    pub fn new(service: Service, actions: Vec<ServiceAction>) -> Self {
        Self { service, actions }
    }
}

/// Reads nsswitch.conf and parses the "hosts:" database.
pub struct NsswitchReader {
    file_read: Box<dyn Fn() -> Vec<u8>>,
}

impl NsswitchReader {
    /// The default reader: reads the file with `file` on each call, and
    /// records histograms in `histograms`.
    pub fn new(file: impl NsswitchFile + 'static, histograms: Histograms) -> Self {
        Self {
            file_read: Box::new(move || read_nsswitch(&file, &histograms)),
        }
    }

    /// Replaces the file read, for tests. `file_read` is called once for each
    /// `read_and_parse_hosts` call.
    pub fn with_file_read(file_read: impl Fn() -> Vec<u8> + 'static) -> Self {
        Self {
            file_read: Box::new(file_read),
        }
    }

    /// Reads nsswitch.conf and parses the "hosts:" database. In case of
    /// multiple matching databases, only parses the first. Assumes a basic
    /// default configuration if the file cannot be read or a "hosts:" database
    /// cannot be found.
    pub fn read_and_parse_hosts(&self) -> Vec<ServiceSpecification> {
        let file = (self.file_read)();
        if file.is_empty() {
            return default_hosts();
        }

        let hosts = find_database(&file, b"hosts:");
        if hosts.is_empty() {
            return default_hosts();
        }

        tokenize_database(hosts)
    }
}

fn default_hosts() -> Vec<ServiceSpecification> {
    vec![
        ServiceSpecification::new(Service::Files, Vec::new()),
        ServiceSpecification::new(Service::Dns, Vec::new()),
    ]
}

/// `base::kWhitespaceASCII`, as bytes.
fn is_ascii_whitespace(byte: u8) -> bool {
    matches!(byte, b' ' | b'\t' | b'\n' | b'\r' | 0x0B | 0x0C)
}

/// `base::TrimWhitespaceASCII(..., TRIM_LEADING)`.
fn trim_leading(text: &[u8]) -> &[u8] {
    let start = text
        .iter()
        .position(|&b| !is_ascii_whitespace(b))
        .unwrap_or(text.len());
    text.get(start..).unwrap_or(&[])
}

/// `base::TrimWhitespaceASCII(..., TRIM_ALL)`.
fn trim_all(text: &[u8]) -> &[u8] {
    let trimmed = trim_leading(text);
    let end = trimmed
        .iter()
        .rposition(|&b| !is_ascii_whitespace(b))
        .map_or(0, |last| last + 1);
    trimmed.get(..end).unwrap_or(&[])
}

/// `base::StartsWith(..., INSENSITIVE_ASCII)`, returning the rest of `text`.
fn strip_prefix_ignore_ascii_case<'a>(text: &'a [u8], prefix: &[u8]) -> Option<&'a [u8]> {
    let head = text.get(..prefix.len())?;
    if head.eq_ignore_ascii_case(prefix) {
        text.get(prefix.len()..)
    } else {
        None
    }
}

/// Returns the text from the first newline on, so that the newline is kept.
/// Returns empty if there is no newline. Same as `SkipRestOfLine` in C++.
fn skip_rest_of_line(text: &[u8]) -> &[u8] {
    match text.iter().position(|&b| b == b'\n') {
        None => &[],
        Some(line_end) => text.get(line_end..).unwrap_or(&[]),
    }
}

/// Finds the first entry for `database_name` and returns its trimmed value.
/// Returns empty if it is not found. Comment lines are skipped because they
/// do not start with the database name.
fn find_database<'a>(mut text: &'a [u8], database_name: &[u8]) -> &'a [u8] {
    while !text.is_empty() {
        text = trim_leading(text);

        if let Some(rest) = strip_prefix_ignore_ascii_case(text, database_name) {
            let value = match rest.iter().position(|&b| b == b'\n') {
                Some(line_end) => rest.get(..line_end).unwrap_or(&[]),
                None => rest,
            };
            return trim_all(value);
        }

        text = skip_rest_of_line(text);
    }

    &[]
}

/// Tokenizes one `STATUS=ACTION` column. Any part that is not recognized
/// becomes `Unknown`. A column that does not have exactly one `=` is all
/// `Unknown`.
fn tokenize_action(action_column: &[u8]) -> ServiceAction {
    let mut result = ServiceAction {
        negated: false,
        status: Status::Unknown,
        action: Action::Unknown,
    };

    // Empty pieces are kept, so "A=" and "=B" are split into two pieces.
    let parts: Vec<&[u8]> = action_column.split(|&b| b == b'=').collect();
    let [status_part, action_part] = parts.as_slice() else {
        return result;
    };

    // A lone "!" is not a negation.
    let status_part = match status_part.split_first() {
        Some((b'!', rest)) if !rest.is_empty() => {
            result.negated = true;
            rest
        }
        _ => status_part,
    };

    if status_part.eq_ignore_ascii_case(b"SUCCESS") {
        result.status = Status::Success;
    } else if status_part.eq_ignore_ascii_case(b"NOTFOUND") {
        result.status = Status::NotFound;
    } else if status_part.eq_ignore_ascii_case(b"UNAVAIL") {
        result.status = Status::Unavailable;
    } else if status_part.eq_ignore_ascii_case(b"TRYAGAIN") {
        result.status = Status::TryAgain;
    }

    if action_part.eq_ignore_ascii_case(b"RETURN") {
        result.action = Action::Return;
    } else if action_part.eq_ignore_ascii_case(b"CONTINUE") {
        result.action = Action::Continue;
    } else if action_part.eq_ignore_ascii_case(b"MERGE") {
        result.action = Action::Merge;
    }

    result
}

/// Tokenizes the inside of one bracket pair, split on whitespace.
fn tokenize_actions(actions: &[u8]) -> Vec<ServiceAction> {
    actions
        .split(|&b| is_ascii_whitespace(b))
        .filter(|column| !column.is_empty())
        .map(tokenize_action)
        .collect()
}

const SERVICE_NAMES: [(&[u8], Service); 11] = [
    (b"files", Service::Files),
    (b"dns", Service::Dns),
    (b"mdns", Service::Mdns),
    (b"mdns4", Service::Mdns4),
    (b"mdns6", Service::Mdns6),
    (b"mdns_minimal", Service::MdnsMinimal),
    (b"mdns4_minimal", Service::Mdns4Minimal),
    (b"mdns6_minimal", Service::Mdns6Minimal),
    (b"myhostname", Service::MyHostname),
    (b"resolve", Service::Resolve),
    (b"nis", Service::Nis),
];

/// Tokenizes one service name. Unrecognized names become `Unknown`.
fn tokenize_service(service_column: &[u8]) -> ServiceSpecification {
    let service = SERVICE_NAMES
        .iter()
        .find(|(name, _)| service_column.eq_ignore_ascii_case(name))
        .map_or(Service::Unknown, |&(_, service)| service);
    ServiceSpecification::new(service, Vec::new())
}

/// Returns the actions without the brackets, and the number of bytes used in
/// `database`. The number includes the brackets, any extra brackets after the
/// first one, and trailing whitespace. `database` must start with '['.
fn get_actions_string_and_remove_brackets(database: &[u8]) -> (&[u8], usize) {
    let after_open = database.get(1..).unwrap_or(&[]);

    let (mut actions, mut num_bytes) = match after_open.iter().position(|&b| b == b']') {
        // Without a closing bracket, all of the text is the actions.
        None => (after_open, database.len()),
        // `close` is the index of ']' in `after_open`, which is one less than
        // in `database`.
        Some(close) => (after_open.get(..close).unwrap_or(&[]), close + 1),
    };

    // Ignore repeated '[' at the start of the actions.
    actions = trim_leading(actions);
    while let Some((b'[', rest)) = actions.split_first() {
        actions = trim_leading(rest);
    }

    // Include any trailing ']' and whitespace in the count of bytes used.
    while let Some(&byte) = database.get(num_bytes) {
        if byte == b']' || is_ascii_whitespace(byte) {
            num_bytes += 1;
        } else {
            break;
        }
    }

    (actions, num_bytes)
}

fn tokenize_database(mut database: &[u8]) -> Vec<ServiceSpecification> {
    let mut tokenized: Vec<ServiceSpecification> = Vec::new();

    while let Some(&first) = database.first() {
        // Once a comment is hit, the rest of the database is a comment.
        if first == b'#' {
            return tokenized;
        }

        if first == b'[' {
            // Actions come after a service. If there is none, use Unknown.
            if tokenized.is_empty() {
                tokenized.push(ServiceSpecification::new(Service::Unknown, Vec::new()));
            }

            let (actions, num_bytes) = get_actions_string_and_remove_brackets(database);
            database = database.get(num_bytes..).unwrap_or(&[]);

            if !actions.is_empty() {
                let tokenized_actions = tokenize_actions(actions);
                if let Some(last) = tokenized.last_mut() {
                    last.actions.extend(tokenized_actions);
                }
            }
        } else {
            let (service_column, rest) = match database.iter().position(|&b| is_ascii_whitespace(b))
            {
                None => (database, &[][..]),
                Some(column_end) => (
                    database.get(..column_end).unwrap_or(&[]),
                    database.get(column_end..).unwrap_or(&[]),
                ),
            };
            database = rest;

            tokenized.push(tokenize_service(service_column));
        }

        database = trim_leading(database);
    }

    tokenized
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    use std::rc::Rc;

    /// A fake file that returns `text` once. Calling it again is an error, as
    /// in the C++ test's `CHECK(!already_read_)`.
    struct TestFileReader {
        text: Vec<u8>,
        already_read: Rc<Cell<bool>>,
    }

    impl TestFileReader {
        fn new(text: &str) -> Self {
            Self {
                text: text.as_bytes().to_vec(),
                already_read: Rc::new(Cell::new(false)),
            }
        }

        fn reader(&self) -> NsswitchReader {
            let text = self.text.clone();
            let already_read = self.already_read.clone();
            NsswitchReader::with_file_read(move || {
                assert!(!already_read.get());
                already_read.set(true);
                text.clone()
            })
        }
    }

    fn parse(text: &str) -> Vec<ServiceSpecification> {
        TestFileReader::new(text).reader().read_and_parse_hosts()
    }

    fn spec(service: Service) -> ServiceSpecification {
        ServiceSpecification::new(service, Vec::new())
    }

    fn act(negated: bool, status: Status, action: Action) -> ServiceAction {
        ServiceAction {
            negated,
            status,
            action,
        }
    }

    fn files_and_dns() -> Vec<ServiceSpecification> {
        vec![spec(Service::Files), spec(Service::Dns)]
    }

    #[test]
    fn file_read_error_results_in_default() {
        assert_eq!(files_and_dns(), parse(""));
    }

    #[test]
    fn missing_hosts_results_in_default() {
        assert_eq!(
            files_and_dns(),
            parse("passwd: files ldap\nshadow: files\ngroup: files ldap\n")
        );
    }

    #[test]
    fn parses_all_known_services() {
        assert_eq!(
            vec![
                spec(Service::Files),
                spec(Service::Dns),
                spec(Service::Mdns),
                spec(Service::Mdns4),
                spec(Service::Mdns6),
                spec(Service::MdnsMinimal),
                spec(Service::Mdns4Minimal),
                spec(Service::Mdns6Minimal),
                spec(Service::MyHostname),
                spec(Service::Resolve),
                spec(Service::Nis),
            ],
            parse(
                "hosts: files dns mdns mdns4 mdns6 mdns_minimal mdns4_minimal \
                 mdns6_minimal myhostname resolve nis"
            )
        );
    }

    #[test]
    fn parses_repeated_services() {
        assert_eq!(
            vec![
                spec(Service::Mdns4),
                spec(Service::Mdns6),
                spec(Service::Mdns6),
                spec(Service::MyHostname),
            ],
            parse("hosts: mdns4 mdns6 mdns6 myhostname")
        );
    }

    #[test]
    fn parses_all_known_actions() {
        assert_eq!(
            vec![ServiceSpecification::new(
                Service::Files,
                vec![
                    act(false, Status::Unavailable, Action::Return),
                    act(false, Status::Unavailable, Action::Continue),
                    act(false, Status::Unavailable, Action::Merge),
                ],
            )],
            parse("hosts: files [UNAVAIL=RETURN] [UNAVAIL=CONTINUE] [UNAVAIL=MERGE]")
        );
    }

    #[test]
    fn parses_all_known_statuses() {
        assert_eq!(
            vec![ServiceSpecification::new(
                Service::Dns,
                vec![
                    act(false, Status::Success, Action::Return),
                    act(false, Status::NotFound, Action::Return),
                    act(false, Status::Unavailable, Action::Return),
                    act(false, Status::TryAgain, Action::Return),
                ],
            )],
            parse(
                "hosts: dns [SUCCESS=RETURN] [NOTFOUND=RETURN] [UNAVAIL=RETURN] [TRYAGAIN=RETURN]"
            )
        );
    }

    #[test]
    fn parses_repeated_actions() {
        assert_eq!(
            vec![ServiceSpecification::new(
                Service::Nis,
                vec![
                    act(true, Status::Success, Action::Return),
                    act(false, Status::NotFound, Action::Return),
                    act(false, Status::NotFound, Action::Return),
                    act(true, Status::Unavailable, Action::Return),
                ],
            )],
            parse("hosts: nis [!SUCCESS=RETURN] [NOTFOUND=RETURN] [NOTFOUND=RETURN] [!UNAVAIL=RETURN]")
        );
    }

    #[test]
    fn parses_combined_action_lists() {
        assert_eq!(
            vec![
                ServiceSpecification::new(
                    Service::Dns,
                    vec![
                        act(false, Status::Success, Action::Return),
                        act(true, Status::NotFound, Action::Return),
                        act(false, Status::Unavailable, Action::Return),
                    ],
                ),
                spec(Service::Files),
            ],
            parse("hosts: dns [SUCCESS=RETURN !NOTFOUND=RETURN UNAVAIL=RETURN] files")
        );
    }

    #[test]
    fn handles_atypical_whitespace() {
        assert_eq!(
            vec![
                spec(Service::Files),
                spec(Service::Dns),
                spec(Service::Mdns4),
                spec(Service::Mdns6),
            ],
            parse(
                " database:  service   \n\n   hosts: files\tdns   mdns4 \t mdns6    \t  \t\n\t\n"
            )
        );
    }

    #[test]
    fn handles_atypical_whitespace_in_actions() {
        assert_eq!(
            vec![ServiceSpecification::new(
                Service::Dns,
                vec![
                    act(true, Status::Unavailable, Action::Merge),
                    act(false, Status::NotFound, Action::Return),
                    act(false, Status::Unavailable, Action::Continue),
                ],
            )],
            parse("hosts: dns [ !UNAVAIL=MERGE \t NOTFOUND=RETURN\t][ UNAVAIL=CONTINUE]")
        );
    }

    #[test]
    fn parses_actions_without_service() {
        assert_eq!(
            vec![ServiceSpecification::new(
                Service::Unknown,
                vec![act(false, Status::Success, Action::Return)],
            )],
            parse("hosts: [SUCCESS=RETURN]")
        );
    }

    #[test]
    fn parses_negated_actions() {
        assert_eq!(
            vec![ServiceSpecification::new(
                Service::MdnsMinimal,
                vec![
                    act(true, Status::Unavailable, Action::Return),
                    act(false, Status::NotFound, Action::Continue),
                    act(true, Status::TryAgain, Action::Continue),
                ],
            )],
            parse("hosts: mdns_minimal [!UNAVAIL=RETURN] [NOTFOUND=CONTINUE] [!TRYAGAIN=CONTINUE]")
        );
    }

    #[test]
    fn parses_unrecognized_service_as_unknown() {
        assert_eq!(
            vec![
                spec(Service::Files),
                spec(Service::Unknown),
                spec(Service::MyHostname),
            ],
            parse("passwd: files\nhosts: files super_awesome_service myhostname")
        );
    }

    #[test]
    fn parses_unrecognized_status_as_unknown() {
        assert_eq!(
            vec![ServiceSpecification::new(
                Service::Nis,
                vec![act(false, Status::Unknown, Action::Continue)],
            )],
            parse("hosts: nis [HELLO=CONTINUE]\nshadow: service\ndatabase: cheese")
        );
    }

    #[test]
    fn parses_unrecognized_action_as_unknown() {
        assert_eq!(
            vec![ServiceSpecification::new(
                Service::Mdns6,
                vec![act(true, Status::Unavailable, Action::Unknown)],
            )],
            parse("more: service\nhosts: mdns6 [!UNAVAIL=HI]\nshadow: service")
        );
    }

    #[test]
    fn parses_invalid_actions_as_unknown() {
        assert_eq!(
            vec![
                ServiceSpecification::new(
                    Service::MdnsMinimal,
                    vec![act(false, Status::Unknown, Action::Unknown)],
                ),
                spec(Service::Nis),
            ],
            parse("hosts: mdns_minimal [a=b=c] nis")
        );
    }

    #[test]
    fn ignores_invalidly_closed_actions() {
        assert_eq!(
            vec![ServiceSpecification::new(
                Service::MyHostname,
                vec![act(false, Status::Success, Action::Merge)],
            )],
            parse("hosts: myhostname [SUCCESS=MERGE")
        );
    }

    #[test]
    fn parses_services_after_invalidly_closed_actions_as_unknown() {
        assert_eq!(
            vec![ServiceSpecification::new(
                Service::Resolve,
                vec![
                    act(false, Status::Success, Action::Continue),
                    act(false, Status::Unknown, Action::Unknown),
                ],
            )],
            parse("hosts: resolve [SUCCESS=CONTINUE dns")
        );
    }

    #[test]
    fn ignores_comments() {
        // Expect the default, due to not finding an uncommented "hosts:" row.
        assert_eq!(
            files_and_dns(),
            parse("#hosts: files super_awesome_service myhostname\nnetmask: service")
        );
    }

    #[test]
    fn ignores_end_of_line_comments() {
        assert_eq!(
            vec![
                spec(Service::Files),
                spec(Service::Unknown),
                spec(Service::MyHostname),
            ],
            parse("hosts: files super_awesome_service myhostname # dns")
        );
    }

    #[test]
    fn ignores_capitalization() {
        assert_eq!(
            vec![ServiceSpecification::new(
                Service::Mdns6,
                vec![act(true, Status::Unavailable, Action::Merge)],
            )],
            parse("HoStS: mDNS6 [!uNaVaIl=MeRgE]")
        );
    }

    #[test]
    fn ignores_empty_actions() {
        assert_eq!(
            vec![spec(Service::MdnsMinimal)],
            parse("hosts: mdns_minimal [ \t ][] [ ]")
        );
    }

    #[test]
    fn ignores_repeated_action_brackets() {
        assert_eq!(
            vec![
                ServiceSpecification::new(
                    Service::Mdns,
                    vec![act(false, Status::Success, Action::Return)],
                ),
                spec(Service::Dns),
            ],
            parse("hosts: mdns [[SUCCESS=RETURN]]]dns")
        );
    }

    #[test]
    fn ignores_repeated_action_brackets_with_whitespace() {
        assert_eq!(
            vec![
                ServiceSpecification::new(
                    Service::Mdns,
                    vec![act(false, Status::Success, Action::Return)],
                ),
                spec(Service::Mdns6),
            ],
            parse("hosts: mdns [ [ SUCCESS=RETURN ]\t] ]\t  mdns6")
        );
    }

    #[test]
    fn rejects_non_sensical_action_brackets() {
        assert_eq!(
            vec![ServiceSpecification::new(
                Service::Mdns4,
                vec![act(false, Status::Unknown, Action::Merge)],
            )],
            parse("hosts: mdns4 [UNAVAIL[=MERGE]]")
        );
    }

    #[test]
    fn rejects_services_with_brackets() {
        assert_eq!(vec![spec(Service::Unknown)], parse("hosts: se]r[vice[name"));
    }

    // Other than the case of repeating opening brackets, nested brackets are
    // not valid and should just get treated as part of an action label.
    #[test]
    fn rejects_nested_action_brackets() {
        assert_eq!(
            vec![
                ServiceSpecification::new(
                    Service::Nis,
                    vec![
                        act(false, Status::Success, Action::Return),
                        act(false, Status::Unknown, Action::Continue),
                    ],
                ),
                spec(Service::Unknown),
            ],
            parse("hosts: nis [SUCCESS=RETURN [NOTFOUND=CONTINUE] UNAVAIL=MERGE]")
        );
    }

    #[test]
    fn ignores_empty_action_with_repeated_brackets() {
        assert_eq!(
            vec![spec(Service::Files), spec(Service::Mdns)],
            parse("hosts: files [[[]]]] mdns")
        );
    }

    #[test]
    fn ignores_empty_action_at_end_of_string() {
        assert_eq!(vec![spec(Service::Dns)], parse("hosts: dns [["));
    }

    #[test]
    fn oversized_file_is_recorded_and_treated_as_unreadable() {
        struct Big;
        impl NsswitchFile for Big {
            fn read_with_max_size(&self, max_size: usize) -> (bool, Vec<u8>) {
                (false, vec![b'a'; max_size])
            }
        }
        let histograms = Histograms::default();
        assert!(read_nsswitch(&Big, &histograms).is_empty());
        assert_eq!(vec![1], histograms.samples(READ_HISTOGRAM));
        assert_eq!(vec![1], histograms.samples(TOO_LARGE_HISTOGRAM));
    }

    #[test]
    fn metric_values_match_the_enum() {
        assert_eq!(0, Service::Unknown.metric_value());
        assert_eq!(11, Service::MAX_VALUE.metric_value());
    }
}
