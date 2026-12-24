// Copyright 2014 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of sizes_attribute_parser.{h,cc}.
//!
//! Parses the `sizes` attribute of an image. The attribute is a list of
//! `<media-condition> <source-size>` pairs, followed by an optional fallback
//! size. The first pair whose media condition matches gives the size. A
//! leading `auto` marks the size as auto, so that the image can supply its
//! own size. The grammar and the length rules are ported here. Media
//! conditions, `calc()` functions, length units and the image are supplied by
//! the caller through [`SizesEnvironment`] and [`ImageSizes`].

use crate::token::{at_ident, TokenStream, TokenType};

/// The fit of an image inside its box, as in `EObjectFit`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ObjectFit {
    #[default]
    Fill,
    Contain,
    Cover,
}

/// The size of the box that an image is chosen for, as in `TargetBoxSize`.
///
/// `height` is `None` when the size has only a width. The fit is `Fill` in
/// that case.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TargetBoxSize {
    pub width: f32,
    pub height: Option<f32>,
    pub object_fit: ObjectFit,
}

/// What the sizes parser needs from its caller.
pub trait SizesEnvironment {
    /// The token stream that the attribute is read from.
    type Stream: TokenStream;

    /// Parses a media condition at the current position, and evaluates it.
    /// Returns `None` if no media condition could be parsed, and `Some(matches)`
    /// otherwise. The caller rewinds the stream unless the result is
    /// `Some(true)`.
    fn parse_media_condition_matches(&mut self, stream: &mut Self::Stream) -> Option<bool>;

    /// Parses a math function, such as `calc()`, at the current position. The
    /// function is consumed. Returns the length in pixels, or `None` if the
    /// function is not valid.
    fn parse_math_function(&mut self, stream: &mut Self::Stream) -> Option<f32>;

    /// `CSSPrimitiveValue::IsLength` for a unit.
    fn is_length_unit(&self, unit: &str) -> bool;

    /// `MediaValues::ComputeLength`. Returns `None` if the length cannot be
    /// computed.
    fn compute_length(&self, value: f64, unit: &str) -> Option<f64>;

    /// `MediaValues::Width`, in pixels.
    fn width(&self) -> Option<f64>;

    /// `MediaValues::Height`, in pixels.
    fn height(&self) -> Option<f64>;

    /// `RuntimeEnabledFeatures::SrcsetTwoDimensionalSizesEnabled`.
    fn two_dimensional_sizes_enabled(&self) -> bool;
}

/// The image element as the sizes parser sees it. The methods that store
/// state take `&self`, so an implementation uses interior mutability.
pub trait ImageSizes {
    /// `HTMLImageElement::AllowAutoSizes`.
    fn allow_auto_sizes(&self) -> bool;
    /// `HTMLImageElement::IsBeingRendered`.
    fn is_being_rendered(&self) -> bool;
    /// `HTMLImageElement::AutoSizesSize`: the image's current size.
    fn auto_sizes_size(&self) -> TargetBoxSize;
    /// `HTMLImageElement::UpdateLastAutoSizes`.
    fn update_last_auto_sizes(&self, size: TargetBoxSize);
    /// `HTMLImageElement::LastAutoSizesSize`.
    fn last_auto_sizes_size(&self) -> Option<TargetBoxSize>;
}

/// Converts a length to `f32`, clamping to the finite range of `f32`. This
/// matches `ClampTo<float>`. A NaN is kept as NaN.
fn clamp_to_f32(value: f64) -> f32 {
    let max = f64::from(f32::MAX);
    if value <= -max {
        -f32::MAX
    } else if value >= max {
        f32::MAX
    } else {
        value as f32
    }
}

/// Parser state for the `sizes` attribute.
pub struct SizesAttributeParser<'a, E: SizesEnvironment> {
    env: E,
    img: Option<&'a dyn ImageSizes>,
    /// The fallback size, `100vw`, as `ClampTo<float>(Width())`.
    default_width: f32,
    size: TargetBoxSize,
    size_was_set: bool,
    is_valid: bool,
    is_auto: bool,
}

impl<'a, E: SizesEnvironment> SizesAttributeParser<'a, E> {
    /// Parses `stream`, the attribute text. Returns `None` if the viewport
    /// width or height is missing. The C++ constructor asserts that both are
    /// present.
    pub fn parse(env: E, mut stream: E::Stream, img: Option<&'a dyn ImageSizes>) -> Option<Self> {
        let width = env.width()?;
        env.height()?;
        let mut parser = SizesAttributeParser {
            env,
            img,
            default_width: clamp_to_f32(width),
            size: TargetBoxSize::default(),
            size_was_set: false,
            is_valid: false,
            is_auto: false,
        };
        parser.is_valid = parser.parse_stream(&mut stream);
        Some(parser)
    }

