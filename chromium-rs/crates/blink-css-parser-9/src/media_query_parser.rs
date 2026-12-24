// Copyright 2014 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of media_query_parser.{h,cc}.
//!
//! Parses media query lists, media conditions and the `<mf-plain>`,
//! `<mf-boolean>`, `<mf-range>` and `<style-range>` features. The and/or/not
//! grammar comes from the caller ([`ConditionalGrammar`]). The feature value
//! grammar and the CSS variable tokens come from the caller
//! ([`MediaValueSource`]). Runtime features are passed in as
//! [`MediaFeatureFlags`], already evaluated for the execution context.
//!
//! `ParseCustomMediaDefinition` is not ported: it needs a token boundary at
//! the top-level semicolon, which the stream trait does not provide.

use crate::conditional::{ConditionalGrammar, ParseMode};
use crate::media_query::{
    Bounds, Comparison, MediaQuery, MediaQueryExp, MediaQuerySet, Operator, RestrictorType,
};
use crate::token::{
    consume_if_delimiter, consume_if_ident, is_valid_variable_name, Token, TokenStream, TokenType,
};

/// The runtime features that the media feature grammar depends on. The
/// values are evaluated for the execution context of the parse.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MediaFeatureFlags {
    /// `CSSScrolledContainerQueriesEnabled`.
    pub scrolled_container_queries: bool,
    /// `CSSCustomMediaEnabled`.
    pub custom_media: bool,
    /// `CSSVideoDynamicRangeMediaQueriesEnabled`.
    pub video_dynamic_range_media_queries: bool,
    /// `PrefersReducedDataEnabled`.
    pub prefers_reduced_data: bool,
    /// `PrefersBoldTextEnabled`.
    pub prefers_bold_text: bool,
    /// `ForcedColorsEnabled`.
    pub forced_colors: bool,
    /// `MediaQueryNavigationControlsEnabled`.
    pub navigation_controls: bool,
    /// `OriginTrialsSampleAPIEnabled` for the context.
    pub origin_trials_sample_api: bool,
    /// `ViewportSegmentsEnabled` for the context.
    pub viewport_segments: bool,
    /// `DevicePostureEnabled` for the context.
    pub device_posture: bool,
    /// `InvertedColorsEnabled`.
    pub inverted_colors: bool,
    /// `DesktopPWAsAdditionalWindowingControlsEnabled`.
    pub desktop_pwas_additional_windowing_controls: bool,
    /// `CSSContainerStyleQueriesRangeEnabled`.
    pub container_style_queries_range: bool,
}

/// The source of feature values. This is the part of `media_query_exp.cc` and
/// `css_variable_parser.cc` that is not in this slice.
pub trait MediaValueSource<S: TokenStream> {
    /// A parsed feature value.
    type Value: Clone;

    /// `MediaQueryExp::Create(name, stream, ...)` for `<mf-plain>`. Returns
    /// `None` if the expression is not valid.
    fn consume_plain_exp(
        &mut self,
        name: &str,
        stream: &mut S,
        element_dependent: bool,
    ) -> Option<MediaQueryExp<Self::Value>>;

    /// `MediaQueryExpValue::Consume`. Returns `None` if no value is valid.
    fn consume_value(
        &mut self,
        name: &str,
        stream: &mut S,
        element_dependent: bool,
    ) -> Option<Self::Value>;

    /// `CSSVariableParser::ParseDeclarationValue` on the given text, used for
    /// the unparsed sides of a style range.
    fn parse_unparsed(&mut self, text: &str) -> Option<Self::Value>;

    /// Records a use of the range syntax, `UseCounter::Count`.
    fn count_range_syntax(&mut self);
}

/// `MediaQueryParser::FeatureSet`: the features that a grammar accepts.
pub trait FeatureSet {
    /// True if the feature name is allowed.
    fn is_allowed(&self, feature: &str) -> bool;
    /// True if the feature may be used without a value.
    fn is_allowed_without_value(&self, feature: &str) -> bool;
    /// True if the feature may be used with a value.
    fn is_allowed_with_value(&self, feature: &str) -> bool;
    /// True if the feature name is case-sensitive.
    fn is_case_sensitive(&self, feature: &str) -> bool;
    /// True if the feature is a range-type feature, which can use range
    /// syntax.
    fn is_range_type_feature(&self, feature: &str) -> bool;
    /// True if the features support style range syntax.
    fn supports_style_range(&self) -> bool;
    /// True if the features are evaluated on an element.
    fn supports_element_dependent(&self) -> bool;
}

/// `MediaQueryParser::MediaQueryFeatureSet`, the media feature names.
pub struct MediaQueryFeatureSet<'f> {
    flags: &'f MediaFeatureFlags,
}

impl<'f> MediaQueryFeatureSet<'f> {
    pub fn new(flags: &'f MediaFeatureFlags) -> Self {
        MediaQueryFeatureSet { flags }
    }
}

