// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/zucchini/heuristic_ensemble_matcher.{h,cc}`.
//!
//! The C++ `DetectElementFromDisassembler()` uses the disassemblers that are
//! compiled in. Here the caller gives them as a [`Disassemblers`] value, which
//! the matcher keeps in an `Rc`, so that the element detector can own it.
//!
//! The C++ logs with `LOG(INFO)`, which is left out. The verbose output goes to
//! the stream that the caller gives. The terse output (no stream) writes
//! nothing, since the C++ writes it only to the logging system.

use std::io::Write;
use std::rc::Rc;

use chrome_installer_s2::io_utils::as_hex_u64;
use components_signin_s1::buffer_view::ConstBufferView;
use components_signin_s1::image_utils::{Element, ElementMatch, OffsetT};
use components_zucchini_s1::element_detection::{
    detect_element_from_disassembler, Disassemblers, ElementDetector, ElementFinder,
};
use components_zucchini_s3::binary_data_histogram::{BinaryDataHistogram, OutlierDetector};

use crate::ensemble_matcher::{EnsembleMatcher, EnsembleMatcherState};

/// Maximum number of elements in a file. This is enforced because the matching
/// algorithm is O(n^2), which suffices for regular archive files that should
/// have up to 10's of executable files.
const ELEMENT_LIMIT: usize = 256;

/// Uses `finder` to find the embedded elements of an image. Returns `None` if
/// too many (more than `ELEMENT_LIMIT`) elements are found.
fn find_embedded_elements(mut finder: ElementFinder<'_>) -> Option<Vec<Element>> {
    let mut elements = Vec::new();
    let mut element = finder.get_next();
    while let Some(found) = element {
        // The C++ loop stops once more than ELEMENT_LIMIT elements are found.
        if elements.len() > ELEMENT_LIMIT {
            break;
        }
        elements.push(found);
        element = finder.get_next();
    }
    if elements.len() >= ELEMENT_LIMIT {
        // The C++ logs a warning here, which is left out.
        return None;
    }
    Some(elements)
}

/// Determines whether a proposed comparison between elements should be rejected
/// early. The heuristic prohibits a big difference in size (relative and
/// absolute) between matched elements.
fn unsafe_difference(old_element: &Element, new_element: &Element) -> bool {
    const MAX_BLOAT: f64 = 2.0;
    // 2 << 20 bytes, which is 2MB.
    const MIN_WORRYSOME_DIFFERENCE: usize = 2 << 20;

    let old_size = old_element.region().size;
    let new_size = new_element.region().size;
    let lo_size = old_size.min(new_size);
    let hi_size = old_size.max(new_size);

    if hi_size - lo_size < MIN_WORRYSOME_DIFFERENCE {
        return false;
    }
    if (hi_size as f64) < (lo_size as f64) * MAX_BLOAT {
        return false;
    }
    true
}

/// Formats an element as the C++ `operator<<` does.
fn format_element(element: &Element) -> String {
    let region = element.region();
    let exe_type =
        components_signin_s1::image_utils::cast_executable_type_to_string(element.exe_type);
    format!(
        "({}, {} +{})",
        String::from_utf8_lossy(&exe_type),
        as_hex_u64(region.offset as u64, 8),
        as_hex_u64(region.size as u64, 8)
    )
}

/// A class to output detailed information during ensemble matching. Extracting
/// the functionality to a separate class decouples formatting and printing
/// logic from matching logic. The default methods are stubs.
trait MatchingInfoOut {
    fn init_sizes(&mut self, _old_size: usize, _new_size: usize) {}
    fn declare_type_mismatch(&mut self, _iold: usize, _inew: usize) {}
    fn declare_unsafe_distance(&mut self, _iold: usize, _inew: usize) {}
    fn declare_candidate(&mut self, _iold: usize, _inew: usize) {}
    fn declare_match(&mut self, _iold: usize, _inew: usize, _dist: f64, _is_identical: bool) {}
    fn declare_outlier(&mut self, _iold: usize, _inew: usize) {}
    fn output_compare(&mut self, _old_element: &Element, _new_element: &Element, _dist: f64) {}
    fn output_match(
        &mut self,
        _best_old_element: &Element,
        _new_element: &Element,
        _is_identical: bool,
        _best_dist: f64,
    ) {
    }
    fn output_scores(&mut self, _stats: &str) {}
    fn output_text_grid(&mut self) {}
}