    /// True if the attribute started with `auto`.
    pub fn is_auto(&self) -> bool {
        self.is_auto
    }

    /// The effective size. For an invalid attribute this is the `100vw`
    /// fallback.
    pub fn size(&self) -> TargetBoxSize {
        if self.is_valid {
            self.effective_size()
        } else {
            self.default_value()
        }
    }

    fn parse_stream(&mut self, stream: &mut E::Stream) -> bool {
        while !stream.at_end() {
            stream.consume_whitespace();

            // The `auto` keyword may be followed by fallback sizes, as in
            // `sizes="auto, (max-width: 30em) 100vw, ..."`.
            if at_ident(&stream.peek(), "auto") {
                self.is_auto = true;
                stream.consume();
                stream.consume_whitespace();
                if stream.at_end() {
                    return true;
                }
                if stream.peek().kind != TokenType::Comma {
                    return false;
                }
                stream.consume();
                continue;
            }

            let savepoint = stream.save();
            let matched = self.env.parse_media_condition_matches(stream) == Some(true);
            if !matched {
                // No media condition, or one that did not match. Either way,
                // the tokens may be a source size, so read them again from
                // the start. A calc() expression is a general-enclosed media
                // condition, so it parses as a condition and then fails. It
                // must be read as a size, which is why the rewind is needed.
                stream.restore(savepoint);
            }

            if self.env.two_dimensional_sizes_enabled()
                && (at_ident(&stream.peek(), "contain") || at_ident(&stream.peek(), "cover"))
            {
                if self.parse_two_dimensional_size(stream) {
                    return true;
                }
            } else if stream.peek().kind != TokenType::Comma {
                if let Some(length) = self.calculate_length_in_pixels(stream) {
                    stream.consume_whitespace();
                    if stream.at_end() || stream.peek().kind == TokenType::Comma {
                        self.size = TargetBoxSize {
                            width: length,
                            ..TargetBoxSize::default()
                        };
                        self.size_was_set = true;
                        return true;
                    }
                }
            }

            // This source size is not usable. Skip to the next one.
            stream.skip_until_peeked_type(&[TokenType::Comma]);
            if !stream.at_end() {
                stream.consume();
            }
        }
        false
    }

    /// Parses `[contain | cover] <length> <length>`, followed by the end of the
    /// stream or a comma. On failure the stream is left at an unspecified
    /// position inside this source size, and the caller skips to the next
    /// comma.
    fn parse_two_dimensional_size(&mut self, stream: &mut E::Stream) -> bool {
        let object_fit = if at_ident(&stream.peek(), "contain") {
            ObjectFit::Contain
        } else {
            ObjectFit::Cover
        };
        stream.consume_including_whitespace();

        let Some(width) = self.calculate_length_in_pixels(stream) else {
            return false;
        };
        stream.consume_whitespace();
        let Some(height) = self.calculate_length_in_pixels(stream) else {
            return false;
        };
        stream.consume_whitespace();
        if !stream.at_end() && stream.peek().kind != TokenType::Comma {
            return false;
        }

        self.size = TargetBoxSize {
            width,
            height: Some(height),
            object_fit,
        };
        self.size_was_set = true;
        true
    }

    /// Reads a length, a math function or a unitless zero. Returns the length
    /// in pixels. A dimension is consumed only if it is a valid length with a
    /// non-negative value.
    fn calculate_length_in_pixels(&mut self, stream: &mut E::Stream) -> Option<f32> {
        let start = stream.peek();
        match start.kind {
            TokenType::Dimension => {
                if !self.env.is_length_unit(&start.unit) {
                    return None;
                }
                let length = self.env.compute_length(start.number, &start.unit)?;
                // The C++ test is `length >= 0`, which is false for NaN.
                if length.is_nan() || length < 0.0 {
                    return None;
                }
                stream.consume();
                Some(clamp_to_f32(length))
            }
            TokenType::Function => self.env.parse_math_function(stream),
            TokenType::Number if start.number == 0.0 => {
                stream.consume();
                Some(0.0)
            }
            _ => None,
        }
    }

    fn effective_size(&self) -> TargetBoxSize {
        // Spec: https://html.spec.whatwg.org/#parsing-a-sizes-attribute
        //
        // 3.3: if the size is auto, and the image allows auto-sizes, use the
        // image's size when it is being rendered and remember it. Otherwise
        // use the last remembered size, if there is one.
        if self.is_auto {
            if let Some(img) = self.img {
                if img.allow_auto_sizes() {
                    if img.is_being_rendered() {
                        let size = img.auto_sizes_size();
                        img.update_last_auto_sizes(size);
                        return size;
                    }
                    if let Some(last) = img.last_auto_sizes_size() {
                        return last;
                    }
                }
            }
        }

        // 3.6: a size that is not auto is used. This is the explicit fallback
        // after an ignored auto.
        if self.size_was_set {
            return self.size;
        }

        // 4: 100vw.
        self.default_value()
    }

