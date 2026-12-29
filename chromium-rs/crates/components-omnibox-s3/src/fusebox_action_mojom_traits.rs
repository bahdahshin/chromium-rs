// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of components/omnibox/browser/fusebox_action_mojom_traits.{h,cc}.
//!
//! `EnumTraits<fusebox_action::mojom::SuggestInventory, omnibox::SuggestInventory>`.
//! The mojom enum is closed in Rust, so a value that the wire does not list
//! cannot reach `from_mojom`. The C++ `FromMojom` returns `std::nullopt` for
//! that case; here the match is exhaustive and returns `Some` for every value.

use chromium_mojom::components::omnibox::browser::fusebox_action::SuggestInventory as MojomSuggestInventory;
use chromium_proto::third_party::omnibox_proto::suggest_inventory::SuggestInventory;

/// `EnumTraits<fusebox_action::mojom::SuggestInventory, omnibox::SuggestInventory>`.
pub struct SuggestInventoryTraits;

impl SuggestInventoryTraits {
    /// `EnumTraits::ToMojom`. Every value that is not listed in the switch,
    /// including values that the proto does not name, becomes `kDefault`.
    pub fn to_mojom(input: SuggestInventory) -> MojomSuggestInventory {
        match input {
            SuggestInventory::SUGGEST_INVENTORY_DEFAULT => MojomSuggestInventory::kDefault,
            SuggestInventory::SUGGEST_INVENTORY_TRAVEL => MojomSuggestInventory::kTravel,
            SuggestInventory::SUGGEST_INVENTORY_AIM_IO_HP_TAKEOVER => {
                MojomSuggestInventory::kAimTakeover
            }
            SuggestInventory::SUGGEST_INVENTORY_IMG_GEN_IO_HP_TAKEOVER => {
                MojomSuggestInventory::kImageGenTakeover
            }
            SuggestInventory::SUGGEST_INVENTORY_AIM_CONVERSATION_STARTERS => {
                MojomSuggestInventory::kConversationStarters
            }
            SuggestInventory::SUGGEST_INVENTORY_AI_HP_CREATE_CHIP => {
                MojomSuggestInventory::kAiHpCreateChip
            }
            SuggestInventory::SUGGEST_INVENTORY_AI_HP_GET_IT_DONE_CHIP => {
                MojomSuggestInventory::kAiHpGetItDoneChip
            }
            SuggestInventory::SUGGEST_INVENTORY_AI_HP_SIMPLIFY_CHIP => {
                MojomSuggestInventory::kAiHpSimplifyChip
            }
            SuggestInventory::SUGGEST_INVENTORY_AI_HP_IFL => MojomSuggestInventory::kAiHpIfl,
            SuggestInventory::SUGGEST_INVENTORY_AI_HP_RESERVATIONS => {
                MojomSuggestInventory::kAiHpReservations
            }
            SuggestInventory::SUGGEST_INVENTORY_BRAINSTORM => MojomSuggestInventory::kBrainstorm,
            SuggestInventory::SUGGEST_INVENTORY_HELP_ME_LEARN => {
                MojomSuggestInventory::kHelpMeLearn
            }
            SuggestInventory::SUGGEST_INVENTORY_WRITE_OR_EDIT => {
                MojomSuggestInventory::kWriteOrEdit
            }
            SuggestInventory::SUGGEST_INVENTORY_ADD_FILE => MojomSuggestInventory::kAddFile,
            SuggestInventory::SUGGEST_INVENTORY_ADD_TAB => MojomSuggestInventory::kAddTab,
            SuggestInventory::SUGGEST_INVENTORY_AIM_IMAGES => MojomSuggestInventory::kAimImages,
            SuggestInventory::SUGGEST_INVENTORY_IMAGE_GEN_SEASONAL_PROMO => {
                MojomSuggestInventory::kImageGenSeasonalPromo
            }
            _ => MojomSuggestInventory::kDefault,
        }
    }

    /// `EnumTraits::FromMojom`.
    pub fn from_mojom(input: MojomSuggestInventory) -> Option<SuggestInventory> {
        Some(match input {
            MojomSuggestInventory::kDefault => SuggestInventory::SUGGEST_INVENTORY_DEFAULT,
            MojomSuggestInventory::kTravel => SuggestInventory::SUGGEST_INVENTORY_TRAVEL,
            MojomSuggestInventory::kAimTakeover => {
                SuggestInventory::SUGGEST_INVENTORY_AIM_IO_HP_TAKEOVER
            }
            MojomSuggestInventory::kImageGenTakeover => {
                SuggestInventory::SUGGEST_INVENTORY_IMG_GEN_IO_HP_TAKEOVER
            }
            MojomSuggestInventory::kConversationStarters => {
                SuggestInventory::SUGGEST_INVENTORY_AIM_CONVERSATION_STARTERS
            }
            MojomSuggestInventory::kAiHpCreateChip => {
                SuggestInventory::SUGGEST_INVENTORY_AI_HP_CREATE_CHIP
            }
            MojomSuggestInventory::kAiHpGetItDoneChip => {
                SuggestInventory::SUGGEST_INVENTORY_AI_HP_GET_IT_DONE_CHIP
            }
            MojomSuggestInventory::kAiHpSimplifyChip => {
                SuggestInventory::SUGGEST_INVENTORY_AI_HP_SIMPLIFY_CHIP
            }
            MojomSuggestInventory::kAiHpIfl => SuggestInventory::SUGGEST_INVENTORY_AI_HP_IFL,
            MojomSuggestInventory::kAiHpReservations => {
                SuggestInventory::SUGGEST_INVENTORY_AI_HP_RESERVATIONS
            }
            MojomSuggestInventory::kBrainstorm => SuggestInventory::SUGGEST_INVENTORY_BRAINSTORM,
            MojomSuggestInventory::kHelpMeLearn => {
                SuggestInventory::SUGGEST_INVENTORY_HELP_ME_LEARN
            }
            MojomSuggestInventory::kWriteOrEdit => {
                SuggestInventory::SUGGEST_INVENTORY_WRITE_OR_EDIT
            }
            MojomSuggestInventory::kAddFile => SuggestInventory::SUGGEST_INVENTORY_ADD_FILE,
            MojomSuggestInventory::kAddTab => SuggestInventory::SUGGEST_INVENTORY_ADD_TAB,
            MojomSuggestInventory::kAimImages => SuggestInventory::SUGGEST_INVENTORY_AIM_IMAGES,
            MojomSuggestInventory::kImageGenSeasonalPromo => {
                SuggestInventory::SUGGEST_INVENTORY_IMAGE_GEN_SEASONAL_PROMO
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_every_mojom_value() {
        for &value in MojomSuggestInventory::ALL {
            let proto = SuggestInventoryTraits::from_mojom(value);
            assert!(proto.is_some());
            let Some(proto) = proto else { return };
            assert_eq!(SuggestInventoryTraits::to_mojom(proto), value);
        }
    }

    #[test]
    fn unlisted_proto_value_becomes_default() {
        assert_eq!(
            SuggestInventoryTraits::to_mojom(SuggestInventory(999)),
            MojomSuggestInventory::kDefault
        );
    }
}
