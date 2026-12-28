// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/omnibox/browser/suggest_inventory_fallback_prompts.h`.
//!
//! The prompts are pairs of grit string ids (`IDS_NTP_ACTION_CHIP_...`). The
//! numbers of the ids are given out at build time, so the ids are the variants
//! of [`StringId`], and [`StringId::c_name`] gives the C++ name. The text that
//! an id stands for is looked up by the caller (`l10n_util`).
//!
//! The C++ `std::to_array` tables are arrays here, in the same order.

/// A grit string id used by the suggest inventory fallback prompts. The names
/// are the C++ names in Rust style.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StringId {
    /// `IDS_NTP_ACTION_CHIP_BRAINSTORM_SHORT_PROMPT_1`.
    NtpActionChipBrainstormShortPrompt1,
    /// `IDS_NTP_ACTION_CHIP_BRAINSTORM_PROMPT_3`.
    NtpActionChipBrainstormPrompt3,
    /// `IDS_NTP_ACTION_CHIP_BRAINSTORM_SHORT_PROMPT_2`.
    NtpActionChipBrainstormShortPrompt2,
    /// `IDS_NTP_ACTION_CHIP_BRAINSTORM_PROMPT_5`.
    NtpActionChipBrainstormPrompt5,
    /// `IDS_NTP_ACTION_CHIP_BRAINSTORM_SHORT_PROMPT_3`.
    NtpActionChipBrainstormShortPrompt3,
    /// `IDS_NTP_ACTION_CHIP_BRAINSTORM_PROMPT_6`.
    NtpActionChipBrainstormPrompt6,
    /// `IDS_NTP_ACTION_CHIP_BRAINSTORM_SHORT_PROMPT_4`.
    NtpActionChipBrainstormShortPrompt4,
    /// `IDS_NTP_ACTION_CHIP_BRAINSTORM_PROMPT_7`.
    NtpActionChipBrainstormPrompt7,
    /// `IDS_NTP_ACTION_CHIP_BRAINSTORM_SHORT_PROMPT_5`.
    NtpActionChipBrainstormShortPrompt5,
    /// `IDS_NTP_ACTION_CHIP_BRAINSTORM_PROMPT_8`.
    NtpActionChipBrainstormPrompt8,
    /// `IDS_NTP_ACTION_CHIP_BRAINSTORM_SHORT_PROMPT_6`.
    NtpActionChipBrainstormShortPrompt6,
    /// `IDS_NTP_ACTION_CHIP_BRAINSTORM_PROMPT_9`.
    NtpActionChipBrainstormPrompt9,
    /// `IDS_NTP_ACTION_CHIP_BRAINSTORM_SHORT_PROMPT_7`.
    NtpActionChipBrainstormShortPrompt7,
    /// `IDS_NTP_ACTION_CHIP_BRAINSTORM_PROMPT_11`.
    NtpActionChipBrainstormPrompt11,
    /// `IDS_NTP_ACTION_CHIP_BRAINSTORM_SHORT_PROMPT_8`.
    NtpActionChipBrainstormShortPrompt8,
    /// `IDS_NTP_ACTION_CHIP_BRAINSTORM_PROMPT_12`.
    NtpActionChipBrainstormPrompt12,
    /// `IDS_NTP_ACTION_CHIP_BRAINSTORM_SHORT_PROMPT_9`.
    NtpActionChipBrainstormShortPrompt9,
    /// `IDS_NTP_ACTION_CHIP_BRAINSTORM_PROMPT_13`.
    NtpActionChipBrainstormPrompt13,
    /// `IDS_NTP_ACTION_CHIP_BRAINSTORM_SHORT_PROMPT_10`.
    NtpActionChipBrainstormShortPrompt10,
    /// `IDS_NTP_ACTION_CHIP_BRAINSTORM_PROMPT_15`.
    NtpActionChipBrainstormPrompt15,
    /// `IDS_NTP_ACTION_CHIP_BRAINSTORM_SHORT_PROMPT_11`.
    NtpActionChipBrainstormShortPrompt11,
    /// `IDS_NTP_ACTION_CHIP_BRAINSTORM_PROMPT_17`.
    NtpActionChipBrainstormPrompt17,
    /// `IDS_NTP_ACTION_CHIP_BRAINSTORM_SHORT_PROMPT_12`.
    NtpActionChipBrainstormShortPrompt12,
    /// `IDS_NTP_ACTION_CHIP_BRAINSTORM_PROMPT_18`.
    NtpActionChipBrainstormPrompt18,
    /// `IDS_NTP_ACTION_CHIP_BRAINSTORM_SHORT_PROMPT_13`.
    NtpActionChipBrainstormShortPrompt13,
    /// `IDS_NTP_ACTION_CHIP_BRAINSTORM_PROMPT_19`.
    NtpActionChipBrainstormPrompt19,
    /// `IDS_NTP_ACTION_CHIP_BRAINSTORM_SHORT_PROMPT_14`.
    NtpActionChipBrainstormShortPrompt14,
    /// `IDS_NTP_ACTION_CHIP_BRAINSTORM_PROMPT_23`.
    NtpActionChipBrainstormPrompt23,
    /// `IDS_NTP_ACTION_CHIP_BRAINSTORM_SHORT_PROMPT_15`.
    NtpActionChipBrainstormShortPrompt15,
    /// `IDS_NTP_ACTION_CHIP_BRAINSTORM_PROMPT_24`.
    NtpActionChipBrainstormPrompt24,
    /// `IDS_NTP_ACTION_CHIP_BRAINSTORM_SHORT_PROMPT_16`.
    NtpActionChipBrainstormShortPrompt16,
    /// `IDS_NTP_ACTION_CHIP_BRAINSTORM_PROMPT_25`.
    NtpActionChipBrainstormPrompt25,
    /// `IDS_NTP_ACTION_CHIP_BRAINSTORM_SHORT_PROMPT_17`.
    NtpActionChipBrainstormShortPrompt17,
    /// `IDS_NTP_ACTION_CHIP_BRAINSTORM_PROMPT_26`.
    NtpActionChipBrainstormPrompt26,
    /// `IDS_NTP_ACTION_CHIP_BRAINSTORM_SHORT_PROMPT_18`.
    NtpActionChipBrainstormShortPrompt18,
    /// `IDS_NTP_ACTION_CHIP_BRAINSTORM_PROMPT_27`.
    NtpActionChipBrainstormPrompt27,
    /// `IDS_NTP_ACTION_CHIP_BRAINSTORM_SHORT_PROMPT_19`.
    NtpActionChipBrainstormShortPrompt19,
    /// `IDS_NTP_ACTION_CHIP_BRAINSTORM_PROMPT_28`.
    NtpActionChipBrainstormPrompt28,
    /// `IDS_NTP_ACTION_CHIP_HELP_ME_LEARN_SHORT_PROMPT_1`.
    NtpActionChipHelpMeLearnShortPrompt1,
    /// `IDS_NTP_ACTION_CHIP_HELP_ME_LEARN_PROMPT_1`.
    NtpActionChipHelpMeLearnPrompt1,
    /// `IDS_NTP_ACTION_CHIP_HELP_ME_LEARN_SHORT_PROMPT_2`.
    NtpActionChipHelpMeLearnShortPrompt2,
    /// `IDS_NTP_ACTION_CHIP_HELP_ME_LEARN_PROMPT_2`.
    NtpActionChipHelpMeLearnPrompt2,
    /// `IDS_NTP_ACTION_CHIP_HELP_ME_LEARN_SHORT_PROMPT_3`.
    NtpActionChipHelpMeLearnShortPrompt3,
    /// `IDS_NTP_ACTION_CHIP_HELP_ME_LEARN_PROMPT_3`.
    NtpActionChipHelpMeLearnPrompt3,
    /// `IDS_NTP_ACTION_CHIP_HELP_ME_LEARN_SHORT_PROMPT_4`.
    NtpActionChipHelpMeLearnShortPrompt4,
    /// `IDS_NTP_ACTION_CHIP_HELP_ME_LEARN_PROMPT_4`.
    NtpActionChipHelpMeLearnPrompt4,
    /// `IDS_NTP_ACTION_CHIP_HELP_ME_LEARN_SHORT_PROMPT_5`.
    NtpActionChipHelpMeLearnShortPrompt5,
    /// `IDS_NTP_ACTION_CHIP_HELP_ME_LEARN_PROMPT_5`.
    NtpActionChipHelpMeLearnPrompt5,
    /// `IDS_NTP_ACTION_CHIP_HELP_ME_LEARN_SHORT_PROMPT_6`.
    NtpActionChipHelpMeLearnShortPrompt6,
    /// `IDS_NTP_ACTION_CHIP_HELP_ME_LEARN_PROMPT_6`.
    NtpActionChipHelpMeLearnPrompt6,
    /// `IDS_NTP_ACTION_CHIP_HELP_ME_LEARN_SHORT_PROMPT_7`.
    NtpActionChipHelpMeLearnShortPrompt7,
    /// `IDS_NTP_ACTION_CHIP_HELP_ME_LEARN_PROMPT_7`.
    NtpActionChipHelpMeLearnPrompt7,
    /// `IDS_NTP_ACTION_CHIP_WRITE_EDIT_SHORT_PROMPT_1`.
    NtpActionChipWriteEditShortPrompt1,
    /// `IDS_NTP_ACTION_CHIP_WRITE_EDIT_PROMPT_1`.
    NtpActionChipWriteEditPrompt1,
    /// `IDS_NTP_ACTION_CHIP_WRITE_EDIT_SHORT_PROMPT_2`.
    NtpActionChipWriteEditShortPrompt2,
    /// `IDS_NTP_ACTION_CHIP_WRITE_EDIT_PROMPT_2`.
    NtpActionChipWriteEditPrompt2,
    /// `IDS_NTP_ACTION_CHIP_WRITE_EDIT_SHORT_PROMPT_3`.
    NtpActionChipWriteEditShortPrompt3,
    /// `IDS_NTP_ACTION_CHIP_WRITE_EDIT_PROMPT_3`.
    NtpActionChipWriteEditPrompt3,
    /// `IDS_NTP_ACTION_CHIP_WRITE_EDIT_SHORT_PROMPT_4`.
    NtpActionChipWriteEditShortPrompt4,
    /// `IDS_NTP_ACTION_CHIP_WRITE_EDIT_PROMPT_4`.
    NtpActionChipWriteEditPrompt4,
    /// `IDS_NTP_ACTION_CHIP_WRITE_EDIT_SHORT_PROMPT_5`.
    NtpActionChipWriteEditShortPrompt5,
    /// `IDS_NTP_ACTION_CHIP_WRITE_EDIT_PROMPT_5`.
    NtpActionChipWriteEditPrompt5,
    /// `IDS_NTP_ACTION_CHIP_WRITE_EDIT_SHORT_PROMPT_6`.
    NtpActionChipWriteEditShortPrompt6,
    /// `IDS_NTP_ACTION_CHIP_WRITE_EDIT_PROMPT_6`.
    NtpActionChipWriteEditPrompt6,
    /// `IDS_NTP_ACTION_CHIP_WRITE_EDIT_SHORT_PROMPT_7`.
    NtpActionChipWriteEditShortPrompt7,
    /// `IDS_NTP_ACTION_CHIP_WRITE_EDIT_PROMPT_7`.
    NtpActionChipWriteEditPrompt7,
    /// `IDS_NTP_ACTION_CHIP_WRITE_EDIT_SHORT_PROMPT_8`.
    NtpActionChipWriteEditShortPrompt8,
    /// `IDS_NTP_ACTION_CHIP_WRITE_EDIT_PROMPT_8`.
    NtpActionChipWriteEditPrompt8,
}

