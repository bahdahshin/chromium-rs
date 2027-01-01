// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `third_party/blink/public/common/page/v8_compile_hints_histograms.h`.

/// The histogram of the compile hints status.
pub const STATUS_HISTOGRAM: &str = "WebCore.Scripts.V8CompileHintsStatus";
/// The histogram of the local compile hints generated.
pub const LOCAL_COMPILE_HINTS_GENERATED_HISTOGRAM: &str =
    "WebCore.Scripts.V8LocalCompileHintsGenerated";
/// The histogram of the local compile hints obsoleted by the code cache.
pub const LOCAL_COMPILE_HINTS_OBSOLETED_BY_CODE_CACHE_HISTOGRAM: &str =
    "WebCore.Scripts.V8LocalCompileHintsObsoletedByCodeCache";

/// The status of the V8 compile hints, as recorded in `STATUS_HISTOGRAM`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Status {
    ConsumeLocalCompileHintsClassicNonStreaming = 0,
    ConsumeLocalCompileHintsModuleNonStreaming = 1,
    ConsumeCrowdsourcedCompileHintsClassicNonStreaming = 2,
    ConsumeCrowdsourcedCompileHintsModuleNonStreaming = 3,
    ProduceCompileHintsClassicNonStreaming = 4,
    ProduceCompileHintsModuleNonStreaming = 5,
    ConsumeCodeCacheClassicNonStreaming = 6,
    ConsumeCodeCacheModuleNonStreaming = 7,
    ConsumeLocalCompileHintsStreaming = 8,
    ConsumeCrowdsourcedCompileHintsStreaming = 9,
    ProduceCompileHintsStreaming = 10,
    NoCompileHintsClassicNonStreaming = 11,
    NoCompileHintsModuleNonStreaming = 12,
    NoCompileHintsStreaming = 13,
}

impl Status {
    /// `kMaxValue`, the largest value of the histogram.
    pub const MAX_VALUE: Status = Status::NoCompileHintsStreaming;

    /// The value that is recorded in the histogram.
    pub const fn as_sample(self) -> i64 {
        self as i64
    }
}

/// Whether the local compile hints were final when they were generated.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum LocalCompileHintsGenerated {
    NonFinal = 0,
    Final = 1,
}

impl LocalCompileHintsGenerated {
    /// `kMaxValue`, the largest value of the histogram.
    pub const MAX_VALUE: LocalCompileHintsGenerated = LocalCompileHintsGenerated::Final;

    /// The value that is recorded in the histogram.
    pub const fn as_sample(self) -> i64 {
        self as i64
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn histogram_names() {
        assert_eq!(STATUS_HISTOGRAM, "WebCore.Scripts.V8CompileHintsStatus");
        assert_eq!(
            LOCAL_COMPILE_HINTS_GENERATED_HISTOGRAM,
            "WebCore.Scripts.V8LocalCompileHintsGenerated"
        );
        assert_eq!(
            LOCAL_COMPILE_HINTS_OBSOLETED_BY_CODE_CACHE_HISTOGRAM,
            "WebCore.Scripts.V8LocalCompileHintsObsoletedByCodeCache"
        );
    }

    #[test]
    fn status_values_and_max() {
        assert_eq!(
            Status::ConsumeLocalCompileHintsClassicNonStreaming.as_sample(),
            0
        );
        assert_eq!(Status::ProduceCompileHintsStreaming.as_sample(), 10);
        assert_eq!(Status::MAX_VALUE, Status::NoCompileHintsStreaming);
        assert_eq!(Status::MAX_VALUE.as_sample(), 13);
    }

    #[test]
    fn local_compile_hints_values_and_max() {
        assert_eq!(LocalCompileHintsGenerated::NonFinal.as_sample(), 0);
        assert_eq!(LocalCompileHintsGenerated::Final.as_sample(), 1);
        assert_eq!(LocalCompileHintsGenerated::MAX_VALUE.as_sample(), 1);
    }
}
