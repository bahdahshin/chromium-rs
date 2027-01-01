//! Port of `chrome/browser/ash/input_method/input_method_settings_consts.h`.

/// `ash::input_method::kPkAutocorrectLevelPrefName`.
pub const PK_AUTOCORRECT_LEVEL_PREF_NAME: &str = "physicalKeyboardAutoCorrectionLevel";
/// `ash::input_method::kPkAutocorrectEnabledByDefaultPrefName`.
pub const PK_AUTOCORRECT_ENABLED_BY_DEFAULT_PREF_NAME: &str =
    "physicalKeyboardAutoCorrectionEnabledByDefault";
/// `ash::input_method::kPkEnablePredictiveWritingPrefName`.
pub const PK_ENABLE_PREDICTIVE_WRITING_PREF_NAME: &str = "physicalKeyboardEnablePredictiveWriting";
/// `ash::input_method::kVkAutocorrectLevelPrefName`.
pub const VK_AUTOCORRECT_LEVEL_PREF_NAME: &str = "virtualKeyboardAutoCorrectionLevel";
/// `ash::input_method::kJpPrefAutomaticallySwitchToHalfwidth`.
pub const JP_PREF_AUTOMATICALLY_SWITCH_TO_HALFWIDTH: &str = "AutomaticallySwitchToHalfwidth";
/// `ash::input_method::kJpPrefShiftKeyModeStyle`.
pub const JP_PREF_SHIFT_KEY_MODE_STYLE: &str = "ShiftKeyModeStyle";
/// `ash::input_method::kJpPrefUseInputHistory`.
pub const JP_PREF_USE_INPUT_HISTORY: &str = "UseInputHistory";
/// `ash::input_method::kJpPrefUseSystemDictionary`.
pub const JP_PREF_USE_SYSTEM_DICTIONARY: &str = "UseSystemDictionary";
/// `ash::input_method::kJpPrefNumberOfSuggestions`.
pub const JP_PREF_NUMBER_OF_SUGGESTIONS: &str = "numberOfSuggestions";
/// `ash::input_method::kJpPrefInputMode`.
pub const JP_PREF_INPUT_MODE: &str = "JapaneseInputMode";
/// `ash::input_method::kJpPrefPunctuationStyle`.
pub const JP_PREF_PUNCTUATION_STYLE: &str = "JapanesePunctuationStyle";
/// `ash::input_method::kJpPrefSymbolStyle`.
pub const JP_PREF_SYMBOL_STYLE: &str = "JapaneseSymbolStyle";
/// `ash::input_method::kJpPrefSpaceInputStyle`.
pub const JP_PREF_SPACE_INPUT_STYLE: &str = "JapaneseSpaceInputStyle";
/// `ash::input_method::kJpPrefSelectionShortcut`.
pub const JP_PREF_SELECTION_SHORTCUT: &str = "JapaneseSectionShortcut";
/// `ash::input_method::kJpPrefKeymapStyle`.
pub const JP_PREF_KEYMAP_STYLE: &str = "JapaneseKeymapStyle";
/// `ash::input_method::kJpPrefDisablePersonalizedSuggestions`.
pub const JP_PREF_DISABLE_PERSONALIZED_SUGGESTIONS: &str = "JapaneseDisableSuggestions";
/// `ash::input_method::kJpPrefAutomaticallySendStatisticsToGoogle`.
pub const JP_PREF_AUTOMATICALLY_SEND_STATISTICS_TO_GOOGLE: &str =
    "AutomaticallySendStatisticsToGoogle";
