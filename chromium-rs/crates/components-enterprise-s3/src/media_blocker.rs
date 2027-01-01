// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/media_control/browser/media_blocker.{h,cc}`.
//!
//! The C++ class observes a `WebContents`. Its calls into the render process
//! go through an associated mojo interface. Here the web contents and its
//! render frames are traits. The embedder calls [`MediaBlocker::render_frame_created`]
//! and [`MediaBlocker::render_view_ready`] in place of the observer overrides,
//! and [`MediaBlocker::web_contents_destroyed`] in place of
//! `WebContentsDestroyed`.

use std::rc::Weak;

/// A render frame that can be told whether it may load media.
pub trait RenderFrameMediaPlayback {
    /// `RenderFrameHost::IsRenderFrameLive()`.
    fn is_render_frame_live(&self) -> bool;
    /// `MediaPlaybackOptions::SetMediaLoadingBlocked()`, over the associated
    /// interface of the frame.
    fn set_media_loading_blocked(&self, blocked: bool);
}

/// The web contents that the blocker observes.
pub trait WebContentsRenderFrames {
    /// `WebContents::ForEachRenderFrameHost()`.
    fn for_each_render_frame(&self, visit: &mut dyn FnMut(&dyn RenderFrameMediaPlayback));
}

/// Hooks that a subclass of `MediaBlocker` overrides.
pub trait MediaBlockerHooks {
    /// `OnBlockMediaLoadingChanged()`: called after the blocked state changed.
    fn on_block_media_loading_changed(&mut self) {}
    /// `OnRenderFrameCreated()`: called after a render frame was created.
    fn on_render_frame_created(&mut self, _render_frame: &dyn RenderFrameMediaPlayback) {}
}

/// The hooks of a plain `MediaBlocker`, which does nothing more.
#[derive(Clone, Copy, Debug, Default)]
pub struct NoHooks;

impl MediaBlockerHooks for NoHooks {}

/// Blocks or unblocks media loading of a web contents. Media is unblocked by
/// default.
pub struct MediaBlocker<H: MediaBlockerHooks = NoHooks> {
    /// `web_contents()`: the observed web contents. It is not owned here, as
    /// the C++ observer does not own it. `None` after it was destroyed.
    web_contents: Option<Weak<dyn WebContentsRenderFrames>>,
    media_loading_blocked: bool,
    hooks: H,
}

impl MediaBlocker<NoHooks> {
    /// `MediaBlocker(web_contents)`: observes `web_contents`.
    pub fn new(web_contents: Weak<dyn WebContentsRenderFrames>) -> Self {
        Self::with_hooks(web_contents, NoHooks)
    }
}

impl<H: MediaBlockerHooks> MediaBlocker<H> {
    /// A blocker whose subclass hooks are `hooks`.
    pub fn with_hooks(web_contents: Weak<dyn WebContentsRenderFrames>, hooks: H) -> Self {
        Self {
            web_contents: Some(web_contents),
            media_loading_blocked: false,
            hooks,
        }
    }

    /// `media_loading_blocked()`.
    pub fn media_loading_blocked(&self) -> bool {
        self.media_loading_blocked
    }

    /// `hooks()`: the hooks of the subclass.
    pub fn hooks(&self) -> &H {
        &self.hooks
    }

    /// `WebContentsDestroyed()`: stops observing.
    pub fn web_contents_destroyed(&mut self) {
        self.web_contents = None;
    }

    /// `BlockMediaLoading()`: sets whether the web contents may load and play
    /// media. When media is unblocked, suspended elements begin playing again.
    pub fn block_media_loading(&mut self, blocked: bool) {
        if self.media_loading_blocked == blocked {
            return;
        }
        self.media_loading_blocked = blocked;
        self.update_media_loading_blocked_state();
        self.hooks.on_block_media_loading_changed();
    }

    /// `RenderFrameCreated()`: a render frame was created.
    pub fn render_frame_created(&mut self, render_frame: &dyn RenderFrameMediaPlayback) {
        self.update_render_frame_media_loading_blocked_state(render_frame);
        self.hooks.on_render_frame_created(render_frame);
    }