impl StringId {
    /// The C++ name of the id, as in the grit header.
    pub const fn c_name(self) -> &'static str {
        match self {
            Self::NtpActionChipBrainstormShortPrompt1 => {
                "IDS_NTP_ACTION_CHIP_BRAINSTORM_SHORT_PROMPT_1"
            }
            Self::NtpActionChipBrainstormPrompt3 => "IDS_NTP_ACTION_CHIP_BRAINSTORM_PROMPT_3",
            Self::NtpActionChipBrainstormShortPrompt2 => {
                "IDS_NTP_ACTION_CHIP_BRAINSTORM_SHORT_PROMPT_2"
            }
            Self::NtpActionChipBrainstormPrompt5 => "IDS_NTP_ACTION_CHIP_BRAINSTORM_PROMPT_5",
            Self::NtpActionChipBrainstormShortPrompt3 => {
                "IDS_NTP_ACTION_CHIP_BRAINSTORM_SHORT_PROMPT_3"
            }
            Self::NtpActionChipBrainstormPrompt6 => "IDS_NTP_ACTION_CHIP_BRAINSTORM_PROMPT_6",
            Self::NtpActionChipBrainstormShortPrompt4 => {
                "IDS_NTP_ACTION_CHIP_BRAINSTORM_SHORT_PROMPT_4"
            }
            Self::NtpActionChipBrainstormPrompt7 => "IDS_NTP_ACTION_CHIP_BRAINSTORM_PROMPT_7",
            Self::NtpActionChipBrainstormShortPrompt5 => {
                "IDS_NTP_ACTION_CHIP_BRAINSTORM_SHORT_PROMPT_5"
            }
            Self::NtpActionChipBrainstormPrompt8 => "IDS_NTP_ACTION_CHIP_BRAINSTORM_PROMPT_8",
            Self::NtpActionChipBrainstormShortPrompt6 => {
                "IDS_NTP_ACTION_CHIP_BRAINSTORM_SHORT_PROMPT_6"
            }
            Self::NtpActionChipBrainstormPrompt9 => "IDS_NTP_ACTION_CHIP_BRAINSTORM_PROMPT_9",
            Self::NtpActionChipBrainstormShortPrompt7 => {
                "IDS_NTP_ACTION_CHIP_BRAINSTORM_SHORT_PROMPT_7"
            }
            Self::NtpActionChipBrainstormPrompt11 => "IDS_NTP_ACTION_CHIP_BRAINSTORM_PROMPT_11",
            Self::NtpActionChipBrainstormShortPrompt8 => {
                "IDS_NTP_ACTION_CHIP_BRAINSTORM_SHORT_PROMPT_8"
            }
            Self::NtpActionChipBrainstormPrompt12 => "IDS_NTP_ACTION_CHIP_BRAINSTORM_PROMPT_12",
            Self::NtpActionChipBrainstormShortPrompt9 => {
                "IDS_NTP_ACTION_CHIP_BRAINSTORM_SHORT_PROMPT_9"
            }
            Self::NtpActionChipBrainstormPrompt13 => "IDS_NTP_ACTION_CHIP_BRAINSTORM_PROMPT_13",
            Self::NtpActionChipBrainstormShortPrompt10 => {
                "IDS_NTP_ACTION_CHIP_BRAINSTORM_SHORT_PROMPT_10"
            }
            Self::NtpActionChipBrainstormPrompt15 => "IDS_NTP_ACTION_CHIP_BRAINSTORM_PROMPT_15",
            Self::NtpActionChipBrainstormShortPrompt11 => {
                "IDS_NTP_ACTION_CHIP_BRAINSTORM_SHORT_PROMPT_11"
            }
            Self::NtpActionChipBrainstormPrompt17 => "IDS_NTP_ACTION_CHIP_BRAINSTORM_PROMPT_17",
            Self::NtpActionChipBrainstormShortPrompt12 => {
                "IDS_NTP_ACTION_CHIP_BRAINSTORM_SHORT_PROMPT_12"
            }
            Self::NtpActionChipBrainstormPrompt18 => "IDS_NTP_ACTION_CHIP_BRAINSTORM_PROMPT_18",
            Self::NtpActionChipBrainstormShortPrompt13 => {
                "IDS_NTP_ACTION_CHIP_BRAINSTORM_SHORT_PROMPT_13"
            }
            Self::NtpActionChipBrainstormPrompt19 => "IDS_NTP_ACTION_CHIP_BRAINSTORM_PROMPT_19",
            Self::NtpActionChipBrainstormShortPrompt14 => {
                "IDS_NTP_ACTION_CHIP_BRAINSTORM_SHORT_PROMPT_14"
            }
            Self::NtpActionChipBrainstormPrompt23 => "IDS_NTP_ACTION_CHIP_BRAINSTORM_PROMPT_23",
            Self::NtpActionChipBrainstormShortPrompt15 => {
                "IDS_NTP_ACTION_CHIP_BRAINSTORM_SHORT_PROMPT_15"
            }
            Self::NtpActionChipBrainstormPrompt24 => "IDS_NTP_ACTION_CHIP_BRAINSTORM_PROMPT_24",
            Self::NtpActionChipBrainstormShortPrompt16 => {
                "IDS_NTP_ACTION_CHIP_BRAINSTORM_SHORT_PROMPT_16"
            }
            Self::NtpActionChipBrainstormPrompt25 => "IDS_NTP_ACTION_CHIP_BRAINSTORM_PROMPT_25",
            Self::NtpActionChipBrainstormShortPrompt17 => {
                "IDS_NTP_ACTION_CHIP_BRAINSTORM_SHORT_PROMPT_17"
            }
            Self::NtpActionChipBrainstormPrompt26 => "IDS_NTP_ACTION_CHIP_BRAINSTORM_PROMPT_26",
            Self::NtpActionChipBrainstormShortPrompt18 => {
                "IDS_NTP_ACTION_CHIP_BRAINSTORM_SHORT_PROMPT_18"
            }
            Self::NtpActionChipBrainstormPrompt27 => "IDS_NTP_ACTION_CHIP_BRAINSTORM_PROMPT_27",
            Self::NtpActionChipBrainstormShortPrompt19 => {
                "IDS_NTP_ACTION_CHIP_BRAINSTORM_SHORT_PROMPT_19"
            }
            Self::NtpActionChipBrainstormPrompt28 => "IDS_NTP_ACTION_CHIP_BRAINSTORM_PROMPT_28",
            Self::NtpActionChipHelpMeLearnShortPrompt1 => {
                "IDS_NTP_ACTION_CHIP_HELP_ME_LEARN_SHORT_PROMPT_1"
            }
            Self::NtpActionChipHelpMeLearnPrompt1 => "IDS_NTP_ACTION_CHIP_HELP_ME_LEARN_PROMPT_1",
            Self::NtpActionChipHelpMeLearnShortPrompt2 => {
                "IDS_NTP_ACTION_CHIP_HELP_ME_LEARN_SHORT_PROMPT_2"
            }
            Self::NtpActionChipHelpMeLearnPrompt2 => "IDS_NTP_ACTION_CHIP_HELP_ME_LEARN_PROMPT_2",
            Self::NtpActionChipHelpMeLearnShortPrompt3 => {
                "IDS_NTP_ACTION_CHIP_HELP_ME_LEARN_SHORT_PROMPT_3"
            }
            Self::NtpActionChipHelpMeLearnPrompt3 => "IDS_NTP_ACTION_CHIP_HELP_ME_LEARN_PROMPT_3",
            Self::NtpActionChipHelpMeLearnShortPrompt4 => {
                "IDS_NTP_ACTION_CHIP_HELP_ME_LEARN_SHORT_PROMPT_4"
            }
            Self::NtpActionChipHelpMeLearnPrompt4 => "IDS_NTP_ACTION_CHIP_HELP_ME_LEARN_PROMPT_4",
            Self::NtpActionChipHelpMeLearnShortPrompt5 => {
                "IDS_NTP_ACTION_CHIP_HELP_ME_LEARN_SHORT_PROMPT_5"
            }
            Self::NtpActionChipHelpMeLearnPrompt5 => "IDS_NTP_ACTION_CHIP_HELP_ME_LEARN_PROMPT_5",
            Self::NtpActionChipHelpMeLearnShortPrompt6 => {
                "IDS_NTP_ACTION_CHIP_HELP_ME_LEARN_SHORT_PROMPT_6"
            }
            Self::NtpActionChipHelpMeLearnPrompt6 => "IDS_NTP_ACTION_CHIP_HELP_ME_LEARN_PROMPT_6",
            Self::NtpActionChipHelpMeLearnShortPrompt7 => {
                "IDS_NTP_ACTION_CHIP_HELP_ME_LEARN_SHORT_PROMPT_7"
            }
            Self::NtpActionChipHelpMeLearnPrompt7 => "IDS_NTP_ACTION_CHIP_HELP_ME_LEARN_PROMPT_7",
            Self::NtpActionChipWriteEditShortPrompt1 => {
                "IDS_NTP_ACTION_CHIP_WRITE_EDIT_SHORT_PROMPT_1"
            }
            Self::NtpActionChipWriteEditPrompt1 => "IDS_NTP_ACTION_CHIP_WRITE_EDIT_PROMPT_1",
            Self::NtpActionChipWriteEditShortPrompt2 => {
                "IDS_NTP_ACTION_CHIP_WRITE_EDIT_SHORT_PROMPT_2"
            }
            Self::NtpActionChipWriteEditPrompt2 => "IDS_NTP_ACTION_CHIP_WRITE_EDIT_PROMPT_2",
            Self::NtpActionChipWriteEditShortPrompt3 => {
                "IDS_NTP_ACTION_CHIP_WRITE_EDIT_SHORT_PROMPT_3"
            }
            Self::NtpActionChipWriteEditPrompt3 => "IDS_NTP_ACTION_CHIP_WRITE_EDIT_PROMPT_3",
            Self::NtpActionChipWriteEditShortPrompt4 => {
                "IDS_NTP_ACTION_CHIP_WRITE_EDIT_SHORT_PROMPT_4"
            }
            Self::NtpActionChipWriteEditPrompt4 => "IDS_NTP_ACTION_CHIP_WRITE_EDIT_PROMPT_4",
            Self::NtpActionChipWriteEditShortPrompt5 => {
                "IDS_NTP_ACTION_CHIP_WRITE_EDIT_SHORT_PROMPT_5"
            }
            Self::NtpActionChipWriteEditPrompt5 => "IDS_NTP_ACTION_CHIP_WRITE_EDIT_PROMPT_5",
            Self::NtpActionChipWriteEditShortPrompt6 => {
                "IDS_NTP_ACTION_CHIP_WRITE_EDIT_SHORT_PROMPT_6"
            }
            Self::NtpActionChipWriteEditPrompt6 => "IDS_NTP_ACTION_CHIP_WRITE_EDIT_PROMPT_6",
            Self::NtpActionChipWriteEditShortPrompt7 => {
                "IDS_NTP_ACTION_CHIP_WRITE_EDIT_SHORT_PROMPT_7"
            }
            Self::NtpActionChipWriteEditPrompt7 => "IDS_NTP_ACTION_CHIP_WRITE_EDIT_PROMPT_7",
            Self::NtpActionChipWriteEditShortPrompt8 => {
                "IDS_NTP_ACTION_CHIP_WRITE_EDIT_SHORT_PROMPT_8"
            }
            Self::NtpActionChipWriteEditPrompt8 => "IDS_NTP_ACTION_CHIP_WRITE_EDIT_PROMPT_8",
        }
    }
}

