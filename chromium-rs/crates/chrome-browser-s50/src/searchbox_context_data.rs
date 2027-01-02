// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ui/contextual_search/searchbox_context_data.{h,cc}`.
//!
//! The C++ `SEQUENCE_CHECKER` has no counterpart here: the value is a `Rc`,
//! which is not `Send`, so it stays on the thread that created it.

use std::cell::{RefCell, RefMut};
use std::rc::{Rc, Weak};

use chrome_browser_s8::ui::browser_window::public::browser_window_interface::BrowserWindowInterface;
use chromium_mojom::components::omnibox::browser::searchbox::SearchContextAttachment;
use chromium_mojom::mojo::public::mojom::base::unguessable_token::UnguessableToken as MojoUnguessableToken;
use chromium_proto::third_party::omnibox_proto::model_mode::ModelMode;
use chromium_proto::third_party::omnibox_proto::tool_mode::ToolMode;
use components_search_provider_logos_s1::lens_overlay_invocation_source::LensOverlayInvocationSource;
use components_trusted_vault_s1::input_state::{ModelKey, ToolKey};
use ui_base_s3::scoped_unowned_user_data::{ScopedUnownedUserData, UserData};
use ui_base_s3::unowned_user_data_host::UnownedUserDataHost;

/// `omnibox::kUnspecifiedToolKey`.
pub const UNSPECIFIED_TOOL_KEY: ToolKey = ToolMode::TOOL_MODE_UNSPECIFIED.0;

/// `omnibox::kUnspecifiedModelKey`.
pub const UNSPECIFIED_MODEL_KEY: ModelKey = ModelMode::MODEL_MODE_UNSPECIFIED.0;

/// `SearchboxContextData::Context`: the state of the searchbox that is passed on
/// with the next query.
pub struct Context {
    pub text: String,
    pub file_infos: Vec<SearchContextAttachment>,
    pub mode: ToolKey,
    pub model: ModelKey,
    pub invocation_source: Option<LensOverlayInvocationSource>,
}

impl Default for Context {
    /// `Context::Context()`: empty text and attachments, and the unspecified
    /// tool and model keys.
    fn default() -> Self {
        Self {
            text: String::new(),
            file_infos: Vec::new(),
            mode: UNSPECIFIED_TOOL_KEY,
            model: UNSPECIFIED_MODEL_KEY,
            invocation_source: None,
        }
    }
}

/// `SearchboxContextData`: holds the pending searchbox context of a browser
/// window. It is registered in the window's unowned user data host, and is
/// removed from it when it is dropped.
pub struct SearchboxContextData {
    _scoped_unowned_user_data: ScopedUnownedUserData<SearchboxContextData>,
    pending_context: RefCell<Option<Box<Context>>>,
}

ui_base_s3::user_data!(SearchboxContextData);

impl SearchboxContextData {
    /// `SearchboxContextData(UnownedUserDataHost& host)`: registers the new
    /// value in `host`. `host` is the host of the browser window, or a host of
    /// a test.
    pub fn new(host: Rc<UnownedUserDataHost>) -> Rc<Self> {
        Rc::new_cyclic(|weak: &Weak<Self>| Self {
            _scoped_unowned_user_data: ScopedUnownedUserData::new(host, weak.clone()),
            pending_context: RefCell::new(None),
        })
    }

    /// `SearchboxContextData::From(browser)`: the data of `browser`, or none if
    /// it does not have any.
    pub fn from_browser<B: BrowserWindowInterface + ?Sized>(browser: &B) -> Option<Rc<Self>> {
        Self::get(browser.get_unowned_user_data_host())
    }

    /// `SetPendingContext`: takes ownership of `context`, which replaces the
    /// pending context if there is one.
    pub fn set_pending_context(&self, context: Box<Context>) {
        *self.pending_context.borrow_mut() = Some(context);
    }

    /// `TakePendingContext`: transfers the pending context to the caller, and
    /// leaves none behind.
    pub fn take_pending_context(&self) -> Option<Box<Context>> {
        self.pending_context.borrow_mut().take()
    }

    /// `GetOrCreatePendingContext`: the pending context, created empty if there
    /// is none, so that the caller may add to it without taking it.
    pub fn get_or_create_pending_context(&self) -> RefMut<'_, Context> {
        RefMut::map(self.pending_context.borrow_mut(), |pending| {
            &mut **pending.get_or_insert_with(|| Box::new(Context::default()))
        })
    }
}

/// Makes a token with the given halves. The C++ tests use `Create()`, which is
/// random, and check nothing about the value.
pub fn unguessable_token(high: u64, low: u64) -> MojoUnguessableToken {
    MojoUnguessableToken { high, low }
}

#[cfg(test)]
mod tests {
    use chromium_mojom::components::omnibox::browser::searchbox::{
        FileAttachment, SearchContextAttachment, TabAttachment, TabAttachmentSource,
    };
    use chromium_mojom::url::mojom::url::Url;
    use chromium_proto::third_party::omnibox_proto::model_mode::ModelMode;
    use chromium_proto::third_party::omnibox_proto::tool_mode::ToolMode;
    use url_parse_s1::gurl;

    use super::*;

    const HELLO_TEXT: &str = "hello";
    const WORLD_TEXT: &str = "world";
    const TEST_PDF: &str = "test.pdf";
    const APPLICATION_PDF: &str = "application/pdf";
    const IMAGE_URL: &str = "image url";
    const TAB_NAME: &str = "My Tab";
    const TAB_ID: i32 = 123;
    const EXAMPLE_URL: &str = "https://example.com";

