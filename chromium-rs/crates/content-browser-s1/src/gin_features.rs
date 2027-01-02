// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `gin/gin_features.h` and `gin/gin_features.cc`.
//!
//! The V8 feature flags. Each feature has its C++ name without the leading `k`,
//! and the default state of the C++ `BASE_FEATURE`. Where the default is set by
//! V8, the feature is off here, as in C++ (`FEATURE_DISABLED_BY_DEFAULT`).
//! Feature state is passed in as a `FeatureList` argument, not read from a
//! global.

use chromium_base::feature::{Feature, FeatureParam};

/// `features::kFeatureDefaultStateControlledByV8`: the default state of a
/// feature whose default V8 sets, which is `FEATURE_DISABLED_BY_DEFAULT`.
pub const FEATURE_DEFAULT_STATE_CONTROLLED_BY_V8: bool = false;

/// `features::kV8CompactCodeSpaceWithStack`.
pub const V8_COMPACT_CODE_SPACE_WITH_STACK: Feature = Feature {
    name: "V8CompactCodeSpaceWithStack",
    enabled_by_default: false,
};

/// `features::kV8CompactWithStack`.
pub const V8_COMPACT_WITH_STACK: Feature = Feature {
    name: "V8CompactWithStack",
    enabled_by_default: false,
};

/// `features::kV8OptimizeJavascript`.
pub const V8_OPTIMIZE_JAVASCRIPT: Feature = Feature {
    name: "V8OptimizeJavascript",
    enabled_by_default: false,
};

/// `features::kV8FlushBytecode`.
pub const V8_FLUSH_BYTECODE: Feature = Feature {
    name: "V8FlushBytecode",
    enabled_by_default: false,
};

/// `features::kV8FlushBaselineCode`.
pub const V8_FLUSH_BASELINE_CODE: Feature = Feature {
    name: "V8FlushBaselineCode",
    enabled_by_default: false,
};

/// `features::kV8FlushCodeBasedOnTabVisibility`.
pub const V8_FLUSH_CODE_BASED_ON_TAB_VISIBILITY: Feature = Feature {
    name: "V8FlushCodeBasedOnTabVisibility",
    enabled_by_default: false,
};

/// `features::kV8FlushCodeBasedOnTime`.
pub const V8_FLUSH_CODE_BASED_ON_TIME: Feature = Feature {
    name: "V8FlushCodeBasedOnTime",
    enabled_by_default: false,
};

/// `features::kV8OffThreadFinalization`.
pub const V8_OFF_THREAD_FINALIZATION: Feature = Feature {
    name: "V8OffThreadFinalization",
    enabled_by_default: false,
};

/// `features::kV8LazyFeedbackAllocation`.
pub const V8_LAZY_FEEDBACK_ALLOCATION: Feature = Feature {
    name: "V8LazyFeedbackAllocation",
    enabled_by_default: false,
};

/// `features::kV8PerContextMarkingWorklist`.
pub const V8_PER_CONTEXT_MARKING_WORKLIST: Feature = Feature {
    name: "V8PerContextMarkingWorklist",
    enabled_by_default: false,
};

/// `features::kV8FlushEmbeddedBlobICache`.
pub const V8_FLUSH_EMBEDDED_BLOB_I_CACHE: Feature = Feature {
    name: "V8FlushEmbeddedBlobICache",
    enabled_by_default: false,
};

/// `features::kV8ReduceConcurrentMarkingTasks`.
pub const V8_REDUCE_CONCURRENT_MARKING_TASKS: Feature = Feature {
    name: "V8ReduceConcurrentMarkingTasks",
    enabled_by_default: false,
};

/// `features::kV8NoReclaimUnmodifiedWrappers`.
pub const V8_NO_RECLAIM_UNMODIFIED_WRAPPERS: Feature = Feature {
    name: "V8NoReclaimUnmodifiedWrappers",
    enabled_by_default: false,
};

/// `features::kV8CodeMemoryWriteProtection`.
pub const V8_CODE_MEMORY_WRITE_PROTECTION: Feature = Feature {
    name: "V8CodeMemoryWriteProtection",
    enabled_by_default: false,
};

/// `features::kV8ExperimentalRegexpEngine`.
pub const V8_EXPERIMENTAL_REGEXP_ENGINE: Feature = Feature {
    name: "V8ExperimentalRegexpEngine",
    enabled_by_default: false,
};

/// `features::kV8Turbofan`.
pub const V8_TURBOFAN: Feature = Feature {
    name: "V8Turbofan",
    enabled_by_default: false,
};

/// `features::kV8Turboshaft`.
pub const V8_TURBOSHAFT: Feature = Feature {
    name: "V8Turboshaft",
    enabled_by_default: false,
};

/// `features::kV8TurboshaftInstructionSelection`.
pub const V8_TURBOSHAFT_INSTRUCTION_SELECTION: Feature = Feature {
    name: "V8TurboshaftInstructionSelection",
    enabled_by_default: false,
};

/// `features::kV8Maglev`.
pub const V8_MAGLEV: Feature = Feature {
    name: "V8Maglev",
    enabled_by_default: false,
};

