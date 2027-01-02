// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ash/input_method/japanese_settings.{h,cc}` and of
//! the `JpPref...` names of `input_method_settings_consts.h`.
//!
//! The mojom struct `ash::ime::mojom::JapaneseSettings` is in no crate. Its
//! fields and enums are written here as plain types, with the mojom names in
//! Rust style. `LOG(ERROR)` for an unknown preference value is not ported: an
//! unknown value keeps the default, as in the C++ code.

use chromium_base::metrics::Histograms;
use chromium_base::value::{Dict, Value};

/// The preference names that the Japanese input method uses. They are copied
/// from `input_method_settings_consts.h`.
pub const JP_PREF_AUTOMATICALLY_SWITCH_TO_HALFWIDTH: &str = "AutomaticallySwitchToHalfwidth";
pub const JP_PREF_SHIFT_KEY_MODE_STYLE: &str = "ShiftKeyModeStyle";
pub const JP_PREF_USE_INPUT_HISTORY: &str = "UseInputHistory";
pub const JP_PREF_USE_SYSTEM_DICTIONARY: &str = "UseSystemDictionary";
pub const JP_PREF_NUMBER_OF_SUGGESTIONS: &str = "numberOfSuggestions";
pub const JP_PREF_INPUT_MODE: &str = "JapaneseInputMode";
pub const JP_PREF_PUNCTUATION_STYLE: &str = "JapanesePunctuationStyle";
pub const JP_PREF_SYMBOL_STYLE: &str = "JapaneseSymbolStyle";
pub const JP_PREF_SPACE_INPUT_STYLE: &str = "JapaneseSpaceInputStyle";
pub const JP_PREF_SELECTION_SHORTCUT: &str = "JapaneseSectionShortcut";
pub const JP_PREF_KEYMAP_STYLE: &str = "JapaneseKeymapStyle";
pub const JP_PREF_DISABLE_PERSONALIZED_SUGGESTIONS: &str = "JapaneseDisableSuggestions";
pub const JP_PREF_AUTOMATICALLY_SEND_STATISTICS_TO_GOOGLE: &str =
    "AutomaticallySendStatisticsToGoogle";
pub const JP_PREF_INPUT_MODE_KANA: &str = "Kana";
pub const JP_PREF_INPUT_MODE_ROMAJI: &str = "Romaji";
pub const JP_PREF_PUNCTUATION_STYLE_TOUTEN_KUTEN: &str = "KutenTouten";
pub const JP_PREF_PUNCTUATION_STYLE_COMMA_PERIOD: &str = "CommaPeriod";
pub const JP_PREF_PUNCTUATION_STYLE_TOUTEN_PERIOD: &str = "KutenPeriod";
pub const JP_PREF_PUNCTUATION_STYLE_COMMA_KUTEN: &str = "CommaTouten";
pub const JP_PREF_SYMBOL_STYLE_CORNER_BRACKET_MIDDLE_DOT: &str = "CornerBracketMiddleDot";
pub const JP_PREF_SYMBOL_STYLE_SQUARE_BRACKET_SLASH: &str = "SquareBracketSlash";
pub const JP_PREF_SYMBOL_STYLE_CORNER_BRACKET_SLASH: &str = "CornerBracketSlash";
pub const JP_PREF_SYMBOL_STYLE_SQUARE_BRACKET_MIDDLE_DOT: &str = "SquareBracketMiddleDot";
pub const JP_PREF_SPACE_INPUT_STYLE_INPUT_MODE: &str = "InputMode";
pub const JP_PREF_SPACE_INPUT_STYLE_FULLWIDTH: &str = "Fullwidth";
pub const JP_PREF_SPACE_INPUT_STYLE_HALFWIDTH: &str = "Halfwidth";
pub const JP_PREF_SELECTION_SHORTCUT_NO_SHORTCUT: &str = "NoShortcut";
pub const JP_PREF_SELECTION_SHORTCUT_DIGITS_123456789: &str = "Digits123456789";
pub const JP_PREF_SELECTION_SHORTCUT_ASDFGHJKL: &str = "ASDFGHJKL";
pub const JP_PREF_KEYMAP_STYLE_CUSTOM: &str = "Custom";
pub const JP_PREF_KEYMAP_STYLE_ATOK: &str = "Atok";
pub const JP_PREF_KEYMAP_STYLE_MS_IME: &str = "MsIme";
pub const JP_PREF_KEYMAP_STYLE_KOTOERI: &str = "Kotoeri";
pub const JP_PREF_KEYMAP_STYLE_MOBILE: &str = "Mobile";
pub const JP_PREF_KEYMAP_STYLE_CHROME_OS: &str = "ChromeOs";
pub const JP_PREF_SHIFT_KEY_MODE_STYLE_OFF: &str = "Off";
pub const JP_PREF_SHIFT_KEY_MODE_STYLE_ALPHANUMERIC: &str = "Alphanumeric";
pub const JP_PREF_SHIFT_KEY_MODE_STYLE_KATAKANA: &str = "Katakana";
pub const JP_PREF_METADATA_OPTIONS_SOURCE: &str = "Metadata-OptionsSource";

