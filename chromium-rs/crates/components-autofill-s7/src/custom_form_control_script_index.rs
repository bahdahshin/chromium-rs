// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/core/browser/integrators/custom_form_controls/custom_form_control_script_index.h`
//! and `.cc`.
//!
//! The C++ class reads `index.json` on a background sequence and replies on the
//! browser UI sequence. The port reads on the calling thread, so
//! [`CustomFormControlScriptIndex::initialize_from_directory`] has finished
//! when it returns. The sequence checks of the C++ do not exist here, and the
//! weak pointer of the reply is not needed.
//!
//! RE2 is not in any crate. The C++ `re2::RE2` is the trait [`Re2Library`],
//! and the dependencies that `SetEntries` needs (IDNA, the public suffix list)
//! come in through [`IndexDeps`].

use std::path::{Component, Path};

use chromium_base::value::{JsonOptions, Value};
use net_base_s1::registry_controlled_domain::{
    host_has_registry_controlled_domain, PrivateRegistryFilter, SuffixSet, UnknownRegistryFilter,
};
use net_base_s1::url_util::canonicalize_host;
use third_party_api::icu::Idna;
use url_s1::url_canon::CanonHostInfo;
use url_s2::gurl::GURL;

/// `kMaxCustomFormControlScriptSizeBytes`: the maximum size of a custom form
/// control script.
pub const MAX_CUSTOM_FORM_CONTROL_SCRIPT_SIZE_BYTES: usize = 64 * 1024;

/// `re2::RE2`, as far as this file uses it: a pattern that is compiled once,
/// and then matched against a URL path.
pub trait Re2Regex {
    /// `RE2::PartialMatch`: true if the pattern matches anywhere in `text`.
    fn partial_match(&self, text: &[u8]) -> bool;
}

/// The RE2 library: compiling a pattern. RE2 is not in any crate.
pub trait Re2Library {
    /// Compiles `pattern`, as `re2::RE2(pattern)`. `None` if RE2 says the
    /// pattern is not OK (`!filter->ok()`).
    fn compile(&self, pattern: &str) -> Option<Box<dyn Re2Regex>>;
}

/// What `SetEntries` needs from the rest of Chromium.
pub trait IndexDeps {
    /// The IDNA implementation of `net::CanonicalizeHost`.
    fn idna(&self) -> &dyn Idna;
    /// The public suffix list of `net::registry_controlled_domains`.
    fn suffix_set(&self) -> &dyn SuffixSet;
    /// The RE2 library.
    fn re2(&self) -> &dyn Re2Library;
}

/// `CustomFormControlScriptIndex::Entry`.
///
/// Maps a `host` (with a registrable domain, e.g. `example.com` or
/// `shop.example.com`, matching that host and its subdomains) and an optional
/// RE2 `url_filter` to `script` contents. `url_filter` is searched anywhere in
/// `url.PathForRequest()` (canonical path plus optional `?query`, excluding
/// `#fragment`); use `^`/`$` to anchor it. An empty `url_filter` matches all
/// HTTPS URLs on the host.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Entry {
    pub host: String,
    pub url_filter: String,
    pub script: String,
}

/// `CustomFormControlScriptIndex::CompiledEntry`.
struct CompiledEntry {
    host: String,
    filter: Option<Box<dyn Re2Regex>>,
    script: String,
}

/// `ReadFileToStringWithMaxSize`: the file, if it can be read and is not
/// larger than `max_size`.
fn read_file_to_string_with_max_size(path: &Path, max_size: usize) -> Option<String> {
    use std::io::Read;
    // Reads at most one byte past the limit, so that an oversized file is
    // rejected without reading all of it into memory.
    let limit = u64::try_from(max_size)
        .unwrap_or(u64::MAX)
        .saturating_add(1);
    let file = std::fs::File::open(path).ok()?;
    let mut bytes = Vec::new();
    file.take(limit).read_to_end(&mut bytes).ok()?;
    if bytes.len() > max_size {
        return None;
    }
    String::from_utf8(bytes).ok()
}