/// A terse `MatchingInfoOut` that prints nothing. The C++ prints only basic
/// information, with `LOG()`.
#[derive(Default)]
struct MatchingInfoOutTerse;

impl MatchingInfoOut for MatchingInfoOutTerse {}

/// A verbose `MatchingInfoOut` that prints detailed information to `out`,
/// including comparison pairs, scores, and a text grid of the pairwise results.
struct MatchingInfoOutVerbose<'o> {
    out: &'o mut dyn Write,
    // Text grid representation of matches. Rows correspond to "new" and columns
    // correspond to "old".
    text_grid: Vec<Vec<u8>>,
    // For each "new" element, distance of the best match. -1 denotes no match.
    best_dist: Vec<f64>,
}

impl<'o> MatchingInfoOutVerbose<'o> {
    fn new(out: &'o mut dyn Write) -> Self {
        MatchingInfoOutVerbose {
            out,
            text_grid: Vec::new(),
            best_dist: Vec::new(),
        }
    }

    fn set_cell(&mut self, iold: usize, inew: usize, ch: u8) {
        if let Some(cell) = self
            .text_grid
            .get_mut(inew)
            .and_then(|row| row.get_mut(iold))
        {
            *cell = ch;
        }
    }

    fn set_best_dist(&mut self, inew: usize, dist: f64) {
        if let Some(best) = self.best_dist.get_mut(inew) {
            *best = dist;
        }
    }
}

impl MatchingInfoOut for MatchingInfoOutVerbose<'_> {
    fn init_sizes(&mut self, old_size: usize, new_size: usize) {
        // Writing errors are ignored, as the C++ `ostream` does.
        let _ = writeln!(
            self.out,
            "Comparing old ({old_size} elements) and new ({new_size} elements)"
        );
        self.text_grid = vec![vec![b'-'; old_size]; new_size];
        self.best_dist = vec![-1.0; new_size];
    }

    fn declare_type_mismatch(&mut self, iold: usize, inew: usize) {
        self.set_cell(iold, inew, b'T');
    }

    fn declare_unsafe_distance(&mut self, iold: usize, inew: usize) {
        self.set_cell(iold, inew, b'U');
    }

    fn declare_candidate(&mut self, iold: usize, inew: usize) {
        // Provisional.
        self.set_cell(iold, inew, b'C');
    }

    fn declare_match(&mut self, iold: usize, inew: usize, dist: f64, is_identical: bool) {
        self.set_cell(iold, inew, if is_identical { b'I' } else { b'M' });
        self.set_best_dist(inew, dist);
    }

    fn declare_outlier(&mut self, iold: usize, inew: usize) {
        self.set_cell(iold, inew, b'O');
    }

    fn output_compare(&mut self, old_element: &Element, new_element: &Element, dist: f64) {
        let _ = writeln!(
            self.out,
            "Compare old{} to new{} --> {:.5}",
            format_element(old_element),
            format_element(new_element),
            dist
        );
    }

    fn output_match(
        &mut self,
        best_old_element: &Element,
        new_element: &Element,
        is_identical: bool,
        best_dist: f64,
    ) {
        if is_identical {
            let _ = write!(
                self.out,
                "Skipped old{} - identical to new{}",
                format_element(best_old_element),
                format_element(new_element)
            );
        } else {
            let _ = write!(
                self.out,
                "Matched old{} to new{} --> {:.5}",
                format_element(best_old_element),
                format_element(new_element),
                best_dist
            );
        }
        let _ = writeln!(self.out);
    }

    fn output_scores(&mut self, stats: &str) {
        let _ = writeln!(self.out, "Best dists: {stats}");
    }

    fn output_text_grid(&mut self) {
        for (inew, line) in self.text_grid.iter().enumerate() {
            let _ = write!(self.out, "  ");
            for &ch in line {
                let (prefix, suffix) = if ch == b'I' || ch == b'M' {
                    ('(', ')')
                } else {
                    (' ', ' ')
                };
                let _ = write!(self.out, "{prefix}{}{suffix}", ch as char);
            }
            if let Some(&dist) = self.best_dist.get(inew) {
                if dist >= 0.0 {
                    let _ = write!(self.out, "   {dist:.5}");
                }
            }
            let _ = writeln!(self.out);
        }
        if !self.text_grid.is_empty() {
            let _ = writeln!(
                self.out,
                "  Legend: I = identical, M = matched, T = type mismatch, \
                 U = unsafe distance, C = candidate, O = outlier, - = skipped."
            );
        }
    }
}

