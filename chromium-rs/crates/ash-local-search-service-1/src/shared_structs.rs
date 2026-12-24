// Copyright 2020 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Data types shared by the local search backends (shared_structs.h).

/// A string of UTF-16 code units. A C++ `std::u16string` can hold unpaired
/// surrogates, which a Rust `String` cannot, so terms are kept as code units.
pub type U16String = Vec<u16>;

/// Identifies one index. The values are used in metrics and must stay in sync
/// with the histogram definitions.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum IndexId {
    CrosSettings = 0,
    HelpApp = 1,
    HelpAppLauncher = 2,
    Personalization = 3,
    ShortcutsApp = 4,
}

impl IndexId {
    pub const MAX_VALUE: IndexId = IndexId::ShortcutsApp;
}

/// Search backend. The values are persisted to logs and must not be renumbered.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Backend {
    LinearMap = 0,
    InvertedIndex = 1,
}

impl Backend {
    pub const MAX_VALUE: Backend = Backend::InvertedIndex;
}

/// One piece of searchable text in a document.
#[derive(Clone, Debug, PartialEq)]
pub struct Content {
    /// Identifier of the content inside its Data item.
    pub id: String,
    pub content: U16String,
    /// How important this content is, in [0,1]. It scales the term
    /// occurrences in the inverted index. Defaults to 1.0.
    pub weight: f64,
}

impl Content {
    pub fn new(id: impl Into<String>, content: U16String, weight: f64) -> Self {
        Content {
            id: id.into(),
            content,
            weight,
        }
    }
}

impl Default for Content {
    fn default() -> Self {
        Content {
            id: String::new(),
            content: U16String::new(),
            weight: 1.0,
        }
    }
}

/// One document to add to an index.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Data {
    /// Unique across the index. Clients choose it.
    pub id: String,
    pub contents: Vec<Content>,
    /// BCP 47 locale of the document, such as "en-US". `None` means the system
    /// default locale. Only the inverted index uses it.
    pub locale: Option<String>,
}

impl Data {
    pub fn new(id: impl Into<String>, contents: Vec<Content>, locale: Option<String>) -> Self {
        Data {
            id: id.into(),
            contents,
            locale,
        }
    }
}

/// Thresholds for a search. The defaults are the values from the C++ header.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SearchParams {
    /// Used by the linear map backend.
    pub relevance_threshold: f64,
    /// Used by the inverted index backend: a query term matches if its prefix
    /// score or its fuzzy score is at least the matching threshold.
    pub prefix_threshold: f64,
    pub fuzzy_threshold: f64,
}

impl Default for SearchParams {
    fn default() -> Self {
        SearchParams {
            relevance_threshold: 0.64,
            prefix_threshold: 0.6,
            fuzzy_threshold: 0.7,
        }
    }
}

/// Where a match is in the text of one content.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Position {
    pub content_id: String,
    pub start: u32,
    pub length: u32,
}

impl Position {
    pub fn new(content_id: impl Into<String>, start: u32, length: u32) -> Self {
        Position {
            content_id: content_id.into(),
            start,
            length,
        }
    }
}

/// One item that matches a query.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Result {
    /// Id of the data item.
    pub id: String,
    /// Relevance score.
    pub score: f64,
    /// Where the matching text is.
    pub positions: Vec<Position>,
}

impl Result {
    pub fn new(id: impl Into<String>, score: f64, positions: Vec<Position>) -> Self {
        Result {
            id: id.into(),
            score,
            positions,
        }
    }
}

/// Status of a search. The values are persisted to logs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ResponseStatus {
    UnknownError = 0,
    /// The search ran. The result list can still be empty.
    Success = 1,
    EmptyQuery = 2,
    /// The index holds no data.
    EmptyIndex = 3,
}

impl ResponseStatus {
    pub const MAX_VALUE: ResponseStatus = ResponseStatus::EmptyIndex;
}

/// A position with the weight of its content. Used for ranking only, and not
/// returned in search results.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct WeightedPosition {
    pub weight: f64,
    pub position: Position,
}

impl WeightedPosition {
    pub fn new(weight: f64, position: Position) -> Self {
        WeightedPosition { weight, position }
    }
}

/// A processed term. `positions` are the term's positions in one document.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Token {
    pub content: U16String,
    pub positions: Vec<WeightedPosition>,
}

impl Token {
    pub fn new(content: U16String, positions: Vec<WeightedPosition>) -> Self {
        Token { content, positions }
    }
}
