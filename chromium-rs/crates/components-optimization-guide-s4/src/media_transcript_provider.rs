// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/optimization_guide/content/browser/media_transcript_provider.h`
//! and `.cc`.
//!
//! `content::RenderFrameHost` is not in the crates, so it is the empty trait
//! [`RenderFrameHost`]. The provider is stored in the `WebContents` user data
//! through [`WebContentsUserDataHost`], as the C++ does with `SupportsUserData`.
//! The value stored is an `Rc` to the trait object, so that it can be read back
//! through `dyn Any`.

use chromium_proto::components::optimization_guide::proto::features::common_quality_data::MediaTranscript;
use content_public_s3::web_contents_user_data::WebContentsUserDataHost;
use std::any::{Any, TypeId};
use std::rc::Rc;

/// `content::RenderFrameHost`, which is not ported. The methods of the provider
/// take it by reference.
pub trait RenderFrameHost {}

/// `optimization_guide::MediaTranscriptProvider`.
pub trait MediaTranscriptProvider {
    /// `GetTranscriptsForFrame`.
    fn get_transcripts_for_frame(&mut self, rfh: &dyn RenderFrameHost) -> Vec<MediaTranscript>;

    /// `HasTranscriptsForFrame`.
    fn has_transcripts_for_frame(&self, rfh: &dyn RenderFrameHost) -> bool;

    /// `OnTranscriptionBeginForFrame`.
    fn on_transcription_begin_for_frame(&mut self, rfh: &dyn RenderFrameHost);
}

/// The key of the user data. The C++ uses the address of a local constant.
struct MediaTranscriptProviderKey;

/// `MediaTranscriptProvider::UserDataKey`.
fn user_data_key() -> TypeId {
    TypeId::of::<MediaTranscriptProviderKey>()
}

/// `MediaTranscriptProvider::GetFor`. Returns `None` for no `WebContents`, and
/// for a `WebContents` with no provider (or with a cleared one).
pub fn get_for<W: WebContentsUserDataHost + ?Sized>(
    web_contents: Option<&W>,
) -> Option<Rc<dyn MediaTranscriptProvider>> {
    let web_contents = web_contents?;
    let data = web_contents.get_user_data(user_data_key())?;
    let slot = data
        .downcast::<Option<Rc<dyn MediaTranscriptProvider>>>()
        .ok()?;
    (*slot).clone()
}

/// `MediaTranscriptProvider::SetFor`. `None` clears the provider, as the C++
/// `nullptr` does. The C++ `CHECK(web_contents)` cannot fail with a reference,
/// so it is not needed.
pub fn set_for<W: WebContentsUserDataHost + ?Sized>(
    web_contents: &W,
    provider: Option<Box<dyn MediaTranscriptProvider>>,
) {
    let provider: Option<Rc<dyn MediaTranscriptProvider>> = provider.map(Rc::from);
    web_contents.set_user_data(user_data_key(), Rc::new(provider) as Rc<dyn Any>);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::collections::HashMap;

    /// A stand-in for `content::WebContents`: user data stored per key.
    #[derive(Default)]
    struct WebContents {
        user_data: RefCell<HashMap<TypeId, Rc<dyn Any>>>,
    }

    impl WebContentsUserDataHost for WebContents {
        fn set_user_data(&self, key: TypeId, data: Rc<dyn Any>) {
            self.user_data.borrow_mut().insert(key, data);
        }

        fn get_user_data(&self, key: TypeId) -> Option<Rc<dyn Any>> {
            self.user_data.borrow().get(&key).cloned()
        }
    }

    /// `MockMediaTranscriptProvider`. `has` tells the provider apart in tests.
    struct MockProvider {
        has: bool,
    }

    impl MediaTranscriptProvider for MockProvider {
        fn get_transcripts_for_frame(
            &mut self,
            _rfh: &dyn RenderFrameHost,
        ) -> Vec<MediaTranscript> {
            Vec::new()
        }

        fn has_transcripts_for_frame(&self, _rfh: &dyn RenderFrameHost) -> bool {
            self.has
        }

        fn on_transcription_begin_for_frame(&mut self, _rfh: &dyn RenderFrameHost) {}
    }

    struct Frame;

    impl RenderFrameHost for Frame {}

    fn has_provider(contents: &WebContents) -> Option<bool> {
        get_for(Some(contents)).map(|provider| provider.has_transcripts_for_frame(&Frame))
    }

    #[test]
    fn get_for_null_web_contents() {
        assert!(get_for::<WebContents>(None).is_none());
    }

    #[test]
    fn get_for_no_provider_set() {
        let contents = WebContents::default();
        assert!(get_for(Some(&contents)).is_none());
    }

    #[test]
    fn set_and_get() {
        let contents = WebContents::default();
        set_for(&contents, Some(Box::new(MockProvider { has: true })));
        assert_eq!(has_provider(&contents), Some(true));
    }

    #[test]
    fn set_and_clear() {
        let contents = WebContents::default();
        set_for(&contents, Some(Box::new(MockProvider { has: true })));
        assert!(get_for(Some(&contents)).is_some());
        set_for::<WebContents>(&contents, None);
        assert!(get_for(Some(&contents)).is_none());
    }

    #[test]
    fn multiple_web_contents() {
        let contents1 = WebContents::default();
        let contents2 = WebContents::default();
        set_for(&contents1, Some(Box::new(MockProvider { has: true })));
        set_for(&contents2, Some(Box::new(MockProvider { has: false })));
        assert_eq!(has_provider(&contents1), Some(true));
        assert_eq!(has_provider(&contents2), Some(false));
    }
}
