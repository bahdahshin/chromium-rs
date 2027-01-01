// Copyright 2020 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Image stopwords for accessibility image descriptions,
//! `content::AXImageStopwords`
//! (`content/renderer/accessibility/annotations/ax_image_stopwords.h` and
//! `.cc`).
//!
//! A stopword is a word that is filtered out before natural language
//! processing. An image whose label has only stopwords has no useful
//! description.
//!
//! The word list is the C++ `kImageStopwordsUtf8` list, in the same order.
//! Case folding and Unicode block lookup are ICU services, which this crate
//! takes as the [`UnicodeServices`] trait.

use std::collections::HashSet;
use std::sync::OnceLock;

/// The Unicode blocks that the short-word rule looks at.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UnicodeBlock {
    BasicLatin,
    Latin1Supplement,
    LatinExtendedA,
    Devanagari,
    /// Any other block.
    Other,
}

/// The ICU calls that [`AXImageStopwords::is_image_stopword`] makes.
pub trait UnicodeServices {
    /// Full case folding of UTF-16 text, as `base::i18n::FoldCase`. It does
    /// not depend on the locale.
    fn fold_case(&self, text: &[u16]) -> Vec<u16>;

    /// The Unicode block of a code point, as `ublock_getCode`.
    fn block_code(&self, codepoint: u32) -> UnicodeBlock;
}