/// `ash::input_method::kKrPrefEnableSyllableInput`.
pub const KR_PREF_ENABLE_SYLLABLE_INPUT: &str = "koreanEnableSyllableInput";
/// `ash::input_method::kKrPrefKeyboardLayout`.
pub const KR_PREF_KEYBOARD_LAYOUT: &str = "koreanKeyboardLayout";
/// `ash::input_method::kPinyinPrefXkbLayout`.
pub const PINYIN_PREF_XKB_LAYOUT: &str = "xkbLayout";
/// `ash::input_method::kPinyinPrefChinesePunctuation`.
pub const PINYIN_PREF_CHINESE_PUNCTUATION: &str = "pinyinChinesePunctuation";
/// `ash::input_method::kPinyinPrefDefaultChinese`.
pub const PINYIN_PREF_DEFAULT_CHINESE: &str = "pinyinDefaultChinese";
/// `ash::input_method::kPinyinPrefEnableLowerPaging`.
pub const PINYIN_PREF_ENABLE_LOWER_PAGING: &str = "pinyinEnableLowerPaging";
/// `ash::input_method::kPinyinPrefEnableUpperPaging`.
pub const PINYIN_PREF_ENABLE_UPPER_PAGING: &str = "pinyinEnableUpperPaging";
/// `ash::input_method::kPinyinPrefFullWidthCharacter`.
pub const PINYIN_PREF_FULL_WIDTH_CHARACTER: &str = "pinyinFullWidthCharacter";
/// `ash::input_method::kPinyinPrefFuzzyEnEng`.
pub const PINYIN_PREF_FUZZY_EN_ENG: &str = "en:eng";
/// `ash::input_method::kPinyinPrefFuzzyAnAng`.
pub const PINYIN_PREF_FUZZY_AN_ANG: &str = "an:ang";
/// `ash::input_method::kPinyinPrefFuzzyIanIang`.
pub const PINYIN_PREF_FUZZY_IAN_IANG: &str = "ian:iang";
/// `ash::input_method::kPinyinPrefFuzzyKG`.
pub const PINYIN_PREF_FUZZY_KG: &str = "k:g";
/// `ash::input_method::kPinyinPrefFuzzyRL`.
pub const PINYIN_PREF_FUZZY_RL: &str = "r:l";
/// `ash::input_method::kPinyinPrefFuzzyUanUang`.
pub const PINYIN_PREF_FUZZY_UAN_UANG: &str = "uan:uang";
/// `ash::input_method::kPinyinPrefFuzzyCCh`.
pub const PINYIN_PREF_FUZZY_CCH: &str = "c:ch";
/// `ash::input_method::kPinyinPrefFuzzyFH`.
pub const PINYIN_PREF_FUZZY_FH: &str = "f:h";
/// `ash::input_method::kPinyinPrefFuzzyInIng`.
pub const PINYIN_PREF_FUZZY_IN_ING: &str = "in:ing";
/// `ash::input_method::kPinyinPrefFuzzyLN`.
pub const PINYIN_PREF_FUZZY_LN: &str = "l:n";
/// `ash::input_method::kPinyinPrefFuzzySSh`.
pub const PINYIN_PREF_FUZZY_SSH: &str = "s:sh";
/// `ash::input_method::kPinyinPrefFuzzyZZh`.
pub const PINYIN_PREF_FUZZY_ZZH: &str = "z:zh";
/// `ash::input_method::kZhuyinPrefKeyboardLayout`.
pub const ZHUYIN_PREF_KEYBOARD_LAYOUT: &str = "zhuyinKeyboardLayout";
/// `ash::input_method::kZhuyinPrefPageSize`.
pub const ZHUYIN_PREF_PAGE_SIZE: &str = "zhuyinPageSize";
/// `ash::input_method::kZhuyinPrefSelectKeys`.
pub const ZHUYIN_PREF_SELECT_KEYS: &str = "zhuyinSelectKeys";
/// `ash::input_method::kVnPrefVniAllowFlexibleDiacritics`.
pub const VN_PREF_VNI_ALLOW_FLEXIBLE_DIACRITICS: &str = "vietnameseVniAllowFlexibleDiacritics";
/// `ash::input_method::kVnPrefVniNewStyleToneMarkPlacement`.
pub const VN_PREF_VNI_NEW_STYLE_TONE_MARK_PLACEMENT: &str =
    "vietnameseVniNewStyleToneMarkPlacement";
/// `ash::input_method::kVnPrefVniInsertDoubleHornOnUo`.
pub const VN_PREF_VNI_INSERT_DOUBLE_HORN_ON_UO: &str = "vietnameseVniInsertDoubleHornOnUo";
/// `ash::input_method::kVnPrefVniShowUnderline`.
pub const VN_PREF_VNI_SHOW_UNDERLINE: &str = "vietnameseVniShowUnderline";
/// `ash::input_method::kVnPrefTelexAllowFlexibleDiacritics`.
pub const VN_PREF_TELEX_ALLOW_FLEXIBLE_DIACRITICS: &str = "vietnameseTelexAllowFlexibleDiacritics";
/// `ash::input_method::kVnPrefTelexNewStyleToneMarkPlacement`.
pub const VN_PREF_TELEX_NEW_STYLE_TONE_MARK_PLACEMENT: &str =
    "vietnameseTelexNewStyleToneMarkPlacement";
