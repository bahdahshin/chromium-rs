// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of navigation_parser.{h,cc}.
//!
//! Parses the `<navigation-test>` features of `@container`-style navigation
//! queries: `preview`, `history: <type>`, `phase: <phase>`,
//! `at|from|to: <location>` and `between: <location> and <location>`. The
//! location forms are a dashed identifier, an unquoted `url()`, and a quoted
//! `url()` or `url-pattern()`.
//!
//! The condition grammar is the caller's ([`ConditionalGrammar`]). Its
//! `ConsumeFunction` is not ported: the C++ version returns nothing.

use crate::conditional::{ConditionalGrammar, ParseMode};
use crate::token::{is_dashed_ident, Token, TokenStream, TokenType};

/// The preposition of an `at`, `from` or `to` test.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NavigationPreposition {
    At,
    From,
    To,
}

/// The phase of a `phase:` test. `ready` is not supported yet, so it is
/// rejected.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NavigationPhase {
    Loading,
    Committed,
}

/// The type of a `history:` test.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NavigationTypeKeyword {
    Traverse,
    Back,
    Forward,
    Reload,
}

/// The kind of a navigation location.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NavigationLocationKind {
    /// A dashed identifier, `<location-name>`.
    LocationName,
    /// A `url()`, quoted or not.
    Url,
    /// A `url-pattern()`.
    UrlPattern,
}

/// A navigation location, `<navigation-location>`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NavigationLocation {
    pub kind: NavigationLocationKind,
    pub value: String,
}

/// One `<navigation-test>`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NavigationTest {
    /// `preview`. This is not in the spec yet.
    Preview,
    /// `history: <navigation-type-keyword>`.
    Type(NavigationTypeKeyword),
    /// `phase: <navigation-phase-keyword>`.
    Phase(NavigationPhase),
    /// `between: <location> and <location>`.
    LocationBetween(NavigationLocation, NavigationLocation),
    /// `at|from|to: <location>`.
    Location {
        location: NavigationLocation,
        preposition: NavigationPreposition,
    },
}

/// The runtime features that the navigation grammar depends on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct NavigationFlags {
    /// `TwoPhaseViewTransitionEnabled`. Enables `preview`.
    pub two_phase_view_transition: bool,
    /// `NavigationTypeAndPhaseEnabled`. Enables `history:` and `phase:`.
    pub navigation_type_and_phase: bool,
}

/// `NavigationParser::ParsePrepositionIdent`.
pub fn parse_preposition_ident(token: &Token) -> Option<NavigationPreposition> {
    if token.value.eq_ignore_ascii_case("at") {
        return Some(NavigationPreposition::At);
    }
    if token.value.eq_ignore_ascii_case("from") {
        return Some(NavigationPreposition::From);
    }
    if token.value.eq_ignore_ascii_case("to") {
        return Some(NavigationPreposition::To);
    }
    None
}

/// `NavigationParser::ParseNavigationTest`.
pub fn parse_navigation_test<S: TokenStream>(
    stream: &mut S,
    flags: NavigationFlags,
) -> Option<NavigationTest> {
    if stream.peek().kind != TokenType::Ident {
        return None;
    }
    let token = stream.consume_including_whitespace();
    if token.value.eq_ignore_ascii_case("preview") && flags.two_phase_view_transition {
        // The spec does not have this test yet, and it needs no colon.
        return Some(NavigationTest::Preview);
    }
    if stream.peek().kind != TokenType::Colon {
        return None;
    }
    stream.consume_including_whitespace();

    // <navigation-type-test> = history : <navigation-type-keyword>
    // <navigation-type-keyword> = traverse | back | forward | reload
    if token.value.eq_ignore_ascii_case("history") && flags.navigation_type_and_phase {
        if stream.peek().kind != TokenType::Ident {
            return None;
        }
        let type_token = stream.consume_including_whitespace();
        let keyword = if type_token.value.eq_ignore_ascii_case("traverse") {
            NavigationTypeKeyword::Traverse
        } else if type_token.value.eq_ignore_ascii_case("back") {
            NavigationTypeKeyword::Back
        } else if type_token.value.eq_ignore_ascii_case("forward") {
            NavigationTypeKeyword::Forward
        } else if type_token.value.eq_ignore_ascii_case("reload") {
            NavigationTypeKeyword::Reload
        } else {
            return None;
        };
        return Some(NavigationTest::Type(keyword));
    }

    // <navigation-phase-test> = phase : <navigation-phase-keyword>
    // <navigation-phase-keyword> = loading | ready | committed
    if token.value.eq_ignore_ascii_case("phase") && flags.navigation_type_and_phase {
        if stream.peek().kind != TokenType::Ident {
            return None;
        }
        let phase_token = stream.consume_including_whitespace();
        let phase = if phase_token.value.eq_ignore_ascii_case("loading") {
            NavigationPhase::Loading
        } else if phase_token.value.eq_ignore_ascii_case("ready") {
            // Not supported yet.
            return None;
        } else if phase_token.value.eq_ignore_ascii_case("committed") {
            NavigationPhase::Committed
        } else {
            return None;
        };
        return Some(NavigationTest::Phase(phase));
    }

    // <navigation-location-between-test> =
    //   between : <navigation-location> and <navigation-location>
    if token.value.eq_ignore_ascii_case("between") {
        let location1 = parse_location(stream)?;
        stream.consume_whitespace();
        if stream.peek().kind != TokenType::Ident {
            return None;
        }
        let and_token = stream.consume_including_whitespace();
        if and_token.kind != TokenType::Ident || !and_token.value.eq_ignore_ascii_case("and") {
            return None;
        }
        let location2 = parse_location(stream)?;
        if !stream.at_end() {
            return None;
        }
        return Some(NavigationTest::LocationBetween(location1, location2));
    }

    // <navigation-location-test> = <navigation-location-keyword> : <navigation-location>
    // <navigation-location-keyword> = at | from | to
    // <navigation-location> = <location-name> | <url-pattern()>
    // <location-name> = <dashed-ident>
    let preposition = parse_preposition_ident(&token)?;
    let location = parse_location(stream)?;
    if !stream.at_end() {
        return None;
    }
    Some(NavigationTest::Location {
        location,
        preposition,
    })
}