/// One result of the matching: the indices of the old and new elements, and
/// the distance of the pair.
struct Results {
    iold: usize,
    inew: usize,
    dist: f64,
}

/// An ensemble matcher that:
/// - Detects embedded elements in "old" and "new" archive files.
/// - Applies heuristics to create matched pairs.
///
/// It is desired to have matched pairs that have a "reasonable" size difference
/// (see `unsafe_difference()`) and a "minimal distance" among the other
/// potential matched pairs.
pub struct HeuristicEnsembleMatcher<'o> {
    state: EnsembleMatcherState,
    // The file offset to start element detection.
    start_scan_at: OffsetT,
    // Optional stream to print detailed information during matching.
    out: Option<&'o mut dyn Write>,
    disassemblers: Rc<dyn Disassemblers>,
}

impl<'o> HeuristicEnsembleMatcher<'o> {
    /// The constructor. `out` is the optional stream of verbose output, and
    /// `disassemblers` are the disassemblers that detect the elements.
    pub fn new(
        start_scan_at: OffsetT,
        out: Option<&'o mut dyn Write>,
        disassemblers: Rc<dyn Disassemblers>,
    ) -> Self {
        HeuristicEnsembleMatcher {
            state: EnsembleMatcherState::new(),
            start_scan_at,
            out,
            disassemblers,
        }
    }

    /// The element detector of the disassemblers, as `base::BindRepeating()`
    /// of `DetectElementFromDisassembler` gives it.
    fn detector(&self) -> ElementDetector {
        let disassemblers = Rc::clone(&self.disassemblers);
        Box::new(move |image| detect_element_from_disassembler(&*disassemblers, image))
    }

    /// Finds the elements of an image, from `start_scan_at`.
    fn find_elements(&self, image: ConstBufferView<'_>) -> Option<Vec<Element>> {
        find_embedded_elements(ElementFinder::new(
            image,
            self.detector(),
            self.start_scan_at,
        ))
    }
}

