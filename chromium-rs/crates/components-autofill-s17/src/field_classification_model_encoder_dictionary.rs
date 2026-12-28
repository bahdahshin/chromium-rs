// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/core/browser/ml_model/field_classification_model_encoder_dictionary.{h,cc}`.
//!
//! The C++ takes a `RepeatedPtrField<std::string>`. Here the caller passes the
//! same tokens as a slice.

use std::cmp::Ordering;

/// `FieldClassificationModelEncoderDictionary::TokenId`: an index into the
/// vocabulary. Id 0 is padding and id 1 is the unknown token.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct TokenId(pub u32);

/// `FieldClassificationModelEncoderDictionary`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FieldClassificationModelEncoderDictionary {
    /// All tokens concatenated in UTF-8 without null terminators.
    dictionary: String,
    /// The byte offset in `dictionary` of each token id, plus a trailing
    /// sentinel. Its length is the vocabulary size plus one.
    offsets: Vec<u32>,
    /// The token ids sorted by their strings, for binary search.
    match_ids: Vec<TokenId>,
}

impl FieldClassificationModelEncoderDictionary {
    /// `kPaddingTokenId`: the padding token, for example `[?, ?, 0]` for the
    /// label "first name" with an output sequence length of 3.
    pub const PADDING_TOKEN_ID: TokenId = TokenId(0);
    /// `kUnknownTokenId`: a word that is not in the vocabulary.
    pub const UNKNOWN_TOKEN_ID: TokenId = TokenId(1);

    /// Builds the dictionary. The first real token gets id 2, the next id 3,
    /// and so on, in the order given.
    pub fn new(tokens: &[String]) -> Self {
        let total_size: usize = tokens.iter().map(String::len).sum();
        let mut dictionary = String::with_capacity(total_size);
        // Padding and unknown tokens are empty, so both start at offset 0.
        let mut offsets = Vec::with_capacity(tokens.len() + 3);
        offsets.push(0);
        offsets.push(0);
        offsets.push(0);
        let mut match_ids = Vec::with_capacity(tokens.len());
        let mut current_id: u32 = 2;
        for token in tokens {
            dictionary.push_str(token);
            // The C++ stores offsets as uint32_t, and so does this port.
            offsets.push(dictionary.len() as u32);
            match_ids.push(TokenId(current_id));
            current_id = current_id.wrapping_add(1);
        }
        let mut dictionary_with_ids = Self {
            dictionary,
            offsets,
            match_ids,
        };
        // Sort the ids by the string they stand for. The sort is stable, so
        // equal tokens keep their input order.
        let mut match_ids = std::mem::take(&mut dictionary_with_ids.match_ids);
        match_ids.sort_by(|a, b| {
            dictionary_with_ids
                .find_token_by_id(*a)
                .cmp(dictionary_with_ids.find_token_by_id(*b))
        });
        dictionary_with_ids.match_ids = match_ids;
        dictionary_with_ids
    }

    /// `TokenToId`: returns the id of `token`. The empty token is padding, and
    /// a token that is not in the vocabulary is `UNKNOWN_TOKEN_ID`.
    pub fn token_to_id(&self, token: &str) -> TokenId {
        if token.is_empty() {
            return Self::PADDING_TOKEN_ID;
        }
        let index = self
            .match_ids
            .partition_point(|id| self.find_token_by_id(*id).cmp(token) == Ordering::Less);
        match self.match_ids.get(index) {
            Some(id) if self.find_token_by_id(*id) == token => *id,
            _ => Self::UNKNOWN_TOKEN_ID,
        }
    }

    /// `FindTokenById`: returns the string of `id`, or the empty string if the
    /// id is not in the vocabulary.
    pub fn find_token_by_id(&self, id: TokenId) -> &str {
        let index = id.0 as usize;
        // The constructor always leaves three entries, so `offsets` is never
        // empty and `len() - 1` cannot underflow.
        if index >= self.offsets.len() - 1 {
            return "";
        }
        let start = self.offsets[index] as usize;
        let end = self.offsets[index + 1] as usize;
        self.dictionary.get(start..end).unwrap_or("")
    }

