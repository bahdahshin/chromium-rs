// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/services/ime/user_data/japanese_dictionary.{h,cc}`.
//!
//! The generated types of `japanese_dictionary.proto` and of
//! `user_data_japanese_dictionary.mojom` are not in any crate. They are written
//! here from those two files, with the names and numbers of the generated code:
//! the enums [`PosType`] and [`JpPosType`] and the messages in [`proto`] and
//! [`mojom`]. The proto2 presence of the fields is not kept: an unset field has
//! its default value, as the generated getter returns it.

/// `proto::JapaneseDictionary::PosType`, in the order of the proto.
/// `JapaneseDictionary::PosType` of `japanese_dictionary.proto`, in the order of the
/// proto. The proto2 default is the first value.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PosType {
    #[default]
    NoPos,
    Noun,
    Abbreviation,
    SuggestionOnly,
    ProperNoun,
    PersonalName,
    FamilyName,
    FirstName,
    OrganizationName,
    PlaceName,
    SaIrregularConjugationNoun,
    AdjectiveVerbalNoun,
    Number,
    Alphabet,
    Symbol,
    Emoticon,
    Adverb,
    PrenounAdjectival,
    Conjunction,
    Interjection,
    Prefix,
    CounterSuffix,
    GenericSuffix,
    PersonNameSuffix,
    PlaceNameSuffix,
    WaGroup1Verb,
    KaGroup1Verb,
    SaGroup1Verb,
    TaGroup1Verb,
    NaGroup1Verb,
    MaGroup1Verb,
    RaGroup1Verb,
    GaGroup1Verb,
    BaGroup1Verb,
    HaGroup1Verb,
    Group2Verb,
    KuruGroup3Verb,
    SuruGroup3Verb,
    ZuruGroup3Verb,
    RuGroup3Verb,
    Adjective,
    SentenceEndingParticle,
    Punctuation,
    FreeStandingWord,
    SuppressionWord,
}

/// `mojom::JpPosType` of `user_data_japanese_dictionary.mojom`.
#[allow(non_camel_case_types)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum JpPosType {
    #[default]
    kNoPos,
    kNoun,
    kAbbreviation,
    kSuggestionOnly,
    kProperNoun,
    kPersonalName,
    kFamilyName,
    kFirstName,
    kOrganizationName,
    kPlaceName,
    kSaIrregularConjugationNoun,
    kAdjectiveVerbalNoun,
    kNumber,
    kAlphabet,
    kSymbol,
    kEmoticon,
    kAdverb,
    kPrenounAdjectival,
    kConjunction,
    kInterjection,
    kPrefix,
    kCounterSuffix,
    kGenericSuffix,
    kPersonNameSuffix,
    kPlaceNameSuffix,
    kWaGroup1Verb,
    kKaGroup1Verb,
    kSaGroup1Verb,
    kTaGroup1Verb,
    kNaGroup1Verb,
    kMaGroup1Verb,
    kRaGroup1Verb,
    kGaGroup1Verb,
    kBaGroup1Verb,
    kHaGroup1Verb,
    kGroup2Verb,
    kKuruGroup3Verb,
    kSuruGroup3Verb,
    kZuruGroup3Verb,
    kRuGroup3Verb,
    kAdjective,
    kSentenceEndingParticle,
    kPunctuation,
    kFreeStandingWord,
    kSuppressionWord,
}

