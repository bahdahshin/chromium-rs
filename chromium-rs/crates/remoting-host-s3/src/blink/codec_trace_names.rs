// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `third_party/blink/renderer/modules/webcodecs/codec_trace_names.h`.

/// The names of the trace events of one codec.
///
/// The C++ type is not copyable, so that the names are not copied away from the
/// object that owns them. The port does not implement `Clone` for the same
/// reason.
#[derive(Debug, PartialEq, Eq)]
pub struct CodecTraceNames {
    pub configure: String,
    pub encode: String,
    pub decode: String,
    pub flush: String,
    pub handle_error: String,
    pub output: String,
    pub reclaimed: String,
    pub reset: String,
    pub reconfigure: String,
    pub requests_counter: String,
    pub shutdown: String,
}

impl CodecTraceNames {
    /// Builds the trace names for `codec_name`.
    pub fn new(codec_name: &str) -> Self {
        Self {
            configure: format!("{codec_name}::Configure"),
            encode: format!("{codec_name}::Encode"),
            decode: format!("{codec_name}::Decode"),
            flush: format!("{codec_name}::Flush"),
            handle_error: format!("{codec_name}::HandleError"),
            // The C++ spells this name "Ouput". The port keeps the spelling,
            // so the trace names match the C++.
            output: format!("{codec_name}::Ouput"),
            reclaimed: format!("{codec_name}::OnCodecReclaimed"),
            reset: format!("{codec_name}::Reset"),
            reconfigure: format!("{codec_name}::Reconfigure"),
            requests_counter: format!("{codec_name} requests"),
            shutdown: format!("{codec_name}::Shutdown"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_built_from_codec_name() {
        let names = CodecTraceNames::new("avc1");
        assert_eq!("avc1::Encode", names.encode);
        assert_eq!("avc1 requests", names.requests_counter);
        assert_eq!("avc1::Ouput", names.output);
    }
}
