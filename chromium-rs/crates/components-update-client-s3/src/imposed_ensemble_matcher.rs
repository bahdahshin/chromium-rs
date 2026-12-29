// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/zucchini/imposed_ensemble_matcher.{h,cc}`.
//!
//! The C++ `ImposedEnsembleMatcher` binds `DetectElementFromDisassembler()` to
//! the global list of disassemblers. In Rust the list is a [`Disassemblers`]
//! trait object that the caller supplies, and it is stored by reference.
//! `LOG()` output is not ported.

use chrome_installer_s2::io_utils::{eat_char, strict_uint, TextInput};
use components_optimization_guide_s13::ensemble_matcher::{EnsembleMatcher, EnsembleMatcherState};
use components_signin_s1::buffer_view::{BufferRegion, ConstBufferView};
use components_signin_s1::image_utils::{Element, ElementMatch, ExecutableType, OffsetT};
use components_zucchini_s1::element_detection::{detect_element_from_disassembler, Disassemblers};

/// `ImposedMatchParser::Status`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    /// `kSuccess`.
    Success,
    /// `kInvalidDelimiter`: a match is not followed by `,`.
    InvalidDelimiter,
    /// `kParseError`: a number or a separator is malformed.
    ParseError,
    /// `kOutOfBound`: a match is empty or is not inside its image.
    OutOfBound,
    /// `kOverlapInNew`: two matches overlap in the new image.
    OverlapInNew,
    /// `kTypeMismatch`: two known element types differ.
    TypeMismatch,
}

/// `ImposedMatchParser`: parses the imposed match format, which is either an
/// empty string (no imposed patch), or a string formatted as
/// `"#+#=#+#,#+#=#+#,..."`, where each `#+#=#+#` encodes
/// `[offset in old, size in old, offset in new, size in new]`.
#[derive(Debug, Default)]
pub struct ImposedMatchParser {
    num_identical: usize,
    matches: Vec<ElementMatch>,
    // Stores "forgiven" bad matches, so the caller can impose matches for
    // unsupported image types (which will simply be ignored). Imposing matches
    // for known but incompatible image types is an error.
    bad_matches: Vec<ElementMatch>,
}

impl ImposedMatchParser {
    /// `ImposedMatchParser()`.
    pub fn new() -> Self {
        Self::default()
    }

