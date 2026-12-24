// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of part of Blink's CSS parser (`third_party/blink/renderer/core/css/parser`).
//!
//! ## C++ files covered
//!
//! - `find_length_of_declaration_list-inl.h` (SSE2 and AVX2 paths), in
//!   [`find_length`].
//! - `font_variant_alternates_parser.{h,cc}`, in [`font_variant_alternates`].
//! - `font_variant_east_asian_parser.h`, in [`font_variant_east_asian`].
//! - `font_variant_ligatures_parser.h`, in [`font_variant_ligatures`].
//! - `font_variant_numeric_parser.h`, in [`font_variant_numeric`].
//! - `media_query_parser.{h,cc}`, in [`media_query_parser`] and [`media_query`].
//! - `navigation_parser.{h,cc}`, in [`navigation`].
//! - `sizes_attribute_parser.{h,cc}`, in [`sizes_attribute`].
//!
//! The shared parts are [`token`] (the token model and the [`token::TokenStream`]
//! trait) and [`value`] (the plain-data results). [`conditional`] holds the
//! boundary to the condition grammar.
//!
//! ## Not ported
//!
//! - `find_length_of_declaration_list-inl.h`, NEON path and the generic path
//!   without SIMD. Neither is ported.
//! - `media_query_parser.cc`, `ParseCustomMediaDefinition`. It needs a
//!   token-stream boundary at the top-level semicolon, which
//!   [`token::TokenStream`] does not provide.
//! - `media_query_parser.cc` and `navigation_parser.cc`, `ConsumeFunction`.
//!   Both subclasses return no result, so the condition grammar treats it as
//!   absent.
//! - `conditional_parser.{h,cc}`, the and/or/not grammar and general-enclosed
//!   handling. The caller supplies it through [`conditional::ConditionalGrammar`].
//! - `media_query_exp.{h,cc}` (feature value grammar), `css_variable_parser`
//!   (`ParseDeclarationValue`), `media_query_evaluator`, `media_values`,
//!   `sizes_math_function_parser`, `html_image_element` and the runtime
//!   feature flags. The caller supplies these through
//!   [`media_query_parser::MediaValueSource`], [`sizes_attribute::SizesEnvironment`]
//!   and [`sizes_attribute::ImageSizes`]. The feature flags are passed in as
//!   plain values, [`media_query_parser::MediaFeatureFlags`] and
//!   [`navigation::NavigationFlags`].
//! - The garbage-collected classes `NavigationQuery`, `NavigationExpNode`,
//!   `MediaQueryFeatureExpNode` and `ConditionalExpNode`. The parsers return
//!   plain values instead.
//! - `css_parsing_utils` (the helpers that are not in this crate). Only the
//!   helpers that these files use are written here, as [`token`] functions.
//! - The CSS tokenizer, `CSSParserTokenStream`. The caller supplies a
//!   [`token::TokenStream`].
//!
//! ## Tests not ported
//!
//! - `media_query_parser_test.cc`, `media_condition_test.cc`,
//!   `sizes_attribute_parser_test.cc`, `sizes_math_function_parser_test.cc`.
//!   These are not in this slice's test list, and they need the real CSS
//!   tokenizer and media value model. The tests in [`media_query_parser`] and
//!   [`sizes_attribute`] use a small test-only tokenizer and fakes instead.
//! - `css_parser_token_stream` and `css_tokenizer` tests. They are not part of
//!   this slice.
//!
//! ## Differences from the C++
//!
//! - Parsers read through the [`token::TokenStream`] trait. Tokens are plain
//!   data ([`token::Token`]). Keyword ids are the small [`token::ValueId`]
//!   enum, which covers only the keywords that these files compare.
//! - Results are plain values, not `CSSValue` objects. A font-variant result
//!   is [`value::FinalizedValue`].
//! - `find_length`: the SIMD code is replaced by a byte loop that uses the same
//!   lane widths, so it has the same results. The SSE2 path uses 16 units per
//!   step, and the AVX2 path uses 32. A stop byte decides the result, as in
//!   the SIMD code. The NEON and fallback paths are not ported.
//! - `find_length`: units above 255 are treated as a byte that matches nothing,
//!   as the SIMD code does by collapsing them.
//! - `TargetBoxSize` and `EObjectFit` are plain types in
//!   [`sizes_attribute`]. A NaN length is rejected, as the C++ `ClampTo` check
//!   does with `!(length >= 0)`.
//! - `SizesAttributeParser::new` returns `None` when the viewport width or
//!   height is missing. The C++ constructor asserts that both are present.
//! - `MediaQuery::CreateNotAll` is `not all`, the same as the C++ function.
//!   The C++ source of `media_query.cc` was read to confirm it.
//! - The `MediaQueryOperator` order is the C++ order, `None, Eq, Lt, Le, Gt,
//!   Ge`. The style-range check depends on it.
//! - Feature names are the strings in `media_feature_names.json5` at this
//!   commit. Constants whose C++ names come from `-webkit-` names use those
//!   strings, for example `-webkit-device-pixel-ratio`.
//! - Runtime flags that depend on the execution context (origin trials,
//!   viewport segments, device posture) are evaluated by the caller and
//!   passed in as booleans.
//! - Use counters are a trait method, [`media_query_parser::MediaValueSource::count_range_syntax`].
//! - `ConsumeIdent`, `ConsumeIfIdent`, `ConsumeIfDelimiter` and
//!   `ConsumeCommaIncludingWhitespace` consume trailing whitespace, as the C++
//!   versions do. The helpers in [`token`] follow that.
//! - `DCHECK`s are dropped. Where a C++ `DCHECK` guards a value that the
//!   parser can reach, the port returns a value instead. In the font-variant
//!   parsers, a second `FinalizeValue` call returns `normal`, where the C++
//!   code dereferences a null list.
//! - `RestoringBlockGuard` is written as explicit save, enter, exit and restore
//!   calls on the stream. The result is the same, because the guard restores
//!   the position before the block on failure, and consumes the closing token
//!   on success.

pub mod conditional;
pub mod find_length;
pub mod font_variant_alternates;
pub mod font_variant_east_asian;
pub mod font_variant_ligatures;
pub mod font_variant_numeric;
pub mod media_query;
pub mod media_query_parser;
pub mod navigation;
pub mod sizes_attribute;
pub mod token;
pub mod value;