/// `kPosTypes`: the pairs of the proto and mojom values, in the order of the C++ table.
const POS_TYPES: [(PosType, JpPosType); 45] = [
    (PosType::NoPos, JpPosType::kNoPos),
    (PosType::Noun, JpPosType::kNoun),
    (PosType::Abbreviation, JpPosType::kAbbreviation),
    (PosType::SuggestionOnly, JpPosType::kSuggestionOnly),
    (PosType::ProperNoun, JpPosType::kProperNoun),
    (PosType::PersonalName, JpPosType::kPersonalName),
    (PosType::FamilyName, JpPosType::kFamilyName),
    (PosType::FirstName, JpPosType::kFirstName),
    (PosType::OrganizationName, JpPosType::kOrganizationName),
    (PosType::PlaceName, JpPosType::kPlaceName),
    (
        PosType::SaIrregularConjugationNoun,
        JpPosType::kSaIrregularConjugationNoun,
    ),
    (
        PosType::AdjectiveVerbalNoun,
        JpPosType::kAdjectiveVerbalNoun,
    ),
    (PosType::Number, JpPosType::kNumber),
    (PosType::Alphabet, JpPosType::kAlphabet),
    (PosType::Symbol, JpPosType::kSymbol),
    (PosType::Emoticon, JpPosType::kEmoticon),
    (PosType::Adverb, JpPosType::kAdverb),
    (PosType::PrenounAdjectival, JpPosType::kPrenounAdjectival),
    (PosType::Conjunction, JpPosType::kConjunction),
    (PosType::Interjection, JpPosType::kInterjection),
    (PosType::Prefix, JpPosType::kPrefix),
    (PosType::CounterSuffix, JpPosType::kCounterSuffix),
    (PosType::GenericSuffix, JpPosType::kGenericSuffix),
    (PosType::PersonNameSuffix, JpPosType::kPersonNameSuffix),
    (PosType::PlaceNameSuffix, JpPosType::kPlaceNameSuffix),
    (PosType::WaGroup1Verb, JpPosType::kWaGroup1Verb),
    (PosType::KaGroup1Verb, JpPosType::kKaGroup1Verb),
    (PosType::SaGroup1Verb, JpPosType::kSaGroup1Verb),
    (PosType::TaGroup1Verb, JpPosType::kTaGroup1Verb),
    (PosType::NaGroup1Verb, JpPosType::kNaGroup1Verb),
    (PosType::MaGroup1Verb, JpPosType::kMaGroup1Verb),
    (PosType::RaGroup1Verb, JpPosType::kRaGroup1Verb),
    (PosType::GaGroup1Verb, JpPosType::kGaGroup1Verb),
    (PosType::BaGroup1Verb, JpPosType::kBaGroup1Verb),
    (PosType::HaGroup1Verb, JpPosType::kHaGroup1Verb),
    (PosType::Group2Verb, JpPosType::kGroup2Verb),
    (PosType::KuruGroup3Verb, JpPosType::kKuruGroup3Verb),
    (PosType::SuruGroup3Verb, JpPosType::kSuruGroup3Verb),
    (PosType::ZuruGroup3Verb, JpPosType::kZuruGroup3Verb),
    (PosType::RuGroup3Verb, JpPosType::kRuGroup3Verb),
    (PosType::Adjective, JpPosType::kAdjective),
    (
        PosType::SentenceEndingParticle,
        JpPosType::kSentenceEndingParticle,
    ),
    (PosType::Punctuation, JpPosType::kPunctuation),
    (PosType::FreeStandingWord, JpPosType::kFreeStandingWord),
    (PosType::SuppressionWord, JpPosType::kSuppressionWord),
];

/// The proto messages of `japanese_dictionary.proto`.
pub mod proto {
    pub use super::PosType;

    /// `chromeos_input::JapaneseDictionary`.
    #[derive(Clone, Debug, Default, PartialEq, Eq)]
    pub struct JapaneseDictionary {
        pub id: u64,
        pub name: String,
        pub entries: Vec<Entry>,
    }

    /// `chromeos_input::JapaneseDictionary::Entry`.
    #[derive(Clone, Debug, Default, PartialEq, Eq)]
    pub struct Entry {
        pub key: String,
        pub value: String,
        pub pos: PosType,
        pub comment: String,
    }
}

/// The mojom types of `user_data_japanese_dictionary.mojom`.
pub mod mojom {
    pub use super::JpPosType;

    /// `mojom::JapaneseDictionaryEntry`.
    #[derive(Clone, Debug, Default, PartialEq, Eq)]
    pub struct JapaneseDictionaryEntry {
        pub key: String,
        pub value: String,
        pub pos: JpPosType,
        pub comment: String,
    }

    /// `mojom::JapaneseDictionary`.
    #[derive(Clone, Debug, Default, PartialEq, Eq)]
    pub struct JapaneseDictionary {
        pub id: u64,
        pub name: String,
        pub entries: Vec<JapaneseDictionaryEntry>,
    }
}

/// `MakeEntry`: the mojom entry of a proto entry. A position that is not in the
/// table keeps the default value of the mojom enum.
fn make_entry(proto_entry: proto::Entry) -> mojom::JapaneseDictionaryEntry {
    let pos = POS_TYPES
        .iter()
        .find(|(proto_pos, _)| *proto_pos == proto_entry.pos)
        .map(|(_, mojom_pos)| *mojom_pos)
        .unwrap_or_default();
    mojom::JapaneseDictionaryEntry {
        key: proto_entry.key,
        value: proto_entry.value,
        pos,
        comment: proto_entry.comment,
    }
}

/// `MakeMojomJapaneseDictionary`: the mojom dictionary of a proto dictionary.
/// The entries keep their order.
pub fn make_mojom_japanese_dictionary(
    proto_dictionary: proto::JapaneseDictionary,
) -> mojom::JapaneseDictionary {
    mojom::JapaneseDictionary {
        id: proto_dictionary.id,
        name: proto_dictionary.name,
        entries: proto_dictionary
            .entries
            .into_iter()
            .map(make_entry)
            .collect(),
    }
}

/// `MakeProtoJpDictEntry`: the proto entry of a mojom entry. A position that is
/// not in the table keeps the default value of the proto enum.
pub fn make_proto_jp_dict_entry(mojom_entry: &mojom::JapaneseDictionaryEntry) -> proto::Entry {
    let pos = POS_TYPES
        .iter()
        .find(|(_, mojom_pos)| *mojom_pos == mojom_entry.pos)
        .map(|(proto_pos, _)| *proto_pos)
        .unwrap_or_default();
    proto::Entry {
        key: mojom_entry.key.clone(),
        value: mojom_entry.value.clone(),
        pos,
        comment: mojom_entry.comment.clone(),
    }
}