    fn default_value(&self) -> TargetBoxSize {
        TargetBoxSize {
            width: self.default_width,
            ..TargetBoxSize::default()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::token::test_stream::FakeStream;
    use std::cell::Cell;

    /// A viewport of a fixed width. Media conditions are `(min-width: Npx)`
    /// and `(max-width: Npx)`. `calc(Npx)` is a math function that returns N,
    /// and `calc(bad)` is invalid.
    struct FakeEnv {
        viewport_width: f64,
        two_dimensional: bool,
    }

    impl SizesEnvironment for FakeEnv {
        type Stream = FakeStream;

        fn parse_media_condition_matches(&mut self, stream: &mut FakeStream) -> Option<bool> {
            if stream.peek().kind != TokenType::LeftParenthesis {
                return None;
            }
            stream.enter_block();
            stream.consume_whitespace();
            let name = stream.consume_including_whitespace();
            let _colon = stream.consume_including_whitespace();
            let length = stream.consume_including_whitespace();
            stream.exit_block();
            // A media condition is followed by its whitespace, as the real
            // media condition parser consumes it.
            stream.consume_whitespace();
            let limit = length.number;
            let matches = match name.value.as_str() {
                "min-width" => self.viewport_width >= limit,
                "max-width" => self.viewport_width <= limit,
                _ => false,
            };
            Some(matches)
        }

        fn parse_math_function(&mut self, stream: &mut FakeStream) -> Option<f32> {
            stream.enter_block();
            let inner = stream.consume_including_whitespace();
            stream.exit_block();
            if inner.kind == TokenType::Dimension {
                Some(inner.number as f32)
            } else {
                None
            }
        }

        fn is_length_unit(&self, unit: &str) -> bool {
            matches!(unit, "px" | "em" | "vw")
        }

        fn compute_length(&self, value: f64, unit: &str) -> Option<f64> {
            match unit {
                "px" => Some(value),
                "em" => Some(value * 16.0),
                "vw" => Some(value * self.viewport_width / 100.0),
                _ => None,
            }
        }

        fn width(&self) -> Option<f64> {
            Some(self.viewport_width)
        }

        fn height(&self) -> Option<f64> {
            Some(600.0)
        }

        fn two_dimensional_sizes_enabled(&self) -> bool {
            self.two_dimensional
        }
    }

    fn size_of(text: &str, viewport_width: f64) -> (TargetBoxSize, bool) {
        size_with(text, viewport_width, false, None)
    }

    fn size_with(
        text: &str,
        viewport_width: f64,
        two_dimensional: bool,
        img: Option<&dyn ImageSizes>,
    ) -> (TargetBoxSize, bool) {
        let env = FakeEnv {
            viewport_width,
            two_dimensional,
        };
        let parser = SizesAttributeParser::parse(env, FakeStream::new(text), img)
            .expect("width and height are set");
        (parser.size(), parser.is_auto())
    }

    #[test]
    fn single_length() {
        let (size, is_auto) = size_of("100px", 500.0);
        assert_eq!(
            size,
            TargetBoxSize {
                width: 100.0,
                ..Default::default()
            }
        );
        assert!(!is_auto);
    }

    #[test]
    fn unitless_zero_is_a_length() {
        let (size, _) = size_of("0", 500.0);
        assert_eq!(size.width, 0.0);
    }

    #[test]
    fn matching_condition_gives_its_size() {
        let (size, _) = size_of("(max-width: 600px) 50vw, 100vw", 500.0);
        assert_eq!(size.width, 250.0);
    }

    #[test]
    fn failing_condition_moves_to_the_next_source_size() {
        let (size, _) = size_of("(max-width: 600px) 50vw, 100vw", 800.0);
        assert_eq!(size.width, 800.0);
    }

    #[test]
    fn min_width_condition() {
        let (size, _) = size_of("(min-width: 400px) 20px, 30px", 500.0);
        assert_eq!(size.width, 20.0);
        let (size, _) = size_of("(min-width: 400px) 20px, 30px", 300.0);
        assert_eq!(size.width, 30.0);
    }

    #[test]
    fn empty_attribute_gives_the_100vw_fallback() {
        let (size, is_auto) = size_of("", 500.0);
        assert_eq!(size.width, 500.0);
        assert!(!is_auto);
    }

    #[test]
    fn two_lengths_without_comma_are_invalid() {
        let (size, _) = size_of("10em 20px", 500.0);
        assert_eq!(size.width, 500.0);
    }

    #[test]
    fn unknown_unit_is_invalid() {
        let (size, _) = size_of("10foo", 500.0);
        assert_eq!(size.width, 500.0);
    }

    #[test]
    fn em_length_uses_the_fake_font_size() {
        let (size, _) = size_of("2em", 500.0);
        assert_eq!(size.width, 32.0);
    }

    #[test]
    fn calc_is_a_size() {
        let (size, _) = size_of("calc(12px)", 500.0);
        assert_eq!(size.width, 12.0);
    }

    #[test]
    fn auto_with_fallback() {
        let (size, is_auto) = size_of("auto, 40px", 500.0);
        assert!(is_auto);
        assert_eq!(size.width, 40.0);
    }

    #[test]
    fn auto_at_the_end_is_valid_without_a_size() {
        let (size, is_auto) = size_of("auto", 500.0);
        assert!(is_auto);
        assert_eq!(size.width, 500.0);
    }

    #[test]
    fn two_dimensional_size_when_enabled() {
        let (size, _) = size_with("contain 100px 50px", 500.0, true, None);
        assert_eq!(
            size,
            TargetBoxSize {
                width: 100.0,
                height: Some(50.0),
                object_fit: ObjectFit::Contain,
            }
        );
        let (size, _) = size_with("cover 1em 2px", 500.0, true, None);
        assert_eq!(size.object_fit, ObjectFit::Cover);
        assert_eq!(size.width, 16.0);
        assert_eq!(size.height, Some(2.0));
    }

    #[test]
    fn two_dimensional_size_is_invalid_when_disabled() {
        let (size, _) = size_with("contain 100px 50px", 500.0, false, None);
        assert_eq!(size.width, 500.0);
        assert_eq!(size.height, None);
    }

    #[test]
    fn invalid_two_dimensional_source_is_skipped() {
        // "contain 100px" has no second length before the comma, so it is
        // skipped, and the next source size "50px" is used.
        let (size, _) = size_with("contain 100px, 50px", 500.0, true, None);
        assert_eq!(
            size,
            TargetBoxSize {
                width: 50.0,
                ..Default::default()
            }
        );
    }

    struct FakeImage {
        allow: bool,
        rendering: bool,
        current: TargetBoxSize,
        last: Cell<Option<TargetBoxSize>>,
    }

    impl ImageSizes for FakeImage {
        fn allow_auto_sizes(&self) -> bool {
            self.allow
        }
        fn is_being_rendered(&self) -> bool {
            self.rendering
        }
        fn auto_sizes_size(&self) -> TargetBoxSize {
            self.current
        }
        fn update_last_auto_sizes(&self, size: TargetBoxSize) {
            self.last.set(Some(size));
        }
        fn last_auto_sizes_size(&self) -> Option<TargetBoxSize> {
            self.last.get()
        }
    }

    fn image(allow: bool, rendering: bool, last: Option<f32>) -> FakeImage {
        FakeImage {
            allow,
            rendering,
            current: TargetBoxSize {
                width: 77.0,
                ..Default::default()
            },
            last: Cell::new(last.map(|width| TargetBoxSize {
                width,
                ..Default::default()
            })),
        }
    }

    #[test]
    fn auto_uses_the_rendered_image_size_and_remembers_it() {
        let img = image(true, true, None);
        let (size, _) = size_with("auto, 40px", 500.0, false, Some(&img));
        assert_eq!(size.width, 77.0);
        assert_eq!(img.last.get().map(|s| s.width), Some(77.0));
    }

    #[test]
    fn auto_uses_the_last_size_when_not_rendered() {
        let img = image(true, false, Some(55.0));
        let (size, _) = size_with("auto, 40px", 500.0, false, Some(&img));
        assert_eq!(size.width, 55.0);
    }

    #[test]
    fn auto_falls_back_to_the_explicit_size_when_the_image_does_not_allow_it() {
        let img = image(false, true, None);
        let (size, _) = size_with("auto, 40px", 500.0, false, Some(&img));
        assert_eq!(size.width, 40.0);
        assert_eq!(img.last.get(), None);
    }

    #[test]
    fn missing_viewport_size_is_rejected() {
        struct NoHeight;
        impl SizesEnvironment for NoHeight {
            type Stream = FakeStream;
            fn parse_media_condition_matches(&mut self, _: &mut FakeStream) -> Option<bool> {
                None
            }
            fn parse_math_function(&mut self, _: &mut FakeStream) -> Option<f32> {
                None
            }
            fn is_length_unit(&self, _: &str) -> bool {
                false
            }
            fn compute_length(&self, _: f64, _: &str) -> Option<f64> {
                None
            }
            fn width(&self) -> Option<f64> {
                Some(500.0)
            }
            fn height(&self) -> Option<f64> {
                None
            }
            fn two_dimensional_sizes_enabled(&self) -> bool {
                false
            }
        }
        assert!(SizesAttributeParser::parse(NoHeight, FakeStream::new(""), None).is_none());
    }
}
