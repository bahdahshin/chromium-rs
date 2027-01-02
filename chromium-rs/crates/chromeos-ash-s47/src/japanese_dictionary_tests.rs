// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `japanese_dictionary_unittest.cc`.

use crate::japanese_dictionary::{
    make_mojom_japanese_dictionary, make_proto_jp_dict_entry, mojom, proto, JpPosType,
};

fn set_entries(dict: &mut proto::JapaneseDictionary) {
    let data: [(&str, &str, proto::PosType, &str); 45] = [
        ("noPos", "品詞なし", proto::PosType::NoPos, "notes:品詞なし"),
        ("noun", "名詞", proto::PosType::Noun, "notes:名詞"),
        (
            "abbreviation",
            "短縮よみ",
            proto::PosType::Abbreviation,
            "notes:短縮よみ",
        ),
        (
            "suggestionOnly",
            "サジェストのみ",
            proto::PosType::SuggestionOnly,
            "notes:サジェストのみ",
        ),
        (
            "properNoun",
            "固有名詞",
            proto::PosType::ProperNoun,
            "notes:固有名詞",
        ),
        (
            "personalName",
            "人名",
            proto::PosType::PersonalName,
            "notes:人名",
        ),
        ("familyName", "姓", proto::PosType::FamilyName, "notes:姓"),
        ("firstName", "名", proto::PosType::FirstName, "notes:名"),
        (
            "organizationName",
            "組織",
            proto::PosType::OrganizationName,
            "notes:組織",
        ),
        ("placeName", "地名", proto::PosType::PlaceName, "notes:地名"),
        (
            "saIrregularConjugationNoun",
            "名詞サ変",
            proto::PosType::SaIrregularConjugationNoun,
            "notes:名詞サ変",
        ),
        (
            "adjectiveVerbalNoun",
            "名詞形動",
            proto::PosType::AdjectiveVerbalNoun,
            "notes:名詞形動",
        ),
        ("number", "数", proto::PosType::Number, "notes:数"),
        (
            "alphabet",
            "アルファベッ",
            proto::PosType::Alphabet,
            "notes:アルファベット",
        ),
        ("symbol", "記号", proto::PosType::Symbol, "notes:記号"),
        (
            "emoticon",
            "顔文字",
            proto::PosType::Emoticon,
            "notes:顔文字",
        ),
        ("adverb", "副詞", proto::PosType::Adverb, "notes:副詞"),
        (
            "prenounAdjectival",
            "連体詞",
            proto::PosType::PrenounAdjectival,
            "notes:連体詞",
        ),
        (
            "conjunction",
            "接続詞",
            proto::PosType::Conjunction,
            "notes:接続詞",
        ),
        (
            "interjection",
            "感動詞",
            proto::PosType::Interjection,
            "notes:感動詞",
        ),
        ("prefix", "接頭語", proto::PosType::Prefix, "notes:接頭語"),
        (
            "counterSuffix",
            "助数詞",
            proto::PosType::CounterSuffix,
            "notes:助数詞",
        ),
        (
            "genericSuffix",
            "接尾一般",
            proto::PosType::GenericSuffix,
            "notes:接尾一般",
        ),
        (
            "personNameSuffix",
            "接尾人名",
            proto::PosType::PersonNameSuffix,
            "notes:接尾人名",
        ),
        (
            "placeNameSuffix",
            "接尾地名",
            proto::PosType::PlaceNameSuffix,
            "notes:接尾地名",
        ),
        (
            "waGroup1Verb",
            "動詞ワ行五段",
            proto::PosType::WaGroup1Verb,
            "notes:動詞ワ行五段",
        ),
        (
            "kaGroup1Verb",
            "動詞カ行五段",
            proto::PosType::KaGroup1Verb,
            "notes:動詞カ行五段",
        ),
        (
            "saGroup1Verb",
            "動詞サ行五段",
            proto::PosType::SaGroup1Verb,
            "notes:動詞サ行五段",
        ),
        (
            "taGroup1Verb",
            "動詞タ行五段",
            proto::PosType::TaGroup1Verb,
            "notes:動詞タ行五段",
        ),
        (
            "naGroup1Verb",
            "動詞ナ行五段",
            proto::PosType::NaGroup1Verb,
            "notes:動詞ナ行五段",
        ),
        (
            "maGroup1Verb",
            "動詞マ行五段",
            proto::PosType::MaGroup1Verb,
            "notes:動詞マ行五段",
        ),
        (
            "raGroup1Verb",
            "動詞ラ行五段",
            proto::PosType::RaGroup1Verb,
            "notes:動詞ラ行五段",
        ),
        (
            "gaGroup1Verb",
            "動詞ガ行五段",
            proto::PosType::GaGroup1Verb,
            "notes:動詞ガ行五段",
        ),
        (
            "baGroup1Verb",
            "動詞バ行五段",
            proto::PosType::BaGroup1Verb,
            "notes:動詞バ行五段",
        ),
        (
            "haGroup1Verb",
            "動詞ハ行四段",
            proto::PosType::HaGroup1Verb,
            "notes:動詞ハ行四段",
        ),
        (
            "group2Verb",
            "動詞一段",
            proto::PosType::Group2Verb,
            "notes:動詞一段",
        ),
        (
            "kuruGroup3Verb",
            "動詞カ変",
            proto::PosType::KuruGroup3Verb,
            "notes:動詞カ変",
        ),
        (
            "suruGroup3Verb",
            "動詞サ変",
            proto::PosType::SuruGroup3Verb,
            "notes:動詞サ変",
        ),
        (
            "zuruGroup3Verb",
            "動詞ザ変",
            proto::PosType::ZuruGroup3Verb,
            "notes:動詞ザ変",
        ),
        (
            "ruGroup3Verb",
            "動詞ラ変",
            proto::PosType::RuGroup3Verb,
            "notes:動詞ラ変",
        ),
        (
            "adjective",
            "形容詞",
            proto::PosType::Adjective,
            "notes:形容詞",
        ),
        (
            "sentenceEndingParticle",
            "終助詞",
            proto::PosType::SentenceEndingParticle,
            "notes:終助詞",
        ),
        (
            "punctuation",
            "句読点",
            proto::PosType::Punctuation,
            "notes:句読点",
        ),
        (
            "freeStandingWord",
            "独立語",
            proto::PosType::FreeStandingWord,
            "notes:独立語",
        ),
        (
            "suppressionWord",
            "抑制単語",
            proto::PosType::SuppressionWord,
            "notes:抑制単語",
        ),
    ];
    for (key, value, pos_type, comment) in data {
        dict.entries.push(proto::Entry {
            key: key.to_string(),
            value: value.to_string(),
            pos: pos_type,
            comment: comment.to_string(),
        });
    }
}

