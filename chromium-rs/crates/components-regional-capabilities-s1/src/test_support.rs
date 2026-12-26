// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Helpers for the tests of this crate: an IDNA support that accepts only
//! ASCII names, and a small public suffix list. The list holds the rules that
//! the tests of the C++ code need, and no more.

use chromium_base::command_line::CommandLine;
use chromium_base::feature::FeatureList;
use components_url_formatter_s1::url_fixer::FixupEnv;
use net_base_s1::registry_controlled_domain::{
    get_domain_and_registry_for_host, PrivateRegistryFilter, RuleList,
};
use third_party_api::icu::Idna;

use crate::google_util::GoogleEnv;
use crate::url_env::UrlEnv;

/// The IDNA support of a build without ICU: a name that is not ASCII is not
/// valid.
pub struct NoIdna;

impl Idna for NoIdna {
    fn to_ascii(&self, _host: &[u16]) -> Option<Vec<u16>> {
        None
    }
}

/// The IDNA support for the tests.
pub static NO_IDNA: NoIdna = NoIdna;

/// The public suffix list for the tests. These are the ICANN rules and the
/// private rules that the tests use, from the list of the Public Suffix List
/// that the C++ tests use.
pub fn test_suffixes() -> RuleList {
    RuleList::new(
        &[
            "com",
            "uk",
            "co.uk",
            "link",
            "gl",
            "it",
            "trentinosuedtirol.it",
            "br",
            "gov.br",
            "ac.gov.br",
            "ca",
            "de",
            "jp",
            "co.jp",
            "off.ai",
            "ai",
        ],
        &["blogspot.com"],
    )
}

/// The platform calls of `FixupURL` for the tests: there is no home directory
/// and no file, and a host has a registry if the suffix list gives one.
pub struct TestFixupEnv {
    suffixes: RuleList,
}

impl FixupEnv for TestFixupEnv {
    fn home_directory(&self) -> Option<String> {
        None
    }

    fn make_absolute_file_path(&self, _base_dir: Option<&str>, _path: &str) -> Option<String> {
        None
    }

    fn path_exists(&self, _path: &str) -> bool {
        false
    }

    fn file_path_to_url(&self, _path: &str) -> Option<String> {
        None
    }

    fn host_has_registry_controlled_domain(&self, host: &str) -> bool {
        !get_domain_and_registry_for_host(
            &NO_IDNA,
            &self.suffixes,
            host,
            PrivateRegistryFilter::IncludePrivateRegistries,
        )
        .is_empty()
    }
}

/// The state that the Google helpers read, for one test.
pub struct GoogleFixture {
    suffixes: RuleList,
    /// The feature states. The viewer feature is on by default.
    pub features: FeatureList,
    /// The command line of the test.
    pub command_line: CommandLine,
    fixup: TestFixupEnv,
}

impl GoogleFixture {
    /// A fixture with the default features and an empty command line.
    pub fn new() -> Self {
        Self {
            suffixes: test_suffixes(),
            features: FeatureList::default(),
            command_line: CommandLine::from_argv(["chrome"]),
            fixup: TestFixupEnv {
                suffixes: test_suffixes(),
            },
        }
    }

    /// The environment of the Google helpers.
    pub fn env(&self) -> GoogleEnv<'_> {
        GoogleEnv {
            url: UrlEnv::new(&NO_IDNA, &self.suffixes),
            features: &self.features,
            command_line: &self.command_line,
            fixup: &self.fixup,
        }
    }
}
