// Copyright 2020 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The `Index` that uses the inverted index backend (inverted_index_search.h/.cc).

use std::rc::Rc;

use chromium_base::metrics::Histograms;
use chromium_base::task::TaskQueue;
use chromium_base::time::{Clock, TimeDelta};

use crate::analyzer::Analyzer;
use crate::content_extraction_utils::{consolidate_token, extract_content, is_non_latin_locale};
use crate::index::{
    AddOrUpdateCallback, ClearIndexCallback, DeleteCallback, FindCallback, GetSizeCallback, Index,
    IndexBase, UpdateDocumentsCallback,
};
use crate::inverted_index::{DocumentToUpdate, InvertedIndex, TermSet};
use crate::shared_structs::{Backend, Data, IndexId, ResponseStatus, SearchParams, Token};

/// Extracts the tokens of one document. A content's own locale is not used:
/// `data.locale`, or `default_locale` if it is unset, decides the splitting.
fn extract_document_tokens(
    data: &Data,
    default_locale: &str,
    analyzer: &dyn Analyzer,
) -> Vec<Token> {
    let locale = data.locale.as_deref().unwrap_or(default_locale);
    let mut document_tokens = Vec::new();
    for content in &data.contents {
        document_tokens.extend(extract_content(
            &content.id,
            &content.content,
            content.weight,
            locale,
            analyzer,
        ));
    }
    consolidate_token(&document_tokens)
}

/// Extracts the tokens of each document, for the inverted index.
fn extract_documents_content(
    data: &[Data],
    default_locale: &str,
    analyzer: &dyn Analyzer,
) -> DocumentToUpdate {
    data.iter()
        .map(|d| {
            (
                d.id.clone(),
                extract_document_tokens(d, default_locale, analyzer),
            )
        })
        .collect()
}

/// The distinct words of a query. The query is split in camel-case mode when
/// the default locale is non-Latin. The words are not normalized, as in C++.
fn get_tokenized_query(query: &[u16], default_locale: &str, analyzer: &dyn Analyzer) -> TermSet {
    // The query language is not known, so the default locale is used.
    let camel_case = is_non_latin_locale(default_locale);
    analyzer
        .split_words(query, camel_case)
        .into_iter()
        .map(|word| word.text)
        .collect::<TermSet>()
}

/// A search with the inverted index backend. Work runs on `queue`.
pub struct InvertedIndexSearch {
    base: IndexBase,
    inverted_index: InvertedIndex,
    analyzer: Rc<dyn Analyzer>,
    default_locale: String,
    queue: TaskQueue,
}

impl InvertedIndexSearch {
    /// `default_locale` stands in for `GetDefaultIcuLocale()`.
    pub fn new(
        index_id: IndexId,
        queue: TaskQueue,
        histograms: Histograms,
        analyzer: Rc<dyn Analyzer>,
        default_locale: impl Into<String>,
    ) -> Self {
        let clock: Rc<dyn Clock> = Rc::new(queue.clone());
        InvertedIndexSearch {
            base: IndexBase::new(index_id, Backend::InvertedIndex, histograms, clock),
            inverted_index: InvertedIndex::new(queue.clone()),
            analyzer,
            default_locale: default_locale.into(),
            queue,
        }
    }

    pub fn base_mut(&mut self) -> &mut IndexBase {
        &mut self.base
    }

    pub fn search_params_for_testing(&self) -> SearchParams {
        self.base.search_params
    }

    /// Returns the document ids and occurrence counts of `term`, sorted by id.
    pub fn find_term_for_testing(&self, term: &[u16]) -> Vec<(String, u32)> {
        let posting_list = self.inverted_index.find_term(term);
        let mut doc_with_freq: Vec<(String, u32)> = posting_list
            .into_iter()
            .map(|(docid, posting)| (docid, posting.len() as u32))
            .collect();
        doc_with_freq.sort();
        doc_with_freq
    }

    /// Runs `update` on the inverted index after the data is extracted in the
    /// background. This is the `PostTaskAndReplyWithResult` path of the C++
    /// AddOrUpdate and UpdateDocuments.
    fn extract_then<F>(&self, data: Vec<Data>, finalize: F)
    where
        F: FnOnce(InvertedIndex, DocumentToUpdate) + 'static,
    {
        let inverted_index = self.inverted_index.clone();
        let analyzer = self.analyzer.clone();
        let default_locale = self.default_locale.clone();
        let queue = self.queue.clone();
        self.queue.post(move || {
            let documents = extract_documents_content(&data, &default_locale, analyzer.as_ref());
            queue.post(move || finalize(inverted_index, documents));
        });
    }
}