/// `ReadEntriesFromDirectory`: reads the entries listed in `directory`/index.json.
/// Returns `None` if index.json can't be read or isn't a JSON list. Items
/// that are invalid are skipped.
///
/// Must run on a thread that may block. The C++ runs it on a
/// `base::ThreadPool` sequence.
pub fn read_entries_from_directory(directory: &Path) -> Option<Vec<Entry>> {
    let json = read_file_to_string_with_max_size(&directory.join("index.json"), usize::MAX)?;
    let value = Value::from_json_with(&json, JsonOptions::default())?;
    let list = value.as_list()?;
    let mut entries = Vec::new();
    for item in list {
        let Some(dict) = item.as_dict() else {
            continue;
        };
        let host = dict.get("host").and_then(Value::as_str);
        let path = dict.get("script_path").and_then(Value::as_str);
        let filter = dict.get("url_filter").and_then(Value::as_str);
        // `url_filter` is optional: if it's missing, the script runs on every
        // page of `host`. Skip items whose `url_filter` is present but isn't a
        // string, instead of running their script on every page.
        let (Some(host), Some(path)) = (host, path) else {
            continue;
        };
        if filter.is_none() && dict.contains_key("url_filter") {
            continue;
        }
        // Only read scripts inside `directory`.
        let script_path = Path::new(path);
        if path.is_empty()
            || script_path.is_absolute()
            || script_path
                .components()
                .any(|component| component == Component::ParentDir)
        {
            continue;
        }
        if let Some(script) = read_file_to_string_with_max_size(
            &directory.join(script_path),
            MAX_CUSTOM_FORM_CONTROL_SCRIPT_SIZE_BYTES,
        ) {
            entries.push(Entry {
                host: host.to_owned(),
                url_filter: filter.unwrap_or("").to_owned(),
                script,
            });
        }
    }
    Some(entries)
}

/// Maps HTTPS page URLs to custom form control scripts. There is one index per
/// browser process.
///
/// The index is not synchronized: it must be created and used on the same
/// thread.
#[derive(Default)]
pub struct CustomFormControlScriptIndex {
    entries: Vec<CompiledEntry>,
    is_initialized: bool,
}

impl CustomFormControlScriptIndex {
    /// `CustomFormControlScriptIndex()`.
    pub fn new() -> Self {
        Self::default()
    }

    /// `InitializeFromDirectory(directory)`: replaces the entries with the ones
    /// listed in `directory`/index.json. The entries are kept if the index can
    /// not be read. Either way, `is_initialized()` is true afterwards.
    pub fn initialize_from_directory(&mut self, deps: &dyn IndexDeps, directory: &Path) {
        self.is_initialized = false;
        match read_entries_from_directory(directory) {
            Some(entries) => self.set_entries(deps, entries),
            // In the "if" case `SetEntries()` already sets `is_initialized_`.
            None => self.is_initialized = true,
        }
    }

    /// `is_initialized()`: true once `SetEntries()` has been called or the most
    /// recent `InitializeFromDirectory()` call has finished.
    pub fn is_initialized(&self) -> bool {
        self.is_initialized
    }

