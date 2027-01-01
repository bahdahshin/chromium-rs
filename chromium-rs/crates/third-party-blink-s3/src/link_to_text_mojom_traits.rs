// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `third_party/blink/common/link_to_text/link_to_text_mojom_traits.cc`:
//! the enum traits of the link to text errors and of the ready status.
//!
//! The blink mojom enums `LinkGenerationError` and `LinkGenerationReadyStatus`
//! (`third_party/blink/public/mojom/link_to_text/link_to_text.mojom`) have no
//! generated code in `chromium-mojom`, so they are written here with the
//! values of the mojom file. The C++ `NOTREACHED()` after a switch over all
//! values is not needed with exhaustive matches.

use crate::shared_highlighting_metrics::{LinkGenerationError, LinkGenerationReadyStatus};

/// `blink::mojom::LinkGenerationError`, with the values of `link_to_text.mojom`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum MojomLinkGenerationError {
    None = -1,
    IncorrectSelector = 0,
    NoRange = 1,
    NoContext = 2,
    ContextExhausted = 3,
    ContextLimitReached = 4,
    EmptySelection = 5,
    TabHidden = 6,
    OmniboxNavigation = 7,
    TabCrash = 8,
    Unknown = 9,
    IFrame = 10,
    Timeout = 11,
    BlockList = 12,
    NoRemoteConnection = 13,
    NotGenerated = 14,
    NotScrolled = 15,
}

/// `blink::mojom::LinkGenerationReadyStatus`, with the values of
/// `link_to_text.mojom`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum MojomLinkGenerationReadyStatus {
    RequestedBeforeReady = 0,
    RequestedAfterReady = 1,
}

/// `EnumTraits<LinkGenerationError, shared_highlighting::LinkGenerationError>::ToMojom`.
pub fn link_generation_error_to_mojom(input: LinkGenerationError) -> MojomLinkGenerationError {
    match input {
        LinkGenerationError::None => MojomLinkGenerationError::None,
        LinkGenerationError::IncorrectSelector => MojomLinkGenerationError::IncorrectSelector,
        LinkGenerationError::NoRange => MojomLinkGenerationError::NoRange,
        LinkGenerationError::NoContext => MojomLinkGenerationError::NoContext,
        LinkGenerationError::ContextExhausted => MojomLinkGenerationError::ContextExhausted,
        LinkGenerationError::ContextLimitReached => MojomLinkGenerationError::ContextLimitReached,
        LinkGenerationError::EmptySelection => MojomLinkGenerationError::EmptySelection,
        LinkGenerationError::TabHidden => MojomLinkGenerationError::TabHidden,
        LinkGenerationError::OmniboxNavigation => MojomLinkGenerationError::OmniboxNavigation,
        LinkGenerationError::TabCrash => MojomLinkGenerationError::TabCrash,
        LinkGenerationError::Unknown => MojomLinkGenerationError::Unknown,
        LinkGenerationError::IFrame => MojomLinkGenerationError::IFrame,
        LinkGenerationError::Timeout => MojomLinkGenerationError::Timeout,
        LinkGenerationError::BlockList => MojomLinkGenerationError::BlockList,
        LinkGenerationError::NoRemoteConnection => MojomLinkGenerationError::NoRemoteConnection,
        LinkGenerationError::NotGenerated => MojomLinkGenerationError::NotGenerated,
        LinkGenerationError::NotScrolled => MojomLinkGenerationError::NotScrolled,
    }
}

/// `EnumTraits<LinkGenerationError, shared_highlighting::LinkGenerationError>::FromMojom`.
pub fn link_generation_error_from_mojom(input: MojomLinkGenerationError) -> LinkGenerationError {
    match input {
        MojomLinkGenerationError::None => LinkGenerationError::None,
        MojomLinkGenerationError::IncorrectSelector => LinkGenerationError::IncorrectSelector,
        MojomLinkGenerationError::NoRange => LinkGenerationError::NoRange,
        MojomLinkGenerationError::NoContext => LinkGenerationError::NoContext,
        MojomLinkGenerationError::ContextExhausted => LinkGenerationError::ContextExhausted,
        MojomLinkGenerationError::ContextLimitReached => LinkGenerationError::ContextLimitReached,
        MojomLinkGenerationError::EmptySelection => LinkGenerationError::EmptySelection,
        MojomLinkGenerationError::TabHidden => LinkGenerationError::TabHidden,
        MojomLinkGenerationError::OmniboxNavigation => LinkGenerationError::OmniboxNavigation,
        MojomLinkGenerationError::TabCrash => LinkGenerationError::TabCrash,
        MojomLinkGenerationError::Unknown => LinkGenerationError::Unknown,
        MojomLinkGenerationError::IFrame => LinkGenerationError::IFrame,
        MojomLinkGenerationError::Timeout => LinkGenerationError::Timeout,
        MojomLinkGenerationError::BlockList => LinkGenerationError::BlockList,
        MojomLinkGenerationError::NoRemoteConnection => LinkGenerationError::NoRemoteConnection,
        MojomLinkGenerationError::NotGenerated => LinkGenerationError::NotGenerated,
        MojomLinkGenerationError::NotScrolled => LinkGenerationError::NotScrolled,
    }
}

/// `EnumTraits<LinkGenerationReadyStatus, shared_highlighting::LinkGenerationReadyStatus>::ToMojom`.
pub fn link_generation_ready_status_to_mojom(
    input: LinkGenerationReadyStatus,
) -> MojomLinkGenerationReadyStatus {
    match input {
        LinkGenerationReadyStatus::RequestedBeforeReady => {
            MojomLinkGenerationReadyStatus::RequestedBeforeReady
        }
        LinkGenerationReadyStatus::RequestedAfterReady => {
            MojomLinkGenerationReadyStatus::RequestedAfterReady
        }
    }
}

/// `EnumTraits<LinkGenerationReadyStatus, shared_highlighting::LinkGenerationReadyStatus>::FromMojom`.
pub fn link_generation_ready_status_from_mojom(
    input: MojomLinkGenerationReadyStatus,
) -> LinkGenerationReadyStatus {
    match input {
        MojomLinkGenerationReadyStatus::RequestedBeforeReady => {
            LinkGenerationReadyStatus::RequestedBeforeReady
        }
        MojomLinkGenerationReadyStatus::RequestedAfterReady => {
            LinkGenerationReadyStatus::RequestedAfterReady
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn error_values_round_trip() {
        let all = [
            LinkGenerationError::None,
            LinkGenerationError::IncorrectSelector,
            LinkGenerationError::NotScrolled,
        ];
        for error in all {
            let mojom = link_generation_error_to_mojom(error);
            assert_eq!(link_generation_error_from_mojom(mojom), error);
        }
        assert_eq!(
            link_generation_error_to_mojom(LinkGenerationError::None) as i32,
            -1
        );
        assert_eq!(
            link_generation_error_to_mojom(LinkGenerationError::NotScrolled) as i32,
            15
        );
    }

    #[test]
    fn ready_status_round_trip() {
        let mojom =
            link_generation_ready_status_to_mojom(LinkGenerationReadyStatus::RequestedAfterReady);
        assert_eq!(mojom as i32, 1);
        assert_eq!(
            link_generation_ready_status_from_mojom(mojom),
            LinkGenerationReadyStatus::RequestedAfterReady
        );
    }
}
