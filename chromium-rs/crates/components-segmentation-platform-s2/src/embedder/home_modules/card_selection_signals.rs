// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/segmentation_platform/embedder/home_modules/card_selection_signals.{h,cc}`.

use std::collections::BTreeMap;

/// `home_modules::SignalKey`: the name of a signal of a card.
pub type SignalKey = String;

/// `home_modules::CardName`.
pub type CardName = String;

/// Where the position of the card should be placed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EphemeralHomeModuleRank {
    Top,
    Last,
    NotShown,
}

/// `EphemeralHomeModuleRankToScore`.
pub const fn ephemeral_home_module_rank_to_score(rank: EphemeralHomeModuleRank) -> f32 {
    match rank {
        EphemeralHomeModuleRank::Top => 1.0,
        EphemeralHomeModuleRank::Last => 0.01,
        EphemeralHomeModuleRank::NotShown => -1.0,
    }
}

/// `CardSignalMap`: for each card, the index of each of its signals.
pub type CardSignalMap = BTreeMap<CardName, BTreeMap<SignalKey, usize>>;

/// `AllCardSignals`: holds all signals of all the cards in the registry, and a
/// key to fetch the signal of each card.
#[derive(Debug, Default)]
pub struct AllCardSignals {
    signal_map: CardSignalMap,
    signals: Vec<f32>,
}

impl AllCardSignals {
    pub fn new(signal_map: CardSignalMap, signals: Vec<f32>) -> Self {
        Self {
            signal_map,
            signals,
        }
    }

    /// `AllCardSignals::GetSignal`. Returns `None` when the card or the signal
    /// is not found. The C++ `CHECK` on the index is returned as `None` here, so
    /// an index past the end of `signals` gives `None` too.
    pub fn get_signal(&self, card_name: &str, signal_key: &str) -> Option<f32> {
        let index = *self.signal_map.get(card_name)?.get(signal_key)?;
        self.signals.get(index).copied()
    }
}

/// `CardSelectionSignals`: provides the signals that one card needs.
#[derive(Debug)]
pub struct CardSelectionSignals<'a> {
    all_signals: &'a AllCardSignals,
    card_name: CardName,
}

impl<'a> CardSelectionSignals<'a> {
    pub fn new(all_signals: &'a AllCardSignals, card_name: &str) -> Self {
        Self {
            all_signals,
            card_name: card_name.to_owned(),
        }
    }

    /// Returns the result of the signal query for `signal_key`, or `None` if
    /// the key is not found.
    pub fn get_signal(&self, signal_key: &str) -> Option<f32> {
        self.all_signals.get_signal(&self.card_name, signal_key)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn result_conversion() {
        assert!(
            (ephemeral_home_module_rank_to_score(EphemeralHomeModuleRank::Last) - 0.01).abs()
                < 0.00001
        );
        assert!(
            (ephemeral_home_module_rank_to_score(EphemeralHomeModuleRank::Top) - 1.0).abs()
                < 0.00001
        );
    }

    #[test]
    fn get_signals() {
        let mut map = CardSignalMap::new();
        map.entry("card1".to_owned())
            .or_default()
            .insert("signal1".to_owned(), 0);
        map.entry("card1".to_owned())
            .or_default()
            .insert("signal2".to_owned(), 1);
        map.entry("card2".to_owned())
            .or_default()
            .insert("signal1".to_owned(), 2);
        let all_signal_vector = vec![100.0, 200.0, 300.0];
        let all_signals = AllCardSignals::new(map, all_signal_vector);

        let card_signal = CardSelectionSignals::new(&all_signals, "card1");
        assert_eq!(card_signal.get_signal("missing_signal"), None);
        let res1 = card_signal.get_signal("signal2");
        assert!(res1.is_some());
        let value = res1.unwrap_or(0.0);
        assert!((value - 200.0).abs() < 0.01);

        let missing_card = CardSelectionSignals::new(&all_signals, "missing_card");
        assert_eq!(missing_card.get_signal("signal1"), None);
    }
}