/// `omnibox::SuggestFallbackPrompt`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SuggestFallbackPrompt {
    /// `short_prompt_id`.
    pub short_prompt_id: StringId,
    /// `long_prompt_id`.
    pub long_prompt_id: StringId,
}

/// `kBrainstormPrompts`: 19 prompts.
pub const BRAINSTORM_PROMPTS: [SuggestFallbackPrompt; 19] = [
    SuggestFallbackPrompt {
        short_prompt_id: StringId::NtpActionChipBrainstormShortPrompt1,
        long_prompt_id: StringId::NtpActionChipBrainstormPrompt3,
    },
    SuggestFallbackPrompt {
        short_prompt_id: StringId::NtpActionChipBrainstormShortPrompt2,
        long_prompt_id: StringId::NtpActionChipBrainstormPrompt5,
    },
    SuggestFallbackPrompt {
        short_prompt_id: StringId::NtpActionChipBrainstormShortPrompt3,
        long_prompt_id: StringId::NtpActionChipBrainstormPrompt6,
    },
    SuggestFallbackPrompt {
        short_prompt_id: StringId::NtpActionChipBrainstormShortPrompt4,
        long_prompt_id: StringId::NtpActionChipBrainstormPrompt7,
    },
    SuggestFallbackPrompt {
        short_prompt_id: StringId::NtpActionChipBrainstormShortPrompt5,
        long_prompt_id: StringId::NtpActionChipBrainstormPrompt8,
    },
    SuggestFallbackPrompt {
        short_prompt_id: StringId::NtpActionChipBrainstormShortPrompt6,
        long_prompt_id: StringId::NtpActionChipBrainstormPrompt9,
    },
    SuggestFallbackPrompt {
        short_prompt_id: StringId::NtpActionChipBrainstormShortPrompt7,
        long_prompt_id: StringId::NtpActionChipBrainstormPrompt11,
    },
    SuggestFallbackPrompt {
        short_prompt_id: StringId::NtpActionChipBrainstormShortPrompt8,
        long_prompt_id: StringId::NtpActionChipBrainstormPrompt12,
    },
    SuggestFallbackPrompt {
        short_prompt_id: StringId::NtpActionChipBrainstormShortPrompt9,
        long_prompt_id: StringId::NtpActionChipBrainstormPrompt13,
    },
    SuggestFallbackPrompt {
        short_prompt_id: StringId::NtpActionChipBrainstormShortPrompt10,
        long_prompt_id: StringId::NtpActionChipBrainstormPrompt15,
    },
    SuggestFallbackPrompt {
        short_prompt_id: StringId::NtpActionChipBrainstormShortPrompt11,
        long_prompt_id: StringId::NtpActionChipBrainstormPrompt17,
    },
    SuggestFallbackPrompt {
        short_prompt_id: StringId::NtpActionChipBrainstormShortPrompt12,
        long_prompt_id: StringId::NtpActionChipBrainstormPrompt18,
    },
    SuggestFallbackPrompt {
        short_prompt_id: StringId::NtpActionChipBrainstormShortPrompt13,
        long_prompt_id: StringId::NtpActionChipBrainstormPrompt19,
    },
    SuggestFallbackPrompt {
        short_prompt_id: StringId::NtpActionChipBrainstormShortPrompt14,
        long_prompt_id: StringId::NtpActionChipBrainstormPrompt23,
    },
    SuggestFallbackPrompt {
        short_prompt_id: StringId::NtpActionChipBrainstormShortPrompt15,
        long_prompt_id: StringId::NtpActionChipBrainstormPrompt24,
    },
    SuggestFallbackPrompt {
        short_prompt_id: StringId::NtpActionChipBrainstormShortPrompt16,
        long_prompt_id: StringId::NtpActionChipBrainstormPrompt25,
    },
    SuggestFallbackPrompt {
        short_prompt_id: StringId::NtpActionChipBrainstormShortPrompt17,
        long_prompt_id: StringId::NtpActionChipBrainstormPrompt26,
    },
    SuggestFallbackPrompt {
        short_prompt_id: StringId::NtpActionChipBrainstormShortPrompt18,
        long_prompt_id: StringId::NtpActionChipBrainstormPrompt27,
    },
    SuggestFallbackPrompt {
        short_prompt_id: StringId::NtpActionChipBrainstormShortPrompt19,
        long_prompt_id: StringId::NtpActionChipBrainstormPrompt28,
    },
];

