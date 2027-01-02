// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `third_party/blink/public/platform/task_type.h`.
//!
//! Each C++ enumerator keeps its number. The names lose the leading `k`.
//! Entries that the C++ comments out are not in this enum.

/// `blink::TaskType`: the kind of task that a queue runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum TaskType {
    DeprecatedNone = 0,
    DOMManipulation = 1,
    UserInteraction = 2,
    Networking = 3,
    NetworkingUnfreezable = 75,
    NetworkingUnfreezableRenderBlockingLoading = 83,
    NetworkingControl = 4,
    LowPriorityScriptExecution = 81,
    HistoryTraversal = 5,
    Embed = 6,
    MediaElementEvent = 7,
    CanvasBlobSerialization = 8,
    Microtask = 9,
    JavascriptTimerImmediate = 72,
    JavascriptTimerDelayedLowNesting = 73,
    JavascriptTimerDelayedHighNesting = 10,
    RemoteEvent = 11,
    WebSocket = 12,
    PostedMessage = 13,
    UnshippedPortMessage = 14,
    FileReading = 15,
    DatabaseAccess = 16,
    Presentation = 17,
    Sensor = 18,
    PerformanceTimeline = 19,
    WebGL = 20,
    IdleTask = 21,
    MiscPlatformAPI = 22,
    WorkerAnimation = 51,
    FontLoading = 56,
    ApplicationLifeCycle = 57,
    BackgroundFetch = 58,
    Permission = 59,
    ServiceWorkerClientMessage = 60,
    WebLocks = 66,
    WebSchedulingPostedTask = 67,
    WakeLock = 76,
    Storage = 82,
    Clipboard = 85,
    MachineLearning = 86,
    InternalDefault = 23,
    InternalLoading = 24,
    InternalTest = 26,
    InternalWebCrypto = 27,
    InternalMedia = 29,
    InternalMediaRealTime = 30,
    InternalUserInteraction = 32,
    InternalInspector = 33,
    InternalTranslation = 55,
    InternalIntersectionObserver = 44,
    InternalContentCapture = 61,
    InternalNavigationAssociated = 63,
    InternalNavigationAssociatedUnfreezable = 64,
    InternalContinueScriptLoading = 65,
    InternalFrameLifecycleControl = 68,
    InternalFindInPage = 70,
    InternalHighPriorityLocalFrame = 71,
    InternalInputBlocking = 77,
    WebGPU = 78,
    InternalPostMessageForwarding = 79,
    InternalNavigationCancellation = 80,
    InternalAutofill = 88,
    BackForwardCachePostedMessage = 89,
    MainThreadTaskQueueV8 = 37,
    MainThreadTaskQueueV8UserVisible = 84,
    MainThreadTaskQueueV8BestEffort = 87,
    MainThreadTaskQueueCompositor = 38,
    MainThreadTaskQueueDefault = 39,
    MainThreadTaskQueueInput = 40,
    MainThreadTaskQueueIdle = 41,
    MainThreadTaskQueueControl = 43,
    MainThreadTaskQueueMemoryPurge = 62,
    MainThreadTaskQueueNonWaking = 69,
    MainThreadTaskQueueIPCTracking = 74,
    CompositorThreadTaskQueueDefault = 45,
    CompositorThreadTaskQueueInput = 49,
    WorkerThreadTaskQueueDefault = 46,
    WorkerThreadTaskQueueV8 = 47,
    WorkerThreadTaskQueueCompositor = 48,
}

impl TaskType {
    /// `kMaxValue`: the last enumerator.
    pub const MAX_VALUE: Self = Self::BackForwardCachePostedMessage;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_match_the_cpp() {
        assert_eq!(TaskType::DeprecatedNone as u8, 0);
        assert_eq!(TaskType::DOMManipulation as u8, 1);
        assert_eq!(TaskType::Networking as u8, 3);
        assert_eq!(TaskType::NetworkingUnfreezable as u8, 75);
        assert_eq!(TaskType::MainThreadTaskQueueV8 as u8, 37);
        assert_eq!(TaskType::WorkerThreadTaskQueueCompositor as u8, 48);
        assert_eq!(TaskType::MAX_VALUE as u8, 89);
        assert_eq!(TaskType::MAX_VALUE, TaskType::BackForwardCachePostedMessage);
    }