/// `JapaneseSettings::InputMode`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InputMode {
    Romaji,
    Kana,
}

/// `JapaneseSettings::KeymapStyle`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeymapStyle {
    Custom,
    Atok,
    Msime,
    Kotoeri,
    Mobile,
    Chromeos,
}

/// `JapaneseSettings::PunctuationStyle`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PunctuationStyle {
    ToutenKuten,
    CommaPeriod,
    ToutenPeriod,
    CommaKuten,
}

/// `JapaneseSettings::SelectionShortcut`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SelectionShortcut {
    Digits123456789,
    Asdfghjkl,
    NoShortcut,
}

/// `JapaneseSettings::ShiftKeyModeStyle`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShiftKeyModeStyle {
    Off,
    Alphanumeric,
    Katakana,
}

/// `JapaneseSettings::SpaceInputStyle`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SpaceInputStyle {
    InputMode,
    FullWidth,
    HalfWidth,
}

/// `JapaneseSettings::SymbolStyle`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SymbolStyle {
    CornerBracketMiddleDot,
    SquareBracketSlash,
    CornerBracketSlash,
    SquareBracketMiddleDot,
}

/// `ash::ime::mojom::JapaneseSettings`: the settings of the Japanese input
/// method, with the values of `MakeDefaultJapaneseSettings` in `Default`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct JapaneseSettings {
    pub automatically_switch_to_halfwidth: bool,
    pub shift_key_mode_style: ShiftKeyModeStyle,
    pub use_input_history: bool,
    pub use_system_dictionary: bool,
    pub number_of_suggestions: i32,
    pub input_mode: InputMode,
    pub punctuation_style: PunctuationStyle,
    pub symbol_style: SymbolStyle,
    pub space_input_style: SpaceInputStyle,
    pub selection_shortcut: SelectionShortcut,
    pub keymap_style: KeymapStyle,
    pub disable_personalized_suggestions: bool,
    pub unused2: bool,
}

impl Default for JapaneseSettings {
    /// `MakeDefaultJapaneseSettings`. The values match
    /// `input_method_prefs_defaults.ts`.
    fn default() -> Self {
        Self {
            automatically_switch_to_halfwidth: true,
            shift_key_mode_style: ShiftKeyModeStyle::Alphanumeric,
            use_input_history: true,
            use_system_dictionary: true,
            number_of_suggestions: 3,
            input_mode: InputMode::Romaji,
            punctuation_style: PunctuationStyle::ToutenKuten,
            symbol_style: SymbolStyle::CornerBracketMiddleDot,
            space_input_style: SpaceInputStyle::InputMode,
            selection_shortcut: SelectionShortcut::Digits123456789,
            keymap_style: KeymapStyle::Custom,
            disable_personalized_suggestions: false,
            // Unused. It was in the legacy config, but all data is collected
            // with UMA, and the UMA setting is the main toggle.
            unused2: false,
        }
    }
}

/// `HistInputMode`: the values recorded in UMA.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HistInputMode {
    Romaji = 0,
    Kana = 1,
}

/// `HistKeymapStyle`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HistKeymapStyle {
    Custom = 0,
    Atok = 1,
    Msime = 2,
    Kotoeri = 3,
    Mobile = 4,
    Chromeos = 5,
}

/// `HistPunctuationStyle`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HistPunctuationStyle {
    ToutenKuten = 0,
    CommaPeriod = 1,
    ToutenPeriod = 2,
    CommaKuten = 3,
}

/// `HistSelectionShortcut`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HistSelectionShortcut {
    Digits123456789 = 0,
    Asdfghjkl = 1,
    NoShortcut = 2,
}

