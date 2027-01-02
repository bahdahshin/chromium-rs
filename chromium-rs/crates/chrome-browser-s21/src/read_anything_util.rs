// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/common/read_anything/read_anything_util.{h,cc}`.
//!
//! The histograms are recorded to a [`Histograms`] that the caller passes in,
//! as the other crates do for `UmaHistogram*`.

use chromium_base::metrics::Histograms;
use chromium_base::strings::trim_ascii_whitespace;

/// `kMinScale` and `kMaxScale`, in em. These match `visual_browser_proxy.ts`.
const MIN_SCALE: f64 = 0.5;
const MAX_SCALE: f64 = 4.5;
/// `kScaleStepSize`.
const SCALE_STEP_SIZE: f64 = 0.25;
/// `kMaxAiPlaybackFeedbackOtherTextBytes`.
pub const MAX_AI_PLAYBACK_FEEDBACK_OTHER_TEXT_BYTES: usize = 10 * 1024;

/// `kFontNameHistogram`: `Accessibility.ReadAnything.FontName`.
const FONT_NAME_HISTOGRAM: &str = "Accessibility.ReadAnything.FontName";
/// `Accessibility.ReadAnything.FontScale`.
const FONT_SCALE_HISTOGRAM: &str = "Accessibility.ReadAnything.FontScale";

/// `ReadAnythingFont`. The values are persisted in logs, so they are not
/// renumbered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i64)]
enum ReadAnythingFont {
    Poppins = 0,
    SansSerif = 1,
    Serif = 2,
    ComicNeue = 3,
    LexendDeca = 4,
    EbGaramond = 5,
    StixTwoText = 6,
    Andika = 7,
    AtkinsonHyperlegibleNext = 8,
}

/// The languages of each font, as the C++ sets have them, in their order.
const POPPINS_LANGS: &[&str] = &[
    "af", "ca", "cs", "da", "de", "en", "es", "et", "fi", "fil", "fr", "hi", "hr", "hu", "id",
    "it", "lt", "lv", "mr", "ms", "nl", "pl", "pt", "ro", "sk", "sl", "sv", "sw", "tr",
];
const COMIC_NEUE_LANGS: &[&str] = &[
    "af", "ca", "cs", "da", "de", "en", "es", "et", "fi", "fil", "fr", "hr", "hu", "id", "it",
    "ms", "nl", "pl", "pt", "sk", "sl", "sv", "sw",
];
const LEXEND_DECA_LANGS: &[&str] = &[
    "af", "ca", "cs", "da", "de", "en", "es", "et", "fi", "fil", "fr", "hr", "hu", "id", "it",
    "lt", "lv", "ms", "nl", "pl", "pt", "ro", "sk", "sl", "sv", "sw", "tr", "vi",
];
const EB_GARAMOND_LANGS: &[&str] = &[
    "af", "bg", "ca", "cs", "da", "de", "en", "es", "et", "fi", "fil", "fr", "hr", "hu", "id",
    "it", "lt", "lv", "ms", "nl", "pl", "pt", "ro", "ru", "sk", "sl", "sr", "sv", "sw", "tr", "uk",
    "vi",
];
const STIX_TWO_TEXT_LANGS: &[&str] = &[
    "af", "bg", "ca", "cs", "da", "de", "en", "es", "et", "fi", "fil", "fr", "hr", "hu", "id",
    "it", "lt", "lv", "ms", "nl", "pl", "pt", "ro", "ru", "sk", "sl", "sr", "sv", "sw", "tr", "uk",
    "vi",
];
const ANDIKA_LANGS: &[&str] = &[
    "af", "bg", "ca", "cs", "da", "de", "en", "es", "et", "fi", "fil", "fr", "hr", "hu", "id",
    "it", "kr", "lt", "lu", "lv", "ms", "nd", "nl", "nr", "pl", "pt", "ro", "ru", "sk", "sl", "sr",
    "sv", "sw", "tr", "uk", "vi",
];
const ATKINSON_HYPERLEGIBLE_NEXT_LANGS: &[&str] = &[
    "aa", "aat", "abq", "af", "ami", "an", "are", "ast", "aud", "ay", "ba", "bi", "bik", "br",
    "bs", "cak", "cbk", "ceb", "ch", "cic", "cim", "co", "con", "crh", "crs", "cs", "csb", "cy",
    "da", "de", "del", "dhu", "en", "es", "et", "eu", "fi", "fil", "fj", "fo", "fol", "fr", "fur",
    "fy", "ga", "gag", "gcf", "gd", "gil", "gl", "gni", "gsw", "guc", "gv", "gwi", "haa", "hil",
    "hop", "hr", "ht", "hu", "ia", "id", "ie", "igl", "ilo", "io", "is", "it", "jam", "jbo", "jer",
    "jv", "kaa", "krl", "kea", "kek", "kg", "kj", "la", "lb", "lij", "lld", "lmo", "lt", "lua",
    "luo", "moh", "moe", "mrq", "ms", "mt", "mus", "mwf", "mwp", "nag", "nap", "nd", "nds", "ngy",
    "nl", "no", "nov", "oc", "om", "os", "pam", "pap", "pau", "pl", "pms", "pot", "pt", "qu",
    "rar", "rm", "rn", "ro", "roo", "rup", "ruo", "ruq", "rw", "sc", "scn", "se", "sei", "sg",
    "shw", "sl", "slv", "sm", "sn", "so", "sq", "sr", "srm", "srn", "ss", "st", "su", "sv", "sw",
    "szl", "tet", "tkl", "tl", "tlh", "tn", "tpi", "tr", "ts", "ttm", "tum", "tzo", "ulk", "uz",
    "vec", "vep", "vmw", "vo", "vro", "wa", "war", "wbp", "wen", "wim", "win", "wir", "xh", "yap",
    "yij", "zap", "zu", "zun",
];