impl FeatureSet for MediaQueryFeatureSet<'_> {
    fn is_allowed(&self, feature: &str) -> bool {
        if matches!(
            feature,
            "inline-size"
                | "min-inline-size"
                | "max-inline-size"
                | "block-size"
                | "min-block-size"
                | "max-block-size"
                | "stuck"
                | "snapped"
                | "scrollable"
        ) {
            return false;
        }
        if feature == "scrolled" && self.flags.scrolled_container_queries {
            return false;
        }
        if is_valid_variable_name(feature) && !self.flags.custom_media {
            return false;
        }
        true
    }

    fn is_allowed_without_value(&self, feature: &str) -> bool {
        // Media features that are prefixed by min- or max- cannot be used
        // without a value.
        let flags = self.flags;
        matches!(
            feature,
            "monochrome"
                | "color"
                | "color-index"
                | "grid"
                | "height"
                | "width"
                | "device-height"
                | "device-width"
                | "orientation"
                | "aspect-ratio"
                | "device-aspect-ratio"
                | "hover"
                | "any-hover"
                | "-webkit-transform-3d"
                | "pointer"
                | "any-pointer"
                | "-webkit-device-pixel-ratio"
                | "resolution"
                | "display-mode"
                | "scan"
                | "color-gamut"
                | "dynamic-range"
                | "prefers-color-scheme"
                | "prefers-contrast"
                | "prefers-reduced-motion"
                | "overflow-inline"
                | "overflow-block"
                | "update"
                | "prefers-reduced-transparency"
                | "scripting"
        ) || (feature == "video-dynamic-range" && flags.video_dynamic_range_media_queries)
            || (feature == "prefers-reduced-data" && flags.prefers_reduced_data)
            || (feature == "prefers-bold-text" && flags.prefers_bold_text)
            || (feature == "forced-colors" && flags.forced_colors)
            || (feature == "navigation-controls" && flags.navigation_controls)
            || (feature == "origin-trial-test" && flags.origin_trials_sample_api)
            || (feature == "horizontal-viewport-segments" && flags.viewport_segments)
            || (feature == "vertical-viewport-segments" && flags.viewport_segments)
            || (feature == "device-posture" && flags.device_posture)
            || (feature == "inverted-colors" && flags.inverted_colors)
            || is_valid_variable_name(feature)
            || (flags.desktop_pwas_additional_windowing_controls
                && (feature == "display-state" || feature == "resizable"))
    }

    fn is_allowed_with_value(&self, feature: &str) -> bool {
        !self.flags.custom_media || !is_valid_variable_name(feature)
    }

    fn is_case_sensitive(&self, _feature: &str) -> bool {
        false
    }

    fn is_range_type_feature(&self, feature: &str) -> bool {
        matches!(
            feature,
            "height"
                | "width"
                | "device-height"
                | "device-width"
                | "aspect-ratio"
                | "device-aspect-ratio"
                | "resolution"
                | "color"
                | "color-index"
                | "monochrome"
                | "-webkit-device-pixel-ratio"
                | "horizontal-viewport-segments"
                | "vertical-viewport-segments"
        )
    }

    fn supports_style_range(&self) -> bool {
        false
    }

    fn supports_element_dependent(&self) -> bool {
        false
    }
}

/// `IsRestrictorOrLogicalOperator`.
fn is_restrictor_or_logical_operator(token: &Token) -> bool {
    ["not", "and", "or", "only", "layer"]
        .iter()
        .any(|keyword| token.value.eq_ignore_ascii_case(keyword))
}

/// `ConsumeUntilCommaInclusive`: skips to the next comma and consumes it.
fn consume_until_comma_inclusive<S: TokenStream>(stream: &mut S) -> bool {
    stream.skip_until_peeked_type(&[TokenType::Comma]);
    if stream.peek().kind == TokenType::Comma {
        stream.consume_including_whitespace();
        true
    } else {
        false
    }
}

fn is_comparison_delimiter(c: char) -> bool {
    matches!(c, '<' | '>' | '=')
}

/// `SkipUntilComparisonOrColon`.
fn skip_until_comparison_or_colon<S: TokenStream>(stream: &mut S) {
    while !stream.at_end() {
        stream.skip_until_peeked_type(&[TokenType::Delimiter, TokenType::Colon]);
        if stream.at_end() {
            return;
        }
        let token = stream.peek();
        if token.kind == TokenType::Delimiter {
            if is_comparison_delimiter(token.delimiter) {
                return;
            }
            stream.consume();
        } else {
            // A colon. The C++ code asserts this, and then returns.
            return;
        }
    }
}

fn is_lt_le(op: Operator) -> bool {
    matches!(op, Operator::Lt | Operator::Le)
}

fn is_gt_ge(op: Operator) -> bool {
    matches!(op, Operator::Gt | Operator::Ge)
}

