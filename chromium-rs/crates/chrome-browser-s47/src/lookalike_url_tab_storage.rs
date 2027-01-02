// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/lookalikes/lookalike_url_tab_storage.h` and `.cc`.
//!
//! The C++ class is `base::SupportsUserData::Data` of a `WebContents`. Here it
//! is stored through `content_public_s3::web_contents_user_data`, and the
//! parameters sit in a `RefCell`, because the stored value is shared.

use std::cell::RefCell;
use std::rc::Rc;

use content_public_s2::referrer::Referrer;
use content_public_s3::web_contents_user_data::{
    get_or_create_for_web_contents, WebContentsUserDataHost,
};
use url_s2::gurl::GURL;

/// Parameters of the lookalike interstitial that is shown in a tab.
/// `LookalikeUrlTabStorage::InterstitialParams`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct InterstitialParams {
    /// We store a limited amount of information here. This might not be
    /// sufficient to construct the original navigation in some edge cases (e.g.
    /// POST'd to the lookalike URL, which then redirected). However, the
    /// original navigation will be blocked with an interstitial, so this is an
    /// acceptable compromise.
    pub url: GURL,
    /// The redirects of the original navigation.
    pub redirect_chain: Vec<GURL>,
    /// The referrer of the original navigation.
    pub referrer: Referrer,
}

/// A short-lived, per-tab storage for lookalike interstitials, containing
/// extra URL parameters for handling interstitial reloads.
/// `LookalikeUrlTabStorage`.
#[derive(Debug, Default)]
pub struct LookalikeUrlTabStorage {
    /// Parameters associated with the currently displayed interstitial. These
    /// are cleared immediately on next navigation.
    interstitial_params: RefCell<InterstitialParams>,
}

impl LookalikeUrlTabStorage {
    /// `LookalikeUrlTabStorage::LookalikeUrlTabStorage()`.
    pub fn new() -> Self {
        Self::default()
    }

    /// `LookalikeUrlTabStorage::GetOrCreate(WebContents*)`: the storage of the
    /// contents, created when the contents have none yet.
    pub fn get_or_create<W: WebContentsUserDataHost + ?Sized>(
        web_contents: &Rc<W>,
    ) -> Option<Rc<Self>> {
        get_or_create_for_web_contents::<Self, W>(web_contents, |_| Self::new())
    }

    /// Stores parameters associated with a lookalike interstitial. Must be
    /// called when a lookalike interstitial is shown.
    /// `OnLookalikeInterstitialShown`.
    pub fn on_lookalike_interstitial_shown(
        &self,
        url: &GURL,
        referrer: &Referrer,
        redirect_chain: &[GURL],
    ) {
        let mut params = self.interstitial_params.borrow_mut();
        params.url = url.clone();
        params.referrer = referrer.clone();
        params.redirect_chain = redirect_chain.to_vec();
    }

    /// Clears stored parameters associated with a lookalike interstitial.
    /// `ClearInterstitialParams`.
    pub fn clear_interstitial_params(&self) {
        let mut params = self.interstitial_params.borrow_mut();
        params.url = GURL::default();
        params.referrer = Referrer::default();
        params.redirect_chain.clear();
    }

    /// Returns currently stored parameters associated with a lookalike
    /// interstitial. `GetInterstitialParams`.
    pub fn get_interstitial_params(&self) -> InterstitialParams {
        self.interstitial_params.borrow().clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use content_public_s3::web_contents_user_data::from_web_contents;
    use std::any::{Any, TypeId};
    use std::cell::RefCell;
    use std::collections::HashMap;

    /// A `WebContents` stand-in that keeps user data by key.
    #[derive(Default)]
    struct FakeWebContents {
        data: RefCell<HashMap<TypeId, Rc<dyn Any>>>,
    }

    impl WebContentsUserDataHost for FakeWebContents {
        fn set_user_data(&self, key: TypeId, data: Rc<dyn Any>) {
            let mut map = self.data.borrow_mut();
            map.insert(key, data);
        }

        fn get_user_data(&self, key: TypeId) -> Option<Rc<dyn Any>> {
            self.data.borrow().get(&key).cloned()
        }
    }

    fn url(spec: &str) -> GURL {
        url_parse_s1::gurl(spec)
    }

    #[test]
    fn get_or_create_returns_the_same_storage() {
        let contents = Rc::new(FakeWebContents::default());
        let first = LookalikeUrlTabStorage::get_or_create(&contents).expect("storage");
        let second = LookalikeUrlTabStorage::get_or_create(&contents).expect("storage");
        assert!(Rc::ptr_eq(&first, &second));
        let stored = from_web_contents::<LookalikeUrlTabStorage, _>(contents.as_ref());
        assert!(stored.is_some_and(|stored| Rc::ptr_eq(&stored, &first)));
    }

    #[test]
    fn storage_is_empty_before_an_interstitial() {
        let storage = LookalikeUrlTabStorage::new();
        assert_eq!(
            storage.get_interstitial_params(),
            InterstitialParams::default()
        );
    }

    #[test]
    fn shown_interstitial_params_are_returned() {
        let storage = LookalikeUrlTabStorage::new();
        let lookalike = url("https://examp1e.com/");
        let chain = vec![
            url("https://redirect.example/"),
            url("https://examp1e.com/"),
        ];
        let referrer = Referrer {
            url: url("https://referrer.example/"),
            ..Referrer::default()
        };
        storage.on_lookalike_interstitial_shown(&lookalike, &referrer, &chain);
        let params = storage.get_interstitial_params();
        assert_eq!(params.url, lookalike);
        assert_eq!(params.redirect_chain, chain);
        assert_eq!(params.referrer, referrer);
    }

    #[test]
    fn a_new_interstitial_replaces_the_old_one() {
        let storage = LookalikeUrlTabStorage::new();
        storage.on_lookalike_interstitial_shown(
            &url("https://a.example/"),
            &Referrer::default(),
            &[],
        );
        storage.on_lookalike_interstitial_shown(
            &url("https://b.example/"),
            &Referrer::default(),
            &[],
        );
        assert_eq!(
            storage.get_interstitial_params().url,
            url("https://b.example/")
        );
    }

    #[test]
    fn clear_resets_every_field() {
        let storage = LookalikeUrlTabStorage::new();
        let referrer = Referrer {
            url: url("https://referrer.example/"),
            ..Referrer::default()
        };
        storage.on_lookalike_interstitial_shown(
            &url("https://examp1e.com/"),
            &referrer,
            &[url("https://redirect.example/")],
        );
        storage.clear_interstitial_params();
        assert_eq!(
            storage.get_interstitial_params(),
            InterstitialParams::default()
        );
    }
}
