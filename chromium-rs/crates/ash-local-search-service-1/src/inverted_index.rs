// Copyright 2020 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The inverted index with TF-IDF ranking (inverted_index.h/.cc).
//!
//! The C++ class runs its expensive work on a thread pool and replies on the
//! main sequence. Here both run on one [`TaskQueue`]: work is posted to it, and
//! the reply is posted back to it when the work is done. Callbacks run when the
//! queue runs, as in C++.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use chromium_base::task::TaskQueue;

use crate::analyzer::Analyzer;
use crate::search_utils::{relevance_coefficient, sort_results};
use crate::shared_structs::{Result, Token, U16String, WeightedPosition};

/// A list of weighted positions of one term in one document.
pub type Posting = Vec<WeightedPosition>;

/// A map from document id to posting.
pub type PostingList = HashMap<String, Posting>;

/// Document id, the term's positions, and the term's TF-IDF score.
pub type TfidfResult = (String, Posting, f32);

/// A map from document id to the number of terms in the document.
pub type DocLength = HashMap<String, u32>;

/// A map from term to its posting list.
pub type Dictionary = HashMap<U16String, PostingList>;

/// A set of terms.
pub type TermSet = HashSet<U16String>;

/// TF-IDF scores keyed by term.
pub type TfidfCache = HashMap<U16String, Vec<TfidfResult>>;

/// Document length, dictionary and terms to update.
pub type DocumentStateVariables = (DocLength, Dictionary, TermSet);

/// Documents to add or update. A document with no tokens is deleted.
pub type DocumentToUpdate = Vec<(String, Vec<Token>)>;

/// The state of the index. The C++ members are the same fields.
struct State {
    /// The C++ code never sets this after construction. See the crate docs.
    is_index_built: bool,
    terms_to_be_updated: TermSet,
    doc_length: DocLength,
    dictionary: Dictionary,
    tfidf_cache: TfidfCache,
    documents_to_update: DocumentToUpdate,
    num_docs_from_last_update: u32,
}

/// A handle to an inverted index. Clones share the same index, which lets the
/// posted replies reach it.
#[derive(Clone)]
pub struct InvertedIndex {
    state: Rc<RefCell<State>>,
    background: TaskQueue,
}

/// Returns the TF-IDF score of each document that contains the term.
fn calculate_tfidf(postings: &PostingList, doc_length: &DocLength) -> Vec<TfidfResult> {
    let mut results = Vec::with_capacity(postings.len());
    // Weights are not applied to idf, because the effect is likely small.
    let idf = (1.0 + ((1.0 + doc_length.len() as f64) / (1.0 + postings.len() as f64)).ln()) as f32;

    for (docid, posting) in postings {
        // A term with a low weight in a document should count for fewer
        // occurrences. The document length is not weighted, for speed.
        let effective_term_occ: f64 = posting.iter().fold(0.0, |sum, wp| sum + wp.weight);
        // The C++ code uses `at`, which throws for a missing document. That
        // cannot happen while the index is consistent, so 0 is used here.
        let length = doc_length.get(docid).copied().unwrap_or(0);
        let tf = (effective_term_occ / f64::from(length)) as f32;
        results.push((docid.clone(), posting.clone(), tf * idf));
    }
    results
}

/// Builds the TF-IDF cache. If the number of documents has not changed since
/// the last build, only the terms in `terms_to_be_updated` are recomputed.
/// Otherwise every term is recomputed.
fn build_tfidf(
    num_docs_from_last_update: u32,
    doc_length: &DocLength,
    dictionary: &Dictionary,
    terms_to_be_updated: &TermSet,
    mut new_cache: TfidfCache,
) -> TfidfCache {
    if u64::from(num_docs_from_last_update) == doc_length.len() as u64 {
        for term in terms_to_be_updated {
            match dictionary.get(term) {
                Some(postings) => {
                    new_cache.insert(term.clone(), calculate_tfidf(postings, doc_length));
                }
                None => {
                    new_cache.remove(term);
                }
            }
        }
    } else {
        new_cache.clear();
        for (term, postings) in dictionary {
            new_cache.insert(term.clone(), calculate_tfidf(postings, doc_length));
        }
    }
    new_cache
}

/// Removes a document from the state if it exists. Returns true if the
/// document was removed from the postings.
fn remove_document_if_exist(
    document_id: &str,
    doc_length: &mut DocLength,
    dictionary: &mut Dictionary,
    terms_to_be_updated: &mut TermSet,
) -> bool {
    if doc_length.remove(document_id).is_none() {
        return false;
    }
    let mut document_removed = false;
    // Drops a term whose posting list is empty.
    dictionary.retain(|term, postings| {
        if postings.remove(document_id).is_some() {
            terms_to_be_updated.insert(term.clone());
            document_removed = true;
        }
        !postings.is_empty()
    });
    document_removed
}

