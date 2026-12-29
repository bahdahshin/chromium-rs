// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The state that ends access to a Graphite shared image. Ports
//! `gpu/command_buffer/service/shared_image/end_access_state.{h,cc}`.

use crate::graphite_shared_context::{
    GraphiteContext, GraphiteSharedContext, SubmitInfo, SyncToCpu, Validity,
};

/// Holds the Vulkan texture state and the signal semaphore that must be applied
/// before access to a shared image ends in Graphite. It is empty when external
/// synchronization is not needed.
///
/// Once [`EndAccessState::apply`] has run, the semaphore is queued to be
/// signaled by the next submit. If the owner drops the state before that submit,
/// the drop submits the context, as the C++ destructor does.
pub struct EndAccessState<'a, C: GraphiteContext> {
    context: Option<&'a GraphiteSharedContext<C>>,
    texture: Option<C::BackendTexture>,
    /// Set until the texture state has been applied by [`Self::apply`].
    texture_state: Option<C::MutableTextureState>,
    /// Set until the signal semaphore has been enqueued by [`Self::apply`].
    signal_semaphore: Option<C::BackendSemaphore>,
    /// The submit generation when the signal semaphore was enqueued.
    signal_generation: Option<u64>,
}

impl<'a, C: GraphiteContext> Default for EndAccessState<'a, C> {
    /// The empty state, which needs no apply.
    fn default() -> Self {
        Self {
            context: None,
            texture: None,
            texture_state: None,
            signal_semaphore: None,
            signal_generation: None,
        }
    }
}

impl<'a, C: GraphiteContext> EndAccessState<'a, C> {
    /// `EndAccessState()`: the empty state.
    pub fn new() -> Self {
        Self::default()
    }

    /// `EndAccessState(context, texture, texture_state, signal_semaphore)`. When
    /// [`Self::apply`] is called, `signal_semaphore` is enqueued to be signaled
    /// and `texture_state` is applied against `texture`.
    pub fn with_state(
        context: &'a GraphiteSharedContext<C>,
        texture: C::BackendTexture,
        texture_state: C::MutableTextureState,
        signal_semaphore: C::BackendSemaphore,
    ) -> Self {
        debug_assert!(texture.is_valid());
        debug_assert!(texture_state.is_valid());
        debug_assert!(signal_semaphore.is_valid());
        Self {
            context: Some(context),
            texture: Some(texture),
            texture_state: Some(texture_state),
            signal_semaphore: Some(signal_semaphore),
            signal_generation: None,
        }
    }

    /// Returns true if [`Self::apply`] needs to be called.
    pub fn needs_apply(&self) -> bool {
        self.texture_state.is_some()
    }

    /// Applies the texture state and enqueues the signal semaphore. Must be called
    /// after all Graphite recordings that use the image have been inserted into
    /// the context, and before the submit that precedes the end of access. Does
    /// nothing if already applied.
    pub fn apply(&mut self) {
        if !self.needs_apply() {
            return;
        }
        let texture_state = self.texture_state.take();
        let (Some(context), Some(texture), Some(texture_state), Some(signal_semaphore)) = (
            self.context,
            self.texture.as_ref(),
            texture_state,
            self.signal_semaphore.take(),
        ) else {
            // Not reachable: a state that needs apply always has all of these.
            return;
        };
        // A failure is logged in C++. Logging is left out.
        let _ = context.set_mutable_state(texture, &texture_state);
        self.signal_generation = Some(context.add_pending_signal_semaphore(signal_semaphore));
    }
}

impl<C: GraphiteContext> Drop for EndAccessState<'_, C> {
    /// The C++ destructor CHECKs that the state was applied, which panics here
    /// (`# Panics`). If the signal semaphore was enqueued and no submit has
    /// happened since, the context is submitted, so that the semaphore can be
    /// exported. The C++ logs this error, which is left out.
    fn drop(&mut self) {
        assert!(!self.needs_apply(), "EndAccessState dropped before apply()");
        if let (Some(context), Some(signal_generation)) = (self.context, self.signal_generation) {
            // The signal semaphore must be submitted before the representation
            // exports a sync fd from it. If the caller did not submit, submit here.
            if context.submit_generation() == signal_generation {
                context.submit(SubmitInfo::sync(SyncToCpu::No));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::graphite_shared_context::test_support::{
        FakeContext, FakeMutableState, FakeSemaphore, FakeTexture, Fixture,
    };

    fn state_with<'a>(fixture: &'a Fixture) -> EndAccessState<'a, FakeContext> {
        EndAccessState::with_state(
            &fixture.context,
            FakeTexture,
            FakeMutableState,
            FakeSemaphore(true),
        )
    }

    #[test]
    fn default_state_needs_no_apply() {
        let state = EndAccessState::<FakeContext>::new();
        assert!(!state.needs_apply());
    }

    #[test]
    fn apply_enqueues_the_signal_semaphore_once() {
        let fixture = Fixture::new(false);
        let mut state = state_with(&fixture);
        assert!(state.needs_apply());
        let generation = fixture.context.submit_generation();
        state.apply();
        assert!(!state.needs_apply());
        // The semaphore is only enqueued: no submit has happened yet.
        assert_eq!(fixture.context.submit_generation(), generation);
        // Applying again does nothing.
        state.apply();
        assert!(!state.needs_apply());
        // The submit that carries the semaphore moves the generation on.
        fixture.context.submit(SubmitInfo::sync(SyncToCpu::Yes));
        assert_eq!(fixture.context.submit_generation(), generation + 1);
    }

    #[test]
    fn dropping_after_apply_without_submit_submits_once() {
        let fixture = Fixture::new(false);
        let generation = fixture.context.submit_generation();
        {
            let mut state = state_with(&fixture);
            state.apply();
        }
        // The drop submitted the semaphore, which moves the generation on.
        assert_eq!(fixture.context.submit_generation(), generation + 1);
    }

    #[test]
    fn dropping_after_a_submit_does_not_submit_again() {
        let fixture = Fixture::new(false);
        {
            let mut state = state_with(&fixture);
            state.apply();
            fixture.context.submit(SubmitInfo::sync(SyncToCpu::Yes));
        }
        let generation = fixture.context.submit_generation();
        assert!(generation >= 1);
        // A later drop of an unrelated state adds no submit for this generation.
        let before = fixture.context.submit_generation();
        drop(EndAccessState::<FakeContext>::new());
        assert_eq!(fixture.context.submit_generation(), before);
    }

    #[test]
    #[should_panic]
    fn dropping_before_apply_is_rejected() {
        let fixture = Fixture::new(false);
        let _state = state_with(&fixture);
    }
}