    /// `SetEntries(entries)`: validates, compiles, and replaces the current
    /// entries, and marks the index as initialized. Entries with an
    /// uncanonicalizable or public-suffix-only host, an invalid `url_filter`
    /// regex, or an empty or oversized `script` are dropped. Entry order is
    /// preserved (the first matching entry wins).
    pub fn set_entries(&mut self, deps: &dyn IndexDeps, entries: Vec<Entry>) {
        self.entries.clear();
        for entry in entries {
            let is_script_valid = !entry.script.is_empty()
                && entry.script.len() <= MAX_CUSTOM_FORM_CONTROL_SCRIPT_SIZE_BYTES;
            let mut host_info = CanonHostInfo::default();
            let host = canonicalize_host(deps.idna(), &entry.host, &mut host_info);
            let is_host_valid = !host.is_empty()
                && !host.starts_with('.')
                && !host.ends_with('.')
                && host_has_registry_controlled_domain(
                    deps.idna(),
                    deps.suffix_set(),
                    &host,
                    UnknownRegistryFilter::ExcludeUnknownRegistries,
                    PrivateRegistryFilter::IncludePrivateRegistries,
                );
            if !is_script_valid || !is_host_valid {
                continue;
            }
            let filter = if entry.url_filter.is_empty() {
                None
            } else {
                match deps.re2().compile(&entry.url_filter) {
                    Some(filter) => Some(filter),
                    None => continue,
                }
            };
            self.entries.push(CompiledEntry {
                host,
                filter,
                script: entry.script,
            });
        }
        self.is_initialized = true;
    }

    /// `FindScript(url)`: a copy of the script of the first entry matching
    /// `url` (HTTPS only), or `None` if none matches.
    pub fn find_script(&self, url: &GURL) -> Option<String> {
        if !url.is_valid() || !url.scheme_is(b"https") {
            return None;
        }
        let path_for_request = url.path_for_request_piece();
        self.entries
            .iter()
            .find(|entry| {
                url.domain_is(entry.host.as_bytes())
                    && entry
                        .filter
                        .as_ref()
                        .is_none_or(|filter| filter.partial_match(path_for_request))
            })
            .map(|entry| entry.script.clone())
    }
}

#[cfg(test)]
pub(crate) mod test_support {
    //! The test fakes of this module: a suffix list with the rules the tests
    //! need, and an RE2 stand-in for literal patterns.

    use super::*;

    /// The public suffix list that the tests need. The browser's full list is
    /// generated at build time and is not in the source tree.
    pub fn test_suffix_list() -> net_base_s1::registry_controlled_domain::RuleList {
        net_base_s1::registry_controlled_domain::RuleList::new(
            &["com", "org", "uk", "co.uk"],
            &["github.io"],
        )
    }

    /// An IDNA that never converts. The test hosts are ASCII.
    #[derive(Debug)]
    pub struct NoIdna;

    impl Idna for NoIdna {
        fn to_ascii(&self, _host: &[u16]) -> Option<Vec<u16>> {
            None
        }
    }

    /// Stands in for RE2 for patterns of literal text, where a backslash
    /// escapes the next character. It rejects every unescaped metacharacter,
    /// which includes an unclosed `[`. It is not RE2: the regex semantics of
    /// RE2 are not ported, so the tests that depend on them are not here.
    pub struct LiteralRe2;

    struct LiteralPattern(Vec<u8>);

    impl Re2Regex for LiteralPattern {
        fn partial_match(&self, text: &[u8]) -> bool {
            self.0.is_empty()
                || text
                    .windows(self.0.len())
                    .any(|window| window == self.0.as_slice())
        }
    }

    impl Re2Library for LiteralRe2 {
        fn compile(&self, pattern: &str) -> Option<Box<dyn Re2Regex>> {
            let mut literal = Vec::new();
            let mut chars = pattern.chars();
            while let Some(c) = chars.next() {
                match c {
                    '\\' => literal.extend_from_slice(chars.next()?.to_string().as_bytes()),
                    // An unescaped metacharacter is not literal text, and this
                    // stand-in does not implement it.
                    '[' | '(' | '*' | '+' | '?' | '.' | '^' | '$' | '|' | '{' => return None,
                    _ => literal.extend_from_slice(c.to_string().as_bytes()),
                }
            }
            Some(Box::new(LiteralPattern(literal)))
        }
    }

    /// Deps for the tests.
    pub struct TestDeps {
        pub idna: NoIdna,
        pub suffixes: net_base_s1::registry_controlled_domain::RuleList,
        pub re2: LiteralRe2,
    }