/// Applies the documents to the state. Returns the new state and the number of
/// documents that were deleted.
fn update_document_state_variables(
    documents_to_update: DocumentToUpdate,
    mut doc_length: DocLength,
    mut dictionary: Dictionary,
    mut terms_to_be_updated: TermSet,
) -> (DocumentStateVariables, u32) {
    let mut num_deleted = 0u32;
    for (document_id, tokens) in documents_to_update {
        let mut is_deleted = remove_document_if_exist(
            &document_id,
            &mut doc_length,
            &mut dictionary,
            &mut terms_to_be_updated,
        );

        // A document with content is updated, not deleted.
        if !tokens.is_empty() {
            is_deleted = false;
            let doc_len = doc_length.entry(document_id.clone()).or_insert(0);
            for token in tokens {
                // The C++ sum is done in uint32, so it wraps.
                *doc_len = doc_len.wrapping_add(token.positions.len() as u32);
                dictionary
                    .entry(token.content.clone())
                    .or_default()
                    .insert(document_id.clone(), token.positions);
                terms_to_be_updated.insert(token.content);
            }
        }
        if is_deleted {
            num_deleted += 1;
        }
    }

    ((doc_length, dictionary, terms_to_be_updated), num_deleted)
}

impl InvertedIndex {
    /// `background` runs the index work and the replies.
    pub fn new(background: TaskQueue) -> Self {
        InvertedIndex {
            state: Rc::new(RefCell::new(State {
                is_index_built: true,
                terms_to_be_updated: TermSet::new(),
                doc_length: DocLength::new(),
                dictionary: Dictionary::new(),
                tfidf_cache: TfidfCache::new(),
                documents_to_update: DocumentToUpdate::new(),
                num_docs_from_last_update: 0,
            })),
            background,
        }
    }

    /// Returns the document ids and positions of a term.
    pub fn find_term(&self, term: &[u16]) -> PostingList {
        self.state
            .borrow()
            .dictionary
            .get(term)
            .cloned()
            .unwrap_or_default()
    }

    /// Returns the documents that approximately match one or more of `terms`,
    /// ranked by score. The score of a document is the sum, over its matching
    /// terms, of the TF-IDF score times the match relevance.
    pub fn find_matching_documents_approximately(
        &self,
        terms: &TermSet,
        prefix_threshold: f64,
        block_threshold: f64,
        analyzer: &dyn Analyzer,
    ) -> Vec<Result> {
        let state = self.state.borrow();
        let prefix_threshold = prefix_threshold as f32;
        let block_threshold = block_threshold as f32;

        // Keyed by document id: the score, and the positions of all the
        // matching terms.
        let mut matching_docs: HashMap<String, (f64, Posting)> = HashMap::new();
        for (index_term, tfidf_results) in &state.tfidf_cache {
            for term in terms {
                let relevance = relevance_coefficient(
                    term,
                    index_term,
                    prefix_threshold,
                    block_threshold,
                    |query, text| analyzer.block_match(query, text),
                );
                if relevance > 0.0 {
                    // Every document with this index term gets the term's score.
                    for (docid, posting, tfidf) in tfidf_results {
                        let entry = matching_docs.entry(docid.clone()).or_default();
                        // The product is a float, then it is added to the double score.
                        entry.0 += f64::from(tfidf * relevance);
                        entry.1.extend(posting.iter().cloned());
                    }
                    // Other query terms are not needed for this index term.
                    break;
                }
            }
        }

        let mut sorted_matching_docs: Vec<Result> = matching_docs
            .into_iter()
            .map(|(id, (score, postings))| {
                // The weights are not part of the search results.
                let positions = postings.into_iter().map(|wp| wp.position).collect();
                Result::new(id, score, positions)
            })
            .collect();
        sort_results(&mut sorted_matching_docs);
        sorted_matching_docs
    }

    /// Adds documents to the index. A document that is already indexed is
    /// replaced. Nothing happens, and the callback is never run, if `documents`
    /// is empty.
    pub fn add_documents(&self, documents: DocumentToUpdate, callback: Box<dyn FnOnce()>) {
        if documents.is_empty() {
            return;
        }
        self.post_update(documents, Box::new(move |_num_deleted| callback()));
    }

    /// Removes documents. Documents that are not in the index are ignored. The
    /// callback gets the number of documents that were removed.
    pub fn remove_documents(&self, document_ids: &[String], callback: Box<dyn FnOnce(u32)>) {
        let documents = document_ids
            .iter()
            .map(|id| (id.clone(), Vec::new()))
            .collect();
        self.post_update(documents, callback);
    }

    /// Adds, replaces or removes documents. A document with no tokens is
    /// removed. The callback gets the number of documents that were removed.
    pub fn update_documents(&self, documents: DocumentToUpdate, callback: Box<dyn FnOnce(u32)>) {
        self.post_update(documents, callback);
    }

    /// Returns the cached TF-IDF scores of a term. The cache is up to date only
    /// after [`InvertedIndex::build_inverted_index`] has completed.
    pub fn get_tfidf(&self, term: &[u16]) -> Vec<TfidfResult> {
        self.state
            .borrow()
            .tfidf_cache
            .get(term)
            .cloned()
            .unwrap_or_default()
    }

