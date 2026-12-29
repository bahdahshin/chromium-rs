// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/core/browser/form_parsing/field_candidates.{h,cc}`.

use crate::autofill_parsing_util::{MatchAttribute, MatchInfo, MatchInfoAttribute};
use components_autofill_s2::dense_set::DenseSet;
use components_autofill_s3::unique_ids::FieldGlobalId;
use components_autofill_s4::field_types::FieldType;
use std::collections::BTreeMap;

/// `HeuristicParser`: the source heuristic parser.
#[allow(non_camel_case_types)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum HeuristicParser {
    kSearch,
    kMerchantPromoCode,
    kName,
    kLoyaltyCard,
    kPrice,
    kIban,
    kOneTimeCode,
    kCreditCard,
    kAddress,
    kTravel,
    kPhone,
    kEmail,
}

/// Each parser's priority, in ascending order. `kSearch` has the lowest
/// precedence and `kEmail` the highest.
const PARSER_INCREASING_PRIORITY_ORDER: [HeuristicParser; 12] = [
    HeuristicParser::kSearch,
    HeuristicParser::kMerchantPromoCode,
    HeuristicParser::kName,
    HeuristicParser::kLoyaltyCard,
    HeuristicParser::kPrice,
    HeuristicParser::kIban,
    HeuristicParser::kOneTimeCode,
    HeuristicParser::kCreditCard,
    HeuristicParser::kAddress,
    HeuristicParser::kTravel,
    HeuristicParser::kPhone,
    HeuristicParser::kEmail,
];

/// `GetParserPriority`: the index of `parser_type` in
/// `PARSER_INCREASING_PRIORITY_ORDER`.
fn get_parser_priority(parser_type: HeuristicParser) -> usize {
    PARSER_INCREASING_PRIORITY_ORDER
        .iter()
        .position(|parser| *parser == parser_type)
        // The table lists every parser, so this does not happen (NOTREACHED).
        .unwrap_or_else(|| unreachable!("every HeuristicParser is in the priority table"))
}

/// `FieldCandidatePriority`. Priorities are compared lexicographically:
/// 1. By match quality: a name match or high-quality label match takes
///    precedence over a low-quality label match.
/// 2. By parser precedence: if the match quality is equal, the parser with the
///    higher precedence wins.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FieldCandidatePriority {
    pub is_name_or_high_quality_label_match: bool,
    pub parser_priority: usize,
}

impl FieldCandidatePriority {
    pub fn new(is_name_or_high_quality_label_match: bool, parser_type: HeuristicParser) -> Self {
        Self {
            is_name_or_high_quality_label_match,
            parser_priority: get_parser_priority(parser_type),
        }
    }
}

/// `FieldCandidate`: a possible type for a given field.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FieldCandidate {
    /// The associated type for this candidate.
    pub r#type: FieldType,
    /// Whether the `type` was derived based on name or high/low quality label.
    pub match_info: MatchInfo,
    /// How sure the type is for this specific candidate. The higher the more
    /// confidence.
    pub priority: FieldCandidatePriority,
}

/// `FieldCandidates`: collects all the possible types of a field and determines
/// which type is the most likely.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FieldCandidates {
    /// All the possible types for a given field.
    field_candidates: Vec<FieldCandidate>,
}

impl FieldCandidates {
    pub fn new(r#type: FieldType, match_info: MatchInfo, priority: FieldCandidatePriority) -> Self {
        let mut candidates = Self {
            field_candidates: Vec::new(),
        };
        candidates.add_field_candidate(r#type, match_info, priority);
        candidates
    }

    /// `AddFieldCandidate`: includes a possible `type` for a given field.
    ///
    /// Callers are responsible for the scores they add. `FieldCandidates` is
    /// agnostic to the source of these scores and selects the best candidate
    /// based solely on their values.
    pub fn add_field_candidate(
        &mut self,
        r#type: FieldType,
        match_info: MatchInfo,
        priority: FieldCandidatePriority,
    ) {
        self.field_candidates.push(FieldCandidate {
            r#type,
            match_info,
            priority,
        });
    }

    /// `BestHeuristicCandidate()`: the candidate with the highest priority.
    ///
    /// Among equal priorities the first candidate wins, as `std::ranges::max_element`
    /// does. `Iterator::max_by_key` would pick the last one.
    ///
    /// # Panics
    ///
    /// Panics if there is no candidate, as the C++ `CHECK` does.
    pub fn best_heuristic_candidate(&self) -> FieldCandidate {
        assert!(
            !self.field_candidates.is_empty(),
            "BestHeuristicCandidate() needs a candidate"
        );
        let mut best: Option<&FieldCandidate> = None;
        for candidate in &self.field_candidates {
            match best {
                Some(current) if candidate.priority > current.priority => best = Some(candidate),
                None => best = Some(candidate),
                Some(_) => {}
            }
        }
        // The list is not empty, so there is a best candidate.
        best.copied()
            .unwrap_or_else(|| unreachable!("the list is not empty"))
    }

    /// `BestHeuristicTypeReason()`: the `MatchAttribute`s responsible for
    /// [`FieldCandidates::best_heuristic_candidate`].
    pub fn best_heuristic_type_reason(&self) -> DenseSet<MatchAttribute> {
        let mut attributes = DenseSet::default();
        let best_candidate = self.best_heuristic_candidate();
        for candidate in &self.field_candidates {
            if candidate.r#type == best_candidate.r#type {
                attributes.insert(
                    if candidate.match_info.matched_attribute == MatchInfoAttribute::kName {
                        MatchAttribute::kName
                    } else {
                        MatchAttribute::kLabel
                    },
                );
            }
        }
        attributes
    }
}

