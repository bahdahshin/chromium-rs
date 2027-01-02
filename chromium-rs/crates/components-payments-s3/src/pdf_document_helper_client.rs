// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/pdf/browser/pdf_document_helper_client.h`.
//!
//! An interface whose methods all have empty default bodies in C++. The
//! render frame host is an associated type.

use ui_gfx_s8::selection_bound::SelectionBound;

/// `pdf::PDFDocumentHelperClient`.
pub trait PDFDocumentHelperClient {
    /// `content::RenderFrameHost`.
    type RenderFrameHost: ?Sized;

    /// `OnDocumentLoadComplete(content::RenderFrameHost&)`.
    fn on_document_load_complete(&mut self, _render_frame_host: &mut Self::RenderFrameHost) {}

    /// `UpdateContentRestrictions(content::RenderFrameHost&, int)`.
    fn update_content_restrictions(
        &mut self,
        _render_frame_host: &mut Self::RenderFrameHost,
        _content_restrictions: i32,
    ) {
    }

    /// `OnSaveURL()`.
    fn on_save_url(&mut self) {}

    /// `SetPluginCanSave(content::RenderFrameHost&, bool)`.
    fn set_plugin_can_save(
        &mut self,
        _render_frame_host: &mut Self::RenderFrameHost,
        _can_save: bool,
    ) {
    }

    /// `OnDidScroll(const gfx::SelectionBound& start, const gfx::SelectionBound& end)`.
    fn on_did_scroll(&mut self, _start: &SelectionBound, _end: &SelectionBound) {}

    /// `OnSearchifyStarted(content::RenderFrameHost&)`.
    fn on_searchify_started(&mut self, _render_frame_host: &mut Self::RenderFrameHost) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct Client {
        scrolls: usize,
    }

    impl PDFDocumentHelperClient for Client {
        type RenderFrameHost = ();

        fn on_did_scroll(&mut self, _start: &SelectionBound, _end: &SelectionBound) {
            self.scrolls += 1;
        }
    }

    #[test]
    fn on_did_scroll_receives_both_selection_bounds() {
        let mut client = Client::default();
        let bound = SelectionBound::default();
        client.on_did_scroll(&bound, &bound);
        assert_eq!(client.scrolls, 1);
    }

    #[test]
    fn default_methods_do_nothing() {
        let mut client = Client::default();
        client.on_save_url();
        client.on_document_load_complete(&mut ());
        client.update_content_restrictions(&mut (), 3);
        client.set_plugin_can_save(&mut (), true);
        client.on_searchify_started(&mut ());
        assert_eq!(client.scrolls, 0);
    }
}