    fn new_data() -> (Rc<UnownedUserDataHost>, Rc<SearchboxContextData>) {
        let host = Rc::new(UnownedUserDataHost::new());
        let data = SearchboxContextData::new(Rc::clone(&host));
        (host, data)
    }

    #[test]
    fn take_pending_context_returns_none_when_not_set() {
        let (_host, data) = new_data();
        assert!(data.take_pending_context().is_none());
    }

    #[test]
    fn set_and_take_pending_context() {
        let (_host, data) = new_data();
        let context = Context {
            text: HELLO_TEXT.to_string(),
            ..Context::default()
        };
        data.set_pending_context(Box::new(context));

        let taken_context = data.take_pending_context();
        assert!(taken_context.is_some());
        let taken_context = taken_context.unwrap_or_default();
        assert_eq!(HELLO_TEXT, taken_context.text);
        assert!(data.take_pending_context().is_none());
    }

    #[test]
    fn set_and_take_pending_context_with_tool_mode() {
        let (_host, data) = new_data();
        let context = Context {
            mode: ToolMode::TOOL_MODE_IMAGE_GEN.0,
            ..Context::default()
        };
        data.set_pending_context(Box::new(context));

        let taken_context = data.take_pending_context();
        assert!(taken_context.is_some());
        let taken_context = taken_context.unwrap_or_default();
        assert_eq!(ToolMode::TOOL_MODE_IMAGE_GEN.0, taken_context.mode);
        assert!(data.take_pending_context().is_none());
    }

    #[test]
    fn get_or_create_pending_context_creates_context() {
        let (_host, data) = new_data();
        data.get_or_create_pending_context().model = ModelMode::MODEL_MODE_GEMINI_PRO.0;

        let taken_context = data.take_pending_context();
        assert!(taken_context.is_some());
        let taken_context = taken_context.unwrap_or_default();
        assert_eq!(ModelMode::MODEL_MODE_GEMINI_PRO.0, taken_context.model);
        assert!(data.take_pending_context().is_none());
    }

    #[test]
    fn get_or_create_pending_context_keeps_context() {
        let (_host, data) = new_data();
        let context = Context {
            text: HELLO_TEXT.to_string(),
            ..Context::default()
        };
        data.set_pending_context(Box::new(context));
        data.get_or_create_pending_context().mode = ToolMode::TOOL_MODE_DEEP_SEARCH.0;

        let taken_context = data.take_pending_context();
        assert!(taken_context.is_some());
        let taken_context = taken_context.unwrap_or_default();
        assert_eq!(HELLO_TEXT, taken_context.text);
        assert_eq!(ToolMode::TOOL_MODE_DEEP_SEARCH.0, taken_context.mode);
    }

    #[test]
    fn set_and_take_pending_context_with_file_attachment() {
        let (_host, data) = new_data();
        let context = Context {
            text: WORLD_TEXT.to_string(),
            file_infos: vec![SearchContextAttachment::FileAttachment(FileAttachment {
                uuid: unguessable_token(1, 2),
                name: TEST_PDF.to_string(),
                mime_type: APPLICATION_PDF.to_string(),
                image_data_url: Some(IMAGE_URL.to_string()),
                error_type: None,
                icon_url: None,
            })],
            ..Context::default()
        };
        data.set_pending_context(Box::new(context));

        let taken_context = data.take_pending_context();
        assert!(taken_context.is_some());
        let taken_context = taken_context.unwrap_or_default();
        assert_eq!(WORLD_TEXT, taken_context.text);
        assert_eq!(1, taken_context.file_infos.len());
        let SearchContextAttachment::FileAttachment(file) = &taken_context.file_infos[0] else {
            panic!("expected a file attachment");
        };
        assert_eq!(TEST_PDF, file.name);
        assert_eq!(APPLICATION_PDF, file.mime_type);
        assert_eq!(Some(IMAGE_URL.to_string()), file.image_data_url);
        assert!(data.take_pending_context().is_none());
    }

    #[test]
    fn set_and_take_pending_context_with_tab_attachment() {
        let (_host, data) = new_data();
        let example_spec = String::from_utf8_lossy(gurl(EXAMPLE_URL).spec()).into_owned();
        let context = Context {
            text: WORLD_TEXT.to_string(),
            file_infos: vec![SearchContextAttachment::TabAttachment(TabAttachment {
                tab_id: TAB_ID,
                title: TAB_NAME.to_string(),
                url: Url {
                    url: example_spec.clone(),
                },
                source: TabAttachmentSource::kContextMenu,
                from_single_tab_menu_item: false,
                is_active_tab: false,
            })],
            ..Context::default()
        };
        data.set_pending_context(Box::new(context));

        let taken_context = data.take_pending_context();
        assert!(taken_context.is_some());
        let taken_context = taken_context.unwrap_or_default();
        assert_eq!(WORLD_TEXT, taken_context.text);
        assert_eq!(1, taken_context.file_infos.len());
        let SearchContextAttachment::TabAttachment(tab) = &taken_context.file_infos[0] else {
            panic!("expected a tab attachment");
        };
        assert_eq!(TAB_ID, tab.tab_id);
        assert_eq!(TAB_NAME, tab.title);
        assert_eq!(example_spec, tab.url.url);
        assert!(data.take_pending_context().is_none());
    }
}