/// `AsSteps`: the font scale as a number of steps from `MIN_SCALE`, rounded.
/// The C++ `ClampRound` saturates at the limits of `int`, and NaN gives 0, as
/// the `as` cast does.
fn as_steps(font_scale: f64) -> i32 {
    ((font_scale - MIN_SCALE) / SCALE_STEP_SIZE).round() as i32
}

/// `GetSupportedFonts`: the fonts to offer for `language_code`. An empty code
/// offers every font.
pub fn get_supported_fonts(language_code: &str) -> Vec<String> {
    let in_set = |set: &[&str]| language_code.is_empty() || set.contains(&language_code);
    let mut font_choices: Vec<String> = vec!["Sans-serif".to_string(), "Serif".to_string()];
    if in_set(POPPINS_LANGS) {
        // Make this the default by putting it first.
        font_choices.insert(0, "Poppins".to_string());
    }
    if in_set(COMIC_NEUE_LANGS) {
        font_choices.push("Comic Neue".to_string());
    }
    if in_set(LEXEND_DECA_LANGS) {
        font_choices.push("Lexend Deca".to_string());
    }
    if in_set(EB_GARAMOND_LANGS) {
        font_choices.push("EB Garamond".to_string());
    }
    if in_set(STIX_TWO_TEXT_LANGS) {
        font_choices.push("STIX Two Text".to_string());
    }
    if in_set(ANDIKA_LANGS) {
        font_choices.push("Andika".to_string());
    }
    if in_set(ATKINSON_HYPERLEGIBLE_NEXT_LANGS) {
        font_choices.push("Atkinson Hyperlegible Next".to_string());
    }
    font_choices
}

/// `LogFontName`: records the font if it is one of the known names.
pub fn log_font_name(histograms: &Histograms, font_name: &str) {
    let font = match font_name {
        "Poppins" => ReadAnythingFont::Poppins,
        "Sans-serif" => ReadAnythingFont::SansSerif,
        "Serif" => ReadAnythingFont::Serif,
        "Comic Neue" => ReadAnythingFont::ComicNeue,
        "Lexend Deca" => ReadAnythingFont::LexendDeca,
        "EB Garamond" => ReadAnythingFont::EbGaramond,
        "STIX Two Text" => ReadAnythingFont::StixTwoText,
        "Andika" => ReadAnythingFont::Andika,
        "Atkinson Hyperlegible Next" => ReadAnythingFont::AtkinsonHyperlegibleNext,
        _ => return,
    };
    histograms.record(FONT_NAME_HISTOGRAM, font as i64);
}

/// `AdjustFontScale`: the scale moved by `increment` steps, kept in range. The
/// step count saturates at the limits of `i32`.
pub fn adjust_font_scale(font_scale: f64, increment: i32) -> f64 {
    let steps = as_steps(font_scale).saturating_add(increment);
    (MIN_SCALE + f64::from(steps) * SCALE_STEP_SIZE).clamp(MIN_SCALE, MAX_SCALE)
}

/// `LogFontScale`: records the scale as a step number.
pub fn log_font_scale(histograms: &Histograms, font_scale: f64) {
    histograms.record(FONT_SCALE_HISTOGRAM, i64::from(as_steps(font_scale)));
}

/// `CanonicalizeAiPlaybackFeedbackOtherText`. Returns `true` if `text` was
/// already canonical. Otherwise `text` is changed to its canonical form: NUL
/// bytes are removed, ASCII whitespace is trimmed, and text longer than the cap
/// is cut at a character boundary. Text that is empty afterwards, or is not
/// UTF-8, is cleared, and the result is `false`.
///
/// Unicode noncharacters are allowed, as in `IsStringUTF8AllowingNoncharacters`.
pub fn canonicalize_ai_playback_feedback_other_text(text: &mut Vec<u8>) -> bool {
    if std::str::from_utf8(text).is_err() {
        text.clear();
        return false;
    }

    let mut is_canonical = true;
    let before = text.len();
    text.retain(|&byte| byte != 0);
    if text.len() != before {
        is_canonical = false;
    }
    // Removing NUL bytes keeps the text valid UTF-8.
    let Ok(text_str) = std::str::from_utf8(text) else {
        text.clear();
        return false;
    };

    let mut view: &str = trim_ascii_whitespace(text_str);
    if view.len() != text.len() {
        is_canonical = false;
    }

    if view.len() > MAX_AI_PLAYBACK_FEEDBACK_OTHER_TEXT_BYTES {
        is_canonical = false;
        let mut limit = MAX_AI_PLAYBACK_FEEDBACK_OTHER_TEXT_BYTES;
        // Step back past continuation bytes (10xxxxxx), so that a multi-byte
        // character is never split.
        while limit > 0
            && view
                .as_bytes()
                .get(limit)
                .is_some_and(|&b| b & 0xC0 == 0x80)
        {
            limit -= 1;
        }
        view = view
            .get(..limit)
            .unwrap_or_default()
            .trim_end_matches([' ', '\t', '\n', '\r', '\x0B', '\x0C']);
    }

    if view.is_empty() {
        text.clear();
        return false;
    }
    if !is_canonical {
        *text = view.as_bytes().to_vec();
    }
    is_canonical
}
