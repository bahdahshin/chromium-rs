// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/buffering_state.h` and `buffering_state.cc`.

use std::marker::PhantomData;
use std::rc::Rc;

/// `media::BufferingState`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum BufferingState {
    /// No data is buffered. Playback should be paused.
    HaveNothing,
    /// Enough data is buffered. Playback can start or continue.
    HaveEnough,
}

/// `BUFFERING_STATE_MAX`.
pub const BUFFERING_STATE_MAX: BufferingState = BufferingState::HaveEnough;

/// `media::BufferingStateChangeReason`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum BufferingStateChangeReason {
    /// The reason is not known. It is used with all `HaveEnough` events.
    Unknown,
    /// The renderer ran out of frames because the demuxer was slow.
    DemuxerUnderflow,
    /// The renderer ran out of frames because the decoder was slow.
    DecoderUnderflow,
    /// The local demuxer has the data, but the remote renderer has not
    /// received it yet. Only during media "remoting".
    RemotingNetworkCongestion,
}

/// `BUFFERING_STATE_CHANGE_REASON_MAX`.
pub const BUFFERING_STATE_CHANGE_REASON_MAX: BufferingStateChangeReason =
    BufferingStateChangeReason::RemotingNetworkCongestion;

/// `SerializableBufferingStateType`. The C++ template argument is one of
/// these. Here each is a marker type that implements [`SerializableKind`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SerializableBufferingStateType {
    Pipeline,
    Video,
    Audio,
}

/// The kind of a [`SerializableBufferingState`], the template argument `T`.
pub trait SerializableKind {
    /// The `SerializableBufferingStateType` of the marker type.
    const KIND: SerializableBufferingStateType;
}

/// `SerializableBufferingStateType::kPipeline`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PipelineKind;

/// `SerializableBufferingStateType::kVideo`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VideoKind;

/// `SerializableBufferingStateType::kAudio`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AudioKind;

impl SerializableKind for PipelineKind {
    const KIND: SerializableBufferingStateType = SerializableBufferingStateType::Pipeline;
}

impl SerializableKind for VideoKind {
    const KIND: SerializableBufferingStateType = SerializableBufferingStateType::Video;
}

impl SerializableKind for AudioKind {
    const KIND: SerializableBufferingStateType = SerializableBufferingStateType::Audio;
}

/// `SerializableBufferingState<T>`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SerializableBufferingState<T: SerializableKind> {
    pub state: BufferingState,
    pub reason: BufferingStateChangeReason,
    /// Only included in the serialized state if the kind is `Pipeline`.
    pub suspended_start: bool,
    kind: PhantomData<T>,
}

impl<T: SerializableKind> SerializableBufferingState<T> {
    /// A state with `suspended_start` false, as in the C++ default.
    pub fn new(state: BufferingState, reason: BufferingStateChangeReason) -> Self {
        Self {
            state,
            reason,
            suspended_start: false,
            kind: PhantomData,
        }
    }

    /// The `SerializableBufferingStateType` of `T`.
    pub fn kind(&self) -> SerializableBufferingStateType {
        T::KIND
    }
}

/// `BufferingStateCB`. A `RepeatingCallback`, as `Rc<dyn Fn>`.
pub type BufferingStateCb = Rc<dyn Fn(BufferingState, BufferingStateChangeReason)>;

/// `BufferingStateToString`.
pub fn buffering_state_to_string(
    state: BufferingState,
    reason: BufferingStateChangeReason,
) -> String {
    // The C++ DCHECKs that the values are in range. A Rust enum is always in
    // range, so there is nothing to check.
    let mut text = match state {
        BufferingState::HaveNothing => "BUFFERING_HAVE_NOTHING".to_owned(),
        BufferingState::HaveEnough => "BUFFERING_HAVE_ENOUGH".to_owned(),
    };
    match reason {
        BufferingStateChangeReason::DemuxerUnderflow => text += " (DEMUXER_UNDERFLOW)",
        BufferingStateChangeReason::DecoderUnderflow => text += " (DECODER_UNDERFLOW)",
        BufferingStateChangeReason::RemotingNetworkCongestion => {
            text += " (REMOTING_NETWORK_CONGESTION)"
        }
        BufferingStateChangeReason::Unknown => {}
    }
    text
}