    /// `Parse()`. Parses `imposed_matches` and stores the results. `old_image`
    /// and `new_image` are used for validation. `detector` gives the element
    /// types of the matched pairs. It must be called once per instance.
    ///
    /// # Panics
    ///
    /// Panics if matches were already stored, as `CHECK` does in C++.
    pub fn parse(
        &mut self,
        imposed_matches: &[u8],
        old_image: ConstBufferView<'_>,
        new_image: ConstBufferView<'_>,
        detector: &dyn Fn(ConstBufferView<'_>) -> Option<Element>,
    ) -> Status {
        assert!(self.matches.is_empty(), "Parse() must be called only once");
        assert!(
            self.bad_matches.is_empty(),
            "Parse() must be called only once"
        );

        // Parse `imposed_matches` and check bounds.
        let mut input = TextInput::new(imposed_matches);
        let mut first = true;
        // The C++ loop is `while (iss && !iss.eof())`: it ends when the input
        // is at its end, and when a read has failed.
        while !input.failed() && input.peek().is_some() {
            // Eat delimiter.
            if first {
                first = false;
            } else {
                eat_char(&mut input, b',');
                if input.failed() {
                    return Status::InvalidDelimiter;
                }
            }

            // Extract parameters for one imposed match.
            let old_offset: Option<OffsetT> = strict_uint(&mut input);
            eat_char(&mut input, b'+');
            let old_size: Option<u64> = strict_uint(&mut input);
            eat_char(&mut input, b'=');
            let new_offset: Option<OffsetT> = strict_uint(&mut input);
            eat_char(&mut input, b'+');
            let new_size: Option<u64> = strict_uint(&mut input);
            if input.failed() {
                return Status::ParseError;
            }
            let (Some(old_offset), Some(new_offset)) = (old_offset, new_offset) else {
                return Status::ParseError;
            };
            let (Some(old_size), Some(new_size)) = (old_size, new_size) else {
                return Status::ParseError;
            };
            // A size that does not fit in `size_t` is a parse error.
            let (Ok(old_size), Ok(new_size)) =
                (usize::try_from(old_size), usize::try_from(new_size))
            else {
                return Status::ParseError;
            };

            // Check bounds.
            let old_region = BufferRegion {
                offset: usize::try_from(old_offset).unwrap_or(usize::MAX),
                size: old_size,
            };
            let new_region = BufferRegion {
                offset: usize::try_from(new_offset).unwrap_or(usize::MAX),
                size: new_size,
            };
            if old_size == 0
                || new_size == 0
                || !old_image.covers(&old_region)
                || !new_image.covers(&new_region)
            {
                return Status::OutOfBound;
            }

            self.matches.push(ElementMatch {
                // Assign type later.
                old_element: Element::new(old_region, ExecutableType::Unknown),
                new_element: Element::new(new_region, ExecutableType::Unknown),
            });
        }

        // Sort matches by "new" file offsets. This helps with overlap checks.
        // The sort is stable, which the C++ sort need not be: two matches with
        // the same "new" offset overlap, so either order gives the same error.
        self.matches.sort_by_key(|m| m.new_element.offset);

        // Check for overlaps in "new" file.
        if self
            .matches
            .windows(2)
            .any(|pair| pair[0].new_element.hi() > pair[1].new_element.offset)
        {
            return Status::OverlapInNew;
        }

        // Compute types and verify consistency. Remove identical matches and
        // matches where any sub-image has an unknown type.
        let mut write_idx = 0;
        for read_idx in 0..self.matches.len() {
            let current = self.matches[read_idx];
            let old_sub_image = old_image.sub_view(current.old_element.region());
            let new_sub_image = new_image.sub_view(current.new_element.region());

            // Remove identical match.
            if old_sub_image.equals(&new_sub_image) {
                self.num_identical += 1;
                continue;
            }

            // Check executable types of sub-images.
            let old_element = detector(old_sub_image);
            let new_element = detector(new_sub_image);
            let (Some(old_element), Some(new_element)) = (old_element, new_element) else {
                // Skip unknown types, including those mixed with known types.
                self.bad_matches.push(current);
                continue;
            };
            if old_element.exe_type != new_element.exe_type {
                // Error if types are known, but inconsistent.
                return Status::TypeMismatch;
            }

            // Keep match and remove gaps.
            let mut kept = current;
            kept.old_element.exe_type = old_element.exe_type;
            kept.new_element.exe_type = new_element.exe_type;
            self.matches[write_idx] = kept;
            write_idx += 1;
        }
        self.matches.truncate(write_idx);

        Status::Success
    }

    /// `num_identical()`.
    pub fn num_identical(&self) -> usize {
        self.num_identical
    }

    /// `mutable_matches()`.
    pub fn mutable_matches(&mut self) -> &mut Vec<ElementMatch> {
        &mut self.matches
    }

    /// `mutable_bad_matches()`.
    pub fn mutable_bad_matches(&mut self) -> &mut Vec<ElementMatch> {
        &mut self.bad_matches
    }
}

/// `ImposedEnsembleMatcher`: an ensemble matcher that parses a format string
/// that describes matches.
pub struct ImposedEnsembleMatcher<'a> {
    state: EnsembleMatcherState,
    // The C++ `const std::string`. The bytes are parsed as they are.
    imposed_matches: Vec<u8>,
    disassemblers: &'a dyn Disassemblers,
}

impl<'a> ImposedEnsembleMatcher<'a> {
    /// `ImposedEnsembleMatcher(imposed_matches)`. `disassemblers` plays the
    /// role of the global list that `DetectElementFromDisassembler()` uses.
    /// Validation is done in [`EnsembleMatcher::run_match`].
    pub fn new(imposed_matches: impl Into<Vec<u8>>, disassemblers: &'a dyn Disassemblers) -> Self {
        ImposedEnsembleMatcher {
            state: EnsembleMatcherState::new(),
            imposed_matches: imposed_matches.into(),
            disassemblers,
        }
    }
}