    impl TestDeps {
        pub fn new() -> Self {
            Self {
                idna: NoIdna,
                suffixes: test_suffix_list(),
                re2: LiteralRe2,
            }
        }
    }

    impl IndexDeps for TestDeps {
        fn idna(&self) -> &dyn Idna {
            &self.idna
        }
        fn suffix_set(&self) -> &dyn SuffixSet {
            &self.suffixes
        }
        fn re2(&self) -> &dyn Re2Library {
            &self.re2
        }
    }
}

#[cfg(test)]
mod tests {
    use super::test_support::*;
    use super::*;

    fn entry(host: &str, url_filter: &str, script: &str) -> Entry {
        Entry {
            host: host.to_owned(),
            url_filter: url_filter.to_owned(),
            script: script.to_owned(),
        }
    }

    fn url(spec: &str) -> GURL {
        url_parse_s1::gurl(spec)
    }

    #[test]
    fn find_script_matches_host_and_path_for_request() {
        let deps = TestDeps::new();
        let mut index = CustomFormControlScriptIndex::new();
        assert!(!index.is_initialized());
        assert_eq!(index.find_script(&url("https://example.com/")), None);
        index.set_entries(
            &deps,
            vec![
                entry("shop.example.com", "", "subdomain_script"),
                entry("Example.COM", "/checkout", "checkout_script"),
                entry("example.com", r"index\.php\?cl=user", "query_script"),
                entry("example.com", "", "fallback_script"),
            ],
        );
        assert!(index.is_initialized());
        // Subdomain entry matches shop.example.com and its subdomains, not parent.
        assert_eq!(
            index
                .find_script(&url("https://shop.example.com/cart"))
                .as_deref(),
            Some("subdomain_script")
        );
        assert_eq!(
            index
                .find_script(&url("https://us.shop.example.com/cart"))
                .as_deref(),
            Some("subdomain_script")
        );
        // Matches normalized host, subdomains, custom ports, and path/query filter.
        assert_eq!(
            index
                .find_script(&url("https://www.example.com:8443/checkout"))
                .as_deref(),
            Some("checkout_script")
        );
        assert_eq!(
            index
                .find_script(&url("https://a.b.example.com/shop/checkout"))
                .as_deref(),
            Some("checkout_script")
        );
        assert_eq!(
            index
                .find_script(&url("https://example.com/index.php?cl=user&step=1"))
                .as_deref(),
            Some("query_script")
        );
        assert_eq!(
            index
                .find_script(&url("https://example.com/signup"))
                .as_deref(),
            Some("fallback_script")
        );
        // URL fragment (#...) is excluded from `url_filter` matching.
        assert_eq!(
            index
                .find_script(&url("https://example.com/login#/checkout"))
                .as_deref(),
            Some("fallback_script")
        );
        // Non-matching hosts and non-HTTPS schemes return nullopt.
        assert_eq!(index.find_script(&url("http://example.com/checkout")), None);
        assert_eq!(
            index.find_script(&url("https://notexample.com/checkout")),
            None
        );
        assert_eq!(index.find_script(&url("file:///checkout")), None);
        assert_eq!(index.find_script(&url("about:blank")), None);
        assert_eq!(index.find_script(&GURL::default()), None);
    }

