// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ui/webui/top_chrome/preload_context.{h,cc}`.
//!
//! `BrowserWindowInterface` and `Profile` are type parameters: they are not
//! ported by any crate that this one can use. The context borrows the browser
//! or the profile, as the C++ holds a pointer that it does not own.

/// `PreloadContext`: either a browser window or a profile that a WebUI page
/// is preloaded for.
///
/// The context should not outlive the profile or browser window it wraps.
#[derive(Debug)]
pub struct PreloadContext<'a, B: ?Sized, P: ?Sized> {
    store: Store<'a, B, P>,
}

/// `std::variant<BrowserWindowInterface*, Profile*>`.
#[derive(Debug)]
enum Store<'a, B: ?Sized, P: ?Sized> {
    Browser(&'a mut B),
    Profile(&'a mut P),
}

impl<'a, B: ?Sized, P: ?Sized> PreloadContext<'a, B, P> {
    /// `PreloadContext::From(BrowserWindowInterface* browser)`.
    pub fn from_browser(browser: &'a mut B) -> Self {
        Self {
            store: Store::Browser(browser),
        }
    }

    /// `PreloadContext::From(Profile* profile)`.
    pub fn from_profile(profile: &'a mut P) -> Self {
        Self {
            store: Store::Profile(profile),
        }
    }

    /// `PreloadContext::GetBrowser() const`: the browser, or `None` for a
    /// profile.
    pub fn get_browser(&self) -> Option<&B> {
        match &self.store {
            Store::Browser(browser) => Some(browser),
            Store::Profile(_) => None,
        }
    }

    /// `PreloadContext::GetBrowser()`.
    pub fn get_browser_mut(&mut self) -> Option<&mut B> {
        match &mut self.store {
            Store::Browser(browser) => Some(browser),
            Store::Profile(_) => None,
        }
    }

    /// `PreloadContext::GetProfile() const`: the profile, or `None` for a
    /// browser.
    pub fn get_profile(&self) -> Option<&P> {
        match &self.store {
            Store::Profile(profile) => Some(profile),
            Store::Browser(_) => None,
        }
    }

    /// `PreloadContext::GetProfile()`.
    pub fn get_profile_mut(&mut self) -> Option<&mut P> {
        match &mut self.store {
            Store::Profile(profile) => Some(profile),
            Store::Browser(_) => None,
        }
    }

    /// `PreloadContext::IsBrowser()`.
    pub fn is_browser(&self) -> bool {
        matches!(self.store, Store::Browser(_))
    }

    /// `PreloadContext::IsProfile()`.
    pub fn is_profile(&self) -> bool {
        matches!(self.store, Store::Profile(_))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn browser_context_has_only_a_browser() {
        let mut browser = 7_u32;
        let mut context = PreloadContext::<u32, String>::from_browser(&mut browser);
        assert!(context.is_browser());
        assert!(!context.is_profile());
        assert_eq!(context.get_browser(), Some(&7));
        assert_eq!(context.get_profile(), None);
        assert_eq!(context.get_browser_mut().map(|b| *b), Some(7));
        assert!(context.get_profile_mut().is_none());
    }

    #[test]
    fn profile_context_has_only_a_profile() {
        let mut profile = String::from("profile");
        let mut context = PreloadContext::<u32, String>::from_profile(&mut profile);
        assert!(context.is_profile());
        assert!(!context.is_browser());
        assert_eq!(context.get_profile().map(String::as_str), Some("profile"));
        assert_eq!(context.get_browser(), None);
        assert!(context.get_browser_mut().is_none());
        if let Some(profile) = context.get_profile_mut() {
            profile.push('!');
        }
        assert_eq!(profile, "profile!");
    }
}