impl EnsembleMatcher for ImposedEnsembleMatcher<'_> {
    fn run_match(
        &mut self,
        old_image: ConstBufferView<'_>,
        new_image: ConstBufferView<'_>,
    ) -> bool {
        debug_assert!(self.state.matches().is_empty());

        // The C++ moves `imposed_matches_` out, so a second call parses "".
        let imposed_matches = std::mem::take(&mut self.imposed_matches);
        let disassemblers = self.disassemblers;
        let detector =
            |image: ConstBufferView<'_>| detect_element_from_disassembler(disassemblers, image);

        let mut parser = ImposedMatchParser::new();
        let status = parser.parse(&imposed_matches, old_image, new_image, &detector);
        if status != Status::Success {
            return false;
        }

        self.state.set_num_identical(parser.num_identical());
        self.state
            .set_matches(std::mem::take(parser.mutable_matches()));
        self.state.trim();
        true
    }

    fn matches(&self) -> &[ElementMatch] {
        self.state.matches()
    }

    fn num_identical(&self) -> usize {
        self.state.num_identical()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A mock detector: the first byte of an element gives its type. 'W' and
    /// 'w' are Win32 x86, 'E' and 'e' are ELF x86, and anything else is
    /// unknown.
    fn test_detect(image: ConstBufferView<'_>) -> Option<Element> {
        assert!(image.size() > 0);
        match image.as_span().first().copied() {
            Some(b'W' | b'w') => Some(Element::new(image.local_region(), ExecutableType::Win32X86)),
            Some(b'E' | b'e') => Some(Element::new(image.local_region(), ExecutableType::ElfX86)),
            _ => None,
        }
    }

    fn check(m: &ElementMatch, exe_type: ExecutableType, old: (usize, usize), new: (usize, usize)) {
        assert_eq!(exe_type, m.exe_type());
        assert_eq!(exe_type, m.old_element.exe_type);
        assert_eq!(old.0, m.old_element.offset);
        assert_eq!(old.1, m.old_element.size);
        assert_eq!(exe_type, m.new_element.exe_type);
        assert_eq!(new.0, m.new_element.offset);
        assert_eq!(new.1, m.new_element.size);
    }

    #[test]
    fn imposed_match_parser() {
        // Pos:             11111111
        //        012345678901234567
        let old_data = b"1WW222EEEE".to_vec();
        let new_data = b"33eee2222222wwww44".to_vec();
        let old_image = ConstBufferView::with_len(&old_data, old_data.len());
        let new_image = ConstBufferView::with_len(&new_data, new_data.len());
        let detector = |v: ConstBufferView<'_>| test_detect(v);

        let run_test = |imposed: &str| -> (Status, usize, Vec<ElementMatch>, Vec<ElementMatch>) {
            let mut parser = ImposedMatchParser::new();
            let status = parser.parse(imposed.as_bytes(), old_image, new_image, &detector);
            let num_identical = parser.num_identical();
            let matches = std::mem::take(parser.mutable_matches());
            let bad_matches = std::mem::take(parser.mutable_bad_matches());
            (status, num_identical, matches, bad_matches)
        };

        // Empty string: Vacuous but valid.
        let (status, num_identical, matches, bad_matches) = run_test("");
        assert_eq!(Status::Success, status);
        assert_eq!(0, num_identical);
        assert_eq!(0, matches.len());
        assert_eq!(0, bad_matches.len());

        // Full matches. Different permutations give same result.
        for imposed in [
            "1+2=12+4,4+2=5+2,6+4=2+3",
            "1+2=12+4,6+4=2+3,4+2=5+2",
            "4+2=5+2,1+2=12+4,6+4=2+3",
            "4+2=5+2,6+4=2+3,1+2=12+4",
            "6+4=2+3,1+2=12+4,4+2=5+2",
            "6+4=2+3,1+2=12+4,4+2=5+2",
        ] {
            let (status, num_identical, matches, bad_matches) = run_test(imposed);
            assert_eq!(Status::Success, status);
            assert_eq!(1, num_identical); // "4+2=5+2"
            assert_eq!(2, matches.len());
            // Results are sorted by "new" offsets.
            check(&matches[0], ExecutableType::ElfX86, (6, 4), (2, 3));
            check(&matches[1], ExecutableType::Win32X86, (1, 2), (12, 4));
            assert_eq!(0, bad_matches.len());
        }

        // Single subregion match.
        let (status, num_identical, matches, bad_matches) = run_test("1+2=12+4");
        assert_eq!(Status::Success, status);
        assert_eq!(0, num_identical);
        assert_eq!(1, matches.len());
        check(&matches[0], ExecutableType::Win32X86, (1, 2), (12, 4));
        assert_eq!(0, bad_matches.len());

        // Single subregion match. We're lax with redundant 0.
        let (status, num_identical, matches, bad_matches) = run_test("6+04=02+10");
        assert_eq!(Status::Success, status);
        assert_eq!(0, num_identical);
        assert_eq!(1, matches.len());
        check(&matches[0], ExecutableType::ElfX86, (6, 4), (2, 10));
        assert_eq!(0, bad_matches.len());

        // Successive elements, no overlap.
        let (status, num_identical, matches, bad_matches) = run_test("1+1=12+1,2+1=13+1");
        assert_eq!(Status::Success, status);
        assert_eq!(0, num_identical);
        assert_eq!(2, matches.len());
        check(&matches[0], ExecutableType::Win32X86, (1, 1), (12, 1));
        check(&matches[1], ExecutableType::Win32X86, (2, 1), (13, 1));
        assert_eq!(0, bad_matches.len());

        // Overlap in "old" file is okay.
        let (status, num_identical, matches, bad_matches) = run_test("1+2=12+2,1+2=14+2");
        assert_eq!(Status::Success, status);
        assert_eq!(0, num_identical);
        assert_eq!(2, matches.len());
        check(&matches[0], ExecutableType::Win32X86, (1, 2), (12, 2));
        check(&matches[1], ExecutableType::Win32X86, (1, 2), (14, 2));
        assert_eq!(0, bad_matches.len());

        // Entire files: Have unknown type, so are recognized as such, and ignored.
        let (status, num_identical, matches, bad_matches) = run_test("0+10=0+18");
        assert_eq!(Status::Success, status);
        assert_eq!(0, num_identical);
        assert_eq!(0, matches.len());
        assert_eq!(1, bad_matches.len());
        check(&bad_matches[0], ExecutableType::Unknown, (0, 10), (0, 18));

        // Forgive matches that mix known type with unknown type.
        let (status, num_identical, matches, bad_matches) = run_test("1+2=0+18");
        assert_eq!(Status::Success, status);
        assert_eq!(0, num_identical);
        assert_eq!(0, matches.len());
        assert_eq!(1, bad_matches.len());
        check(&bad_matches[0], ExecutableType::Unknown, (1, 2), (0, 18));

        let (status, num_identical, matches, bad_matches) = run_test("0+10=12+4");
        assert_eq!(Status::Success, status);
        assert_eq!(0, num_identical);
        assert_eq!(0, matches.len());
        assert_eq!(1, bad_matches.len());
        check(&bad_matches[0], ExecutableType::Unknown, (0, 10), (12, 4));

        // Test invalid delimiter.
        for imposed in [
            "1+2=12+4,4+2=5+2x",
            "1+2=12+4 4+2=5+2",
            "1+2=12+4,4+2=5+2 ",
            "1+2=12+4 ",
        ] {
            let (status, _, _, _) = run_test(imposed);
            assert_eq!(Status::InvalidDelimiter, status, "{imposed}");
        }

        // Test parse errors, including uint32_t overflow.
        for imposed in [
            "x1+2=12+4,4+2=5+2,6+4=2+3",
            "x1+2=12+4,4+2=5+2,6+4=2+3x",
            ",",
            " ",
            "+2=12+4",
            "1+2+12+4",
            "1=2+12+4",
            " 1+2=12+4",
            "1+2= 12+4",
            "1",
            "1+2",
            "1+2=",
            "1+2=12",
            "1+2=12+",
            "4294967296+2=12+4",
        ] {
            let (status, _, _, _) = run_test(imposed);
            assert_eq!(Status::ParseError, status, "{imposed}");
        }

        // Test bound errors, include 0-size.
        for imposed in [
            "1+10=12+4",
            "1+2=12+7",
            "0+11=0+18",
            "0+12=0+17",
            "10+1=0+18",
            "0+10=18+1",
            "0+0=0+18",
            "0+10=0+0",
            "1000000000+1=0+1000000000",
        ] {
            let (status, _, _, _) = run_test(imposed);
            assert_eq!(Status::OutOfBound, status, "{imposed}");
        }

        // Test overlap errors. Matches that get ignored are still tested.
        for imposed in [
            "1+2=12+4,4+2=5+2,6+4=2+4",
            "0+10=0+18,1+2=12+4",
            "6+4=2+10,3+2=5+2",
        ] {
            let (status, _, _, _) = run_test(imposed);
            assert_eq!(Status::OverlapInNew, status, "{imposed}");
        }

        // Test type mismatch errors.
        let (status, _, _, _) = run_test("1+2=2+3");
        assert_eq!(Status::TypeMismatch, status);
        let (status, _, _, _) = run_test("6+4=12+4");
        assert_eq!(Status::TypeMismatch, status);
    }
}
