// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/speech/extension_api/tts_extension_api_constants.h`.
//!
//! The header has a `static_assert` on `BUILDFLAG(ENABLE_EXTENSIONS_CORE)`. It
//! holds in every build that has this crate, so it is not repeated here.

/// `tts_extension_api_constants::kCharIndexKey`.
pub const CHAR_INDEX_KEY: &str = "charIndex";

/// `tts_extension_api_constants::kLengthKey`.
pub const LENGTH_KEY: &str = "length";

/// `tts_extension_api_constants::kDesiredEventTypesKey`.
pub const DESIRED_EVENT_TYPES_KEY: &str = "desiredEventTypes";

/// `tts_extension_api_constants::kEnqueueKey`.
pub const ENQUEUE_KEY: &str = "enqueue";

/// `tts_extension_api_constants::kErrorKey`.
pub const ERROR_KEY: &str = "error";

/// `tts_extension_api_constants::kErrorMessageKey`.
pub const ERROR_MESSAGE_KEY: &str = "errorMessage";

/// `tts_extension_api_constants::kEventTypeKey`.
pub const EVENT_TYPE_KEY: &str = "type";

/// `tts_extension_api_constants::kEventTypesKey`.
pub const EVENT_TYPES_KEY: &str = "eventTypes";

/// `tts_extension_api_constants::kExtensionIdKey`.
pub const EXTENSION_ID_KEY: &str = "extensionId";

/// `tts_extension_api_constants::kGenderKey`.
pub const GENDER_KEY: &str = "gender";

/// `tts_extension_api_constants::kIdKey`.
pub const ID_KEY: &str = "id";

/// `tts_extension_api_constants::kInstallStatusKey`.
pub const INSTALL_STATUS_KEY: &str = "installStatus";

/// `tts_extension_api_constants::kIsFinalEventKey`.
pub const IS_FINAL_EVENT_KEY: &str = "isFinalEvent";

/// `tts_extension_api_constants::kLangKey`.
pub const LANG_KEY: &str = "lang";

/// `tts_extension_api_constants::kOnEventKey`.
pub const ON_EVENT_KEY: &str = "onEvent";

/// `tts_extension_api_constants::kPitchKey`.
pub const PITCH_KEY: &str = "pitch";

/// `tts_extension_api_constants::kRateKey`.
pub const RATE_KEY: &str = "rate";

/// `tts_extension_api_constants::kRemoteKey`.
pub const REMOTE_KEY: &str = "remote";

/// `tts_extension_api_constants::kUninstallImmediatelyKey`.
pub const UNINSTALL_IMMEDIATELY_KEY: &str = "uninstallImmediately";

/// `tts_extension_api_constants::kRequiredEventTypesKey`.
pub const REQUIRED_EVENT_TYPES_KEY: &str = "requiredEventTypes";

/// `tts_extension_api_constants::kSourceKey`.
pub const SOURCE_KEY: &str = "source";

/// `tts_extension_api_constants::kSrcIdKey`.
pub const SRC_ID_KEY: &str = "srcId";

/// `tts_extension_api_constants::kVoiceNameKey`.
pub const VOICE_NAME_KEY: &str = "voiceName";

/// `tts_extension_api_constants::kVolumeKey`.
pub const VOLUME_KEY: &str = "volume";

/// `tts_extension_api_constants::kSampleRateKey`.
pub const SAMPLE_RATE_KEY: &str = "sampleRate";

/// `tts_extension_api_constants::kBufferSizeKey`.
pub const BUFFER_SIZE_KEY: &str = "bufferSize";

/// `tts_extension_api_constants::kAudioBufferKey`.
pub const AUDIO_BUFFER_KEY: &str = "audioBuffer";

/// `tts_extension_api_constants::kIsLastBufferKey`.
pub const IS_LAST_BUFFER_KEY: &str = "isLastBuffer";

/// `tts_extension_api_constants::kEventTypeCancelled`.
pub const EVENT_TYPE_CANCELLED: &str = "cancelled";

