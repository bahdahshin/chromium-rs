// Copyright 2019 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ui/tabs/tab_muted_utils.{h,cc}`.
//!
//! `LastMuteMetadata` is the `WebContentsUserData` of a tab. It is stored in
//! the contents through [`WebContentsUserDataHost`]. The C++ mutates the fields
//! through a pointer, so the fields are `RefCell`s here.

use std::cell::RefCell;
use std::rc::Rc;

use chrome_browser_s9::tab_enums::TabMutedReason;
use content_public_s3::web_contents::WebContents;
use content_public_s3::web_contents_user_data::{create_for_web_contents, from_web_contents};

/// `LastMuteMetadata`: why the tab was last muted, and by which extension.
#[derive(Debug)]
pub struct LastMuteMetadata {
    /// The reason of the last change of the mute state.
    pub reason: RefCell<TabMutedReason>,
    /// The id of the extension. Only valid when `reason` is `Extension`.
    pub extension_id: RefCell<String>,
}

impl Default for LastMuteMetadata {
    /// The C++ field defaults: `kNone` and an empty extension id.
    fn default() -> Self {
        Self {
            reason: RefCell::new(TabMutedReason::None),
            extension_id: RefCell::new(String::new()),
        }
    }
}

/// `LastMuteMetadata::CreateForWebContents`: ensures the metadata exists.
fn ensure_metadata<W: WebContents + ?Sized>(contents: &Rc<W>) -> Rc<LastMuteMetadata> {
    create_for_web_contents::<LastMuteMetadata, W>(contents, |_| LastMuteMetadata::default());
    from_web_contents::<LastMuteMetadata, W>(contents)
        .unwrap_or_else(|| panic!("the metadata was just created"))
}

/// `GetTabAudioMutedReason`: the reason of the last mute change of `contents`.
pub fn get_tab_audio_muted_reason<W: WebContents + ?Sized>(contents: &Rc<W>) -> TabMutedReason {
    let metadata = ensure_metadata(contents);
    let reason = *metadata.reason.borrow();
    reason
}

/// `SetTabAudioMuted`. Returns true.
///
/// # Panics
///
/// Panics if `reason` is `None`, or if `reason` is `Extension` and
/// `extension_id` is empty. The C++ `CHECK`s both.
pub fn set_tab_audio_muted<W: WebContents + ?Sized>(
    contents: &Rc<W>,
    mute: bool,
    reason: TabMutedReason,
    extension_id: &str,
) -> bool {
    assert!(
        reason != TabMutedReason::None,
        "SetTabAudioMuted needs a reason"
    );
    // Set the metadata before muting the contents. Observers of the mute state
    // then read the new value.
    let metadata = ensure_metadata(contents);
    *metadata.reason.borrow_mut() = reason;
    if reason == TabMutedReason::Extension {
        assert!(
            !extension_id.is_empty(),
            "an extension mute needs an extension id"
        );
        *metadata.extension_id.borrow_mut() = extension_id.to_string();
    } else {
        metadata.extension_id.borrow_mut().clear();
    }
    contents.set_audio_muted(mute);
    true
}