    /// `RenderViewReady()`.
    pub fn render_view_ready(&mut self) {
        self.update_media_loading_blocked_state();
    }

    /// `UpdateMediaLoadingBlockedState()`: updates the live render frames.
    fn update_media_loading_blocked_state(&self) {
        let Some(web_contents) = self.web_contents.as_ref().and_then(Weak::upgrade) else {
            return;
        };
        let blocked = self.media_loading_blocked;
        web_contents.for_each_render_frame(&mut |render_frame| {
            if render_frame.is_render_frame_live() {
                render_frame.set_media_loading_blocked(blocked);
            }
        });
    }

    /// `UpdateRenderFrameMediaLoadingBlockedState()`.
    fn update_render_frame_media_loading_blocked_state(
        &self,
        render_frame: &dyn RenderFrameMediaPlayback,
    ) {
        render_frame.set_media_loading_blocked(self.media_loading_blocked);
    }
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;

    use super::*;

    /// A render frame that records the last state it was given.
    #[derive(Default)]
    struct FakeFrame {
        live: bool,
        blocked: Cell<Option<bool>>,
    }

    impl RenderFrameMediaPlayback for FakeFrame {
        fn is_render_frame_live(&self) -> bool {
            self.live
        }

        fn set_media_loading_blocked(&self, blocked: bool) {
            self.blocked.set(Some(blocked));
        }
    }

    #[derive(Default)]
    struct FakeWebContents {
        frames: RefCell<Vec<Rc<FakeFrame>>>,
    }

    impl WebContentsRenderFrames for FakeWebContents {
        fn for_each_render_frame(&self, visit: &mut dyn FnMut(&dyn RenderFrameMediaPlayback)) {
            for frame in self.frames.borrow().iter() {
                visit(&**frame);
            }
        }
    }

    #[test]
    fn blocks_live_frames_only_when_the_state_changes() {
        let live = Rc::new(FakeFrame {
            live: true,
            ..Default::default()
        });
        let dead = Rc::new(FakeFrame::default());
        let web_contents = Rc::new(FakeWebContents::default());
        web_contents
            .frames
            .borrow_mut()
            .extend([Rc::clone(&live), Rc::clone(&dead)]);
        let weak: Weak<dyn WebContentsRenderFrames> = Rc::downgrade(&web_contents) as _;
        let mut blocker = MediaBlocker::new(weak);
        assert!(!blocker.media_loading_blocked());

        blocker.block_media_loading(true);
        assert!(blocker.media_loading_blocked());
        assert_eq!(live.blocked.get(), Some(true));
        assert_eq!(dead.blocked.get(), None);

        // The same state again does nothing: the C++ returns early.
        live.blocked.set(None);
        blocker.block_media_loading(true);
        assert_eq!(live.blocked.get(), None);

        blocker.block_media_loading(false);
        assert!(!blocker.media_loading_blocked());
        assert_eq!(live.blocked.get(), Some(false));

        // A frame created later gets the current state.
        let fresh = FakeFrame::default();
        blocker.block_media_loading(true);
        blocker.render_frame_created(&fresh);
        assert_eq!(fresh.blocked.get(), Some(true));
    }

    #[test]
    fn does_not_keep_the_web_contents_alive() {
        let frame = Rc::new(FakeFrame {
            live: true,
            ..Default::default()
        });
        let web_contents = Rc::new(FakeWebContents::default());
        web_contents.frames.borrow_mut().push(Rc::clone(&frame));
        let weak: Weak<dyn WebContentsRenderFrames> = Rc::downgrade(&web_contents) as _;
        let mut blocker = MediaBlocker::new(weak);
        drop(web_contents);

        // The web contents is gone, so nothing is sent to its frames.
        blocker.block_media_loading(true);
        assert!(blocker.media_loading_blocked());
        assert_eq!(frame.blocked.get(), None);
    }
}