    /// `GetVocabularySize`: the number of tokens, including padding and unknown
    /// placeholders. A list of 5 tokens gives 7.
    pub fn vocabulary_size(&self) -> usize {
        // `offsets` always has at least three entries, so this is at least 2.
        self.offsets.len() - 1
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tokens(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn initialization_and_lookup() {
        let dictionary =
            FieldClassificationModelEncoderDictionary::new(&tokens(&["apple", "banana", "cherry"]));
        // Vocabulary size should be 2 (padding + unknown) + 3 tokens = 5.
        assert_eq!(dictionary.vocabulary_size(), 5);
        assert_eq!(
            dictionary.token_to_id(""),
            FieldClassificationModelEncoderDictionary::PADDING_TOKEN_ID
        );
        assert_eq!(
            dictionary
                .find_token_by_id(FieldClassificationModelEncoderDictionary::PADDING_TOKEN_ID),
            ""
        );
        assert_eq!(
            dictionary.token_to_id("dragonfruit"),
            FieldClassificationModelEncoderDictionary::UNKNOWN_TOKEN_ID
        );
        assert_eq!(
            dictionary
                .find_token_by_id(FieldClassificationModelEncoderDictionary::UNKNOWN_TOKEN_ID),
            ""
        );
        assert_eq!(dictionary.token_to_id("apple"), TokenId(2));
        assert_eq!(dictionary.token_to_id("banana"), TokenId(3));
        assert_eq!(dictionary.token_to_id("cherry"), TokenId(4));
        assert_eq!(dictionary.find_token_by_id(TokenId(2)), "apple");
        assert_eq!(dictionary.find_token_by_id(TokenId(3)), "banana");
        assert_eq!(dictionary.find_token_by_id(TokenId(4)), "cherry");
    }

    #[test]
    fn empty_dictionary() {
        let dictionary = FieldClassificationModelEncoderDictionary::new(&[]);
        assert_eq!(dictionary.vocabulary_size(), 2);
        assert_eq!(
            dictionary.token_to_id(""),
            FieldClassificationModelEncoderDictionary::PADDING_TOKEN_ID
        );
        assert_eq!(
            dictionary.token_to_id("anything"),
            FieldClassificationModelEncoderDictionary::UNKNOWN_TOKEN_ID
        );
        assert_eq!(
            dictionary
                .find_token_by_id(FieldClassificationModelEncoderDictionary::PADDING_TOKEN_ID),
            ""
        );
        assert_eq!(
            dictionary
                .find_token_by_id(FieldClassificationModelEncoderDictionary::UNKNOWN_TOKEN_ID),
            ""
        );
    }

    #[test]
    fn unsorted_dictionary() {
        let dictionary =
            FieldClassificationModelEncoderDictionary::new(&tokens(&["cherry", "banana", "apple"]));
        assert_eq!(dictionary.vocabulary_size(), 5);
        // The id follows the input order, plus 2 for padding and unknown.
        assert_eq!(dictionary.token_to_id("cherry"), TokenId(2));
        assert_eq!(dictionary.token_to_id("banana"), TokenId(3));
        assert_eq!(dictionary.token_to_id("apple"), TokenId(4));
        assert_eq!(dictionary.find_token_by_id(TokenId(2)), "cherry");
        assert_eq!(dictionary.find_token_by_id(TokenId(3)), "banana");
        assert_eq!(dictionary.find_token_by_id(TokenId(4)), "apple");
    }

    #[test]
    fn id_past_vocabulary_is_empty() {
        let dictionary = FieldClassificationModelEncoderDictionary::new(&tokens(&["a"]));
        assert_eq!(dictionary.find_token_by_id(TokenId(3)), "");
        assert_eq!(dictionary.find_token_by_id(TokenId(u32::MAX)), "");
    }
}