    #[test]
    fn set_entries_drops_invalid_entries() {
        let deps = TestDeps::new();
        let mut index = CustomFormControlScriptIndex::new();
        let too_big = "x".repeat(MAX_CUSTOM_FORM_CONTROL_SCRIPT_SIZE_BYTES + 1);
        index.set_entries(
            &deps,
            vec![
                // Invalid hosts:
                entry("", "", "empty_host"),
                entry("com", "", "public_suffix"),
                entry("co.uk", "", "public_suffix_2"),
                entry("github.io", "", "private_registry"),
                entry(".example.com", "", "leading_dot"),
                entry("example.com.", "", "trailing_dot"),
                entry("example.com:443", "", "with_port"),
                entry("example.com/path", "", "with_path"),
                // Invalid `url_filter`:
                entry("example.com", "[", "bad_regex"),
                // Invalid scripts:
                entry("example.com", "", ""),
                entry("example.com", "", &too_big),
                // Valid entries:
                entry("foo.github.io", "", "private_ok"),
                entry("example.com", "", "valid_script"),
            ],
        );
        assert_eq!(
            index.find_script(&url("https://example.com/")).as_deref(),
            Some("valid_script")
        );
        assert_eq!(
            index.find_script(&url("https://foo.github.io/")).as_deref(),
            Some("private_ok")
        );
        assert_eq!(index.find_script(&url("https://bar.github.io/")), None);
        assert_eq!(index.find_script(&url("https://other.com/")), None);
    }

    #[test]
    fn set_entries_replaces_previous_entries() {
        let deps = TestDeps::new();
        let mut index = CustomFormControlScriptIndex::new();
        index.set_entries(
            &deps,
            vec![
                entry("example.com", "", "old_script"),
                entry("other.com", "", "other_script"),
            ],
        );
        index.set_entries(&deps, vec![entry("example.com", "", "new_script")]);
        assert_eq!(
            index.find_script(&url("https://example.com/")).as_deref(),
            Some("new_script")
        );
        assert_eq!(index.find_script(&url("https://other.com/")), None);
    }

    /// A temporary directory that is removed when the test ends.
    struct TempDir(std::path::PathBuf);

    impl TempDir {
        fn new(name: &str) -> Self {
            let path = std::env::temp_dir().join(format!(
                "custom_form_control_script_index_{}_{name}",
                std::process::id()
            ));
            let _ = std::fs::remove_dir_all(&path);
            std::fs::create_dir_all(&path).expect("temp dir");
            Self(path)
        }

