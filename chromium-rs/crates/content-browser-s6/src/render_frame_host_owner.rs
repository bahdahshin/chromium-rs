// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of content/browser/renderer_host/render_frame_host_owner.h.
//!
//! The header is an interface only. The classes that it names live in other
//! files, so the trait takes them as associated types.

use chromium_base::time::TimeTicks;
use chromium_mojom::services::network::public::mojom::referrer_policy::ReferrerPolicy;
use chromium_mojom::third_party::blink::public::mojom::frame::user_activation_notification_type::UserActivationNotificationType;
use chromium_mojom::third_party::blink::public::mojom::frame::user_activation_update_types::UserActivationUpdateType;
use content_public_s2::frame_type::FrameType;
use content_public_s2::navigation_discard_reason::NavigationDiscardReason;
use content_public_s2::referrer::Referrer;
use net_base_s4::isolation_info::IsolationInfo;
use ui_base_s1::page_transition_types::PageTransition;
use url_s2::gurl::GURL;
use url_s3::origin::Origin;

/// The arguments of `CreateNavigationRequestForSynchronousRendererCommit`.
///
/// `render_frame_host` is the frame that committed the navigation in the
/// renderer. The reporters are owned by the caller, and passed on to the
/// navigation request.
pub struct SynchronousRendererCommitParams<'a, Host, CoepReporter, DipReporter> {
    pub render_frame_host: &'a Host,
    pub is_same_document: bool,
    pub url: GURL,
    pub origin: Origin,
    pub initiator_origin: Option<Origin>,
    pub initiator_base_url: Option<GURL>,
    pub isolation_info_for_subresources: IsolationInfo,
    pub referrer: Referrer,
    pub transition: PageTransition,
    pub should_replace_current_entry: bool,
    pub method: String,
    pub has_transient_activation: bool,
    pub is_overriding_user_agent: bool,
    pub redirects: Vec<GURL>,
    pub original_url: GURL,
    pub coep_reporter: Box<CoepReporter>,
    pub dip_reporter: Box<DipReporter>,
    pub http_response_code: i32,
    pub actual_navigation_start: TimeTicks,
}

/// An interface for `RenderFrameHostImpl` to communicate with the
/// `FrameTreeNode` that owns it, for example to start or cancel a navigation
/// in the frame.
///
/// The main `RenderFrameHostImpl` can move between `FrameTreeNode`s (during
/// prerender activations), so it does not reference its `FrameTreeNode`
/// directly. Instead, a targeted interface is exposed.
pub trait RenderFrameHostOwner {
    /// The navigator of the frame tree node, `Navigator` in C++.
    type Navigator;
    /// `RenderFrameHostManager` in C++.
    type RenderFrameHostManager;
    /// `FrameTreeNode` in C++.
    type FrameTreeNode;
    /// `SiteInstanceGroup` in C++.
    type SiteInstanceGroup;
    /// `NavigationRequest` in C++.
    type NavigationRequest;
    /// `RenderFrameHostImpl` in C++.
    type RenderFrameHostImpl;
    /// `LoadingState` in C++: the loading state of the frame tree.
    type LoadingState;
    /// `CrossOriginEmbedderPolicyReporter` in C++.
    type CrossOriginEmbedderPolicyReporter;
    /// `DocumentIsolationPolicyReporter` in C++.
    type DocumentIsolationPolicyReporter;

    /// A `RenderFrameHost` started loading.
    fn did_start_loading(&mut self, previous_frame_tree_loading_state: Self::LoadingState);

    /// A `RenderFrameHost` in this owner stopped loading.
    fn did_stop_loading(&mut self);

    fn restart_navigation_as_cross_document(
        &mut self,
        navigation_request: Box<Self::NavigationRequest>,
    );

    /// Reloads the current document in this frame. Returns whether an actual
    /// navigation request was created.
    fn reload(&mut self) -> bool;

    fn get_current_navigator(&mut self) -> &mut Self::Navigator;

    fn get_render_frame_host_manager(&mut self) -> &mut Self::RenderFrameHostManager;

    /// Returns the opener frame tree node, or `None` as a null pointer.
    fn get_opener(&self) -> Option<&Self::FrameTreeNode>;

    /// Sets the focused frame. `None` stands for a null source.
    fn set_focused_frame(&mut self, source: Option<&Self::SiteInstanceGroup>);