/// `tts_extension_api_constants::kEventTypeEnd`.
pub const EVENT_TYPE_END: &str = "end";

/// `tts_extension_api_constants::kEventTypeError`.
pub const EVENT_TYPE_ERROR: &str = "error";

/// `tts_extension_api_constants::kEventTypeInterrupted`.
pub const EVENT_TYPE_INTERRUPTED: &str = "interrupted";

/// `tts_extension_api_constants::kEventTypeMarker`.
pub const EVENT_TYPE_MARKER: &str = "marker";

/// `tts_extension_api_constants::kEventTypePause`.
pub const EVENT_TYPE_PAUSE: &str = "pause";

/// `tts_extension_api_constants::kEventTypeResume`.
pub const EVENT_TYPE_RESUME: &str = "resume";

/// `tts_extension_api_constants::kEventTypeSentence`.
pub const EVENT_TYPE_SENTENCE: &str = "sentence";

/// `tts_extension_api_constants::kEventTypeStart`.
pub const EVENT_TYPE_START: &str = "start";

/// `tts_extension_api_constants::kEventTypeWord`.
pub const EVENT_TYPE_WORD: &str = "word";

/// `tts_extension_api_constants::kVoicePackStatusNotInstalled`.
pub const VOICE_PACK_STATUS_NOT_INSTALLED: &str = "notInstalled";

/// `tts_extension_api_constants::kVoicePackStatusInstalling`.
pub const VOICE_PACK_STATUS_INSTALLING: &str = "installing";

/// `tts_extension_api_constants::kVoicePackStatusInstalled`.
pub const VOICE_PACK_STATUS_INSTALLED: &str = "installed";

/// `tts_extension_api_constants::kVoicePackStatusFailed`.
pub const VOICE_PACK_STATUS_FAILED: &str = "failed";

/// `tts_extension_api_constants::kErrorExtensionIdMismatch`.
pub const ERROR_EXTENSION_ID_MISMATCH: &str = "Extension id mismatch.";

/// `tts_extension_api_constants::kErrorInvalidLang`.
pub const ERROR_INVALID_LANG: &str = "Invalid lang.";

/// `tts_extension_api_constants::kErrorInvalidPitch`.
pub const ERROR_INVALID_PITCH: &str = "Invalid pitch.";

/// `tts_extension_api_constants::kErrorInvalidRate`.
pub const ERROR_INVALID_RATE: &str = "Invalid rate.";

/// `tts_extension_api_constants::kErrorInvalidVolume`.
pub const ERROR_INVALID_VOLUME: &str = "Invalid volume.";

/// `tts_extension_api_constants::kErrorMissingPauseOrResume`.
pub const ERROR_MISSING_PAUSE_OR_RESUME: &str =
    "A TTS engine extension should either listen for both onPause and onResume events, or neither.";

/// `tts_extension_api_constants::kErrorUndeclaredEventType`.
pub const ERROR_UNDECLARED_EVENT_TYPE: &str =
    "Cannot send an event type that is not declared in the extension manifest.";

/// `tts_extension_api_constants::kErrorUtteranceTooLong`.
pub const ERROR_UTTERANCE_TOO_LONG: &str = "Utterance length is too long.";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selected_values_match_cpp() {
        assert_eq!(CHAR_INDEX_KEY, "charIndex");
        assert_eq!(EVENT_TYPE_KEY, "type");
        assert_eq!(EVENT_TYPE_WORD, "word");
        assert_eq!(VOICE_PACK_STATUS_NOT_INSTALLED, "notInstalled");
        assert_eq!(ERROR_INVALID_RATE, "Invalid rate.");
        assert_eq!(ERROR_UTTERANCE_TOO_LONG, "Utterance length is too long.");
        assert_eq!(
            ERROR_MISSING_PAUSE_OR_RESUME,
            "A TTS engine extension should either listen for both onPause and onResume events, or neither."
        );
    }
}
