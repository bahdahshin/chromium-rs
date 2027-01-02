// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ui/webui/tab_search/search_handler.{h,cc}`.
//!
//! `SearchHandler` answers `GetRangesIgnoringCaseAndAccents`: for each target
//! it returns the ranges where the search text occurs, matching case
//! insensitively and with asymmetric accents (`kCaseInsensitiveAsymmetricAccents`).
//!
//! The mojom interface `tab_search::mojom::SearchHandler` is generated from
//! `tab_search.mojom`, which no crate has. Its method is the trait
//! [`mojom::SearchHandler`], and `TokenRange` is [`mojom::TokenRange`].
//!
//! `base::i18n::RepeatingStringSearch` is in no crate, so it is the trait
//! [`RepeatingStringSearch`], made by a [`StringSearchFactory`] that the caller
//! supplies.
//!
//! The receiver does not own the handler: it is bound to a small target that
//! holds a `Weak` of it, so that the handler and its receiver do not form a
//! cycle.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_mojom::bindings::{PendingReceiver, Receiver};

/// The parts of `tab_search::mojom` that the handler uses.
pub mod mojom {
    /// `tab_search::mojom::TokenRange`: a range in UTF-16 units.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub struct TokenRange {
        pub start: u32,
        pub length: u32,
    }

    /// `tab_search::mojom::SearchHandler`.
    pub trait SearchHandler {
        /// `GetRangesIgnoringCaseAndAccents(search_text, targets) => (ranges)`.
        /// The callback gets one list of ranges for each target, in order.
        fn get_ranges_ignoring_case_and_accents(
            &self,
            search_text: String,
            targets: Vec<String>,
            callback: Box<dyn FnOnce(Vec<Vec<TokenRange>>)>,
        );
    }
}

/// `base::i18n::RepeatingStringSearch` with
/// `StringSearchSensitivity::kCaseInsensitiveAsymmetricAccents`.
pub trait RepeatingStringSearch {
    /// `NextMatchResult(match_index, match_length)`: the next match as
    /// `(index, length)` in UTF-16 units of the searched text, or `None` when
    /// there is no further match. Matches do not overlap.
    fn next_match_result(&mut self) -> Option<(usize, usize)>;
}

/// Makes the searches for a [`SearchHandler`].
pub trait StringSearchFactory {
    /// `RepeatingStringSearch(find_this, in_this, kCaseInsensitiveAsymmetricAccents)`.
    fn repeating_string_search(
        &self,
        find_this: &[u16],
        in_this: &[u16],
    ) -> Box<dyn RepeatingStringSearch>;
}

/// `SearchHandler`.
pub struct SearchHandler {
    /// `receiver_`: the bound pipe, kept so that the binding lasts as long as
    /// the handler.
    receiver: RefCell<Option<Receiver<dyn mojom::SearchHandler>>>,
    /// The searches that the handler makes for each target.
    searches: Rc<dyn StringSearchFactory>,
}

/// The target that the receiver calls. It holds only a `Weak` handler.
struct ReceiverTarget(Weak<SearchHandler>);

impl mojom::SearchHandler for ReceiverTarget {
    fn get_ranges_ignoring_case_and_accents(
        &self,
        search_text: String,
        targets: Vec<String>,
        callback: Box<dyn FnOnce(Vec<Vec<mojom::TokenRange>>)>,
    ) {
        // If the handler is gone, so is its receiver, and the reply is dropped.
        if let Some(handler) = self.0.upgrade() {
            handler.get_ranges_ignoring_case_and_accents(search_text, targets, callback);
        }
    }
}

/// A `TokenRange` field is `uint32`. A position that does not fit is kept at
/// `u32::MAX`.
fn to_u32(value: usize) -> u32 {
    u32::try_from(value).unwrap_or(u32::MAX)
}

impl SearchHandler {
    /// `SearchHandler(receiver)`: binds `receiver` to the new handler. The
    /// searches come from `searches`, since `base::i18n` is not in any crate.
    pub fn new(
        receiver: PendingReceiver<dyn mojom::SearchHandler>,
        searches: Rc<dyn StringSearchFactory>,
    ) -> Rc<Self> {
        let handler = Rc::new(Self {
            receiver: RefCell::new(None),
            searches,
        });
        let target: Rc<dyn mojom::SearchHandler> = Rc::new(ReceiverTarget(Rc::downgrade(&handler)));
        *handler.receiver.borrow_mut() = Some(receiver.bind(target));
        handler
    }
}