/// `ConsumeComparison`: `=`, `<`, `<=`, `>` or `>=`.
fn consume_comparison<S: TokenStream>(stream: &mut S) -> Operator {
    let first = stream.peek();
    if first.kind != TokenType::Delimiter || !is_comparison_delimiter(first.delimiter) {
        return Operator::Absent;
    }
    match first.delimiter {
        '=' => {
            stream.consume_including_whitespace();
            Operator::Eq
        }
        '<' => {
            stream.consume();
            if consume_if_delimiter(stream, '=') {
                Operator::Le
            } else {
                stream.consume_whitespace();
                Operator::Lt
            }
        }
        _ => {
            stream.consume();
            if consume_if_delimiter(stream, '=') {
                Operator::Ge
            } else {
                stream.consume_whitespace();
                Operator::Gt
            }
        }
    }
}

/// `ConsumeRestrictor`: `not` or `only`.
fn consume_restrictor<S: TokenStream>(stream: &mut S) -> RestrictorType {
    if consume_if_ident(stream, "not") {
        return RestrictorType::Not;
    }
    if consume_if_ident(stream, "only") {
        return RestrictorType::Only;
    }
    RestrictorType::Absent
}

/// `ConsumeType`: a media type. Restrictors and logical operators are not
/// types.
fn consume_type<S: TokenStream>(stream: &mut S) -> Option<String> {
    let peek = stream.peek();
    if peek.kind != TokenType::Ident {
        return None;
    }
    if is_restrictor_or_logical_operator(&peek) {
        return None;
    }
    Some(stream.consume_including_whitespace().value)
}

/// The media query parser. It holds the feature flags, and the value source
/// that the caller supplies.
pub struct MediaQueryParser<'a, Src> {
    flags: &'a MediaFeatureFlags,
    values: &'a mut Src,
}

impl<'a, Src> MediaQueryParser<'a, Src> {
    pub fn new(flags: &'a MediaFeatureFlags, values: &'a mut Src) -> Self {
        MediaQueryParser { flags, values }
    }

    /// `MediaQueryParser::ParseMediaQuerySet`: a comma-separated list of
    /// queries.
    pub fn parse_media_query_set<S, G>(
        &mut self,
        stream: &mut S,
        grammar: &mut G,
    ) -> MediaQuerySet<G::Node>
    where
        S: TokenStream,
        Src: MediaValueSource<S>,
        G: ConditionalGrammar<S, MediaQueryExp<Src::Value>>,
    {
        self.parse_impl(stream, grammar, false)
    }

    /// `MediaQueryParser::ParseMediaCondition`: one media condition, with no
    /// media type.
    pub fn parse_media_condition<S, G>(
        &mut self,
        stream: &mut S,
        grammar: &mut G,
    ) -> MediaQuerySet<G::Node>
    where
        S: TokenStream,
        Src: MediaValueSource<S>,
        G: ConditionalGrammar<S, MediaQueryExp<Src::Value>>,
    {
        self.parse_impl(stream, grammar, true)
    }

    /// `ParseImpl`. The empty input gives an empty set, not "not all".
    fn parse_impl<S, G>(
        &mut self,
        stream: &mut S,
        grammar: &mut G,
        condition_only: bool,
    ) -> MediaQuerySet<G::Node>
    where
        S: TokenStream,
        Src: MediaValueSource<S>,
        G: ConditionalGrammar<S, MediaQueryExp<Src::Value>>,
    {
        stream.consume_whitespace();
        if stream.at_end() {
            return MediaQuerySet {
                queries: Vec::new(),
            };
        }

        if condition_only {
            return self.consume_single_condition(stream, grammar);
        }

        let mut queries = Vec::new();
        loop {
            let query = self.consume_query(stream, grammar);
            let ok = query.is_some() && (stream.at_end() || stream.peek().kind == TokenType::Comma);
            queries.push(match query {
                Some(query) if ok => query,
                _ => MediaQuery::create_not_all(),
            });
            if stream.at_end() || !consume_until_comma_inclusive(stream) {
                break;
            }
        }
        MediaQuerySet { queries }
    }

    /// `ConsumeSingleCondition`, for `ParseMediaCondition`.
    fn consume_single_condition<S, G>(
        &mut self,
        stream: &mut S,
        grammar: &mut G,
    ) -> MediaQuerySet<G::Node>
    where
        S: TokenStream,
        Src: MediaValueSource<S>,
        G: ConditionalGrammar<S, MediaQueryExp<Src::Value>>,
    {
        let mut leaf = |s: &mut S| self.consume_leaf(s);
        let node = grammar.consume_condition(stream, ParseMode::Normal, &mut leaf);
        let query = match node {
            None => MediaQuery::create_not_all(),
            Some(node) => MediaQuery {
                restrictor: RestrictorType::Absent,
                media_type: "all".to_string(),
                condition: Some(node),
            },
        };
        MediaQuerySet {
            queries: vec![query],
        }
    }

