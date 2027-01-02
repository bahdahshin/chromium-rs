// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/lookalikes/core/safety_tip_test_utils.{h,cc}`.

use crate::safety_tips_config::HostRegex;
use crate::safety_tips_config::{
    get_safety_tips_remote_allowlist_for_testing, get_safety_tips_remote_config_proto,
    set_safety_tips_remote_config_proto,
};
use crate::safety_tips_proto::{
    Heuristic, HeuristicLaunchConfig, HostPattern, SafetyTipsConfig, UrlPattern,
};

/// `GetOrCreateSafetyTipsConfig`: a copy of the installed config, with its URL
/// allowlist put back, or a new config when none is installed.
pub fn get_or_create_safety_tips_config() -> Box<SafetyTipsConfig> {
    if let Some(old) = get_safety_tips_remote_config_proto() {
        let mut copy = Box::new((*old).clone());
        // The URL allowlist was moved out of the installed config.
        if let Some(allowlist) = get_safety_tips_remote_allowlist_for_testing() {
            allowlist.copy_to_for_testing(&mut copy);
        }
        return copy;
    }

    // Any version ID will do.
    Box::new(SafetyTipsConfig {
        version_id: Some(4),
        ..SafetyTipsConfig::default()
    })
}

/// `InitializeSafetyTipConfig`.
pub fn initialize_safety_tip_config() {
    set_safety_tips_remote_config_proto(Some(get_or_create_safety_tips_config()));
}

/// `SetSafetyTipAllowlistPatterns`: installs a config whose URL allowlist,
/// target patterns and common words are the given ones, sorted.
pub fn set_safety_tip_allowlist_patterns(
    patterns: Vec<String>,
    target_patterns: Vec<String>,
    common_words: Vec<String>,
) {
    let mut config_proto = get_or_create_safety_tips_config();
    config_proto.allowed_pattern.clear();
    config_proto.allowed_target_pattern.clear();
    config_proto.common_word.clear();

    let mut patterns = patterns;
    let mut target_patterns = target_patterns;
    let mut common_words = common_words;
    patterns.sort();
    target_patterns.sort();
    common_words.sort();

    for pattern in patterns {
        config_proto.allowed_pattern.push(UrlPattern {
            pattern: Some(pattern),
            cohort_index: Vec::new(),
        });
    }
    for pattern in target_patterns {
        config_proto.allowed_target_pattern.push(HostPattern {
            regex: Some(pattern),
        });
    }
    config_proto.common_word.extend(common_words);
    set_safety_tips_remote_config_proto(Some(config_proto));
}

/// `InitializeBlankLookalikeAllowlistForTesting`.
pub fn initialize_blank_lookalike_allowlist_for_testing() {
    set_safety_tip_allowlist_patterns(Vec::new(), Vec::new(), Vec::new());
}

/// `AddSafetyTipHeuristicLaunchConfigForTesting`.
pub fn add_safety_tip_heuristic_launch_config_for_testing(
    heuristic: Heuristic,
    launch_percentage: u32,
) {
    let mut config_proto = get_or_create_safety_tips_config();
    config_proto.launch_config.push(HeuristicLaunchConfig {
        heuristic: Some(heuristic),
        launch_percentage: Some(launch_percentage),
    });
    set_safety_tips_remote_config_proto(Some(config_proto));
}

/// A regex for the tests. It supports literal characters, `\x` escapes, `.`
/// and `*`. Any other construct, such as `(`, is rejected, which is enough for
/// the tests of malformed patterns.
pub struct TestRegex(Vec<Atom>);

#[derive(Debug, Clone, Copy)]
enum Atom {
    Char(char),
    Any,
    Star(AtomChar),
}

#[derive(Debug, Clone, Copy)]
enum AtomChar {
    Char(char),
    Any,
}

impl AtomChar {
    fn matches(self, c: char) -> bool {
        match self {
            AtomChar::Char(expected) => expected == c,
            AtomChar::Any => true,
        }
    }
}

impl HostRegex for TestRegex {
    fn compile(pattern: &str) -> Option<Self> {
        let mut atoms: Vec<Atom> = Vec::new();
        let mut chars = pattern.chars();
        while let Some(c) = chars.next() {
            match c {
                '(' | ')' => return None,
                '*' => {
                    let previous = atoms.pop()?;
                    let inner = match previous {
                        Atom::Char(c) => AtomChar::Char(c),
                        Atom::Any => AtomChar::Any,
                        Atom::Star(_) => return None,
                    };
                    atoms.push(Atom::Star(inner));
                }
                '\\' => atoms.push(Atom::Char(chars.next()?)),
                '.' => atoms.push(Atom::Any),
                other => atoms.push(Atom::Char(other)),
            }
        }
        Some(TestRegex(atoms))
    }

    fn full_match(&self, text: &str) -> bool {
        let text: Vec<char> = text.chars().collect();
        matches_from(&self.0, &text)
    }
}

/// Backtracking match of `atoms` against all of `text`.
fn matches_from(atoms: &[Atom], text: &[char]) -> bool {
    match atoms.split_first() {
        None => text.is_empty(),
        Some((Atom::Char(expected), rest)) => {
            text.first() == Some(expected) && matches_from(rest, &text[1..])
        }
        Some((Atom::Any, rest)) => !text.is_empty() && matches_from(rest, &text[1..]),
        Some((Atom::Star(inner), rest)) => {
            if matches_from(rest, text) {
                return true;
            }
            let mut count = 0;
            while count < text.len() && inner.matches(text[count]) {
                count += 1;
                if matches_from(rest, &text[count..]) {
                    return true;
                }
            }
            false
        }
    }
}