/// The stopword list, in the order of the C++ `kImageStopwordsUtf8`. The
/// C++ splits one newline-delimited string, trims whitespace and drops the
/// empty pieces. This list holds the pieces that remain.
const IMAGE_STOPWORDS_UTF8: &[&str] = &[
    "com",
    "edu",
    "http",
    "https",
    "www",
    "and",
    "are",
    "for",
    "from",
    "how",
    "online",
    "our",
    "the",
    "this",
    "with",
    "you",
    "your",
    "art",
    "avatar",
    "background",
    "backgrounds",
    "black",
    "download",
    "drawing",
    "drawings",
    "free",
    "gif",
    "icon",
    "icons",
    "illustration",
    "illustrations",
    "image",
    "images",
    "jpeg",
    "jpg",
    "logo",
    "logos",
    "meme",
    "memes",
    "photo",
    "photos",
    "picture",
    "pictures",
    "png",
    "stock",
    "transparent",
    "vector",
    "vectors",
    "video",
    "videos",
    "wallpaper",
    "wallpapers",
    "white",
    "may",
    "contain",
    "highlights",
    "info",
    "row",
    "portrait",
    "landscape",
    "post",
    "january",
    "jan",
    "february",
    "feb",
    "march",
    "mar",
    "april",
    "apr",
    "may",
    "june",
    "jun",
    "july",
    "jul",
    "august",
    "aug",
    "september",
    "sep",
    "october",
    "oct",
    "november",
    "nov",
    "december",
    "dec",
    "monday",
    "mon",
    "tuesday",
    "tue",
    "wednesday",
    "wed",
    "thursday",
    "thu",
    "friday",
    "fri",
    "saturday",
    "sat",
    "sunday",
    "sun",
    "les",
    "pour",
    "des",
    "sur",
    "avec",
    "une",
    "dans",
    "est",
    "plus",
    "par",
    "vous",
    "pas",
    "qui",
    "aux",
    "son",
    "nous",
    "voir",
    "noir",
    "blanc",
    "dessin",
    "font",
    "peinture",
    "janvier",
    "janv",
    "février",
    "févr",
    "mars",
    "avril",
    "mai",
    "juin",
    "juillet",
    "juil",
    "août",
    "septembre",
    "sept",
    "octobre",
    "oct",
    "novembre",
    "nov",
    "décembre",
    "déc",
    "lundi",
    "lun",
    "mardi",
    "mar",
    "mercredi",
    "mer",
    "jeudi",
    "jeu",
    "vendredi",
    "ven",
    "samedi",
    "sam",
    "dimanche",
    "dim",
    "con",
    "per",
    "non",
    "come",
    "più",
    "dal",
    "dallo",
    "dai",
    "dagli",
    "dall",
    "dagl",
    "dalla",
    "dalle",
    "del",
    "dello",
    "dei",
    "degli",
    "dell",
    "degl",
    "della",
    "delle",
    "nel",
    "nello",
    "nei",
    "negli",
    "nell",
    "negl",
    "nella",
    "nelle",
    "sul",
    "sullo",
    "sui",
    "sugli",
    "sull",
    "sugl",
    "sulla",
    "sulle",
    "arte",
    "immagini",
    "illustrazione",
    "fotografia",
    "icona",
    "bianca",
    "bianco",
    "nera",
    "nero",
    "contenere",
    "gennaio",
    "genn",
    "febbraio",
    "febbr",
    "marzo",
    "mar",
    "aprile",
    "apr",
    "maggio",
    "magg",
    "giugno",
    "luglio",
    "agosto",
    "settembre",
    "sett",
    "ottobre",
    "ott",
    "novembre",
    "nov",
    "dicembre",
    "dic",
    "lunedì",
    "lun",
    "martedì",
    "mar",
    "mercoledì",
    "mer",
    "giovedì",
    "gio",
    "venerdì",
    "ven",
    "sabato",
    "sab",
    "domenica",
    "dom",
    "und",
    "mit",
    "für",
    "der",
    "die",
    "von",
    "auf",
    "das",
    "aus",
    "ist",
    "ein",
    "eine",
    "sie",
    "den",
    "zum",
    "zur",
    "bei",
    "des",
    "sprüche",
    "oder",
    "bild",
    "bilder",
    "foto",
    "schwarz",
    "weiß",
    "januar",
    "jan",
    "jän",
    "februar",
    "feb",
    "märz",
    "april",
    "apr",
    "mai",
    "juni",
    "juli",
    "august",
    "aug",
    "september",
    "sept",
    "oktober",
    "okt",
    "november",
    "nov",
    "dezember",
    "dez",
    "montag",
    "dienstag",
    "mittwoch",
    "donnerstag",
    "freitag",
    "samstag",
    "sonntag",
    "con",
    "para",
    "del",
    "que",
    "los",
    "las",
    "una",
    "por",
    "más",
    "como",
    "dibujos",
    "imagen",
    "arte",
    "fondo",
    "fondos",
    "diseño",
    "ilustración",
    "imagenes",
    "blanca",
    "blanco",
    "negra",
    "negro",
    "enero",
    "febrero",
    "feb",
    "marzo",
    "abril",
    "abr",
    "mayo",
    "junio",
    "jun",
    "julio",
    "jul",
    "agosto",
    "septiembre",
    "sept",
    "set",
    "octubre",
    "oct",
    "noviembre",
    "nov",
    "diciembre",
    "dic",
    "lunes",
    "martes",
    "miércoles",
    "jueves",
    "viernes",
    "sábado",
    "domingo",
    "में",
    "लिए",
    "नहीं",
    "एक",
    "साथ",
    "दिया",
    "किया",
    "रहे",
    "सकता",
    "इस",
    "शामिल",
    "तारीख",
    "चित्र",
    "वीडियो",
    "जनवरी",
    "फरवरी",
    "मार्च",
    "अप्रैल",
    "मई",
    "जून",
    "जुलाई",
    "अगस्त",
    "सितंबर",
    "अक्टूबर",
    "नवंबर",
    "दिसंबर",
    "सोमवार",
    "मंगलवार",
    "बुधवार",
    "बृहस्पतिवार",
    "शुक्रवार",
    "शनिवार",
    "रविवार",
];

/// Holds the set of image stopwords.
#[derive(Debug)]
pub struct AXImageStopwords {
    stopword_set: HashSet<&'static str>,
}

static INSTANCE: OnceLock<AXImageStopwords> = OnceLock::new();