/// `ash::input_method::kVnPrefTelexInsertDoubleHornOnUo`.
pub const VN_PREF_TELEX_INSERT_DOUBLE_HORN_ON_UO: &str = "vietnameseTelexInsertDoubleHornOnUo";
/// `ash::input_method::kVnPrefTelexInsertUHornOnW`.
pub const VN_PREF_TELEX_INSERT_UHORN_ON_W: &str = "vietnameseTelexInsertUHornOnW";
/// `ash::input_method::kVnPrefTelexShowUnderline`.
pub const VN_PREF_TELEX_SHOW_UNDERLINE: &str = "vietnameseTelexShowUnderline";
/// `ash::input_method::kJpPrefInputModeKana`.
pub const JP_PREF_INPUT_MODE_KANA: &str = "Kana";
/// `ash::input_method::kJpPrefInputModeRomaji`.
pub const JP_PREF_INPUT_MODE_ROMAJI: &str = "Romaji";
/// `ash::input_method::kJpPrefPunctuationStyleToutenKuten`.
pub const JP_PREF_PUNCTUATION_STYLE_TOUTEN_KUTEN: &str = "KutenTouten";
/// `ash::input_method::kJpPrefPunctuationStyleCommaPeriod`.
pub const JP_PREF_PUNCTUATION_STYLE_COMMA_PERIOD: &str = "CommaPeriod";
/// `ash::input_method::kJpPrefPunctuationStyleToutenPeriod`.
pub const JP_PREF_PUNCTUATION_STYLE_TOUTEN_PERIOD: &str = "KutenPeriod";
/// `ash::input_method::kJpPrefPunctuationStyleCommaKuten`.
pub const JP_PREF_PUNCTUATION_STYLE_COMMA_KUTEN: &str = "CommaTouten";
/// `ash::input_method::kJpPrefSymbolStyleCornerBracketMiddleDot`.
pub const JP_PREF_SYMBOL_STYLE_CORNER_BRACKET_MIDDLE_DOT: &str = "CornerBracketMiddleDot";
/// `ash::input_method::kJpPrefSymbolStyleSquareBracketSlash`.
pub const JP_PREF_SYMBOL_STYLE_SQUARE_BRACKET_SLASH: &str = "SquareBracketSlash";
/// `ash::input_method::kJpPrefSymbolStyleCornerBracketSlash`.
pub const JP_PREF_SYMBOL_STYLE_CORNER_BRACKET_SLASH: &str = "CornerBracketSlash";
/// `ash::input_method::kJpPrefSymbolStyleSquareBracketMiddleDot`.
pub const JP_PREF_SYMBOL_STYLE_SQUARE_BRACKET_MIDDLE_DOT: &str = "SquareBracketMiddleDot";
/// `ash::input_method::kJpPrefSpaceInputStyleInputMode`.
pub const JP_PREF_SPACE_INPUT_STYLE_INPUT_MODE: &str = "InputMode";
/// `ash::input_method::kJpPrefSpaceInputStyleFullwidth`.
pub const JP_PREF_SPACE_INPUT_STYLE_FULLWIDTH: &str = "Fullwidth";
/// `ash::input_method::kJpPrefSpaceInputStyleHalfwidth`.
pub const JP_PREF_SPACE_INPUT_STYLE_HALFWIDTH: &str = "Halfwidth";
/// `ash::input_method::kJpPrefSelectionShortcutNoShortcut`.
pub const JP_PREF_SELECTION_SHORTCUT_NO_SHORTCUT: &str = "NoShortcut";
/// `ash::input_method::kJpPrefSelectionShortcutDigits123456789`.
pub const JP_PREF_SELECTION_SHORTCUT_DIGITS123456789: &str = "Digits123456789";
/// `ash::input_method::kJpPrefSelectionShortcutAsdfghjkl`.
pub const JP_PREF_SELECTION_SHORTCUT_ASDFGHJKL: &str = "ASDFGHJKL";
/// `ash::input_method::kJpPrefKeymapStyleCustom`.
pub const JP_PREF_KEYMAP_STYLE_CUSTOM: &str = "Custom";
/// `ash::input_method::kJpPrefKeymapStyleAtok`.
pub const JP_PREF_KEYMAP_STYLE_ATOK: &str = "Atok";
/// `ash::input_method::kJpPrefKeymapStyleMsIme`.
pub const JP_PREF_KEYMAP_STYLE_MS_IME: &str = "MsIme";
/// `ash::input_method::kJpPrefKeymapStyleKotoeri`.
pub const JP_PREF_KEYMAP_STYLE_KOTOERI: &str = "Kotoeri";
/// `ash::input_method::kJpPrefKeymapStyleMobile`.
pub const JP_PREF_KEYMAP_STYLE_MOBILE: &str = "Mobile";
/// `ash::input_method::kJpPrefKeymapStyleChromeOs`.
pub const JP_PREF_KEYMAP_STYLE_CHROME_OS: &str = "ChromeOs";
/// `ash::input_method::kJpPrefShiftKeyModeStyleOff`.
pub const JP_PREF_SHIFT_KEY_MODE_STYLE_OFF: &str = "Off";
/// `ash::input_method::kJpPrefShiftKeyModeStyleAlphanumeric`.
pub const JP_PREF_SHIFT_KEY_MODE_STYLE_ALPHANUMERIC: &str = "Alphanumeric";
/// `ash::input_method::kJpPrefShiftKeyModeStyleKatakana`.
pub const JP_PREF_SHIFT_KEY_MODE_STYLE_KATAKANA: &str = "Katakana";
/// `ash::input_method::kJpPrefMetadataOptionsSource`.
pub const JP_PREF_METADATA_OPTIONS_SOURCE: &str = "Metadata-OptionsSource";
/// `ash::input_method::kKoreanPrefsLayoutDubeolsik`.
pub const KOREAN_PREFS_LAYOUT_DUBEOLSIK: &str = "2 Set / 두벌식";
/// `ash::input_method::kKoreanPrefsLayoutDubeolsikOldHangeul`.
pub const KOREAN_PREFS_LAYOUT_DUBEOLSIK_OLD_HANGEUL: &str = "2 Set (Old Hangul) / 두벌식 (옛글)";
/// `ash::input_method::kKoreanPrefsLayoutSebeolsik390`.
pub const KOREAN_PREFS_LAYOUT_SEBEOLSIK390: &str = "3 Set (390) / 세벌식 (390)";
/// `ash::input_method::kKoreanPrefsLayoutSebeolsikFinal`.
pub const KOREAN_PREFS_LAYOUT_SEBEOLSIK_FINAL: &str = "3 Set (Final) / 세벌식 (최종)";
/// `ash::input_method::kKoreanPrefsLayoutSebeolsikNoShift`.
pub const KOREAN_PREFS_LAYOUT_SEBEOLSIK_NO_SHIFT: &str = "3 Set (No Shift) / 세벌식 (순아래)";
/// `ash::input_method::kKoreanPrefsLayoutSebeolsikOldHangeul`.
pub const KOREAN_PREFS_LAYOUT_SEBEOLSIK_OLD_HANGEUL: &str = "3 Set (Old Hangul) / 세벌식 (옛글)";
/// `ash::input_method::kPinyinPrefsLayoutUsQwerty`.
pub const PINYIN_PREFS_LAYOUT_US_QWERTY: &str = "US";
/// `ash::input_method::kPinyinPrefsLayoutDvorak`.
pub const PINYIN_PREFS_LAYOUT_DVORAK: &str = "Dvorak";
/// `ash::input_method::kPinyinPrefsLayoutColemak`.
pub const PINYIN_PREFS_LAYOUT_COLEMAK: &str = "Colemak";
/// `ash::input_method::kZhuyinPrefsLayoutStandard`.
pub const ZHUYIN_PREFS_LAYOUT_STANDARD: &str = "Default";
/// `ash::input_method::kZhuyinPrefsLayoutIbm`.
pub const ZHUYIN_PREFS_LAYOUT_IBM: &str = "IBM";
/// `ash::input_method::kZhuyinPrefsLayoutEten`.
pub const ZHUYIN_PREFS_LAYOUT_ETEN: &str = "Eten";
/// `ash::input_method::kZhuyinPrefsSelectionKeys1234567890`.
pub const ZHUYIN_PREFS_SELECTION_KEYS1234567890: &str = "1234567890";
/// `ash::input_method::kZhuyinPrefsSelectionKeysAsdfghjkl`.
pub const ZHUYIN_PREFS_SELECTION_KEYS_ASDFGHJKL: &str = "asdfghjkl;";
/// `ash::input_method::kZhuyinPrefsSelectionKeysAsdfzxcv89`.
pub const ZHUYIN_PREFS_SELECTION_KEYS_ASDFZXCV89: &str = "asdfzxcv89";
/// `ash::input_method::kZhuyinPrefsSelectionKeysAsdfjkl789`.
pub const ZHUYIN_PREFS_SELECTION_KEYS_ASDFJKL789: &str = "asdfjkl789";
/// `ash::input_method::kZhuyinPrefsSelectionKeys1234Qweras`.
pub const ZHUYIN_PREFS_SELECTION_KEYS1234_QWERAS: &str = "1234qweras";
/// `ash::input_method::kZhuyinPrefsPageSize10`.
pub const ZHUYIN_PREFS_PAGE_SIZE10: &str = "10";
/// `ash::input_method::kZhuyinPrefsPageSize9`.
pub const ZHUYIN_PREFS_PAGE_SIZE9: &str = "9";
/// `ash::input_method::kZhuyinPrefsPageSize8`.
pub const ZHUYIN_PREFS_PAGE_SIZE8: &str = "8";