    /// `ConsumeQuery`: `[ not | only ]? <media-type> [ and <media-condition-without-or> ]?`
    /// or else a plain `<media-condition>`.
    fn consume_query<S, G>(
        &mut self,
        stream: &mut S,
        grammar: &mut G,
    ) -> Option<MediaQuery<G::Node>>
    where
        S: TokenStream,
        Src: MediaValueSource<S>,
        G: ConditionalGrammar<S, MediaQueryExp<Src::Value>>,
    {
        let savepoint = stream.save();

        let restrictor = consume_restrictor(stream);
        if let Some(media_type) = consume_type(stream) {
            if !consume_if_ident(stream, "and") {
                return Some(MediaQuery {
                    restrictor,
                    media_type,
                    condition: None,
                });
            }
            let mut leaf = |s: &mut S| self.consume_leaf(s);
            return grammar
                .consume_condition(stream, ParseMode::WithoutOr, &mut leaf)
                .map(|node| MediaQuery {
                    restrictor,
                    media_type,
                    condition: Some(node),
                });
        }
        stream.restore(savepoint);

        // Otherwise, a <media-condition>.
        let mut leaf = |s: &mut S| self.consume_leaf(s);
        grammar
            .consume_condition(stream, ParseMode::Normal, &mut leaf)
            .map(|node| MediaQuery {
                restrictor: RestrictorType::Absent,
                media_type: "all".to_string(),
                condition: Some(node),
            })
    }

    /// `ConsumeLeaf`: a single media feature, such as `(width: 100px)`.
    fn consume_leaf<S>(&mut self, stream: &mut S) -> Option<MediaQueryExp<Src::Value>>
    where
        S: TokenStream,
        Src: MediaValueSource<S>,
    {
        stream.consume_whitespace();
        let flags = self.flags;
        let feature_set = MediaQueryFeatureSet::new(flags);
        let feature = self.consume_feature(stream, &feature_set)?;
        stream.consume_whitespace();
        Some(feature)
    }

    /// `ConsumeAllowedName`: an `<mf-name>` that the feature set allows.
    /// The name is consumed only if it is allowed.
    fn consume_allowed_name<S: TokenStream, F: FeatureSet>(
        stream: &mut S,
        feature_set: &F,
    ) -> Option<String> {
        let peek = stream.peek();
        if peek.kind != TokenType::Ident {
            return None;
        }
        let mut name = peek.value;
        if !feature_set.is_case_sensitive(&name) {
            name = name.to_ascii_lowercase();
        }
        if !feature_set.is_allowed(&name) {
            return None;
        }
        stream.consume_including_whitespace();
        Some(name)
    }

    /// `ConsumeRangeContextFeatureName`: like `ConsumeAllowedName`, but the
    /// name must also be a range-type feature. A name that is consumed but is
    /// not a range-type feature is still consumed, as in the C++ code.
    fn consume_range_context_feature_name<S: TokenStream, F: FeatureSet>(
        stream: &mut S,
        feature_set: &F,
    ) -> Option<String> {
        let name = Self::consume_allowed_name(stream, feature_set)?;
        if feature_set.is_range_type_feature(&name) {
            Some(name)
        } else {
            None
        }
    }

    /// `ConsumeUnparsed`: the text up to the next comparison delimiter,
    /// parsed as a declaration value. Only used for `<style-range>`.
    fn consume_unparsed<S>(&mut self, stream: &mut S) -> Option<Src::Value>
    where
        S: TokenStream,
        Src: MediaValueSource<S>,
    {
        let start = stream.offset();
        while !stream.at_end() {
            stream.skip_until_peeked_type(&[TokenType::Delimiter]);
            if stream.at_end() {
                break;
            }
            if is_comparison_delimiter(stream.peek().delimiter) {
                break;
            }
            if !stream.at_end() {
                stream.consume();
            }
        }
        let end = stream.offset();
        let text = stream.string_range(start, end.saturating_sub(start));
        if text.is_empty() {
            return None;
        }
        self.values.parse_unparsed(&text)
    }