impl AXImageStopwords {
    /// Returns the process-wide instance, which is built on first use.
    pub fn get_instance() -> &'static AXImageStopwords {
        INSTANCE.get_or_init(AXImageStopwords::new)
    }

    fn new() -> Self {
        Self {
            stopword_set: IMAGE_STOPWORDS_UTF8.iter().copied().collect(),
        }
    }

    /// Returns true if `word_utf8` is an image stopword. The input is one
    /// word, already split at punctuation and whitespace. The check ignores
    /// case and covers the words of all supported languages.
    ///
    /// Bytes that are not valid UTF-8 are replaced with U+FFFD first. An
    /// empty word is a stopword. A word of at most two code points, all in
    /// the Basic Latin, Latin-1 Supplement, Latin Extended-A or Devanagari
    /// blocks, is a stopword.
    pub fn is_image_stopword<S: UnicodeServices + ?Sized>(
        &self,
        word_utf8: &[u8],
        icu: &S,
    ) -> bool {
        let word_utf16: Vec<u16> = String::from_utf8_lossy(word_utf8).encode_utf16().collect();
        // The empty string is a stopword too.
        if word_utf16.is_empty() {
            return true;
        }

        // Case folding works independently of the current locale.
        let folded = icu.fold_case(&word_utf16);

        // Count the code points, and those from a supported block.
        let mut supported_count = 0usize;
        let mut codepoint_count = 0usize;
        for unit in char::decode_utf16(folded.iter().copied()) {
            let codepoint = match unit {
                Ok(c) => u32::from(c),
                Err(e) => u32::from(e.unpaired_surrogate()),
            };
            codepoint_count += 1;
            match icu.block_code(codepoint) {
                UnicodeBlock::BasicLatin
                | UnicodeBlock::Latin1Supplement
                | UnicodeBlock::LatinExtendedA
                | UnicodeBlock::Devanagari => supported_count += 1,
                UnicodeBlock::Other => {}
            }
        }

        // Two or fewer code points in a supported block are a stopword.
        if supported_count == codepoint_count && codepoint_count <= 2 {
            return true;
        }

        let folded_utf8 = String::from_utf16_lossy(&folded);
        self.stopword_set.contains(folded_utf8.as_str())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Test stand-in for ICU. Case folding uses the lowercase mapping, which
    /// is the same for the letters in these tests.
    struct TestIcu;

    impl UnicodeServices for TestIcu {
        fn fold_case(&self, text: &[u16]) -> Vec<u16> {
            String::from_utf16_lossy(text)
                .chars()
                .flat_map(char::to_lowercase)
                .collect::<String>()
                .encode_utf16()
                .collect()
        }

        fn block_code(&self, codepoint: u32) -> UnicodeBlock {
            match codepoint {
                0x0000..=0x007F => UnicodeBlock::BasicLatin,
                0x0080..=0x00FF => UnicodeBlock::Latin1Supplement,
                0x0100..=0x017F => UnicodeBlock::LatinExtendedA,
                0x0900..=0x097F => UnicodeBlock::Devanagari,
                _ => UnicodeBlock::Other,
            }
        }
    }

    fn is_stopword(word: &str) -> bool {
        AXImageStopwords::get_instance().is_image_stopword(word.as_bytes(), &TestIcu)
    }

    #[test]
    fn list_has_the_c_entries() {
        assert_eq!(IMAGE_STOPWORDS_UTF8.len(), 371);
        assert_eq!(IMAGE_STOPWORDS_UTF8[0], "com");
        assert_eq!(
            IMAGE_STOPWORDS_UTF8[IMAGE_STOPWORDS_UTF8.len() - 1],
            "रविवार"
        );
        assert_eq!(IMAGE_STOPWORDS_UTF8[4], "www");
        assert_eq!(IMAGE_STOPWORDS_UTF8[5], "and");
        assert!(IMAGE_STOPWORDS_UTF8.contains(&"november"));
        assert!(IMAGE_STOPWORDS_UTF8.iter().all(|w| !w.is_empty()
            && w.trim_matches(|c: char| matches!(c, ' ' | '\t' | '\n' | '\r' | '\x0b' | '\x0c'))
                == *w));
    }

    #[test]
    fn empty_string_is_a_stopword() {
        assert!(is_stopword(""));
    }

    #[test]
    fn english() {
        assert!(is_stopword("the"));
        assert!(is_stopword("http"));
        assert!(is_stopword("for"));
        assert!(is_stopword("with"));
        assert!(is_stopword("background"));
        assert!(is_stopword("sunday"));
        assert!(is_stopword("november"));
        assert!(!is_stopword("cat"));
        assert!(!is_stopword("obama"));
        assert!(!is_stopword("heart"));
        assert!(!is_stopword("home"));
    }

    #[test]
    fn english_case_insensitive() {
        assert!(is_stopword("the"));
        assert!(is_stopword("THE"));
        assert!(is_stopword("tHe"));
    }

    #[test]
    fn english_all_short_words_are_stopwords() {
        // One and two-letter words are always stopwords no matter what
        // characters, as long as they're Latin characters.
        assert!(is_stopword("q"));
        assert!(is_stopword("I"));
        assert!(is_stopword("ff"));
        assert!(is_stopword("zU"));
        // Three-letter words aren't stopwords unless they're in our set.
        assert!(!is_stopword("fff"));
        assert!(!is_stopword("GGG"));
    }

    #[test]
    fn french() {
        assert!(is_stopword("les"));
        assert!(is_stopword("BLANC"));
        assert!(is_stopword("FÉVR"));
        assert!(!is_stopword("modèle"));
        assert!(!is_stopword("recettes"));
        assert!(!is_stopword("ciel"));
    }

    #[test]
    fn italian() {
        assert!(is_stopword("con"));
        assert!(is_stopword("PIÙ"));
        assert!(is_stopword("Immagini"));
        assert!(!is_stopword("montagna"));
        assert!(!is_stopword("pubblico"));
        assert!(!is_stopword("Cultura"));
    }

    #[test]
    fn german() {
        assert!(is_stopword("und"));
        assert!(is_stopword("FÜR"));
        assert!(is_stopword("sprüche"));
        assert!(!is_stopword("haus"));
        assert!(!is_stopword("gesichter"));
        assert!(!is_stopword("Deutsche"));
    }

    #[test]
    fn spanish() {
        assert!(is_stopword("con"));
        assert!(is_stopword("MÁS"));
        assert!(is_stopword("enero"));
        assert!(!is_stopword("tortuga"));
        assert!(!is_stopword("flores"));
        assert!(!is_stopword("actividades"));
    }

    #[test]
    fn hindi() {
        assert!(is_stopword("रहे"));
        assert!(is_stopword("चित्र"));
        assert!(is_stopword("वीडियो"));
        assert!(!is_stopword("जानिए"));
        assert!(!is_stopword("भारतीय"));
    }

    #[test]
    fn hindi_short_words_are_stopwords() {
        // All Hindi words with two or fewer unicode codepoints are stopwords.
        // These appear to have one glyph, but are two codepoints: a consonant
        // and a vowel.
        assert!(is_stopword("की")); // "of"
        assert!(is_stopword("में")); // "in"
                                   // Some two-character Hindi words are stopwords, they're in our set.
        assert!(is_stopword("एक")); // "one"
                                    // Other two-character Hindi words are not stopwords.
        assert!(!is_stopword("सदा")); // "always"
        assert!(!is_stopword("खाना")); // "food"
    }

    #[test]
    fn invalid_utf8_is_replaced_before_lookup() {
        // A lone 0xFF byte becomes U+FFFD, which is not in a supported block.
        assert!(!is_stopword_bytes(&[0xFF, b'a', b'b']));
        // Invalid bytes alone are one code point of an unsupported block.
        assert!(!is_stopword_bytes(&[0xFF]));
    }

    fn is_stopword_bytes(word: &[u8]) -> bool {
        AXImageStopwords::get_instance().is_image_stopword(word, &TestIcu)
    }
}
