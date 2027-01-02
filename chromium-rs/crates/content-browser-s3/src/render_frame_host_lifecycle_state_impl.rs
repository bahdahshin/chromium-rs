// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/browser/renderer_host/render_frame_host_lifecycle_state_impl.{h,cc}`:
//! the lifecycle states of a render frame host, and their names.

use std::fmt;

/// `RenderFrameHostLifecycleStateImpl`. The order is the order of the C++ enum.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum RenderFrameHostLifecycleStateImpl {
    Speculative,
    PendingCommit,
    Prerendering,
    Active,
    InBackForwardCache,
    RunningUnloadHandlers,
    ReadyToBeDeleted,
}

impl RenderFrameHostLifecycleStateImpl {
    /// `RenderFrameHostLifecycleStateImplToString`: the name of the state.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Speculative => "Speculative",
            Self::PendingCommit => "PendingCommit",
            Self::Prerendering => "Prerendering",
            Self::Active => "Active",
            Self::InBackForwardCache => "InBackForwardCache",
            Self::RunningUnloadHandlers => "RunningUnloadHandlers",
            Self::ReadyToBeDeleted => "ReadyToBeDeleted",
        }
    }
}

/// `operator<<`: writes the name of the state.
impl fmt::Display for RenderFrameHostLifecycleStateImpl {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_match_the_cpp_strings() {
        let pairs = [
            (
                RenderFrameHostLifecycleStateImpl::Speculative,
                "Speculative",
            ),
            (
                RenderFrameHostLifecycleStateImpl::PendingCommit,
                "PendingCommit",
            ),
            (
                RenderFrameHostLifecycleStateImpl::Prerendering,
                "Prerendering",
            ),
            (RenderFrameHostLifecycleStateImpl::Active, "Active"),
            (
                RenderFrameHostLifecycleStateImpl::InBackForwardCache,
                "InBackForwardCache",
            ),
            (
                RenderFrameHostLifecycleStateImpl::RunningUnloadHandlers,
                "RunningUnloadHandlers",
            ),
            (
                RenderFrameHostLifecycleStateImpl::ReadyToBeDeleted,
                "ReadyToBeDeleted",
            ),
        ];
        for (state, name) in pairs {
            assert_eq!(state.as_str(), name);
            assert_eq!(state.to_string(), name);
        }
    }

    #[test]
    fn states_are_ordered_as_the_enum_is() {
        assert!(
            RenderFrameHostLifecycleStateImpl::Speculative
                < RenderFrameHostLifecycleStateImpl::Active
        );
        assert!(
            RenderFrameHostLifecycleStateImpl::Active
                < RenderFrameHostLifecycleStateImpl::ReadyToBeDeleted
        );
    }
}
