// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/public/browser/picture_in_picture_window_controller.h`.
//!
//! The static functions `GetOrCreateVideoPictureInPictureController()` and
//! `GetOrCreateDocumentPictureInPictureController()` are defined in
//! `video_picture_in_picture_window_controller_impl.cc` and
//! `document_picture_in_picture_window_controller_impl.cc`. Those classes are
//! not in any crate, so the trait [`PictureInPictureControllerFactory`] stands
//! in for them: the caller supplies the two lookups.

use ui_gfx_s2::geometry::rect::Rect;
use url_s3::origin::Origin;

/// The two static functions of `PictureInPictureWindowController`. Each
/// returns the controller of `web_contents`, and creates one if there is none
/// yet (the C++ returns a non-null pointer in both cases). The associated types
/// are the video and document controller classes, which the caller supplies.
pub trait PictureInPictureControllerFactory {
    /// `content::WebContents`.
    type WebContents: ?Sized;
    /// `VideoPictureInPictureWindowController`.
    type VideoController;
    /// `DocumentPictureInPictureWindowController`.
    type DocumentController;

    /// `GetOrCreateVideoPictureInPictureController(WebContents*)`.
    fn get_or_create_video_picture_in_picture_controller(
        &self,
        web_contents: &mut Self::WebContents,
    ) -> Self::VideoController;

    /// `GetOrCreateDocumentPictureInPictureController(WebContents*)`.
    fn get_or_create_document_picture_in_picture_controller(
        &self,
        web_contents: &mut Self::WebContents,
    ) -> Self::DocumentController;
}

/// `content::PictureInPictureWindowController`: the interface of the
/// controllers of the Picture in Picture window. The C++ `WebContents` is an
/// associated type here.
pub trait PictureInPictureWindowController {
    type WebContents: ?Sized;

    /// Shows the Picture-in-Picture window.
    fn show(&mut self);

    /// Notifies the controller that the initiator should be focused.
    fn focus_initiator(&mut self);

    /// Notifies the controller that the window was requested to be closed by
    /// the user or the content.
    fn close(&mut self, should_pause_video: bool);

    /// Notifies the controller that the window was requested to be closed by
    /// the content, and that the initiator should be focused.
    fn close_and_focus_initiator(&mut self);

    /// Notifies the controller that the window was requested to be closed and
    /// destroyed by the system.
    fn on_window_destroyed(&mut self, should_pause_video: bool);

    /// The opener web contents for video or document Picture in Picture.
    fn get_web_contents(&mut self) -> Option<&mut Self::WebContents>;

    /// The Picture-in-Picture window bounds.
    fn get_window_bounds_in_screen(&self) -> Option<Rect>;

    /// The child web contents that are shown in Picture in Picture for
    /// document Picture in Picture. `None` for video.
    fn get_child_web_contents(&mut self) -> Option<&mut Self::WebContents>;

    /// The origin of the initiator. `None` except for video Picture in
    /// Picture.
    fn get_origin(&self) -> Option<Origin>;
}