    /// `ConsumeStyleFeatureRange`:
    /// `<unparsed> <mf-comparison> <unparsed>`, or a two-comparison range
    /// `<unparsed> <mf-lt> <unparsed> <mf-lt> <unparsed>` (and the `gt`
    /// version). The stream is restored on failure.
    fn consume_style_feature_range<S>(
        &mut self,
        stream: &mut S,
    ) -> Option<MediaQueryExp<Src::Value>>
    where
        S: TokenStream,
        Src: MediaValueSource<S>,
    {
        let start = stream.save();

        let Some(value1) = self.consume_unparsed(stream) else {
            stream.restore(start);
            return None;
        };
        if stream.at_end() {
            stream.restore(start);
            return None;
        }

        let op1 = consume_comparison(stream);
        if op1 == Operator::Absent {
            stream.restore(start);
            return None;
        }

        let Some(value2) = self.consume_unparsed(stream) else {
            stream.restore(start);
            return None;
        };

        if stream.at_end() {
            return Some(MediaQueryExp::Reference {
                value: value2,
                bounds: Bounds {
                    left: Comparison::new(value1, op1),
                    right: Comparison::default(),
                },
            });
        }

        let op2 = consume_comparison(stream);
        if op2 == Operator::Absent || (op2.cpp_rank() - op1.cpp_rank()).abs() > 1 {
            stream.restore(start);
            return None;
        }

        let Some(value3) = self.consume_unparsed(stream) else {
            stream.restore(start);
            return None;
        };
        if !stream.at_end() {
            stream.restore(start);
            return None;
        }

        Some(MediaQueryExp::Reference {
            value: value2,
            bounds: Bounds {
                left: Comparison::new(value1, op1),
                right: Comparison::new(value3, op2),
            },
        })
    }