/// `HistShiftKeyModeStyle`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HistShiftKeyModeStyle {
    Off = 0,
    Alphanumeric = 1,
    Katakana = 2,
}

/// `HistSpaceInputStyle`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HistSpaceInputStyle {
    InputMode = 0,
    FullWidth = 1,
    HalfWidth = 2,
}

/// `HistSymbolStyle`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HistSymbolStyle {
    CornerBracketMiddleDot = 0,
    SquareBracketSlash = 1,
    CornerBracketSlash = 2,
    SquareBracketMiddleDot = 3,
}

fn find_str<'a>(prefs: &'a Dict, key: &str) -> Option<&'a str> {
    prefs.get(key).and_then(Value::as_str)
}

fn find_bool(prefs: &Dict, key: &str) -> Option<bool> {
    prefs.get(key).and_then(Value::as_bool)
}

fn find_int(prefs: &Dict, key: &str) -> Option<i32> {
    prefs.get(key).and_then(Value::as_int)
}

/// `ToMojomInputMethodSettings`: the settings from the preferences. A missing
/// or unknown value keeps its default. Then the settings are recorded with
/// `RecordJapaneseSettingsMetrics`.
pub fn to_mojom_input_method_settings(prefs: &Dict, histograms: &Histograms) -> JapaneseSettings {
    let mut response = JapaneseSettings::default();
    if let Some(input_mode) = find_str(prefs, JP_PREF_INPUT_MODE).and_then(input_mode_from_pref) {
        response.input_mode = input_mode;
    }
    if let Some(punctuation) =
        find_str(prefs, JP_PREF_PUNCTUATION_STYLE).and_then(punctuation_from_pref)
    {
        response.punctuation_style = punctuation;
    }
    if let Some(symbol) = find_str(prefs, JP_PREF_SYMBOL_STYLE).and_then(symbol_from_pref) {
        response.symbol_style = symbol;
    }
    if let Some(space) = find_str(prefs, JP_PREF_SPACE_INPUT_STYLE).and_then(space_from_pref) {
        response.space_input_style = space;
    }
    if let Some(shortcut) =
        find_str(prefs, JP_PREF_SELECTION_SHORTCUT).and_then(selection_shortcut_from_pref)
    {
        response.selection_shortcut = shortcut;
    }
    if let Some(keymap) = find_str(prefs, JP_PREF_KEYMAP_STYLE).and_then(keymap_from_pref) {
        response.keymap_style = keymap;
    }
    if let Some(shift) =
        find_str(prefs, JP_PREF_SHIFT_KEY_MODE_STYLE).and_then(shift_key_mode_from_pref)
    {
        response.shift_key_mode_style = shift;
    }
    response.use_input_history =
        find_bool(prefs, JP_PREF_USE_INPUT_HISTORY).unwrap_or(response.use_input_history);
    response.use_system_dictionary =
        find_bool(prefs, JP_PREF_USE_SYSTEM_DICTIONARY).unwrap_or(response.use_system_dictionary);
    response.number_of_suggestions =
        find_int(prefs, JP_PREF_NUMBER_OF_SUGGESTIONS).unwrap_or(response.number_of_suggestions);
    response.disable_personalized_suggestions =
        find_bool(prefs, JP_PREF_DISABLE_PERSONALIZED_SUGGESTIONS)
            .unwrap_or(response.disable_personalized_suggestions);
    response.automatically_switch_to_halfwidth =
        find_bool(prefs, JP_PREF_AUTOMATICALLY_SWITCH_TO_HALFWIDTH)
            .unwrap_or(response.automatically_switch_to_halfwidth);
    record_japanese_settings_metrics(&response, histograms);
    response
}

fn input_mode_from_pref(value: &str) -> Option<InputMode> {
    match value {
        JP_PREF_INPUT_MODE_ROMAJI => Some(InputMode::Romaji),
        JP_PREF_INPUT_MODE_KANA => Some(InputMode::Kana),
        _ => None,
    }
}