/// `NavigationParser::ParseLocation`.
pub fn parse_location<S: TokenStream>(stream: &mut S) -> Option<NavigationLocation> {
    if is_dashed_ident(&stream.peek()) {
        // <location-name>
        let name = stream.consume_including_whitespace().value;
        return Some(NavigationLocation {
            kind: NavigationLocationKind::LocationName,
            value: name,
        });
    }

    if stream.peek().kind == TokenType::Url {
        // An unquoted url().
        let token = stream.consume_including_whitespace();
        return Some(NavigationLocation {
            kind: NavigationLocationKind::Url,
            value: token.value,
        });
    }

    // url-pattern() or a quoted url().
    let peek = stream.peek();
    if peek.kind != TokenType::Function {
        return None;
    }
    let kind = if peek.value.eq_ignore_ascii_case("url-pattern") {
        NavigationLocationKind::UrlPattern
    } else if peek.value.eq_ignore_ascii_case("url") {
        NavigationLocationKind::Url
    } else {
        return None;
    };

    // The C++ BlockGuard leaves the block on every path, so the block is
    // exited before the result is checked.
    stream.enter_block();
    let value = consume_block_string(stream);
    stream.exit_block();
    let value = value?;

    // Consume any whitespace after the function.
    stream.consume_whitespace();
    Some(NavigationLocation { kind, value })
}

/// The string argument of a quoted `url()` or `url-pattern()`, read inside its
/// block. The string must be the only thing in the block.
fn consume_block_string<S: TokenStream>(stream: &mut S) -> Option<String> {
    stream.consume_whitespace();
    if stream.peek().kind != TokenType::String {
        return None;
    }
    let token = stream.consume_including_whitespace();
    if token.kind == TokenType::BadString || !stream.at_end() {
        return None;
    }
    Some(token.value)
}

/// `NavigationParser::ConsumeLeaf`: one `<navigation-test>`. The caller
/// restores the stream when this returns `None`.
pub fn consume_leaf<S: TokenStream>(
    stream: &mut S,
    flags: NavigationFlags,
) -> Option<NavigationTest> {
    parse_navigation_test(stream, flags)
}