/// `FieldCandidatesMap`: a map from the field's global ID to its candidates.
pub type FieldCandidatesMap = BTreeMap<FieldGlobalId, FieldCandidates>;

#[cfg(test)]
mod tests {
    use super::*;
    use components_autofill_s4::field_types::FieldType::{
        COMPANY_NAME, IBAN_VALUE, MERCHANT_PROMO_CODE, NAME_FULL,
    };

    fn match_info(attribute: MatchInfoAttribute) -> MatchInfo {
        MatchInfo {
            matched_attribute: attribute,
        }
    }

    #[test]
    fn single_candidate() {
        let field_candidates = FieldCandidates::new(
            COMPANY_NAME,
            match_info(MatchInfoAttribute::kName),
            FieldCandidatePriority::new(true, HeuristicParser::kName),
        );
        assert_eq!(
            COMPANY_NAME,
            field_candidates.best_heuristic_candidate().r#type
        );
    }

    #[test]
    fn two_candidates() {
        let mut field_candidates = FieldCandidates::new(
            NAME_FULL,
            match_info(MatchInfoAttribute::kHighQualityLabel),
            FieldCandidatePriority::new(true, HeuristicParser::kName),
        );
        field_candidates.add_field_candidate(
            MERCHANT_PROMO_CODE,
            match_info(MatchInfoAttribute::kName),
            FieldCandidatePriority::new(true, HeuristicParser::kMerchantPromoCode),
        );
        assert_eq!(
            NAME_FULL,
            field_candidates.best_heuristic_candidate().r#type
        );
        assert_eq!(
            MatchInfoAttribute::kHighQualityLabel,
            field_candidates
                .best_heuristic_candidate()
                .match_info
                .matched_attribute
        );
    }

    #[test]
    fn two_candidates_opposite_order() {
        let mut field_candidates = FieldCandidates::new(
            MERCHANT_PROMO_CODE,
            match_info(MatchInfoAttribute::kName),
            FieldCandidatePriority::new(true, HeuristicParser::kMerchantPromoCode),
        );
        field_candidates.add_field_candidate(
            NAME_FULL,
            match_info(MatchInfoAttribute::kHighQualityLabel),
            FieldCandidatePriority::new(true, HeuristicParser::kName),
        );
        assert_eq!(
            NAME_FULL,
            field_candidates.best_heuristic_candidate().r#type
        );
        assert_eq!(
            MatchInfoAttribute::kHighQualityLabel,
            field_candidates
                .best_heuristic_candidate()
                .match_info
                .matched_attribute
        );
    }

    #[test]
    fn equal_priorities_keep_the_first_candidate() {
        let mut field_candidates = FieldCandidates::new(
            NAME_FULL,
            match_info(MatchInfoAttribute::kName),
            FieldCandidatePriority::new(true, HeuristicParser::kName),
        );
        field_candidates.add_field_candidate(
            COMPANY_NAME,
            match_info(MatchInfoAttribute::kName),
            FieldCandidatePriority::new(true, HeuristicParser::kName),
        );
        assert_eq!(
            NAME_FULL,
            field_candidates.best_heuristic_candidate().r#type
        );
    }

    #[test]
    fn best_heuristic_type_reason() {
        let mut field_candidates = FieldCandidates::new(
            NAME_FULL,
            match_info(MatchInfoAttribute::kLowQualityLabel),
            FieldCandidatePriority::new(false, HeuristicParser::kName),
        );
        assert_eq!(
            field_candidates
                .best_heuristic_type_reason()
                .iter()
                .collect::<Vec<_>>(),
            vec![MatchAttribute::kLabel]
        );
        field_candidates.add_field_candidate(
            IBAN_VALUE,
            match_info(MatchInfoAttribute::kLowQualityLabel),
            FieldCandidatePriority::new(false, HeuristicParser::kIban),
        );
        // The best type becomes IBAN_VALUE due to a higher parser priority.
        assert_eq!(
            field_candidates
                .best_heuristic_type_reason()
                .iter()
                .collect::<Vec<_>>(),
            vec![MatchAttribute::kLabel]
        );
        field_candidates.add_field_candidate(
            IBAN_VALUE,
            match_info(MatchInfoAttribute::kName),
            FieldCandidatePriority::new(true, HeuristicParser::kIban),
        );
        // The best type remains, but the reason now includes the kName match.
        assert_eq!(
            field_candidates
                .best_heuristic_type_reason()
                .iter()
                .collect::<Vec<_>>(),
            vec![MatchAttribute::kLabel, MatchAttribute::kName]
        );
    }

    #[test]
    fn parser_priority_follows_the_table() {
        assert_eq!(get_parser_priority(HeuristicParser::kSearch), 0);
        assert_eq!(get_parser_priority(HeuristicParser::kEmail), 11);
        assert!(
            FieldCandidatePriority::new(false, HeuristicParser::kEmail)
                < FieldCandidatePriority::new(true, HeuristicParser::kSearch)
        );
    }
}