fn punctuation_from_pref(value: &str) -> Option<PunctuationStyle> {
    match value {
        JP_PREF_PUNCTUATION_STYLE_TOUTEN_KUTEN => Some(PunctuationStyle::ToutenKuten),
        JP_PREF_PUNCTUATION_STYLE_COMMA_PERIOD => Some(PunctuationStyle::CommaPeriod),
        JP_PREF_PUNCTUATION_STYLE_TOUTEN_PERIOD => Some(PunctuationStyle::ToutenPeriod),
        JP_PREF_PUNCTUATION_STYLE_COMMA_KUTEN => Some(PunctuationStyle::CommaKuten),
        _ => None,
    }
}

fn symbol_from_pref(value: &str) -> Option<SymbolStyle> {
    match value {
        JP_PREF_SYMBOL_STYLE_CORNER_BRACKET_MIDDLE_DOT => Some(SymbolStyle::CornerBracketMiddleDot),
        JP_PREF_SYMBOL_STYLE_SQUARE_BRACKET_SLASH => Some(SymbolStyle::SquareBracketSlash),
        JP_PREF_SYMBOL_STYLE_CORNER_BRACKET_SLASH => Some(SymbolStyle::CornerBracketSlash),
        JP_PREF_SYMBOL_STYLE_SQUARE_BRACKET_MIDDLE_DOT => Some(SymbolStyle::SquareBracketMiddleDot),
        _ => None,
    }
}

fn space_from_pref(value: &str) -> Option<SpaceInputStyle> {
    match value {
        JP_PREF_SPACE_INPUT_STYLE_INPUT_MODE => Some(SpaceInputStyle::InputMode),
        JP_PREF_SPACE_INPUT_STYLE_FULLWIDTH => Some(SpaceInputStyle::FullWidth),
        JP_PREF_SPACE_INPUT_STYLE_HALFWIDTH => Some(SpaceInputStyle::HalfWidth),
        _ => None,
    }
}

fn selection_shortcut_from_pref(value: &str) -> Option<SelectionShortcut> {
    match value {
        JP_PREF_SELECTION_SHORTCUT_DIGITS_123456789 => Some(SelectionShortcut::Digits123456789),
        JP_PREF_SELECTION_SHORTCUT_ASDFGHJKL => Some(SelectionShortcut::Asdfghjkl),
        JP_PREF_SELECTION_SHORTCUT_NO_SHORTCUT => Some(SelectionShortcut::NoShortcut),
        _ => None,
    }
}

fn keymap_from_pref(value: &str) -> Option<KeymapStyle> {
    match value {
        JP_PREF_KEYMAP_STYLE_CUSTOM => Some(KeymapStyle::Custom),
        JP_PREF_KEYMAP_STYLE_ATOK => Some(KeymapStyle::Atok),
        JP_PREF_KEYMAP_STYLE_MS_IME => Some(KeymapStyle::Msime),
        JP_PREF_KEYMAP_STYLE_KOTOERI => Some(KeymapStyle::Kotoeri),
        JP_PREF_KEYMAP_STYLE_MOBILE => Some(KeymapStyle::Mobile),
        JP_PREF_KEYMAP_STYLE_CHROME_OS => Some(KeymapStyle::Chromeos),
        _ => None,
    }
}

fn shift_key_mode_from_pref(value: &str) -> Option<ShiftKeyModeStyle> {
    match value {
        JP_PREF_SHIFT_KEY_MODE_STYLE_OFF => Some(ShiftKeyModeStyle::Off),
        JP_PREF_SHIFT_KEY_MODE_STYLE_ALPHANUMERIC => Some(ShiftKeyModeStyle::Alphanumeric),
        JP_PREF_SHIFT_KEY_MODE_STYLE_KATAKANA => Some(ShiftKeyModeStyle::Katakana),
        _ => None,
    }
}