    /// Rebuilds the TF-IDF cache in the background. While the build runs, the
    /// cache is held by the build and is empty for queries.
    pub fn build_inverted_index(&self, callback: Box<dyn FnOnce()>) {
        let (num_docs, doc_length, dictionary, terms, cache) = {
            let mut state = self.state.borrow_mut();
            (
                state.num_docs_from_last_update,
                state.doc_length.clone(),
                state.dictionary.clone(),
                std::mem::take(&mut state.terms_to_be_updated),
                std::mem::take(&mut state.tfidf_cache),
            )
        };
        let index = self.clone();
        self.background.post(move || {
            let new_cache = build_tfidf(num_docs, &doc_length, &dictionary, &terms, cache);
            let reply = index.clone();
            index
                .background
                .post(move || reply.on_build_tfidf_complete(new_cache, callback));
        });
    }

    /// Removes all data from the index. The document count stays the same until
    /// the clear completes, as in C++.
    pub fn clear_inverted_index(&self, callback: Box<dyn FnOnce()>) {
        let (documents, dictionary, terms, cache) = {
            let mut state = self.state.borrow_mut();
            (
                std::mem::take(&mut state.documents_to_update),
                std::mem::take(&mut state.dictionary),
                std::mem::take(&mut state.terms_to_be_updated),
                std::mem::take(&mut state.tfidf_cache),
            )
        };
        let index = self.clone();
        self.background.post(move || {
            // The clear runs in the background, like the C++ `ClearData`.
            let (dictionary, terms, cache) = clear_data(documents, dictionary, terms, cache);
            let reply = index.clone();
            index
                .background
                .post(move || reply.on_data_cleared(dictionary, terms, cache, callback));
        });
    }

    /// Returns true if the TF-IDF cache is up to date. As in C++, this is never
    /// set back to true after construction, so it is always true.
    pub fn is_inverted_index_built(&self) -> bool {
        self.state.borrow().is_index_built
    }

    /// Returns the number of documents in the index.
    pub fn number_documents(&self) -> u64 {
        self.state.borrow().doc_length.len() as u64
    }

    /// Takes the state that an update works on. The index is empty until the
    /// reply puts it back.
    fn take_document_state(&self) -> DocumentStateVariables {
        let mut state = self.state.borrow_mut();
        (
            std::mem::take(&mut state.doc_length),
            std::mem::take(&mut state.dictionary),
            std::mem::take(&mut state.terms_to_be_updated),
        )
    }

    /// Runs an update in the background, then rebuilds the cache and calls
    /// `on_done` with the number of documents removed.
    fn post_update(&self, documents: DocumentToUpdate, on_done: Box<dyn FnOnce(u32)>) {
        let (doc_length, dictionary, terms) = self.take_document_state();
        let index = self.clone();
        self.background.post(move || {
            let (variables, num_deleted) =
                update_document_state_variables(documents, doc_length, dictionary, terms);
            let reply = index.clone();
            index
                .background
                .post(move || reply.on_update_documents_complete(variables, num_deleted, on_done));
        });
    }

    fn on_build_tfidf_complete(&self, new_cache: TfidfCache, callback: Box<dyn FnOnce()>) {
        {
            let mut state = self.state.borrow_mut();
            state.num_docs_from_last_update = state.doc_length.len() as u32;
            state.tfidf_cache = new_cache;
        }
        callback();
    }

    fn on_update_documents_complete(
        &self,
        variables: DocumentStateVariables,
        num_deleted: u32,
        callback: Box<dyn FnOnce(u32)>,
    ) {
        self.put_back(variables);
        self.build_inverted_index(Box::new(move || callback(num_deleted)));
    }

    fn on_data_cleared(
        &self,
        dictionary: Dictionary,
        terms: TermSet,
        cache: TfidfCache,
        callback: Box<dyn FnOnce()>,
    ) {
        {
            let mut state = self.state.borrow_mut();
            state.doc_length = DocLength::new();
            state.dictionary = dictionary;
            state.terms_to_be_updated = terms;
            state.tfidf_cache = cache;
            state.num_docs_from_last_update = 0;
        }
        callback();
    }

    /// Puts the state taken by an update back into the index.
    fn put_back(&self, variables: DocumentStateVariables) {
        let (doc_length, dictionary, terms) = variables;
        let mut state = self.state.borrow_mut();
        state.doc_length = doc_length;
        state.dictionary = dictionary;
        state.terms_to_be_updated = terms;
    }
}