    /// Called when the referrer policy changes.
    fn did_change_referrer_policy(&mut self, referrer_policy: ReferrerPolicy);

    fn update_user_activation_state(
        &mut self,
        update_type: UserActivationUpdateType,
        notification_type: UserActivationNotificationType,
    ) -> bool;

    /// Notifies all frames of a page that the history user activation has
    /// been consumed, in response to an event in the renderer process.
    fn did_consume_history_user_activation(&mut self);

    /// Called when `document.open` occurs, which means the frame is no longer
    /// in an initial empty document state.
    fn did_open_document_input_stream(&mut self);

    /// Creates a navigation request for a synchronous navigation that has
    /// committed in the renderer process: same-document renderer-initiated
    /// navigations, and synchronous `about:blank` navigations.
    fn create_navigation_request_for_synchronous_renderer_commit(
        &mut self,
        params: SynchronousRendererCommitParams<
            '_,
            Self::RenderFrameHostImpl,
            Self::CrossOriginEmbedderPolicyReporter,
            Self::DocumentIsolationPolicyReporter,
        >,
    ) -> Box<Self::NavigationRequest>;

    /// Cancels the navigation owned by the `FrameTreeNode`. This does not
    /// cancel navigations owned by the current or speculative
    /// `RenderFrameHost`s.
    fn cancel_navigation(&mut self, reason: NavigationDiscardReason);

    /// Resets every non-speculative navigation in this frame and its
    /// descendants. Called after the outermost main frame has been discarded.
    ///
    /// This takes into account the non-pending-commit `NavigationRequest`
    /// owned by the `FrameTreeNode`, and the pending-commit one owned by the
    /// current `RenderFrameHost`.
    fn reset_navigations_for_discard(&mut self);

    /// Returns the value of the `iframe.credentialless` attribute.
    fn credentialless(&self) -> bool;

    fn get_current_frame_type(&self) -> FrameType;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trait_is_object_safe_for_a_concrete_implementation_type() {
        // The trait has associated types, so it is used through generics.
        // This checks that a minimal implementation compiles and reports the
        // defaults that the trait documents.
        struct Owner {
            reloads: u32,
        }
        impl RenderFrameHostOwner for Owner {
            type Navigator = ();
            type RenderFrameHostManager = ();
            type FrameTreeNode = ();
            type SiteInstanceGroup = ();
            type NavigationRequest = ();
            type RenderFrameHostImpl = ();
            type LoadingState = bool;
            type CrossOriginEmbedderPolicyReporter = ();
            type DocumentIsolationPolicyReporter = ();

            fn did_start_loading(&mut self, _previous: bool) {}
            fn did_stop_loading(&mut self) {}
            fn restart_navigation_as_cross_document(&mut self, _request: Box<()>) {}
            fn reload(&mut self) -> bool {
                self.reloads += 1;
                true
            }
            fn get_current_navigator(&mut self) -> &mut () {
                unreachable!("not used by this test")
            }
            fn get_render_frame_host_manager(&mut self) -> &mut () {
                unreachable!("not used by this test")
            }
            fn get_opener(&self) -> Option<&()> {
                None
            }
            fn set_focused_frame(&mut self, _source: Option<&()>) {}
            fn did_change_referrer_policy(&mut self, _policy: ReferrerPolicy) {}
            fn update_user_activation_state(
                &mut self,
                _update_type: UserActivationUpdateType,
                _notification_type: UserActivationNotificationType,
            ) -> bool {
                false
            }
            fn did_consume_history_user_activation(&mut self) {}
            fn did_open_document_input_stream(&mut self) {}
            fn create_navigation_request_for_synchronous_renderer_commit(
                &mut self,
                _params: SynchronousRendererCommitParams<'_, (), (), ()>,
            ) -> Box<()> {
                Box::new(())
            }
            fn cancel_navigation(&mut self, _reason: NavigationDiscardReason) {}
            fn reset_navigations_for_discard(&mut self) {}
            fn credentialless(&self) -> bool {
                false
            }
            fn get_current_frame_type(&self) -> FrameType {
                FrameType::kSubframe
            }
        }
        let mut owner = Owner { reloads: 0 };
        assert!(owner.reload());
        assert_eq!(owner.reloads, 1);
        assert!(owner.get_opener().is_none());
        assert!(!owner.credentialless());
    }
}