/// `features::kV8ConcurrentMaglevHighPriorityThreads`.
pub const V8_CONCURRENT_MAGLEV_HIGH_PRIORITY_THREADS: Feature = Feature {
    name: "V8ConcurrentMaglevHighPriorityThreads",
    enabled_by_default: false,
};

/// `features::kV8MaxValidPolymorphicMapCount`.
pub const V8_MAX_VALID_POLYMORPHIC_MAP_COUNT: Feature = Feature {
    name: "V8MaxValidPolymorphicMapCount",
    enabled_by_default: false,
};

/// `features::kV8HighEndAndroid`.
pub const V8_HIGH_END_ANDROID: Feature = Feature {
    name: "V8HighEndAndroid",
    enabled_by_default: false,
};

/// `features::kV8MemoryPoolReleaseOnMallocFailures`.
pub const V8_MEMORY_POOL_RELEASE_ON_MALLOC_FAILURES: Feature = Feature {
    name: "V8MemoryPoolReleaseOnMallocFailures",
    enabled_by_default: false,
};

/// `features::kV8MemoryReducerDelay`.
pub const V8_MEMORY_REDUCER_DELAY: Feature = Feature {
    name: "V8MemoryReducerDelay",
    enabled_by_default: false,
};

/// `features::kV8ScavengerHigherCapacity`.
pub const V8_SCAVENGER_HIGHER_CAPACITY: Feature = Feature {
    name: "V8ScavengerHigherCapacity",
    enabled_by_default: false,
};

/// `features::kV8Sparkplug`.
pub const V8_SPARKPLUG: Feature = Feature {
    name: "V8Sparkplug",
    enabled_by_default: false,
};

/// `features::kV8ConcurrentSparkplug`.
pub const V8_CONCURRENT_SPARKPLUG: Feature = Feature {
    name: "V8ConcurrentSparkplug",
    enabled_by_default: false,
};

/// `features::kV8ConcurrentSparkplugHighPriorityThreads`.
pub const V8_CONCURRENT_SPARKPLUG_HIGH_PRIORITY_THREADS: Feature = Feature {
    name: "V8ConcurrentSparkplugHighPriorityThreads",
    enabled_by_default: false,
};

/// `features::kV8SparkplugNeedsShortBuiltinCalls`.
pub const V8_SPARKPLUG_NEEDS_SHORT_BUILTIN_CALLS: Feature = Feature {
    name: "V8SparkplugNeedsShortBuiltinCalls",
    enabled_by_default: false,
};

/// `features::kV8BaselineBatchCompilation`.
pub const V8_BASELINE_BATCH_COMPILATION: Feature = Feature {
    name: "V8BaselineBatchCompilation",
    enabled_by_default: false,
};

/// `features::kV8ShortBuiltinCalls`.
pub const V8_SHORT_BUILTIN_CALLS: Feature = Feature {
    name: "V8ShortBuiltinCalls",
    enabled_by_default: false,
};

/// `features::kV8TurboFastApiCalls`.
pub const V8_TURBO_FAST_API_CALLS: Feature = Feature {
    name: "V8TurboFastApiCalls",
    enabled_by_default: false,
};

/// `features::kV8MegaDomIC`.
pub const V8_MEGA_DOM_IC: Feature = Feature {
    name: "V8MegaDomIC",
    enabled_by_default: false,
};

/// `features::kV8SideStepTransitions`.
pub const V8_SIDE_STEP_TRANSITIONS: Feature = Feature {
    name: "V8SideStepTransitions",
    enabled_by_default: false,
};

/// `features::kV8SingleThreadedGCInBackground`.
pub const V8_SINGLE_THREADED_GC_IN_BACKGROUND: Feature = Feature {
    name: "V8SingleThreadedGCInBackground",
    enabled_by_default: false,
};

/// `features::kV8SingleThreadedGCInBackgroundParallelPause`.
pub const V8_SINGLE_THREADED_GC_IN_BACKGROUND_PARALLEL_PAUSE: Feature = Feature {
    name: "V8SingleThreadedGCInBackgroundParallelPause",
    enabled_by_default: false,
};

/// `features::kV8SingleThreadedGCInBackgroundNoIncrementalMarking`.
pub const V8_SINGLE_THREADED_GC_IN_BACKGROUND_NO_INCREMENTAL_MARKING: Feature = Feature {
    name: "V8SingleThreadedGCInBackgroundNoIncrementalMarking",
    enabled_by_default: false,
};

/// `features::kV8SlowHistograms`.
pub const V8_SLOW_HISTOGRAMS: Feature = Feature {
    name: "V8SlowHistograms",
    enabled_by_default: false,
};

/// `features::kV8SlowHistogramsCodeMemoryWriteProtection`.
pub const V8_SLOW_HISTOGRAMS_CODE_MEMORY_WRITE_PROTECTION: Feature = Feature {
    name: "V8SlowHistogramsCodeMemoryWriteProtection",
    enabled_by_default: false,
};