/// `RecordJapaneseSettingsMetrics`: one sample for each setting. The enums
/// are recorded with their UMA values.
pub fn record_japanese_settings_metrics(settings: &JapaneseSettings, histograms: &Histograms) {
    let input_mode = match settings.input_mode {
        InputMode::Romaji => HistInputMode::Romaji,
        InputMode::Kana => HistInputMode::Kana,
    };
    histograms.record(
        "InputMethod.PhysicalKeyboard.Japanese.Settings.InputMode",
        input_mode as i64,
    );
    let keymap = match settings.keymap_style {
        KeymapStyle::Custom => HistKeymapStyle::Custom,
        KeymapStyle::Atok => HistKeymapStyle::Atok,
        KeymapStyle::Msime => HistKeymapStyle::Msime,
        KeymapStyle::Kotoeri => HistKeymapStyle::Kotoeri,
        KeymapStyle::Mobile => HistKeymapStyle::Mobile,
        KeymapStyle::Chromeos => HistKeymapStyle::Chromeos,
    };
    histograms.record(
        "InputMethod.PhysicalKeyboard.Japanese.Settings.KeymapStyle",
        keymap as i64,
    );
    let punctuation = match settings.punctuation_style {
        PunctuationStyle::ToutenKuten => HistPunctuationStyle::ToutenKuten,
        PunctuationStyle::CommaPeriod => HistPunctuationStyle::CommaPeriod,
        PunctuationStyle::ToutenPeriod => HistPunctuationStyle::ToutenPeriod,
        PunctuationStyle::CommaKuten => HistPunctuationStyle::CommaKuten,
    };
    histograms.record(
        "InputMethod.PhysicalKeyboard.Japanese.Settings.PunctuationStyle",
        punctuation as i64,
    );
    let shortcut = match settings.selection_shortcut {
        SelectionShortcut::Digits123456789 => HistSelectionShortcut::Digits123456789,
        SelectionShortcut::Asdfghjkl => HistSelectionShortcut::Asdfghjkl,
        SelectionShortcut::NoShortcut => HistSelectionShortcut::NoShortcut,
    };
    histograms.record(
        "InputMethod.PhysicalKeyboard.Japanese.Settings.SelectionShortcut",
        shortcut as i64,
    );
    let shift = match settings.shift_key_mode_style {
        ShiftKeyModeStyle::Off => HistShiftKeyModeStyle::Off,
        ShiftKeyModeStyle::Alphanumeric => HistShiftKeyModeStyle::Alphanumeric,
        ShiftKeyModeStyle::Katakana => HistShiftKeyModeStyle::Katakana,
    };
    histograms.record(
        "InputMethod.PhysicalKeyboard.Japanese.Settings.ShiftKeyModeStyle",
        shift as i64,
    );
    let space = match settings.space_input_style {
        SpaceInputStyle::InputMode => HistSpaceInputStyle::InputMode,
        SpaceInputStyle::FullWidth => HistSpaceInputStyle::FullWidth,
        SpaceInputStyle::HalfWidth => HistSpaceInputStyle::HalfWidth,
    };
    histograms.record(
        "InputMethod.PhysicalKeyboard.Japanese.Settings.SpaceInputStyle",
        space as i64,
    );
    let symbol = match settings.symbol_style {
        SymbolStyle::CornerBracketMiddleDot => HistSymbolStyle::CornerBracketMiddleDot,
        SymbolStyle::SquareBracketSlash => HistSymbolStyle::SquareBracketSlash,
        SymbolStyle::CornerBracketSlash => HistSymbolStyle::CornerBracketSlash,
        SymbolStyle::SquareBracketMiddleDot => HistSymbolStyle::SquareBracketMiddleDot,
    };
    histograms.record(
        "InputMethod.PhysicalKeyboard.Japanese.Settings.SymbolStyle",
        symbol as i64,
    );
    histograms.record(
        "InputMethod.PhysicalKeyboard.Japanese.Settings.NumberOfSuggestions",
        i64::from(settings.number_of_suggestions),
    );
    histograms.record(
        "InputMethod.PhysicalKeyboard.Japanese.Settings.AutoSwitchToHalfwidth",
        i64::from(settings.automatically_switch_to_halfwidth),
    );
    histograms.record(
        "InputMethod.PhysicalKeyboard.Japanese.Settings.DisablePersonalizedSuggestions",
        i64::from(settings.disable_personalized_suggestions),
    );
    histograms.record(
        "InputMethod.PhysicalKeyboard.Japanese.Settings.UseInputHistory",
        i64::from(settings.use_input_history),
    );
    histograms.record(
        "InputMethod.PhysicalKeyboard.Japanese.Settings.UseSystemDictionary",
        i64::from(settings.use_system_dictionary),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn on_set_prefs_sets_settings_from_prefs() {
        let mut prefs = Dict::new();
        prefs.insert(
            "AutomaticallySwitchToHalfwidth".to_owned(),
            Value::Bool(false),
        );
        prefs.insert("JapaneseDisableSuggestions".to_owned(), Value::Bool(true));
        prefs.insert("JapaneseInputMode".to_owned(), Value::from("Kana"));
        prefs.insert("JapaneseKeymapStyle".to_owned(), Value::from("ChromeOs"));
        prefs.insert(
            "JapanesePunctuationStyle".to_owned(),
            Value::from("CommaPeriod"),
        );
        prefs.insert(
            "JapaneseSectionShortcut".to_owned(),
            Value::from("ASDFGHJKL"),
        );
        prefs.insert(
            "JapaneseSpaceInputStyle".to_owned(),
            Value::from("Fullwidth"),
        );
        prefs.insert(
            "JapaneseSymbolStyle".to_owned(),
            Value::from("SquareBracketMiddleDot"),
        );
        prefs.insert("ShiftKeyModeStyle".to_owned(), Value::from("Off"));
        prefs.insert("UseInputHistory".to_owned(), Value::Bool(false));
        prefs.insert("UseSystemDictionary".to_owned(), Value::Bool(false));
        prefs.insert("numberOfSuggestions".to_owned(), Value::Int(5));
        let histograms = Histograms::default();

        let response = to_mojom_input_method_settings(&prefs, &histograms);

        let expected = JapaneseSettings {
            unused2: false,
            automatically_switch_to_halfwidth: false,
            disable_personalized_suggestions: true,
            input_mode: InputMode::Kana,
            keymap_style: KeymapStyle::Chromeos,
            punctuation_style: PunctuationStyle::CommaPeriod,
            selection_shortcut: SelectionShortcut::Asdfghjkl,
            space_input_style: SpaceInputStyle::FullWidth,
            symbol_style: SymbolStyle::SquareBracketMiddleDot,
            shift_key_mode_style: ShiftKeyModeStyle::Off,
            use_input_history: false,
            use_system_dictionary: false,
            number_of_suggestions: 5,
        };
        assert_eq!(response, expected);
    }

    #[test]
    fn on_unset_prefs_sets_default() {
        let histograms = Histograms::default();
        let response = to_mojom_input_method_settings(&Dict::new(), &histograms);
        let expected = JapaneseSettings {
            automatically_switch_to_halfwidth: true,
            shift_key_mode_style: ShiftKeyModeStyle::Alphanumeric,
            use_input_history: true,
            use_system_dictionary: true,
            number_of_suggestions: 3,
            input_mode: InputMode::Romaji,
            punctuation_style: PunctuationStyle::ToutenKuten,
            symbol_style: SymbolStyle::CornerBracketMiddleDot,
            space_input_style: SpaceInputStyle::InputMode,
            selection_shortcut: SelectionShortcut::Digits123456789,
            keymap_style: KeymapStyle::Custom,
            disable_personalized_suggestions: false,
            unused2: false,
        };
        assert_eq!(response, expected);
        assert_eq!(response, JapaneseSettings::default());
    }

    #[test]
    fn record_japanese_settings_metrics_records_each_setting() {
        let settings = JapaneseSettings {
            automatically_switch_to_halfwidth: true,
            disable_personalized_suggestions: true,
            use_input_history: false,
            use_system_dictionary: false,
            ..JapaneseSettings::default()
        };
        let histograms = Histograms::default();
        record_japanese_settings_metrics(&settings, &histograms);
        let name =
            |suffix: &str| format!("InputMethod.PhysicalKeyboard.Japanese.Settings.{suffix}");
        assert_eq!(vec![1], histograms.samples(&name("AutoSwitchToHalfwidth")));
        assert_eq!(
            vec![1],
            histograms.samples(&name("DisablePersonalizedSuggestions"))
        );
        assert_eq!(vec![0], histograms.samples(&name("UseInputHistory")));
        assert_eq!(vec![0], histograms.samples(&name("UseSystemDictionary")));
        assert_eq!(vec![3], histograms.samples(&name("NumberOfSuggestions")));
        assert_eq!(vec![0], histograms.samples(&name("InputMode")));
        assert_eq!(vec![0], histograms.samples(&name("KeymapStyle")));
        assert_eq!(vec![0], histograms.samples(&name("PunctuationStyle")));
        assert_eq!(vec![0], histograms.samples(&name("SelectionShortcut")));
        assert_eq!(vec![1], histograms.samples(&name("ShiftKeyModeStyle")));
        assert_eq!(vec![0], histograms.samples(&name("SpaceInputStyle")));
        assert_eq!(vec![0], histograms.samples(&name("SymbolStyle")));
    }
}