/// `kHelpMeLearnPrompts`: 7 prompts.
pub const HELP_ME_LEARN_PROMPTS: [SuggestFallbackPrompt; 7] = [
    SuggestFallbackPrompt {
        short_prompt_id: StringId::NtpActionChipHelpMeLearnShortPrompt1,
        long_prompt_id: StringId::NtpActionChipHelpMeLearnPrompt1,
    },
    SuggestFallbackPrompt {
        short_prompt_id: StringId::NtpActionChipHelpMeLearnShortPrompt2,
        long_prompt_id: StringId::NtpActionChipHelpMeLearnPrompt2,
    },
    SuggestFallbackPrompt {
        short_prompt_id: StringId::NtpActionChipHelpMeLearnShortPrompt3,
        long_prompt_id: StringId::NtpActionChipHelpMeLearnPrompt3,
    },
    SuggestFallbackPrompt {
        short_prompt_id: StringId::NtpActionChipHelpMeLearnShortPrompt4,
        long_prompt_id: StringId::NtpActionChipHelpMeLearnPrompt4,
    },
    SuggestFallbackPrompt {
        short_prompt_id: StringId::NtpActionChipHelpMeLearnShortPrompt5,
        long_prompt_id: StringId::NtpActionChipHelpMeLearnPrompt5,
    },
    SuggestFallbackPrompt {
        short_prompt_id: StringId::NtpActionChipHelpMeLearnShortPrompt6,
        long_prompt_id: StringId::NtpActionChipHelpMeLearnPrompt6,
    },
    SuggestFallbackPrompt {
        short_prompt_id: StringId::NtpActionChipHelpMeLearnShortPrompt7,
        long_prompt_id: StringId::NtpActionChipHelpMeLearnPrompt7,
    },
];