/// `features::kV8SlowHistogramsSparkplugAndroid`.
pub const V8_SLOW_HISTOGRAMS_SPARKPLUG_ANDROID: Feature = Feature {
    name: "V8SlowHistogramsSparkplugAndroid",
    enabled_by_default: false,
};

/// `features::kV8ConcurrentMarkingHighPriorityThreads`.
pub const V8_CONCURRENT_MARKING_HIGH_PRIORITY_THREADS: Feature = Feature {
    name: "V8ConcurrentMarkingHighPriorityThreads",
    enabled_by_default: false,
};

/// `features::kV8CppGCAllocationSampler`.
pub const V8_CPP_GC_ALLOCATION_SAMPLER: Feature = Feature {
    name: "V8CppGCAllocationSampler",
    enabled_by_default: false,
};

/// `features::kV8UseOriginalMessageForStackTrace`.
pub const V8_USE_ORIGINAL_MESSAGE_FOR_STACK_TRACE: Feature = Feature {
    name: "V8UseOriginalMessageForStackTrace",
    enabled_by_default: false,
};

/// `features::kV8IdleGcOnContextDisposal`.
pub const V8_IDLE_GC_ON_CONTEXT_DISPOSAL: Feature = Feature {
    name: "V8IdleGcOnContextDisposal",
    enabled_by_default: false,
};

/// `features::kV8IgnitionElideRedundantTdzChecks`.
pub const V8_IGNITION_ELIDE_REDUNDANT_TDZ_CHECKS: Feature = Feature {
    name: "V8IgnitionElideRedundantTdzChecks",
    enabled_by_default: false,
};

/// `features::kJavaScriptImportAttributes`.
pub const JAVA_SCRIPT_IMPORT_ATTRIBUTES: Feature = Feature {
    name: "JavaScriptImportAttributes",
    enabled_by_default: false,
};

/// `features::kV8FlushBytecodeOldAge`.
pub const V8_FLUSH_BYTECODE_OLD_AGE: FeatureParam<i32> = FeatureParam {
    feature: &V8_FLUSH_BYTECODE,
    name: "V8FlushBytecodeOldAge",
    default: 5,
};

/// `features::kV8FlushCodeOldTime`.
pub const V8_FLUSH_CODE_OLD_TIME: FeatureParam<i32> = FeatureParam {
    feature: &V8_FLUSH_CODE_BASED_ON_TIME,
    name: "V8FlushCodeOldTime",
    default: 30,
};

/// `features::kV8HighEndAndroidMemoryThreshold`.
pub const V8_HIGH_END_ANDROID_MEMORY_THRESHOLD: FeatureParam<i32> = FeatureParam {
    feature: &V8_HIGH_END_ANDROID,
    name: "V8HighEndAndroidMemoryThreshold",
    default: 8,
};

/// `features::kV8MemoryReducerDelayInSeconds`.
pub const V8_MEMORY_REDUCER_DELAY_IN_SECONDS: FeatureParam<i32> = FeatureParam {
    feature: &V8_MEMORY_REDUCER_DELAY,
    name: "V8MemoryReducerDelayInSeconds",
    default: 8,
};

/// `features::kV8ScavengerMaxCapacity`.
pub const V8_SCAVENGER_MAX_CAPACITY: FeatureParam<i32> = FeatureParam {
    feature: &V8_SCAVENGER_HIGHER_CAPACITY,
    name: "V8ScavengerMaxCapacity",
    default: 16,
};

/// `features::kV8ConcurrentSparkplugMaxThreads`.
pub const V8_CONCURRENT_SPARKPLUG_MAX_THREADS: FeatureParam<i32> = FeatureParam {
    feature: &V8_CONCURRENT_SPARKPLUG,
    name: "V8ConcurrentSparkplugMaxThreads",
    default: 0,
};

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::feature::FeatureList;

    #[test]
    fn features_are_named_without_the_k_and_off_by_default() {
        assert_eq!(V8_FLUSH_BYTECODE.name, "V8FlushBytecode");
        assert!(!FeatureList::default().is_enabled(&V8_FLUSH_BYTECODE));
        assert_eq!(
            V8_MAX_VALID_POLYMORPHIC_MAP_COUNT.name,
            "V8MaxValidPolymorphicMapCount"
        );
    }

    #[test]
    fn parameters_use_their_default_until_set() {
        let features = FeatureList::default();
        assert_eq!(V8_FLUSH_BYTECODE_OLD_AGE.feature.name, "V8FlushBytecode");
        assert_eq!(V8_FLUSH_BYTECODE_OLD_AGE.get(&features), 5);
        assert_eq!(V8_FLUSH_CODE_OLD_TIME.get(&features), 30);
    }

    #[test]
    fn a_set_parameter_is_read_when_the_feature_is_on() {
        let mut features = FeatureList::default();
        features.set_param(&V8_FLUSH_BYTECODE, "V8FlushBytecodeOldAge", "7");
        assert_eq!(V8_FLUSH_BYTECODE_OLD_AGE.get(&features), 5);
        features.set_enabled(&V8_FLUSH_BYTECODE, true);
        assert_eq!(V8_FLUSH_BYTECODE_OLD_AGE.get(&features), 7);
    }
}