impl EnsembleMatcher for HeuristicEnsembleMatcher<'_> {
    fn run_match(
        &mut self,
        old_image: ConstBufferView<'_>,
        new_image: ConstBufferView<'_>,
    ) -> bool {
        debug_assert!(self.state.matches().is_empty());

        // Find all elements in "old" and "new".
        let Some(old_elements) = self.find_elements(old_image) else {
            return false;
        };
        let Some(new_elements) = self.find_elements(new_image) else {
            return false;
        };

        let mut info_out: Box<dyn MatchingInfoOut + '_> = match self.out.as_deref_mut() {
            Some(out) => Box::new(MatchingInfoOutVerbose::new(out)),
            None => Box::new(MatchingInfoOutTerse),
        };

        let num_new_elements = new_elements.len();
        let num_old_elements = old_elements.len();
        info_out.init_sizes(num_old_elements, num_new_elements);

        // For each "new" element, match it with the "old" element that is
        // nearest to it, with the distance from BinaryDataHistogram. Possible
        // outcomes:
        // - Type mismatch: No match.
        // - unsafe_difference() heuristics fail: No match.
        // - Identical match: Skip "new", since this is a trivial case.
        // - Non-identical match: Match "new" with "old" with min distance.
        // - No match: Skip "new".
        let mut results: Vec<Results> = Vec::new();
        let mut num_identical = 0usize;

        // Precompute histograms for "old", since they are reused.
        let mut old_his: Vec<BinaryDataHistogram> = Vec::with_capacity(num_old_elements);
        for old_element in &old_elements {
            let sub_image = old_image.sub_view(old_element.region());
            let mut his = BinaryDataHistogram::new();
            his.compute(sub_image);
            // ProgramDetector should have imposed a minimal size limit on
            // `sub_image`, so the histogram is expected to be valid.
            assert!(his.is_valid());
            old_his.push(his);
        }

        for (inew, cur_new_element) in new_elements.iter().enumerate() {
            let cur_new_sub_image = new_image.sub_view(cur_new_element.region());
            let mut new_his = BinaryDataHistogram::new();
            new_his.compute(cur_new_sub_image);
            assert!(new_his.is_valid());

            let mut best_dist = f64::INFINITY;
            let mut best_iold = None;
            let mut is_identical = false;
            for (iold, cur_old_element) in old_elements.iter().enumerate() {
                if cur_old_element.exe_type != cur_new_element.exe_type {
                    info_out.declare_type_mismatch(iold, inew);
                    continue;
                }
                if unsafe_difference(cur_old_element, cur_new_element) {
                    info_out.declare_unsafe_distance(iold, inew);
                    continue;
                }
                let Some(old_his_item) = old_his.get(iold) else {
                    continue;
                };
                let dist = old_his_item.distance(&new_his);
                info_out.declare_candidate(iold, inew);
                info_out.output_compare(cur_old_element, cur_new_element, dist);
                // Tie resolution: first one, first served.
                if best_dist > dist {
                    best_iold = Some(iold);
                    best_dist = dist;
                    if best_dist == 0.0 {
                        let sub_image = old_image.sub_view(cur_old_element.region());
                        if sub_image.equals(&cur_new_sub_image) {
                            is_identical = true;
                            break;
                        }
                    }
                }
            }

            if let Some(best_iold) = best_iold {
                if let Some(&best_old_element) = old_elements.get(best_iold) {
                    info_out.declare_match(best_iold, inew, best_dist, is_identical);
                    if is_identical {
                        // Skip "new" if an identical match is found.
                        num_identical += 1;
                    } else {
                        results.push(Results {
                            iold: best_iold,
                            inew,
                            dist: best_dist,
                        });
                    }
                    info_out.output_match(
                        &best_old_element,
                        cur_new_element,
                        is_identical,
                        best_dist,
                    );
                }
            }
        }

        // Populate the matches from the results. To reduce the chance of
        // false-positive matches, statistics on the distances are computed. A
        // match whose distance is an outlier is rejected.
        if !results.is_empty() {
            let mut detector = OutlierDetector::new();
            for result in &results {
                if result.dist > 0.0 {
                    detector.add(result.dist);
                }
            }
            detector.prepare();
            info_out.output_scores(&detector.render_stats());

            let mut accepted_matches = Vec::new();
            for result in &results {
                if detector.decide_outlier(result.dist) > 0 {
                    info_out.declare_outlier(result.iold, result.inew);
                } else if let (Some(&old_element), Some(&new_element)) =
                    (old_elements.get(result.iold), new_elements.get(result.inew))
                {
                    accepted_matches.push(ElementMatch {
                        old_element,
                        new_element,
                    });
                }
            }
            info_out.output_text_grid();
            self.state.set_matches(accepted_matches);
        }

        // The C++ adds the identical matches to the count while matching. Nothing
        // reads the count in between, so it is set once here.
        self.state
            .set_num_identical(self.state.num_identical() + num_identical);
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