/// `kWriteOrEditPrompts`: 8 prompts.
pub const WRITE_OR_EDIT_PROMPTS: [SuggestFallbackPrompt; 8] = [
    SuggestFallbackPrompt {
        short_prompt_id: StringId::NtpActionChipWriteEditShortPrompt1,
        long_prompt_id: StringId::NtpActionChipWriteEditPrompt1,
    },
    SuggestFallbackPrompt {
        short_prompt_id: StringId::NtpActionChipWriteEditShortPrompt2,
        long_prompt_id: StringId::NtpActionChipWriteEditPrompt2,
    },
    SuggestFallbackPrompt {
        short_prompt_id: StringId::NtpActionChipWriteEditShortPrompt3,
        long_prompt_id: StringId::NtpActionChipWriteEditPrompt3,
    },
    SuggestFallbackPrompt {
        short_prompt_id: StringId::NtpActionChipWriteEditShortPrompt4,
        long_prompt_id: StringId::NtpActionChipWriteEditPrompt4,
    },
    SuggestFallbackPrompt {
        short_prompt_id: StringId::NtpActionChipWriteEditShortPrompt5,
        long_prompt_id: StringId::NtpActionChipWriteEditPrompt5,
    },
    SuggestFallbackPrompt {
        short_prompt_id: StringId::NtpActionChipWriteEditShortPrompt6,
        long_prompt_id: StringId::NtpActionChipWriteEditPrompt6,
    },
    SuggestFallbackPrompt {
        short_prompt_id: StringId::NtpActionChipWriteEditShortPrompt7,
        long_prompt_id: StringId::NtpActionChipWriteEditPrompt7,
    },
    SuggestFallbackPrompt {
        short_prompt_id: StringId::NtpActionChipWriteEditShortPrompt8,
        long_prompt_id: StringId::NtpActionChipWriteEditPrompt8,
    },
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn table_sizes_match_the_header() {
        assert_eq!(19, BRAINSTORM_PROMPTS.len());
        assert_eq!(7, HELP_ME_LEARN_PROMPTS.len());
        assert_eq!(8, WRITE_OR_EDIT_PROMPTS.len());
    }

    #[test]
    fn first_brainstorm_prompt_is_the_first_pair() {
        assert_eq!(
            SuggestFallbackPrompt {
                short_prompt_id: StringId::NtpActionChipBrainstormShortPrompt1,
                long_prompt_id: StringId::NtpActionChipBrainstormPrompt3,
            },
            BRAINSTORM_PROMPTS[0]
        );
        assert_eq!(
            "IDS_NTP_ACTION_CHIP_BRAINSTORM_PROMPT_3",
            BRAINSTORM_PROMPTS[0].long_prompt_id.c_name()
        );
    }
}