/// `NavigationParser::ParseQuery`: a condition whose leaves are navigation
/// tests.
pub fn parse_query<S, G>(stream: &mut S, grammar: &mut G, flags: NavigationFlags) -> Option<G::Node>
where
    S: TokenStream,
    G: ConditionalGrammar<S, NavigationTest>,
{
    let mut leaf = |s: &mut S| consume_leaf(s, flags);
    grammar.consume_condition(stream, ParseMode::Normal, &mut leaf)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::token::test_stream::FakeStream;

    const ALL: NavigationFlags = NavigationFlags {
        two_phase_view_transition: true,
        navigation_type_and_phase: true,
    };

    fn test_of(text: &str) -> Option<NavigationTest> {
        let mut stream = FakeStream::new(text);
        parse_navigation_test(&mut stream, ALL)
    }

    fn location(kind: NavigationLocationKind, value: &str) -> NavigationLocation {
        NavigationLocation {
            kind,
            value: value.to_string(),
        }
    }

    #[test]
    fn preview_needs_its_flag_and_no_colon() {
        assert_eq!(test_of("preview"), Some(NavigationTest::Preview));
        let mut stream = FakeStream::new("preview");
        let off = NavigationFlags {
            two_phase_view_transition: false,
            ..ALL
        };
        assert_eq!(parse_navigation_test(&mut stream, off), None);
    }

    #[test]
    fn history_types() {
        assert_eq!(
            test_of("history: traverse"),
            Some(NavigationTest::Type(NavigationTypeKeyword::Traverse))
        );
        assert_eq!(
            test_of("history: BACK"),
            Some(NavigationTest::Type(NavigationTypeKeyword::Back))
        );
        assert_eq!(
            test_of("history: forward"),
            Some(NavigationTest::Type(NavigationTypeKeyword::Forward))
        );
        assert_eq!(
            test_of("history: reload"),
            Some(NavigationTest::Type(NavigationTypeKeyword::Reload))
        );
        assert_eq!(test_of("history: sideways"), None);
    }

    #[test]
    fn history_needs_its_flag() {
        let off = NavigationFlags {
            navigation_type_and_phase: false,
            ..ALL
        };
        let mut stream = FakeStream::new("history: back");
        assert_eq!(parse_navigation_test(&mut stream, off), None);
    }

    #[test]
    fn phase_keywords() {
        assert_eq!(
            test_of("phase: loading"),
            Some(NavigationTest::Phase(NavigationPhase::Loading))
        );
        assert_eq!(
            test_of("phase: committed"),
            Some(NavigationTest::Phase(NavigationPhase::Committed))
        );
        assert_eq!(test_of("phase: ready"), None);
    }

    #[test]
    fn dashed_ident_location() {
        assert_eq!(
            test_of("at: --page"),
            Some(NavigationTest::Location {
                location: location(NavigationLocationKind::LocationName, "--page"),
                preposition: NavigationPreposition::At,
            })
        );
    }

    #[test]
    fn plain_ident_is_not_a_location() {
        assert_eq!(test_of("from: page"), None);
    }

    #[test]
    fn unquoted_url_location() {
        assert_eq!(
            test_of("from: url(https://example.com/a)"),
            Some(NavigationTest::Location {
                location: location(NavigationLocationKind::Url, "https://example.com/a"),
                preposition: NavigationPreposition::From,
            })
        );
    }

    #[test]
    fn quoted_url_and_url_pattern() {
        assert_eq!(
            test_of("to: url(\"/a\")"),
            Some(NavigationTest::Location {
                location: location(NavigationLocationKind::Url, "/a"),
                preposition: NavigationPreposition::To,
            })
        );
        assert_eq!(
            test_of("to: url-pattern('/b/*')"),
            Some(NavigationTest::Location {
                location: location(NavigationLocationKind::UrlPattern, "/b/*"),
                preposition: NavigationPreposition::To,
            })
        );
    }

    #[test]
    fn url_pattern_needs_a_string_only() {
        assert_eq!(test_of("at: url-pattern(bare)"), None);
        assert_eq!(test_of("at: url-pattern('a' 'b')"), None);
    }

    #[test]
    fn unknown_function_is_not_a_location() {
        assert_eq!(test_of("at: calc('x')"), None);
    }

    #[test]
    fn between_two_locations() {
        assert_eq!(
            test_of("between: --a and --b"),
            Some(NavigationTest::LocationBetween(
                location(NavigationLocationKind::LocationName, "--a"),
                location(NavigationLocationKind::LocationName, "--b"),
            ))
        );
    }

    #[test]
    fn between_needs_and() {
        assert_eq!(test_of("between: --a or --b"), None);
    }

    #[test]
    fn trailing_tokens_are_rejected() {
        assert_eq!(test_of("at: --a extra"), None);
    }

    #[test]
    fn unknown_test_name_is_rejected() {
        assert_eq!(test_of("sideways: --a"), None);
    }

    #[test]
    fn preposition_ident() {
        let token = Token {
            value: "FROM".to_string(),
            ..Token::simple(TokenType::Ident, 0, 4)
        };
        assert_eq!(
            parse_preposition_ident(&token),
            Some(NavigationPreposition::From)
        );
        let token = Token {
            value: "into".to_string(),
            ..Token::simple(TokenType::Ident, 0, 4)
        };
        assert_eq!(parse_preposition_ident(&token), None);
    }

    /// Accepts a single navigation test, in a block.
    struct OneTest;

    impl ConditionalGrammar<FakeStream, NavigationTest> for OneTest {
        type Node = NavigationTest;

        fn consume_condition(
            &mut self,
            stream: &mut FakeStream,
            _mode: ParseMode,
            leaf: &mut dyn FnMut(&mut FakeStream) -> Option<NavigationTest>,
        ) -> Option<NavigationTest> {
            if stream.peek().kind != TokenType::LeftParenthesis {
                return None;
            }
            stream.enter_block();
            let node = leaf(stream);
            let at_end = stream.at_end();
            stream.exit_block();
            if at_end {
                node
            } else {
                None
            }
        }
    }

    #[test]
    fn query_uses_the_leaf() {
        let mut stream = FakeStream::new("(phase: committed)");
        let node = parse_query(&mut stream, &mut OneTest, ALL);
        assert_eq!(
            node,
            Some(NavigationTest::Phase(NavigationPhase::Committed))
        );
    }
}