impl Index for InvertedIndexSearch {
    fn get_size(&self, callback: GetSizeCallback) {
        callback(self.inverted_index.number_documents());
    }

    fn add_or_update(&self, data: Vec<Data>, callback: AddOrUpdateCallback) {
        let metrics = self.base.metrics();
        let start_time = metrics.now();
        self.extract_then(data, move |inverted_index, documents| {
            let size_source = inverted_index.clone();
            inverted_index.add_documents(
                documents,
                Box::new(move || {
                    metrics.add_or_update_callback_with_time(
                        callback,
                        start_time,
                        size_source.number_documents() as u32,
                    )
                }),
            );
        });
    }

    fn delete(&self, ids: Vec<String>, callback: DeleteCallback) {
        let metrics = self.base.metrics();
        let start_time = metrics.now();
        let inverted_index = self.inverted_index.clone();
        let queue = self.queue.clone();
        // The C++ code posts a no-op first, then finalizes the delete.
        self.queue.post(move || {
            queue.post(move || {
                let size_source = inverted_index.clone();
                inverted_index.remove_documents(
                    &ids,
                    Box::new(move |num_deleted| {
                        metrics.delete_callback_with_time(
                            callback,
                            start_time,
                            num_deleted,
                            size_source.number_documents() as u32,
                        )
                    }),
                );
            });
        });
    }

    fn update_documents(&self, data: Vec<Data>, callback: UpdateDocumentsCallback) {
        let metrics = self.base.metrics();
        let start_time = metrics.now();
        self.extract_then(data, move |inverted_index, documents| {
            let size_source = inverted_index.clone();
            inverted_index.update_documents(
                documents,
                Box::new(move |num_deleted| {
                    metrics.update_documents_callback_with_time(
                        callback,
                        start_time,
                        num_deleted,
                        size_source.number_documents() as u32,
                    )
                }),
            );
        });
    }

    fn find(&self, query: &[u16], max_results: u32, callback: FindCallback) {
        let metrics = self.base.metrics();
        let start = metrics.now_ticks();
        if query.is_empty() {
            self.base.maybe_log_search_results_stats(
                ResponseStatus::EmptyQuery,
                0,
                TimeDelta::ZERO,
            );
            callback(ResponseStatus::EmptyQuery, None);
            return;
        }
        if self.inverted_index.number_documents() == 0 {
            self.base.maybe_log_search_results_stats(
                ResponseStatus::EmptyIndex,
                0,
                TimeDelta::ZERO,
            );
            callback(ResponseStatus::EmptyIndex, None);
            return;
        }

        let params = self.base.search_params;
        let mut results = self.inverted_index.find_matching_documents_approximately(
            &get_tokenized_query(query, &self.default_locale, self.analyzer.as_ref()),
            params.prefix_threshold,
            params.fuzzy_threshold,
            self.analyzer.as_ref(),
        );

        if results.len() > max_results as usize && max_results > 0 {
            results.truncate(max_results as usize);
        }

        let end = metrics.now_ticks();
        self.base.maybe_log_search_results_stats(
            ResponseStatus::Success,
            results.len(),
            end - start,
        );
        callback(ResponseStatus::Success, Some(results));
    }

    fn clear_index(&self, callback: ClearIndexCallback) {
        let metrics = self.base.metrics();
        let start_time = metrics.now();
        self.inverted_index.clear_inverted_index(Box::new(move || {
            metrics.clear_index_callback_with_time(callback, start_time)
        }));
    }

    fn get_index_size(&self) -> u32 {
        self.inverted_index.number_documents() as u32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn index_id_and_backend_are_recorded() {
        let histograms = Histograms::default();
        let _index = InvertedIndexSearch::new(
            IndexId::HelpApp,
            TaskQueue::default(),
            histograms.clone(),
            Rc::new(NoopAnalyzer),
            "en-US",
        );
        assert_eq!(
            histograms.samples("LocalSearchService.HelpApp.Backend"),
            vec![Backend::InvertedIndex as i64]
        );
    }

    struct NoopAnalyzer;

    impl Analyzer for NoopAnalyzer {
        fn split_words(&self, _text: &[u16], _camel_case: bool) -> Vec<crate::analyzer::WordSpan> {
            Vec::new()
        }
        fn normalize_non_ascii(&self, word: &[u16], _remove_hyphen: bool) -> Vec<u16> {
            word.to_vec()
        }
        fn block_match(&self, _query: &[u16], _text: &[u16]) -> f32 {
            0.0
        }
        fn fuzzy_relevance(&self, _query: &[u16], _tag: &[u16]) -> f64 {
            0.0
        }
    }
}
