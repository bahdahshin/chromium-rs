// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/public/common/mhtml_generation_params.{h,cc}`.

use std::path::PathBuf;
use std::rc::Rc;

use content_public_s7::stand_ins::RenderFrameHost;

/// `MHTMLGenerationParams::FrameFilterCallback`: returns true for the frames to
/// save.
pub type FrameFilterCallback = Rc<dyn Fn(&mut dyn RenderFrameHost) -> bool>;

/// `content::MHTMLGenerationParams`.
#[derive(Clone)]
pub struct MhtmlGenerationParams {
    pub file_path: PathBuf,
    pub use_binary_encoding: bool,
    pub remove_popup_overlay: bool,
    /// `FrameFilterCallback`: returns true for the frames to save. Unset (`None`)
    /// means every frame is saved.
    pub frame_filter: Option<FrameFilterCallback>,
}

impl MhtmlGenerationParams {
    /// The C++ constructor with the file path. The two flags are false and the
    /// filter is unset.
    pub fn new(file_path: PathBuf) -> Self {
        Self {
            file_path,
            use_binary_encoding: false,
            remove_popup_overlay: false,
            frame_filter: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_match_cpp() {
        let params = MhtmlGenerationParams::new(PathBuf::from("page.mhtml"));
        assert_eq!(params.file_path, PathBuf::from("page.mhtml"));
        assert!(!params.use_binary_encoding);
        assert!(!params.remove_popup_overlay);
        assert!(params.frame_filter.is_none());
    }
}