        fn write(&self, relative: &str, content: &str) {
            let path = self.0.join(relative);
            std::fs::create_dir_all(path.parent().expect("parent")).expect("dirs");
            std::fs::write(path, content).expect("write");
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn loads_valid_entries_and_skips_invalid_ones() {
        let deps = TestDeps::new();
        let dir = TempDir::new("loads_valid");
        dir.write(
            "index.json",
            concat!(
                "[",
                r#"{"host": "Example.COM", "url_filter": "/buy", "script_path": "a.js"},"#,
                r#"{"host": "nofilter.com", "script_path": "b.js"},"#,
                r#"{"host": "subdir.com", "script_path": "dir/c.js"},"#,
                r#"{"host": "traversal.com", "script_path": "../a.js"},"#,
                r#"{"host": "traversal2.com", "script_path": "dir/../../a.js"},"#,
                r#"{"host": "absolute.com", "script_path": "/tmp/a.js"},"#,
                r#"{"host": "missing.com", "script_path": "missing.js"},"#,
                r#"{"host": "badfilter.com", "url_filter": 1, "script_path": "a.js"},"#,
                r#"{"host": 1, "script_path": "a.js"},"#,
                r#"{"host": "noname.com"},"#,
                r#""not an object""#,
                "]"
            ),
        );
        dir.write("a.js", "script_a");
        dir.write("b.js", "script_b");
        dir.write("dir/c.js", "script_c");
        let mut index = CustomFormControlScriptIndex::new();
        index.initialize_from_directory(&deps, &dir.0);
        assert!(index.is_initialized());
        assert_eq!(
            index
                .find_script(&url("https://shop.example.com/buy"))
                .as_deref(),
            Some("script_a")
        );
        assert_eq!(index.find_script(&url("https://shop.example.com/")), None);
        assert_eq!(
            index
                .find_script(&url("https://nofilter.com/any/page"))
                .as_deref(),
            Some("script_b")
        );
        assert_eq!(
            index.find_script(&url("https://subdir.com/")).as_deref(),
            Some("script_c")
        );
        for spec in [
            "https://traversal.com/",
            "https://traversal2.com/",
            "https://absolute.com/",
            "https://missing.com/",
            "https://badfilter.com/",
            "https://noname.com/",
        ] {
            assert_eq!(index.find_script(&url(spec)), None, "{spec}");
        }
    }

    #[test]
    fn keeps_entries_if_index_is_missing_or_invalid() {
        let deps = TestDeps::new();
        let dir = TempDir::new("keeps_entries");
        let mut index = CustomFormControlScriptIndex::new();
        index.set_entries(&deps, vec![entry("example.org", "", "old_script")]);
        index.initialize_from_directory(&deps, &dir.0); // No index.json.
        assert!(index.is_initialized());
        assert_eq!(
            index.find_script(&url("https://example.org/")).as_deref(),
            Some("old_script")
        );
        dir.write("ok.js", "script_body");
        for json in [
            "not json",
            r#"{"host": "a.com", "script_path": "ok.js"}"#,
            r#"[{"host": "a.com", "script_path": "ok.js"},]"#,
        ] {
            dir.write("index.json", json);
            index.initialize_from_directory(&deps, &dir.0);
            assert_eq!(
                index.find_script(&url("https://example.org/")).as_deref(),
                Some("old_script"),
                "{json}"
            );
        }
    }

    #[test]
    fn empty_list_clears_entries() {
        let deps = TestDeps::new();
        let dir = TempDir::new("empty_list");
        let mut index = CustomFormControlScriptIndex::new();
        index.set_entries(&deps, vec![entry("example.org", "", "old_script")]);
        dir.write("index.json", "[]");
        index.initialize_from_directory(&deps, &dir.0);
        assert_eq!(index.find_script(&url("https://example.org/")), None);
    }

    #[test]
    fn skips_absolute_script_path() {
        let deps = TestDeps::new();
        let dir = TempDir::new("absolute_path");
        dir.write("a.js", "script_a");
        let absolute = dir.0.join("a.js");
        dir.write(
            "index.json",
            &format!(
                r#"[{{"host": "relative.com", "script_path": "a.js"}},
                    {{"host": "absolute.com", "script_path": {:?}}}]"#,
                absolute.to_string_lossy()
            ),
        );
        let mut index = CustomFormControlScriptIndex::new();
        index.initialize_from_directory(&deps, &dir.0);
        assert_eq!(
            index.find_script(&url("https://relative.com/")).as_deref(),
            Some("script_a")
        );
        assert_eq!(index.find_script(&url("https://absolute.com/")), None);
    }

    #[test]
    fn skips_script_file_larger_than_the_limit() {
        let deps = TestDeps::new();
        let dir = TempDir::new("oversized_script");
        dir.write(
            "big.js",
            &"x".repeat(MAX_CUSTOM_FORM_CONTROL_SCRIPT_SIZE_BYTES + 1),
        );
        dir.write("ok.js", "script_ok");
        dir.write(
            "index.json",
            r#"[{"host": "big.com", "script_path": "big.js"},
                {"host": "ok.com", "script_path": "ok.js"}]"#,
        );
        let mut index = CustomFormControlScriptIndex::new();
        index.initialize_from_directory(&deps, &dir.0);
        assert_eq!(index.find_script(&url("https://big.com/")), None);
        assert_eq!(
            index.find_script(&url("https://ok.com/")).as_deref(),
            Some("script_ok")
        );
    }

    #[test]
    fn literal_entry_is_compiled_and_applied() {
        let deps = TestDeps::new();
        let mut index = CustomFormControlScriptIndex::new();
        index.set_entries(&deps, vec![entry("example.com", "", "s")]);
        assert_eq!(
            index.find_script(&url("https://example.com/")).as_deref(),
            Some("s")
        );
    }
}
