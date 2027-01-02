// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `gin/public/gin_embedders.h`: the embedder ids and the tags of the
//! external pointers that V8 checks. The values are the C++ enum values, which
//! are stored as `uint16_t`.

/// `gin::GinEmbedder`: the owner of the embedder data on V8 objects.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u16)]
pub enum GinEmbedder {
    NativeGin = 0,
    Blink = 1,
    PDFium = 2,
    Fuchsia = 3,
}

/// `gin::EmbedderDataTag`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u16)]
pub enum EmbedderDataTag {
    /// `kDefaultEmbedderDataTag`: for embedders without V8 type tagging.
    DefaultEmbedderDataTag = 0,
    BlinkScriptState = 1,
}

/// `gin::ExternalPointerTypeTag`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u16)]
pub enum ExternalPointerTypeTag {
    /// `kExternalPointerTypeTagDefaultTag`.
    DefaultTag = 0,
    AppHooksDelegateTag = 1,
    AuctionConfigLazyFillerTag = 2,
    AuctionV8LoggerTestTestLazyFillerTag = 3,
    BiddingBrowserSignalsLazyFillerTag = 4,
    DeprecatedUrlLazyFillerTag = 5,
    ForDebuggingOnlyBindingsTag = 6,
    InterestGroupLazyFillerTag = 7,
    PrivateAggregationBindingsTag = 8,
    PrivateModelTrainingBindingsTag = 9,
    RealTimeReportingBindingsTag = 10,
    RegisterAdBeaconBindingsTag = 11,
    RegisterAdMacroBindingsTag = 12,
    ReportBindingsTag = 13,
    ReportWinBrowserSignalsLazyFillerTag = 14,
    SellerBrowserSignalsLazyFillerTag = 15,
    SetBidBindingsTag = 16,
    SetPriorityBindingsTag = 17,
    SetPrioritySignalsOverrideBindingsTag = 18,
    WebIDLCompatTestTag = 19,
    DeclarativeContentHooksDelegateHandlerCallbackTag = 20,
    APIBindingHandlerCallbackTag = 21,
    APIBindingEventDataTag = 22,
    APIBindingCustomPropertyDataTag = 23,
    APIBindingJSUtilUnittestErrorInfoTag = 24,
    EventEmitterUnittestListenerClosureDataTag = 25,
    ModuleSystemTag = 26,
    ThreadDebuggerCommonImplTag = 27,
    ViewTransitionTestDataTag = 28,
    ViewTransitionTestDocumentTag = 29,
    ViewTransitionTestBoolTag = 30,
    FXJSEFunctionDescriptorTag = 31,
    FXJSEClassDescriptorTag = 32,
    V8IsolateTag = 33,
}

impl ExternalPointerTypeTag {
    /// `kLastExternalPointerTypeTag`, which is `kV8IsolateTag`.
    pub const LAST: ExternalPointerTypeTag = ExternalPointerTypeTag::V8IsolateTag;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedder_values() {
        assert_eq!(0, GinEmbedder::NativeGin as u16);
        assert_eq!(1, GinEmbedder::Blink as u16);
        assert_eq!(2, GinEmbedder::PDFium as u16);
        assert_eq!(3, GinEmbedder::Fuchsia as u16);
    }

    #[test]
    fn embedder_data_tag_values() {
        assert_eq!(0, EmbedderDataTag::DefaultEmbedderDataTag as u16);
        assert_eq!(1, EmbedderDataTag::BlinkScriptState as u16);
    }

    #[test]
    fn external_pointer_tags_count_up_to_the_last() {
        assert_eq!(0, ExternalPointerTypeTag::DefaultTag as u16);
        assert_eq!(1, ExternalPointerTypeTag::AppHooksDelegateTag as u16);
        assert_eq!(19, ExternalPointerTypeTag::WebIDLCompatTestTag as u16);
        assert_eq!(33, ExternalPointerTypeTag::V8IsolateTag as u16);
        assert_eq!(
            ExternalPointerTypeTag::V8IsolateTag,
            ExternalPointerTypeTag::LAST
        );
    }
}