impl mojom::SearchHandler for SearchHandler {
    /// `GetRangesIgnoringCaseAndAccents`. The search text is converted to
    /// UTF-16 as `base::UTF8ToUTF16` does. An empty search text gives an
    /// empty list of ranges for each target.
    fn get_ranges_ignoring_case_and_accents(
        &self,
        search_text: String,
        targets: Vec<String>,
        callback: Box<dyn FnOnce(Vec<Vec<mojom::TokenRange>>)>,
    ) {
        let mut results: Vec<Vec<mojom::TokenRange>> = Vec::with_capacity(targets.len());

        let find_this: Vec<u16> = search_text.encode_utf16().collect();

        if find_this.is_empty() {
            results.resize_with(targets.len(), Vec::new);
            callback(results);
            return;
        }

        for target in &targets {
            let in_this: Vec<u16> = target.encode_utf16().collect();
            let mut search = self.searches.repeating_string_search(&find_this, &in_this);

            let mut ranges = Vec::new();
            while let Some((match_index, match_length)) = search.next_match_result() {
                ranges.push(mojom::TokenRange {
                    start: to_u32(match_index),
                    length: to_u32(match_length),
                });
            }
            results.push(ranges);
        }

        callback(results);
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use chromium_base::task::TaskQueue;
    use chromium_mojom::bindings::{pipe, Remote};

    use super::mojom::TokenRange;
    use super::*;

    /// A test-only search for the characters that the tests use. It compares
    /// the text with the lower-case folding of `char::to_lowercase`. A query
    /// letter without an accent matches any accent, and a query letter with an
    /// accent matches only the same accent. Only the accented Latin letters of
    /// the table below are decomposed.
    fn decompose(c: char) -> (char, Option<char>) {
        match c {
            'á' => ('a', Some('\u{301}')),
            'à' => ('a', Some('\u{300}')),
            'â' => ('a', Some('\u{302}')),
            'ä' => ('a', Some('\u{308}')),
            'é' => ('e', Some('\u{301}')),
            'è' => ('e', Some('\u{300}')),
            'ê' => ('e', Some('\u{302}')),
            'ë' => ('e', Some('\u{308}')),
            'í' => ('i', Some('\u{301}')),
            'ì' => ('i', Some('\u{300}')),
            'ó' => ('o', Some('\u{301}')),
            'ò' => ('o', Some('\u{300}')),
            'ô' => ('o', Some('\u{302}')),
            'ö' => ('o', Some('\u{308}')),
            'ú' => ('u', Some('\u{301}')),
            'ù' => ('u', Some('\u{300}')),
            'û' => ('u', Some('\u{302}')),
            'ü' => ('u', Some('\u{308}')),
            'ç' => ('c', Some('\u{327}')),
            'ñ' => ('n', Some('\u{303}')),
            other => (other, None),
        }
    }

    fn fold(c: char) -> (char, Option<char>) {
        let lower = c.to_lowercase().next().unwrap_or(c);
        decompose(lower)
    }

    /// The characters of `text` with their offsets in UTF-16 units and their
    /// lengths in UTF-16 units.
    fn chars_with_offsets(text: &[u16]) -> Vec<(usize, usize, char)> {
        let s = String::from_utf16_lossy(text);
        let mut offset = 0;
        let mut out = Vec::new();
        for c in s.chars() {
            let len = c.len_utf16();
            out.push((offset, len, c));
            offset += len;
        }
        out
    }

    struct ReferenceSearch {
        find_this: Vec<(char, Option<char>)>,
        text: Vec<(usize, usize, char)>,
        position: usize,
    }

    impl RepeatingStringSearch for ReferenceSearch {
        fn next_match_result(&mut self) -> Option<(usize, usize)> {
            let m = self.find_this.len();
            while self.position + m <= self.text.len() {
                let start = self.position;
                let matched = self.find_this.iter().enumerate().all(|(k, &(q, qa))| {
                    let (t, ta) = fold(self.text[start + k].2);
                    q == t
                        && match qa {
                            Some(accent) => ta == Some(accent),
                            None => true,
                        }
                });
                if matched {
                    let (offset, _, _) = self.text[start];
                    let (last_offset, last_len, _) = self.text[start + m - 1];
                    self.position = start + m;
                    return Some((offset, last_offset + last_len - offset));
                }
                self.position += 1;
            }
            None
        }
    }

    struct ReferenceSearchFactory;

    impl StringSearchFactory for ReferenceSearchFactory {
        fn repeating_string_search(
            &self,
            find_this: &[u16],
            in_this: &[u16],
        ) -> Box<dyn RepeatingStringSearch> {
            let find_this = String::from_utf16_lossy(find_this)
                .chars()
                .map(fold)
                .collect();
            Box::new(ReferenceSearch {
                find_this,
                text: chars_with_offsets(in_this),
                position: 0,
            })
        }
    }

    /// Sends `GetRangesIgnoringCaseAndAccents` through a pipe and runs the
    /// queue until the reply has come back.
    fn get_ranges(search_text: &str, targets: &[&str]) -> Vec<Vec<TokenRange>> {
        let queue = TaskQueue::default();
        let (pending_remote, pending_receiver) = pipe::<dyn mojom::SearchHandler>(&queue);
        let _handler = SearchHandler::new(pending_receiver, Rc::new(ReferenceSearchFactory));
        let remote: Remote<dyn mojom::SearchHandler> = pending_remote.bind();

        let reply: Rc<RefCell<Option<Vec<Vec<TokenRange>>>>> = Rc::new(RefCell::new(None));
        let sink = Rc::clone(&reply);
        let text = search_text.to_string();
        let targets: Vec<String> = targets.iter().map(|t| t.to_string()).collect();
        remote.call(move |handler| {
            handler.get_ranges_ignoring_case_and_accents(
                text,
                targets,
                Box::new(move |ranges| *sink.borrow_mut() = Some(ranges)),
            );
        });
        queue.run_until_idle();

        let ranges = reply.borrow_mut().take();
        ranges.unwrap_or_default()
    }

    #[test]
    fn get_ranges_ignoring_case_and_accents_empty() {
        let ranges = get_ranges("", &["test", "hello"]);

        assert_eq!(2, ranges.len());
        assert!(ranges[0].is_empty());
        assert!(ranges[1].is_empty());
    }

    #[test]
    fn get_ranges_ignoring_case_and_accents_match() {
        let ranges = get_ranges("cafe", &["Café de Paris", "No match", "Café and café"]);

        assert_eq!(3, ranges.len());
        assert_eq!(1, ranges[0].len());
        assert_eq!(0, ranges[0][0].start);
        assert_eq!(4, ranges[0][0].length);

        assert!(ranges[1].is_empty());

        assert_eq!(2, ranges[2].len());
        assert_eq!(0, ranges[2][0].start);
        assert_eq!(4, ranges[2][0].length);
        assert_eq!(9, ranges[2][1].start);
        assert_eq!(4, ranges[2][1].length);
    }

    // The handler always passes the asymmetric mode, so the test does not need
    // `base::i18n::kAsymmetricDiacriticStringSearch`, which the handler does not read.
    #[test]
    fn get_ranges_asymmetric_diacritics() {
        let ranges = get_ranges(
            "café",
            &["cafe de Paris", "Café de Paris", "cafè", "Café and café"],
        );

        assert_eq!(4, ranges.len());
        assert!(ranges[0].is_empty());

        assert_eq!(1, ranges[1].len());
        assert_eq!(0, ranges[1][0].start);
        assert_eq!(4, ranges[1][0].length);

        assert!(ranges[2].is_empty());

        assert_eq!(2, ranges[3].len());
        assert_eq!(0, ranges[3][0].start);
        assert_eq!(4, ranges[3][0].length);
        assert_eq!(9, ranges[3][1].start);
        assert_eq!(4, ranges[3][1].length);
    }

    #[test]
    fn handler_is_dropped_before_reply_is_sent() {
        let queue = TaskQueue::default();
        let (pending_remote, pending_receiver) = pipe::<dyn mojom::SearchHandler>(&queue);
        let handler = SearchHandler::new(pending_receiver, Rc::new(ReferenceSearchFactory));
        let remote: Remote<dyn mojom::SearchHandler> = pending_remote.bind();
        drop(handler);

        let called = Rc::new(RefCell::new(false));
        let flag = Rc::clone(&called);
        remote.call(move |h| {
            h.get_ranges_ignoring_case_and_accents(
                "a".to_string(),
                vec!["a".to_string()],
                Box::new(move |_| *flag.borrow_mut() = true),
            );
        });
        queue.run_until_idle();
        assert!(!*called.borrow());
    }
}