/// Empties the data of the index. Returns the cleared dictionary, terms and cache.
fn clear_data(
    mut documents_to_update: DocumentToUpdate,
    mut dictionary: Dictionary,
    mut terms: TermSet,
    mut cache: TfidfCache,
) -> (Dictionary, TermSet, TfidfCache) {
    documents_to_update.clear();
    dictionary.clear();
    terms.clear();
    cache.clear();
    (dictionary, terms, cache)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analyzer::WordSpan;
    use crate::shared_structs::Position;
    use std::cell::Cell;

    const DEFAULT_WEIGHT: f64 = 1.0;

    fn utf16(s: &str) -> U16String {
        s.encode_utf16().collect()
    }

    fn wp(weight: f64, content_id: &str, start: u32, length: u32) -> WeightedPosition {
        WeightedPosition::new(weight, Position::new(content_id, start, length))
    }

    fn token(term: &str, positions: Vec<WeightedPosition>) -> Token {
        Token::new(utf16(term), positions)
    }

    /// Stands in for the sequence matcher. With thresholds of 1.0 the tests
    /// only need a block match of 1.0 for identical single-letter terms and 0.0
    /// otherwise, and that is what this returns. The other methods are not
    /// used by these tests.
    struct ExactAnalyzer;

    impl Analyzer for ExactAnalyzer {
        fn split_words(&self, _text: &[u16], _camel_case: bool) -> Vec<WordSpan> {
            Vec::new()
        }
        fn normalize_non_ascii(&self, word: &[u16], _remove_hyphen: bool) -> Vec<u16> {
            word.to_vec()
        }
        fn block_match(&self, query: &[u16], text: &[u16]) -> f32 {
            if query == text {
                1.0
            } else {
                0.0
            }
        }
        fn fuzzy_relevance(&self, _query: &[u16], _tag: &[u16]) -> f64 {
            0.0
        }
    }

    /// Same formula as `TfIdfScore` in test_utils.cc.
    fn tf_idf_score(
        num_docs: usize,
        num_docs_with_term: usize,
        weighted_num_term_occurrence_in_doc: f32,
        doc_length: usize,
    ) -> f32 {
        let idf = (1.0 + ((1.0 + num_docs as f64) / (1.0 + num_docs_with_term as f64)).ln()) as f32;
        let tf = weighted_num_term_occurrence_in_doc / doc_length as f32;
        tf * idf
    }

    /// `std::roundf(score * 100) / 100`, as in the C++ test helper.
    fn round2(score: f32) -> f32 {
        (score * 100.0).round() / 100.0
    }

    /// The scores of the results, rounded to two decimals, sorted.
    fn scores_of(results: &[TfidfResult]) -> Vec<f32> {
        let mut scores: Vec<f32> = results.iter().map(|r| round2(r.2)).collect();
        scores.sort_by(|a, b| a.total_cmp(b));
        scores
    }

    fn sorted(mut scores: Vec<f32>) -> Vec<f32> {
        scores.sort_by(|a, b| a.total_cmp(b));
        scores
    }

    /// Same as `InvertedIndexTest::SetUp`. The fixture is set up directly,
    /// without going through AddDocuments.
    fn fixture() -> (TaskQueue, InvertedIndex) {
        let queue = TaskQueue::default();
        let index = InvertedIndex::new(queue.clone());
        {
            let mut state = index.state.borrow_mut();
            state.doc_length = DocLength::from([("doc1".to_owned(), 8), ("doc2".to_owned(), 6)]);

            let mut a = PostingList::new();
            a.insert(
                "doc1".to_owned(),
                vec![
                    wp(DEFAULT_WEIGHT, "header", 1, 1),
                    wp(DEFAULT_WEIGHT, "header", 3, 1),
                    wp(DEFAULT_WEIGHT, "body", 5, 1),
                    wp(DEFAULT_WEIGHT, "body", 7, 1),
                ],
            );
            a.insert(
                "doc2".to_owned(),
                vec![
                    wp(DEFAULT_WEIGHT, "header", 2, 1),
                    wp(DEFAULT_WEIGHT, "header", 4, 1),
                ],
            );
            state.dictionary.insert(utf16("A"), a);

            let mut b = PostingList::new();
            b.insert(
                "doc1".to_owned(),
                vec![
                    wp(DEFAULT_WEIGHT, "header", 2, 1),
                    wp(DEFAULT_WEIGHT, "body", 4, 1),
                    wp(DEFAULT_WEIGHT, "header", 6, 1),
                    wp(DEFAULT_WEIGHT, "body", 8, 1),
                ],
            );
            state.dictionary.insert(utf16("B"), b);

            let mut c = PostingList::new();
            c.insert(
                "doc2".to_owned(),
                vec![
                    wp(DEFAULT_WEIGHT, "header", 1, 1),
                    wp(DEFAULT_WEIGHT, "body", 3, 1),
                    wp(DEFAULT_WEIGHT, "header", 5, 1),
                    wp(DEFAULT_WEIGHT, "body", 7, 1),
                ],
            );
            state.dictionary.insert(utf16("C"), c);

            state.terms_to_be_updated.insert(utf16("A"));
            state.terms_to_be_updated.insert(utf16("B"));
            state.terms_to_be_updated.insert(utf16("C"));

            // The docs were not added through AddDocuments, so this is set by hand.
            state.is_index_built = false;
        }
        (queue, index)
    }

    fn add_documents_and_check(queue: &TaskQueue, index: &InvertedIndex, docs: DocumentToUpdate) {
        let done = Rc::new(Cell::new(false));
        let flag = done.clone();
        index.add_documents(docs, Box::new(move || flag.set(true)));
        queue.run_until_idle();
        assert!(done.get());
    }

    fn remove_documents_and_check(
        queue: &TaskQueue,
        index: &InvertedIndex,
        doc_ids: &[&str],
        expect_num_deleted: u32,
    ) {
        let done = Rc::new(Cell::new(false));
        let num_deleted = Rc::new(Cell::new(0u32));
        let (flag, count) = (done.clone(), num_deleted.clone());
        let ids: Vec<String> = doc_ids.iter().map(|s| (*s).to_owned()).collect();
        index.remove_documents(
            &ids,
            Box::new(move |n| {
                flag.set(true);
                count.set(n);
            }),
        );
        queue.run_until_idle();
        assert!(done.get());
        assert_eq!(num_deleted.get(), expect_num_deleted);
    }

    fn update_documents_and_check(
        queue: &TaskQueue,
        index: &InvertedIndex,
        docs: DocumentToUpdate,
        expect_num_deleted: u32,
    ) {
        let done = Rc::new(Cell::new(false));
        let num_deleted = Rc::new(Cell::new(0u32));
        let (flag, count) = (done.clone(), num_deleted.clone());
        index.update_documents(
            docs,
            Box::new(move |n| {
                flag.set(true);
                count.set(n);
            }),
        );
        queue.run_until_idle();
        assert!(done.get());
        assert_eq!(num_deleted.get(), expect_num_deleted);
    }

    fn clear_inverted_index_and_check(queue: &TaskQueue, index: &InvertedIndex) {
        let done = Rc::new(Cell::new(false));
        let flag = done.clone();
        index.clear_inverted_index(Box::new(move || flag.set(true)));
        queue.run_until_idle();
        assert!(done.get());
    }

    fn build_inverted_index_and_check(queue: &TaskQueue, index: &InvertedIndex) {
        let done = Rc::new(Cell::new(false));
        let flag = done.clone();
        index.build_inverted_index(Box::new(move || flag.set(true)));
        queue.run_until_idle();
        assert!(done.get());
    }

    /// Finds the TF-IDF score and posting size of `docid` for `term`.
    fn tfidf_for_doc_id(index: &InvertedIndex, term: &str, docid: &str) -> Option<(f32, usize)> {
        index
            .get_tfidf(&utf16(term))
            .into_iter()
            .find(|r| r.0 == docid)
            .map(|r| (r.2, r.1.len()))
    }

    #[test]
    fn find_term_test() {
        let (_queue, index) = fixture();
        let result = index.find_term(&utf16("A"));
        assert_eq!(result.len(), 2);
        let doc1 = &result["doc1"];
        assert_eq!(doc1[0].weight, DEFAULT_WEIGHT);
        assert_eq!(doc1[0].position.start, 1);
        assert_eq!(doc1[1].weight, DEFAULT_WEIGHT);
        assert_eq!(doc1[1].position.start, 3);
        assert_eq!(doc1[2].weight, DEFAULT_WEIGHT);
        assert_eq!(doc1[2].position.start, 5);
        assert_eq!(doc1[3].weight, DEFAULT_WEIGHT);
        assert_eq!(doc1[3].position.start, 7);

        let doc2 = &result["doc2"];
        assert_eq!(doc2[0].weight, DEFAULT_WEIGHT);
        assert_eq!(doc2[0].position.start, 2);
        assert_eq!(doc2[1].weight, DEFAULT_WEIGHT);
        assert_eq!(doc2[1].position.start, 4);
    }

    #[test]
    fn add_new_document_test() {
        let (queue, index) = fixture();
        let a = utf16("A");
        let d = utf16("D");

        add_documents_and_check(
            &queue,
            &index,
            vec![(
                "doc3".to_owned(),
                vec![
                    token(
                        "A",
                        vec![
                            wp(DEFAULT_WEIGHT, "header", 1, 1),
                            wp(DEFAULT_WEIGHT / 2.0, "body", 2, 1),
                            wp(DEFAULT_WEIGHT, "header", 4, 1),
                        ],
                    ),
                    token(
                        "D",
                        vec![
                            wp(DEFAULT_WEIGHT, "header", 3, 1),
                            wp(DEFAULT_WEIGHT / 2.0, "body", 5, 1),
                        ],
                    ),
                ],
            )],
        );

        assert_eq!(index.state.borrow().doc_length["doc3"], 5);

        // Find "A". doc1 and doc2 still have it from the fixture.
        let result = index.find_term(&a);
        assert_eq!(result.len(), 3);
        let doc3 = &result["doc3"];
        assert_eq!(doc3.len(), 3);
        assert_eq!(doc3[0].weight, DEFAULT_WEIGHT);
        assert_eq!(doc3[0].position.start, 1);
        assert_eq!(doc3[1].weight, DEFAULT_WEIGHT / 2.0);
        assert_eq!(doc3[1].position.start, 2);
        assert_eq!(doc3[2].weight, DEFAULT_WEIGHT);
        assert_eq!(doc3[2].position.start, 4);

        // Find "D".
        let result = index.find_term(&d);
        assert_eq!(result.len(), 1);
        let doc3 = &result["doc3"];
        assert_eq!(doc3.len(), 2);
        assert_eq!(doc3[0].weight, DEFAULT_WEIGHT);
        assert_eq!(doc3[0].position.start, 3);
        assert_eq!(doc3[1].weight, DEFAULT_WEIGHT / 2.0);
        assert_eq!(doc3[1].position.start, 5);

        // Add multiple documents.
        add_documents_and_check(
            &queue,
            &index,
            vec![
                (
                    "doc4".to_owned(),
                    vec![
                        token(
                            "E",
                            vec![
                                wp(DEFAULT_WEIGHT, "header", 1, 1),
                                wp(DEFAULT_WEIGHT / 2.0, "body", 2, 1),
                                wp(DEFAULT_WEIGHT, "header", 4, 1),
                            ],
                        ),
                        token(
                            "F",
                            vec![
                                wp(DEFAULT_WEIGHT, "header", 3, 1),
                                wp(DEFAULT_WEIGHT / 2.0, "body", 5, 1),
                            ],
                        ),
                    ],
                ),
                (
                    "doc5".to_owned(),
                    vec![
                        token(
                            "E",
                            vec![
                                wp(DEFAULT_WEIGHT, "header", 1, 1),
                                wp(DEFAULT_WEIGHT / 2.0, "body", 2, 1),
                                wp(DEFAULT_WEIGHT, "header", 4, 1),
                            ],
                        ),
                        token(
                            "G",
                            vec![
                                wp(DEFAULT_WEIGHT, "header", 3, 1),
                                wp(DEFAULT_WEIGHT / 2.0, "body", 5, 1),
                            ],
                        ),
                    ],
                ),
            ],
        );

        // Find "E".
        assert_eq!(index.find_term(&utf16("E")).len(), 2);
        // Find "F".
        assert_eq!(index.find_term(&utf16("F")).len(), 1);
    }

    #[test]
    fn replace_document_test() {
        let (queue, index) = fixture();
        let a = utf16("A");
        let d = utf16("D");

        add_documents_and_check(
            &queue,
            &index,
            vec![(
                "doc1".to_owned(),
                vec![
                    token(
                        "A",
                        vec![
                            wp(DEFAULT_WEIGHT, "header", 1, 1),
                            wp(DEFAULT_WEIGHT / 4.0, "body", 2, 1),
                            wp(DEFAULT_WEIGHT / 2.0, "header", 4, 1),
                        ],
                    ),
                    token(
                        "D",
                        vec![
                            wp(DEFAULT_WEIGHT / 3.0, "header", 3, 1),
                            wp(DEFAULT_WEIGHT / 5.0, "body", 5, 1),
                        ],
                    ),
                ],
            )],
        );

        assert_eq!(index.state.borrow().doc_length["doc1"], 5);
        assert_eq!(index.state.borrow().doc_length["doc2"], 6);

        // Find "A".
        let result = index.find_term(&a);
        assert_eq!(result.len(), 2);
        let doc1 = &result["doc1"];
        assert_eq!(doc1.len(), 3);
        assert_eq!(doc1[0].weight, DEFAULT_WEIGHT);
        assert_eq!(doc1[0].position.start, 1);
        assert_eq!(doc1[1].weight, DEFAULT_WEIGHT / 4.0);
        assert_eq!(doc1[1].position.start, 2);
        assert_eq!(doc1[2].weight, DEFAULT_WEIGHT / 2.0);
        assert_eq!(doc1[2].position.start, 4);

        // Find "B".
        assert_eq!(index.find_term(&utf16("B")).len(), 0);

        // Find "D".
        let result = index.find_term(&d);
        assert_eq!(result.len(), 1);
        let doc1 = &result["doc1"];
        assert_eq!(doc1.len(), 2);
        assert_eq!(doc1[0].weight, DEFAULT_WEIGHT / 3.0);
        assert_eq!(doc1[0].position.start, 3);
        assert_eq!(doc1[1].weight, DEFAULT_WEIGHT / 5.0);
        assert_eq!(doc1[1].position.start, 5);
    }

    #[test]
    fn remove_document_test() {
        let (queue, index) = fixture();
        assert_eq!(index.state.borrow().dictionary.len(), 3);
        assert_eq!(index.state.borrow().doc_length.len(), 2);

        remove_documents_and_check(&queue, &index, &["doc1"], 1);

        assert_eq!(index.state.borrow().dictionary.len(), 2);
        assert_eq!(index.state.borrow().doc_length.len(), 1);
        assert_eq!(index.state.borrow().doc_length["doc2"], 6);

        // Find "A".
        let result = index.find_term(&utf16("A"));
        assert_eq!(result.len(), 1);
        let doc2 = &result["doc2"];
        assert_eq!(doc2.len(), 2);
        assert_eq!(doc2[0].weight, DEFAULT_WEIGHT);
        assert_eq!(doc2[0].position.start, 2);
        assert_eq!(doc2[1].weight, DEFAULT_WEIGHT);
        assert_eq!(doc2[1].position.start, 4);

        // Find "B".
        assert_eq!(index.find_term(&utf16("B")).len(), 0);

        // Find "C".
        let result = index.find_term(&utf16("C"));
        assert_eq!(result.len(), 1);
        let doc2 = &result["doc2"];
        assert_eq!(doc2.len(), 4);
        assert_eq!(doc2[0].position.start, 1);
        assert_eq!(doc2[1].position.start, 3);
        assert_eq!(doc2[2].position.start, 5);
        assert_eq!(doc2[3].position.start, 7);

        // Removes several documents, but only "doc2" is in the index.
        remove_documents_and_check(&queue, &index, &["doc1", "doc2", "doc3"], 1);
        assert_eq!(index.state.borrow().dictionary.len(), 0);
        assert_eq!(index.state.borrow().doc_length.len(), 0);
    }

    #[test]
    fn update_index_test() {
        let (queue, index) = fixture();
        assert_eq!(index.state.borrow().tfidf_cache.len(), 0);
        build_inverted_index_and_check(&queue, &index);
        assert_eq!(index.state.borrow().tfidf_cache.len(), 3);

        // Replaces "doc1".
        add_documents_and_check(
            &queue,
            &index,
            vec![(
                "doc1".to_owned(),
                vec![
                    token(
                        "A",
                        vec![
                            wp(DEFAULT_WEIGHT / 2.0, "header", 1, 1),
                            wp(DEFAULT_WEIGHT / 4.0, "body", 2, 1),
                            wp(DEFAULT_WEIGHT / 2.0, "header", 4, 1),
                        ],
                    ),
                    token(
                        "D",
                        vec![
                            wp(DEFAULT_WEIGHT, "header", 3, 1),
                            wp(DEFAULT_WEIGHT, "body", 5, 1),
                        ],
                    ),
                ],
            )],
        );

        assert!(!index.is_inverted_index_built());
        build_inverted_index_and_check(&queue, &index);

        assert_eq!(index.state.borrow().tfidf_cache.len(), 3);

        let results = index.get_tfidf(&utf16("A"));
        let expected_a_doc1 = round2(tf_idf_score(
            2,
            2,
            DEFAULT_WEIGHT as f32 / 2.0 + DEFAULT_WEIGHT as f32 / 4.0 + DEFAULT_WEIGHT as f32 / 2.0,
            5,
        ));
        let expected_a_doc2 = round2(tf_idf_score(2, 2, DEFAULT_WEIGHT as f32 * 2.0, 6));
        assert_eq!(
            scores_of(&results),
            sorted(vec![expected_a_doc1, expected_a_doc2])
        );

        assert_eq!(scores_of(&index.get_tfidf(&utf16("B"))), Vec::<f32>::new());

        let results = index.get_tfidf(&utf16("C"));
        let expected_c_doc2 = round2(tf_idf_score(2, 1, DEFAULT_WEIGHT as f32 * 4.0, 6));
        assert_eq!(scores_of(&results), vec![expected_c_doc2]);

        let results = index.get_tfidf(&utf16("D"));
        let expected_d_doc1 = round2(tf_idf_score(2, 1, DEFAULT_WEIGHT as f32 * 2.0, 5));
        assert_eq!(scores_of(&results), vec![expected_d_doc1]);
    }

    #[test]
    fn update_documents_test() {
        let (queue, index) = fixture();
        assert_eq!(index.state.borrow().tfidf_cache.len(), 0);
        build_inverted_index_and_check(&queue, &index);
        assert_eq!(index.state.borrow().tfidf_cache.len(), 3);

        // Replaces "doc1" and removes "doc2".
        update_documents_and_check(
            &queue,
            &index,
            vec![
                (
                    "doc1".to_owned(),
                    vec![
                        token(
                            "A",
                            vec![
                                wp(DEFAULT_WEIGHT / 2.0, "header", 1, 1),
                                wp(DEFAULT_WEIGHT / 4.0, "body", 2, 1),
                                wp(DEFAULT_WEIGHT / 2.0, "header", 4, 1),
                            ],
                        ),
                        token(
                            "D",
                            vec![
                                wp(DEFAULT_WEIGHT, "header", 3, 1),
                                wp(DEFAULT_WEIGHT, "body", 5, 1),
                            ],
                        ),
                    ],
                ),
                ("doc2".to_owned(), Vec::new()),
            ],
            1,
        );
        build_inverted_index_and_check(&queue, &index);

        assert_eq!(index.state.borrow().tfidf_cache.len(), 2);
        assert_eq!(index.get_tfidf(&utf16("C")).len(), 0);
    }

    #[test]
    fn clear_inverted_index_test() {
        let (queue, index) = fixture();
        assert_eq!(index.state.borrow().tfidf_cache.len(), 0);
        build_inverted_index_and_check(&queue, &index);
        assert_eq!(index.state.borrow().tfidf_cache.len(), 3);

        // Adds a document and clears the index at the same time.
        add_documents_and_check(
            &queue,
            &index,
            vec![(
                "doc3".to_owned(),
                vec![
                    token(
                        "A",
                        vec![
                            wp(DEFAULT_WEIGHT, "header", 1, 1),
                            wp(DEFAULT_WEIGHT / 2.0, "body", 2, 1),
                            wp(DEFAULT_WEIGHT, "header", 4, 1),
                        ],
                    ),
                    token(
                        "D",
                        vec![
                            wp(DEFAULT_WEIGHT, "header", 3, 1),
                            wp(DEFAULT_WEIGHT / 2.0, "body", 5, 1),
                        ],
                    ),
                ],
            )],
        );
        clear_inverted_index_and_check(&queue, &index);

        let state = index.state.borrow();
        assert_eq!(state.tfidf_cache.len(), 0);
        assert_eq!(state.terms_to_be_updated.len(), 0);
        assert_eq!(state.doc_length.len(), 0);
        assert_eq!(state.dictionary.len(), 0);
        assert_eq!(state.documents_to_update.len(), 0);
    }

    #[test]
    fn find_matching_documents_approximately_test() {
        let (queue, index) = fixture();
        let analyzer = ExactAnalyzer;
        let prefix_threshold = 1.0;
        let block_threshold = 1.0;
        let a = utf16("A");
        let b = utf16("B");
        let c = utf16("C");
        let d = utf16("D");

        // Replaces doc1: the same occurrences, with different weights.
        add_documents_and_check(
            &queue,
            &index,
            vec![(
                "doc1".to_owned(),
                vec![
                    token(
                        "A",
                        vec![
                            wp(DEFAULT_WEIGHT, "header", 1, 1),
                            wp(DEFAULT_WEIGHT, "header", 3, 1),
                            wp(DEFAULT_WEIGHT / 2.0, "body", 5, 1),
                            wp(DEFAULT_WEIGHT / 2.0, "body", 7, 1),
                        ],
                    ),
                    token(
                        "B",
                        vec![
                            wp(DEFAULT_WEIGHT / 2.0, "header", 2, 1),
                            wp(DEFAULT_WEIGHT / 2.0, "header", 6, 1),
                            wp(DEFAULT_WEIGHT / 3.0, "body", 4, 1),
                            wp(DEFAULT_WEIGHT / 3.0, "body", 5, 1),
                        ],
                    ),
                ],
            )],
        );

        {
            // "A" is in "doc1" and "doc2". Each score is the TF-IDF of "A".
            let matching_docs = index.find_matching_documents_approximately(
                &TermSet::from([a.clone()]),
                prefix_threshold,
                block_threshold,
                &analyzer,
            );
            assert_eq!(matching_docs.len(), 2);
            let expected_docids = ["doc1", "doc2"];
            let mut actual_scores = Vec::new();
            for (i, docid) in expected_docids.iter().enumerate() {
                let (expected_score, expected_num_pos) =
                    tfidf_for_doc_id(&index, "A", docid).expect("doc is indexed for A");
                let result = &matching_docs[i];
                assert_eq!(result.id, *docid);
                assert!((result.score - f64::from(expected_score)).abs() < 0.001);
                assert_eq!(result.positions.len(), expected_num_pos);
                actual_scores.push(expected_score);
            }
            // The scores are not increasing from the first result to the second.
            assert!(actual_scores[0] >= actual_scores[1]);
        }

        {
            // "D" is not in the index.
            let matching_docs = index.find_matching_documents_approximately(
                &TermSet::from([d.clone()]),
                prefix_threshold,
                block_threshold,
                &analyzer,
            );
            assert!(matching_docs.is_empty());
        }

        {
            // The query {"A", "B", "C"} matches all documents.
            let query = TermSet::from([a.clone(), b.clone(), c.clone()]);
            let matching_docs = index.find_matching_documents_approximately(
                &query,
                prefix_threshold,
                block_threshold,
                &analyzer,
            );
            assert_eq!(matching_docs.len(), 2);

            // The ranking is doc2, then doc1.
            // doc2 scores the sum of the TF-IDF of "A" and "C".
            let (score2_a, pos2_a) = tfidf_for_doc_id(&index, "A", "doc2").expect("A in doc2");
            let (score2_c, pos2_c) = tfidf_for_doc_id(&index, "C", "doc2").expect("C in doc2");
            let expected_score2 = score2_a + score2_c;
            let expected_num_pos2 = pos2_a + pos2_c;
            assert_eq!(matching_docs[0].id, "doc2");
            assert!((matching_docs[0].score - f64::from(expected_score2)).abs() < 0.001);
            assert_eq!(matching_docs[0].positions.len(), expected_num_pos2);

            // doc1 scores the sum of the TF-IDF of "A" and "B".
            let (score1_a, _pos1_a) = tfidf_for_doc_id(&index, "A", "doc1").expect("A in doc1");
            let (score1_b, pos1_b) = tfidf_for_doc_id(&index, "B", "doc1").expect("B in doc1");
            let expected_score1 = score1_a + score1_b;
            // Same expression as in the C++ test, which counts B twice.
            let expected_num_pos1 = pos1_b + pos1_b;
            assert_eq!(matching_docs[1].id, "doc1");
            assert!((matching_docs[1].score - f64::from(expected_score1)).abs() < 0.001);
            assert_eq!(matching_docs[1].positions.len(), expected_num_pos1);

            assert!(expected_score2 >= expected_score1);
        }
    }
}