    #[test]
    fn numbers_are_unique_and_no_larger_than_the_maximum() {
        let mut numbers: Vec<u8> = ALL.iter().map(|task| *task as u8).collect();
        assert_eq!(numbers.len(), ALL.len());
        numbers.sort_unstable();
        numbers.dedup();
        assert_eq!(numbers.len(), ALL.len());
        assert!(ALL.iter().all(|task| *task <= TaskType::MAX_VALUE));
    }

    const ALL: &[TaskType] = &[
        TaskType::DeprecatedNone,
        TaskType::DOMManipulation,
        TaskType::UserInteraction,
        TaskType::Networking,
        TaskType::NetworkingUnfreezable,
        TaskType::NetworkingUnfreezableRenderBlockingLoading,
        TaskType::NetworkingControl,
        TaskType::LowPriorityScriptExecution,
        TaskType::HistoryTraversal,
        TaskType::Embed,
        TaskType::MediaElementEvent,
        TaskType::CanvasBlobSerialization,
        TaskType::Microtask,
        TaskType::JavascriptTimerImmediate,
        TaskType::JavascriptTimerDelayedLowNesting,
        TaskType::JavascriptTimerDelayedHighNesting,
        TaskType::RemoteEvent,
        TaskType::WebSocket,
        TaskType::PostedMessage,
        TaskType::UnshippedPortMessage,
        TaskType::FileReading,
        TaskType::DatabaseAccess,
        TaskType::Presentation,
        TaskType::Sensor,
        TaskType::PerformanceTimeline,
        TaskType::WebGL,
        TaskType::IdleTask,
        TaskType::MiscPlatformAPI,
        TaskType::WorkerAnimation,
        TaskType::FontLoading,
        TaskType::ApplicationLifeCycle,
        TaskType::BackgroundFetch,
        TaskType::Permission,
        TaskType::ServiceWorkerClientMessage,
        TaskType::WebLocks,
        TaskType::WebSchedulingPostedTask,
        TaskType::WakeLock,
        TaskType::Storage,
        TaskType::Clipboard,
        TaskType::MachineLearning,
        TaskType::InternalDefault,
        TaskType::InternalLoading,
        TaskType::InternalTest,
        TaskType::InternalWebCrypto,
        TaskType::InternalMedia,
        TaskType::InternalMediaRealTime,
        TaskType::InternalUserInteraction,
        TaskType::InternalInspector,
        TaskType::InternalTranslation,
        TaskType::InternalIntersectionObserver,
        TaskType::InternalContentCapture,
        TaskType::InternalNavigationAssociated,
        TaskType::InternalNavigationAssociatedUnfreezable,
        TaskType::InternalContinueScriptLoading,
        TaskType::InternalFrameLifecycleControl,
        TaskType::InternalFindInPage,
        TaskType::InternalHighPriorityLocalFrame,
        TaskType::InternalInputBlocking,
        TaskType::WebGPU,
        TaskType::InternalPostMessageForwarding,
        TaskType::InternalNavigationCancellation,
        TaskType::InternalAutofill,
        TaskType::BackForwardCachePostedMessage,
        TaskType::MainThreadTaskQueueV8,
        TaskType::MainThreadTaskQueueV8UserVisible,
        TaskType::MainThreadTaskQueueV8BestEffort,
        TaskType::MainThreadTaskQueueCompositor,
        TaskType::MainThreadTaskQueueDefault,
        TaskType::MainThreadTaskQueueInput,
        TaskType::MainThreadTaskQueueIdle,
        TaskType::MainThreadTaskQueueControl,
        TaskType::MainThreadTaskQueueMemoryPurge,
        TaskType::MainThreadTaskQueueNonWaking,
        TaskType::MainThreadTaskQueueIPCTracking,
        TaskType::CompositorThreadTaskQueueDefault,
        TaskType::CompositorThreadTaskQueueInput,
        TaskType::WorkerThreadTaskQueueDefault,
        TaskType::WorkerThreadTaskQueueV8,
        TaskType::WorkerThreadTaskQueueCompositor,
    ];
}