fn expected_entries() -> Vec<mojom::JapaneseDictionaryEntry> {
    vec![
        mojom::JapaneseDictionaryEntry {
            key: "noPos".to_string(),
            value: "品詞なし".to_string(),
            pos: JpPosType::kNoPos,
            comment: "notes:品詞なし".to_string(),
        },
        mojom::JapaneseDictionaryEntry {
            key: "noun".to_string(),
            value: "名詞".to_string(),
            pos: JpPosType::kNoun,
            comment: "notes:名詞".to_string(),
        },
        mojom::JapaneseDictionaryEntry {
            key: "abbreviation".to_string(),
            value: "短縮よみ".to_string(),
            pos: JpPosType::kAbbreviation,
            comment: "notes:短縮よみ".to_string(),
        },
        mojom::JapaneseDictionaryEntry {
            key: "suggestionOnly".to_string(),
            value: "サジェストのみ".to_string(),
            pos: JpPosType::kSuggestionOnly,
            comment: "notes:サジェストのみ".to_string(),
        },
        mojom::JapaneseDictionaryEntry {
            key: "properNoun".to_string(),
            value: "固有名詞".to_string(),
            pos: JpPosType::kProperNoun,
            comment: "notes:固有名詞".to_string(),
        },
        mojom::JapaneseDictionaryEntry {
            key: "personalName".to_string(),
            value: "人名".to_string(),
            pos: JpPosType::kPersonalName,
            comment: "notes:人名".to_string(),
        },
        mojom::JapaneseDictionaryEntry {
            key: "familyName".to_string(),
            value: "姓".to_string(),
            pos: JpPosType::kFamilyName,
            comment: "notes:姓".to_string(),
        },
        mojom::JapaneseDictionaryEntry {
            key: "firstName".to_string(),
            value: "名".to_string(),
            pos: JpPosType::kFirstName,
            comment: "notes:名".to_string(),
        },
        mojom::JapaneseDictionaryEntry {
            key: "organizationName".to_string(),
            value: "組織".to_string(),
            pos: JpPosType::kOrganizationName,
            comment: "notes:組織".to_string(),
        },
        mojom::JapaneseDictionaryEntry {
            key: "placeName".to_string(),
            value: "地名".to_string(),
            pos: JpPosType::kPlaceName,
            comment: "notes:地名".to_string(),
        },
        mojom::JapaneseDictionaryEntry {
            key: "saIrregularConjugationNoun".to_string(),
            value: "名詞サ変".to_string(),
            pos: JpPosType::kSaIrregularConjugationNoun,
            comment: "notes:名詞サ変".to_string(),
        },
        mojom::JapaneseDictionaryEntry {
            key: "adjectiveVerbalNoun".to_string(),
            value: "名詞形動".to_string(),
            pos: JpPosType::kAdjectiveVerbalNoun,
            comment: "notes:名詞形動".to_string(),
        },
        mojom::JapaneseDictionaryEntry {
            key: "number".to_string(),
            value: "数".to_string(),
            pos: JpPosType::kNumber,
            comment: "notes:数".to_string(),
        },
        mojom::JapaneseDictionaryEntry {
            key: "alphabet".to_string(),
            value: "アルファベッ".to_string(),
            pos: JpPosType::kAlphabet,
            comment: "notes:アルファベット".to_string(),
        },
        mojom::JapaneseDictionaryEntry {
            key: "symbol".to_string(),
            value: "記号".to_string(),
            pos: JpPosType::kSymbol,
            comment: "notes:記号".to_string(),
        },
        mojom::JapaneseDictionaryEntry {
            key: "emoticon".to_string(),
            value: "顔文字".to_string(),
            pos: JpPosType::kEmoticon,
            comment: "notes:顔文字".to_string(),
        },
        mojom::JapaneseDictionaryEntry {
            key: "adverb".to_string(),
            value: "副詞".to_string(),
            pos: JpPosType::kAdverb,
            comment: "notes:副詞".to_string(),
        },
        mojom::JapaneseDictionaryEntry {
            key: "prenounAdjectival".to_string(),
            value: "連体詞".to_string(),
            pos: JpPosType::kPrenounAdjectival,
            comment: "notes:連体詞".to_string(),
        },
        mojom::JapaneseDictionaryEntry {
            key: "conjunction".to_string(),
            value: "接続詞".to_string(),
            pos: JpPosType::kConjunction,
            comment: "notes:接続詞".to_string(),
        },
        mojom::JapaneseDictionaryEntry {
            key: "interjection".to_string(),
            value: "感動詞".to_string(),
            pos: JpPosType::kInterjection,
            comment: "notes:感動詞".to_string(),
        },
        mojom::JapaneseDictionaryEntry {
            key: "prefix".to_string(),
            value: "接頭語".to_string(),
            pos: JpPosType::kPrefix,
            comment: "notes:接頭語".to_string(),
        },
        mojom::JapaneseDictionaryEntry {
            key: "counterSuffix".to_string(),
            value: "助数詞".to_string(),
            pos: JpPosType::kCounterSuffix,
            comment: "notes:助数詞".to_string(),
        },
        mojom::JapaneseDictionaryEntry {
            key: "genericSuffix".to_string(),
            value: "接尾一般".to_string(),
            pos: JpPosType::kGenericSuffix,
            comment: "notes:接尾一般".to_string(),
        },
        mojom::JapaneseDictionaryEntry {
            key: "personNameSuffix".to_string(),
            value: "接尾人名".to_string(),
            pos: JpPosType::kPersonNameSuffix,
            comment: "notes:接尾人名".to_string(),
        },
        mojom::JapaneseDictionaryEntry {
            key: "placeNameSuffix".to_string(),
            value: "接尾地名".to_string(),
            pos: JpPosType::kPlaceNameSuffix,
            comment: "notes:接尾地名".to_string(),
        },
        mojom::JapaneseDictionaryEntry {
            key: "waGroup1Verb".to_string(),
            value: "動詞ワ行五段".to_string(),
            pos: JpPosType::kWaGroup1Verb,
            comment: "notes:動詞ワ行五段".to_string(),
        },
        mojom::JapaneseDictionaryEntry {
            key: "kaGroup1Verb".to_string(),
            value: "動詞カ行五段".to_string(),
            pos: JpPosType::kKaGroup1Verb,
            comment: "notes:動詞カ行五段".to_string(),
        },
        mojom::JapaneseDictionaryEntry {
            key: "saGroup1Verb".to_string(),
            value: "動詞サ行五段".to_string(),
            pos: JpPosType::kSaGroup1Verb,
            comment: "notes:動詞サ行五段".to_string(),
        },
        mojom::JapaneseDictionaryEntry {
            key: "taGroup1Verb".to_string(),
            value: "動詞タ行五段".to_string(),
            pos: JpPosType::kTaGroup1Verb,
            comment: "notes:動詞タ行五段".to_string(),
        },
        mojom::JapaneseDictionaryEntry {
            key: "naGroup1Verb".to_string(),
            value: "動詞ナ行五段".to_string(),
            pos: JpPosType::kNaGroup1Verb,
            comment: "notes:動詞ナ行五段".to_string(),
        },
        mojom::JapaneseDictionaryEntry {
            key: "maGroup1Verb".to_string(),
            value: "動詞マ行五段".to_string(),
            pos: JpPosType::kMaGroup1Verb,
            comment: "notes:動詞マ行五段".to_string(),
        },
        mojom::JapaneseDictionaryEntry {
            key: "raGroup1Verb".to_string(),
            value: "動詞ラ行五段".to_string(),
            pos: JpPosType::kRaGroup1Verb,
            comment: "notes:動詞ラ行五段".to_string(),
        },
        mojom::JapaneseDictionaryEntry {
            key: "gaGroup1Verb".to_string(),
            value: "動詞ガ行五段".to_string(),
            pos: JpPosType::kGaGroup1Verb,
            comment: "notes:動詞ガ行五段".to_string(),
        },
        mojom::JapaneseDictionaryEntry {
            key: "baGroup1Verb".to_string(),
            value: "動詞バ行五段".to_string(),
            pos: JpPosType::kBaGroup1Verb,
            comment: "notes:動詞バ行五段".to_string(),
        },
        mojom::JapaneseDictionaryEntry {
            key: "haGroup1Verb".to_string(),
            value: "動詞ハ行四段".to_string(),
            pos: JpPosType::kHaGroup1Verb,
            comment: "notes:動詞ハ行四段".to_string(),
        },
        mojom::JapaneseDictionaryEntry {
            key: "group2Verb".to_string(),
            value: "動詞一段".to_string(),
            pos: JpPosType::kGroup2Verb,
            comment: "notes:動詞一段".to_string(),
        },
        mojom::JapaneseDictionaryEntry {
            key: "kuruGroup3Verb".to_string(),
            value: "動詞カ変".to_string(),
            pos: JpPosType::kKuruGroup3Verb,
            comment: "notes:動詞カ変".to_string(),
        },
        mojom::JapaneseDictionaryEntry {
            key: "suruGroup3Verb".to_string(),
            value: "動詞サ変".to_string(),
            pos: JpPosType::kSuruGroup3Verb,
            comment: "notes:動詞サ変".to_string(),
        },
        mojom::JapaneseDictionaryEntry {
            key: "zuruGroup3Verb".to_string(),
            value: "動詞ザ変".to_string(),
            pos: JpPosType::kZuruGroup3Verb,
            comment: "notes:動詞ザ変".to_string(),
        },
        mojom::JapaneseDictionaryEntry {
            key: "ruGroup3Verb".to_string(),
            value: "動詞ラ変".to_string(),
            pos: JpPosType::kRuGroup3Verb,
            comment: "notes:動詞ラ変".to_string(),
        },
        mojom::JapaneseDictionaryEntry {
            key: "adjective".to_string(),
            value: "形容詞".to_string(),
            pos: JpPosType::kAdjective,
            comment: "notes:形容詞".to_string(),
        },
        mojom::JapaneseDictionaryEntry {
            key: "sentenceEndingParticle".to_string(),
            value: "終助詞".to_string(),
            pos: JpPosType::kSentenceEndingParticle,
            comment: "notes:終助詞".to_string(),
        },
        mojom::JapaneseDictionaryEntry {
            key: "punctuation".to_string(),
            value: "句読点".to_string(),
            pos: JpPosType::kPunctuation,
            comment: "notes:句読点".to_string(),
        },
        mojom::JapaneseDictionaryEntry {
            key: "freeStandingWord".to_string(),
            value: "独立語".to_string(),
            pos: JpPosType::kFreeStandingWord,
            comment: "notes:独立語".to_string(),
        },
        mojom::JapaneseDictionaryEntry {
            key: "suppressionWord".to_string(),
            value: "抑制単語".to_string(),
            pos: JpPosType::kSuppressionWord,
            comment: "notes:抑制単語".to_string(),
        },
    ]
}

#[test]
fn make_mojom_japanese_dictionary_test() {
    let mut dict = proto::JapaneseDictionary {
        id: 1,
        name: "Dictionary 1 ください".to_string(),
        entries: Vec::new(),
    };
    set_entries(&mut dict);

    let result = make_mojom_japanese_dictionary(dict);
    let expected = mojom::JapaneseDictionary {
        id: 1,
        name: "Dictionary 1 ください".to_string(),
        entries: expected_entries(),
    };
    assert_eq!(result, expected);
}

#[test]
fn make_proto_jp_dict_entry_test() {
    let mojom_entry = mojom::JapaneseDictionaryEntry {
        key: "firstName".to_string(),
        value: "value".to_string(),
        pos: JpPosType::kFirstName,
        comment: "notes".to_string(),
    };

    let result = make_proto_jp_dict_entry(&mojom_entry);

    assert_eq!(result.key, "firstName");
    assert_eq!(result.value, "value");
    assert_eq!(result.pos, proto::PosType::FirstName);
    assert_eq!(result.comment, "notes");
}