    /// `ConsumeFeature`: one `<media-feature>`. The C++ code tries each grammar
    /// in turn, and restores the stream between attempts.
    fn consume_feature<S, F>(
        &mut self,
        stream: &mut S,
        feature_set: &F,
    ) -> Option<MediaQueryExp<Src::Value>>
    where
        S: TokenStream,
        Src: MediaValueSource<S>,
        F: FeatureSet,
    {
        let flags = self.flags;
        let start = stream.save();

        {
            let feature_name = Self::consume_allowed_name(stream, feature_set);

            // <mf-boolean> = <mf-name>
            if let Some(name) = &feature_name {
                if stream.at_end() && feature_set.is_allowed_without_value(name) {
                    if flags.custom_media
                        && is_valid_variable_name(name)
                        && !feature_set.is_allowed_with_value(name)
                    {
                        // A custom media query used as a boolean.
                        return Some(MediaQueryExp::Feature {
                            name: name.clone(),
                            bounds: None,
                        });
                    }
                    return Some(MediaQueryExp::Feature {
                        name: name.clone(),
                        bounds: Some(Bounds::default()),
                    });
                }
            }

            // <mf-plain> = <mf-name> : <mf-value>
            if let Some(name) = &feature_name {
                if stream.peek().kind == TokenType::Colon && feature_set.is_allowed_with_value(name)
                {
                    stream.consume_including_whitespace();

                    // An empty <mf-value> is legal, so the stream is not
                    // checked for the end here.
                    let element_dependent = feature_set.supports_element_dependent();
                    if let Some(exp) =
                        self.values
                            .consume_plain_exp(name, stream, element_dependent)
                    {
                        if stream.at_end() {
                            return Some(exp);
                        }
                    }
                }
            }

            stream.restore(start);
        }

        if feature_set.supports_style_range() && flags.container_style_queries_range {
            // A feature set supports either regular ranges or style ranges.
            return self.consume_style_feature_range(stream);
        }

        // Otherwise <mf-range>:
        //
        // <mf-range> = <mf-name> <mf-comparison> <mf-value>
        //            | <mf-value> <mf-comparison> <mf-name>
        //            | <mf-value> <mf-lt> <mf-name> <mf-lt> <mf-value>
        //            | <mf-value> <mf-gt> <mf-name> <mf-gt> <mf-value>
        {
            // Try <mf-name> <mf-comparison> <mf-value>, as in "width <= 10px".
            let feature_name = Self::consume_range_context_feature_name(stream, feature_set);
            if let Some(name) = feature_name {
                if !stream.at_end() {
                    let op = consume_comparison(stream);
                    if op != Operator::Absent {
                        let element_dependent = feature_set.supports_element_dependent();
                        if let Some(value) =
                            self.values.consume_value(&name, stream, element_dependent)
                        {
                            if stream.at_end() {
                                self.values.count_range_syntax();
                                return Some(MediaQueryExp::Feature {
                                    name,
                                    bounds: Some(Bounds {
                                        left: Comparison::default(),
                                        right: Comparison::new(value, op),
                                    }),
                                });
                            }
                        }
                    }
                }
            }
            stream.restore(start);
        }

        // One of these must match:
        //
        // <mf-value> <mf-comparison> <mf-name>   (for example, "10px = width")
        // <mf-value> <mf-lt> <mf-name> <mf-lt> <mf-value>
        // <mf-value> <mf-gt> <mf-name> <mf-gt> <mf-value>
        //
        // The first <mf-value> cannot be parsed yet. The code skips it, reads
        // <mf-name>, and then goes back to the first <mf-value>.
        skip_until_comparison_or_colon(stream);
        if stream.at_end() {
            return None;
        }
        let offset_after_value1 = stream.look_ahead_offset();

        let op1 = consume_comparison(stream);
        if op1 == Operator::Absent {
            return None;
        }

        let name = Self::consume_range_context_feature_name(stream, feature_set)?;

        stream.consume_whitespace();
        let after_feature_name = stream.save();

        stream.restore(start);
        let element_dependent = feature_set.supports_element_dependent();
        let value1 = self
            .values
            .consume_value(&name, stream, element_dependent)?;

        if stream.look_ahead_offset() != offset_after_value1 {
            // Junk between <value1> and <op1>.
            return None;
        }

        // Skip over the comparison and the name again.
        stream.restore(after_feature_name);

        if stream.at_end() {
            // <mf-value> <mf-comparison> <mf-name>
            self.values.count_range_syntax();
            return Some(MediaQueryExp::Feature {
                name,
                bounds: Some(Bounds {
                    left: Comparison::new(value1, op1),
                    right: Comparison::default(),
                }),
            });
        }

        // The last <mf-value>.
        let op2 = consume_comparison(stream);
        if op2 == Operator::Absent {
            return None;
        }

        // The grammar does not allow mixing <= and >=.
        let both_lt_le = is_lt_le(op1) && is_lt_le(op2);
        let both_gt_ge = is_gt_ge(op1) && is_gt_ge(op2);
        if !(both_lt_le || both_gt_ge) {
            return None;
        }

        let value2 = self
            .values
            .consume_value(&name, stream, element_dependent)?;

        self.values.count_range_syntax();
        Some(MediaQueryExp::Feature {
            name,
            bounds: Some(Bounds {
                left: Comparison::new(value1, op1),
                right: Comparison::new(value2, op2),
            }),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::token::test_stream::FakeStream;

    /// The value of a feature in these tests: the text of the value tokens,
    /// or the text of an unparsed value.
    #[derive(Clone, Debug, PartialEq)]
    struct Val(String);

    /// Accepts any single token as a value. `count` records range uses.
    #[derive(Default)]
    struct FakeValues {
        count: u32,
    }

    impl MediaValueSource<FakeStream> for FakeValues {
        type Value = Val;

        fn consume_plain_exp(
            &mut self,
            name: &str,
            stream: &mut FakeStream,
            _element_dependent: bool,
        ) -> Option<MediaQueryExp<Val>> {
            let value = self.consume_value(name, stream, false)?;
            Some(MediaQueryExp::Feature {
                name: name.to_string(),
                bounds: Some(Bounds {
                    left: Comparison::default(),
                    right: Comparison::new(value, Operator::Absent),
                }),
            })
        }

        fn consume_value(
            &mut self,
            _name: &str,
            stream: &mut FakeStream,
            _element_dependent: bool,
        ) -> Option<Val> {
            if stream.at_end() {
                return None;
            }
            // MediaQueryExpValue::Consume takes trailing whitespace, which
            // the junk check in ConsumeFeature relies on.
            let token = stream.consume_including_whitespace();
            let text = if token.kind == TokenType::Dimension {
                format!("{}{}", token.number, token.unit)
            } else {
                token.value
            };
            Some(Val(text))
        }

        fn parse_unparsed(&mut self, text: &str) -> Option<Val> {
            Some(Val(text.trim().to_string()))
        }

        fn count_range_syntax(&mut self) {
            self.count += 1;
        }
    }

    /// A grammar for the tests: a single parenthesized feature, or a feature
    /// without parentheses. It does not handle and, or and not.
    struct FakeGrammar;

    impl ConditionalGrammar<FakeStream, MediaQueryExp<Val>> for FakeGrammar {
        type Node = MediaQueryExp<Val>;

        fn consume_condition(
            &mut self,
            stream: &mut FakeStream,
            _mode: ParseMode,
            leaf: &mut dyn FnMut(&mut FakeStream) -> Option<MediaQueryExp<Val>>,
        ) -> Option<MediaQueryExp<Val>> {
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

    fn flags() -> MediaFeatureFlags {
        MediaFeatureFlags {
            custom_media: true,
            container_style_queries_range: true,
            ..Default::default()
        }
    }

    fn feature(
        name: &str,
        left: Option<(&str, Operator)>,
        right: Option<(&str, Operator)>,
    ) -> MediaQueryExp<Val> {
        let side = |s: Option<(&str, Operator)>| match s {
            Some((v, op)) => Comparison::new(Val(v.to_string()), op),
            None => Comparison::default(),
        };
        MediaQueryExp::Feature {
            name: name.to_string(),
            bounds: Some(Bounds {
                left: side(left),
                right: side(right),
            }),
        }
    }

    fn parse_set(
        text: &str,
        flags: &MediaFeatureFlags,
    ) -> (MediaQuerySet<MediaQueryExp<Val>>, u32) {
        let mut stream = FakeStream::new(text);
        let mut values = FakeValues::default();
        let mut grammar = FakeGrammar;
        let set = MediaQueryParser::new(flags, &mut values)
            .parse_media_query_set(&mut stream, &mut grammar);
        (set, values.count)
    }

    #[test]
    fn empty_input_gives_an_empty_set() {
        let (set, _) = parse_set("", &flags());
        assert!(set.queries.is_empty());
    }

    #[test]
    fn media_type_alone() {
        let (set, _) = parse_set("screen", &flags());
        assert_eq!(
            set.queries,
            vec![MediaQuery {
                restrictor: RestrictorType::Absent,
                media_type: "screen".to_string(),
                condition: None,
            }]
        );
    }

    #[test]
    fn restrictor_and_type() {
        let (set, _) = parse_set("only print", &flags());
        assert_eq!(set.queries[0].restrictor, RestrictorType::Only);
        assert_eq!(set.queries[0].media_type, "print");
        let (set, _) = parse_set("not print", &flags());
        assert_eq!(set.queries[0].restrictor, RestrictorType::Not);
    }

    #[test]
    fn type_then_and_condition() {
        let (set, _) = parse_set("screen and (width: 100px)", &flags());
        assert_eq!(set.queries.len(), 1);
        assert_eq!(set.queries[0].media_type, "screen");
        assert_eq!(
            set.queries[0].condition,
            Some(feature("width", None, Some(("100px", Operator::Absent))))
        );
    }

    #[test]
    fn type_is_not_a_restrictor_keyword() {
        // "and" is a logical operator, so it cannot be a media type.
        let (set, _) = parse_set("and", &flags());
        assert_eq!(set.queries, vec![MediaQuery::create_not_all()]);
    }

    #[test]
    fn comma_separated_queries_with_failures() {
        let (set, _) = parse_set("screen, bogus (", &flags());
        assert_eq!(set.queries.len(), 2);
        assert_eq!(set.queries[0].media_type, "screen");
        assert_eq!(set.queries[1], MediaQuery::create_not_all());
    }

    #[test]
    fn boolean_feature_without_value() {
        let (set, _) = parse_set("(color)", &flags());
        assert_eq!(
            set.queries[0].condition,
            Some(MediaQueryExp::Feature {
                name: "color".to_string(),
                bounds: Some(Bounds::default()),
            })
        );
    }

    #[test]
    fn feature_names_are_lowercased() {
        let (set, _) = parse_set("(COLOR)", &flags());
        assert_eq!(
            set.queries[0].condition,
            Some(MediaQueryExp::Feature {
                name: "color".to_string(),
                bounds: Some(Bounds::default()),
            })
        );
    }

    #[test]
    fn disallowed_feature_is_not_all() {
        // "inline-size" is not allowed in media queries.
        let (set, _) = parse_set("(inline-size)", &flags());
        assert_eq!(set.queries, vec![MediaQuery::create_not_all()]);
    }

    #[test]
    fn plain_feature_with_value() {
        let (set, _) = parse_set("(height: 600px)", &flags());
        assert_eq!(
            set.queries[0].condition,
            Some(feature("height", None, Some(("600px", Operator::Absent))))
        );
    }

    #[test]
    fn range_with_name_on_the_left() {
        let (set, count) = parse_set("(width >= 600px)", &flags());
        assert_eq!(
            set.queries[0].condition,
            Some(feature("width", None, Some(("600px", Operator::Ge))))
        );
        assert_eq!(count, 1);
    }

    #[test]
    fn range_with_value_on_the_left() {
        let (set, count) = parse_set("(600px <= width)", &flags());
        assert_eq!(
            set.queries[0].condition,
            Some(feature("width", Some(("600px", Operator::Le)), None))
        );
        assert_eq!(count, 1);
    }

    #[test]
    fn double_range() {
        let (set, count) = parse_set("(400px < width < 600px)", &flags());
        assert_eq!(
            set.queries[0].condition,
            Some(feature(
                "width",
                Some(("400px", Operator::Lt)),
                Some(("600px", Operator::Lt))
            ))
        );
        assert_eq!(count, 1);
    }

    #[test]
    fn double_range_mixing_lt_and_gt_is_rejected() {
        let (set, _) = parse_set("(400px < width > 600px)", &flags());
        assert_eq!(set.queries, vec![MediaQuery::create_not_all()]);
    }

    #[test]
    fn custom_media_name_as_boolean() {
        let (set, _) = parse_set("(--narrow)", &flags());
        assert_eq!(
            set.queries[0].condition,
            Some(MediaQueryExp::Feature {
                name: "--narrow".to_string(),
                bounds: None,
            })
        );
    }

    #[test]
    fn custom_media_names_need_the_flag() {
        let off = MediaFeatureFlags {
            custom_media: false,
            ..flags()
        };
        let (set, _) = parse_set("(--narrow)", &off);
        assert_eq!(set.queries, vec![MediaQuery::create_not_all()]);
    }

    /// A feature set for container-style queries. It allows any name and
    /// supports style ranges. Media queries never do.
    struct StyleSet;

    impl FeatureSet for StyleSet {
        fn is_allowed(&self, _feature: &str) -> bool {
            true
        }
        fn is_allowed_without_value(&self, _feature: &str) -> bool {
            false
        }
        fn is_allowed_with_value(&self, _feature: &str) -> bool {
            true
        }
        fn is_case_sensitive(&self, _feature: &str) -> bool {
            false
        }
        fn is_range_type_feature(&self, _feature: &str) -> bool {
            true
        }
        fn supports_style_range(&self) -> bool {
            true
        }
        fn supports_element_dependent(&self) -> bool {
            false
        }
    }

    /// Parses one feature with the style feature set. Also returns whether the
    /// whole input was consumed.
    fn style_feature(text: &str, flags: &MediaFeatureFlags) -> (Option<MediaQueryExp<Val>>, bool) {
        let mut stream = FakeStream::new(text);
        let mut values = FakeValues::default();
        let mut parser = MediaQueryParser::new(flags, &mut values);
        let result = parser.consume_feature(&mut stream, &StyleSet);
        let at_end = stream.at_end();
        (result, at_end)
    }

    #[test]
    fn style_range_with_two_comparisons() {
        let (exp, at_end) = style_feature("10px < 20px < 30px", &flags());
        assert_eq!(
            exp,
            Some(MediaQueryExp::Reference {
                value: Val("20px".to_string()),
                bounds: Bounds {
                    left: Comparison::new(Val("10px".to_string()), Operator::Lt),
                    right: Comparison::new(Val("30px".to_string()), Operator::Lt),
                },
            })
        );
        assert!(at_end, "the whole feature is consumed");
    }

    #[test]
    fn style_range_with_one_comparison() {
        let (exp, _) = style_feature("10px = 20px", &flags());
        // The value is the one in the middle, and the second side is empty.
        assert_eq!(
            exp,
            Some(MediaQueryExp::Reference {
                value: Val("20px".to_string()),
                bounds: Bounds {
                    left: Comparison::new(Val("10px".to_string()), Operator::Eq),
                    right: Comparison::default(),
                },
            })
        );
    }

    #[test]
    fn style_range_accepts_eq_then_lt_as_the_cpp_does() {
        // The C++ check is |op2 - op1| <= 1 on the enum values. Eq (1) and Lt
        // (2) differ by 1, so "=" followed by "<" is accepted. A grammar that
        // allowed only "<" and "<=" pairs would reject it. This test keeps the
        // C++ behaviour.
        let (exp, _) = style_feature("10px = 20px < 30px", &flags());
        assert!(matches!(exp, Some(MediaQueryExp::Reference { .. })));
    }

    #[test]
    fn style_range_needs_its_flag_for_the_media_set() {
        // Media feature sets never support style ranges, so with the media set
        // "10px < 20px" is not a feature.
        let mut stream = FakeStream::new("10px < 20px");
        let mut values = FakeValues::default();
        let f = flags();
        let mut parser = MediaQueryParser::new(&f, &mut values);
        let result = parser.consume_feature(&mut stream, &MediaQueryFeatureSet::new(&f));
        assert_eq!(result, None);
    }

    #[test]
    fn condition_only_parse_is_a_single_query() {
        let mut stream = FakeStream::new("(width: 1px)");
        let mut values = FakeValues::default();
        let mut grammar = FakeGrammar;
        let f = flags();
        let set =
            MediaQueryParser::new(&f, &mut values).parse_media_condition(&mut stream, &mut grammar);
        assert_eq!(set.queries.len(), 1);
        assert_eq!(set.queries[0].restrictor, RestrictorType::Absent);
        assert_eq!(set.queries[0].media_type, "all");
    }

    #[test]
    fn comparison_rank_follows_the_cpp_enum() {
        assert_eq!(Operator::Absent.cpp_rank(), 0);
        assert_eq!(Operator::Eq.cpp_rank(), 1);
        assert_eq!(Operator::Lt.cpp_rank(), 2);
        assert_eq!(Operator::Le.cpp_rank(), 3);
        assert_eq!(Operator::Gt.cpp_rank(), 4);
        assert_eq!(Operator::Ge.cpp_rank(), 5);
    }

    #[test]
    fn feature_set_lists() {
        let f = MediaFeatureFlags {
            origin_trials_sample_api: true,
            ..Default::default()
        };
        let set = MediaQueryFeatureSet::new(&f);
        assert!(set.is_allowed("width"));
        assert!(!set.is_allowed("stuck"));
        assert!(!set.is_allowed("--x"));
        assert!(set.is_allowed_without_value("color"));
        assert!(set.is_allowed_without_value("origin-trial-test"));
        assert!(!set.is_allowed_without_value("prefers-bold-text"));
        assert!(set.is_range_type_feature("width"));
        assert!(!set.is_range_type_feature("grid"));
        assert!(!set.is_case_sensitive("width"));
    }
}
