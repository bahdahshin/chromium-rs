// Copyright 2020 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The `Index` that scans every document (linear_map_search.h/.cc).

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use chromium_base::metrics::Histograms;
use chromium_base::time::{Clock, TimeDelta};

use crate::analyzer::Analyzer;
use crate::index::{
    AddOrUpdateCallback, ClearIndexCallback, DeleteCallback, FindCallback, GetSizeCallback, Index,
    IndexBase, UpdateDocumentsCallback,
};
use crate::search_utils::sort_results;
use crate::shared_structs::{
    Backend, Content, Data, IndexId, Position, ResponseStatus, Result, U16String,
};

/// A map from data id to its search tags: (content id, content text). The text
/// is tokenized by the analyzer when it is compared with a query.
pub type KeyToTagVector = BTreeMap<String, Vec<(String, U16String)>>;

/// Returns the first tag that is relevant to `query`, with its score and
/// position. A tag is relevant if its fuzzy score reaches the threshold.
fn is_item_relevant(
    query: &[u16],
    search_tags: &[(String, U16String)],
    relevance_threshold: f64,
    analyzer: &dyn Analyzer,
) -> Option<(f64, Vec<Position>)> {
    if search_tags.is_empty() {
        return None;
    }

    for (tag_id, tag_text) in search_tags {
        let relevance = analyzer.fuzzy_relevance(query, tag_text);
        if relevance >= relevance_threshold {
            // The length and start are not used by the linear map.
            return Some((relevance, vec![Position::new(tag_id.clone(), 0, 0)]));
        }
    }
    None
}

/// Stores the tags of `id`, replacing any earlier ones.
fn update_data(id: &str, contents: &[Content], data: &mut KeyToTagVector) {
    let tags = data.entry(id.to_owned()).or_default();
    tags.clear();
    tags.extend(
        contents
            .iter()
            .map(|content| (content.id.clone(), content.content.clone())),
    );
}

/// A search that scans all the documents for each query.
pub struct LinearMapSearch {
    base: IndexBase,
    analyzer: Rc<dyn Analyzer>,
    data: RefCell<KeyToTagVector>,
}

impl LinearMapSearch {
    pub fn new(
        index_id: IndexId,
        histograms: Histograms,
        clock: Rc<dyn Clock>,
        analyzer: Rc<dyn Analyzer>,
    ) -> Self {
        LinearMapSearch {
            base: IndexBase::new(index_id, Backend::LinearMap, histograms, clock),
            analyzer,
            data: RefCell::new(KeyToTagVector::new()),
        }
    }

    pub fn base_mut(&mut self) -> &mut IndexBase {
        &mut self.base
    }

    /// Returns all the results for `query`, ranked, and cut to `max_results`
    /// if that is not zero.
    fn get_search_results(&self, query: &[u16], max_results: u32) -> Vec<Result> {
        let data = self.data.borrow();
        let mut results = Vec::new();
        let threshold = self.base.search_params.relevance_threshold;
        for (id, tags) in data.iter() {
            if let Some((score, positions)) =
                is_item_relevant(query, tags, threshold, self.analyzer.as_ref())
            {
                results.push(Result::new(id.clone(), score, positions));
            }
        }

        sort_results(&mut results);
        if results.len() > max_results as usize && max_results > 0 {
            results.truncate(max_results as usize);
        }
        results
    }
}

impl Index for LinearMapSearch {
    fn get_size(&self, callback: GetSizeCallback) {
        callback(self.data.borrow().len() as u64);
    }

    fn add_or_update(&self, data: Vec<Data>, callback: AddOrUpdateCallback) {
        {
            let mut store = self.data.borrow_mut();
            for item in &data {
                update_data(&item.id, &item.contents, &mut store);
            }
        }

        self.base
            .metrics()
            .maybe_log_index_size(self.get_index_size());
        callback();
    }

    fn delete(&self, ids: Vec<String>, callback: DeleteCallback) {
        let mut num_deleted = 0u32;
        {
            let mut store = self.data.borrow_mut();
            for id in &ids {
                if store.remove(id).is_some() {
                    num_deleted += 1;
                }
            }
        }

        self.base
            .metrics()
            .maybe_log_index_size(self.get_index_size());
        callback(num_deleted);
    }

    fn update_documents(&self, data: Vec<Data>, callback: UpdateDocumentsCallback) {
        let mut num_deleted = 0u32;
        {
            let mut store = self.data.borrow_mut();
            for item in &data {
                // An item with no contents is removed.
                if item.contents.is_empty() {
                    if store.remove(&item.id).is_some() {
                        num_deleted += 1;
                    }
                } else {
                    update_data(&item.id, &item.contents, &mut store);
                }
            }
        }

        self.base
            .metrics()
            .maybe_log_index_size(self.get_index_size());
        callback(num_deleted);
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

        if self.data.borrow().is_empty() {
            self.base.maybe_log_search_results_stats(
                ResponseStatus::EmptyIndex,
                0,
                TimeDelta::ZERO,
            );
            callback(ResponseStatus::EmptyIndex, None);
            return;
        }

        let results = self.get_search_results(query, max_results);

        let end = metrics.now_ticks();
        self.base.maybe_log_search_results_stats(
            ResponseStatus::Success,
            results.len(),
            end - start,
        );
        callback(ResponseStatus::Success, Some(results));
    }

    fn clear_index(&self, callback: ClearIndexCallback) {
        self.data.borrow_mut().clear();
        callback();
    }

    fn get_index_size(&self) -> u32 {
        self.data.borrow().len() as u32
    }
}
