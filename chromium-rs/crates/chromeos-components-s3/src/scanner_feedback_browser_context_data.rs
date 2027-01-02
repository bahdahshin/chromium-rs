// Copyright 2023 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ash/webui/scanner_feedback_ui/scanner_feedback_browser_context_data.h`
//! and `.cc`.
//!
//! The functions store a `ScannerFeedbackInfo` by an ID in a browser context, so
//! that a WebUI's page handler and its request filters can both reach it. The
//! C++ keeps the map as user data of the browser context. Here a browser context
//! gives its user data through [`SupportsUserData`], which is the part of
//! `base::SupportsUserData` that this file calls. `base::SupportsUserData` is not
//! in `chromium-base`.
//!
//! The C++ `base::ScopedClosureRunner` is the [`ScannerFeedbackInfoGuard`] here.
//! Its `Weak` stands for `base::WeakPtr<content::BrowserContext>`.

use std::any::{Any, TypeId};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::{Rc, Weak};

use ash_public_s5::scanner_feedback_info::ScannerFeedbackInfo;
use chromium_base::token::UnguessableToken;

/// The part of `base::SupportsUserData` that this file uses.
pub trait SupportsUserData {
    /// `GetUserData`: the data stored under `key`, if any.
    fn get_user_data(&self, key: TypeId) -> Option<Rc<dyn Any>>;

    /// `SetUserData`: stores `data` under `key`, replacing any data there.
    fn set_user_data(&self, key: TypeId, data: Rc<dyn Any>);
}

/// `BrowserContextData`: the feedback info of a browser context, keyed by ID.
/// The C++ keeps a `std::map`, so the entries are ordered by ID.
#[derive(Default)]
struct BrowserContextData {
    feedback_info_map: BTreeMap<UnguessableToken, ScannerFeedbackInfo>,
}

/// `BrowserContextData::GetForBrowserContext`: the data of the browser context,
/// if it has any.
fn get_for_browser_context<B: SupportsUserData>(
    browser_context: &B,
) -> Option<Rc<RefCell<BrowserContextData>>> {
    let data = browser_context.get_user_data(TypeId::of::<BrowserContextData>())?;
    data.downcast::<RefCell<BrowserContextData>>().ok()
}

/// `BrowserContextData::CreateOrGetForBrowserContext`: the data of the browser
/// context, created when it does not have any yet.
fn create_or_get_for_browser_context<B: SupportsUserData>(
    browser_context: &B,
) -> Rc<RefCell<BrowserContextData>> {
    if let Some(current) = get_for_browser_context(browser_context) {
        return current;
    }
    let new_data = Rc::new(RefCell::new(BrowserContextData::default()));
    browser_context.set_user_data(
        TypeId::of::<BrowserContextData>(),
        Rc::clone(&new_data) as Rc<dyn Any>,
    );
    new_data
}

/// Runs the removal of the entry when it is dropped, as the
/// `base::ScopedClosureRunner` of the C++ does. Nothing is removed when the
/// browser context is gone, or when its user data was cleared.
pub struct ScannerFeedbackInfoGuard<B: SupportsUserData + 'static> {
    browser_context: Weak<B>,
    id: UnguessableToken,
}

impl<B: SupportsUserData + 'static> Drop for ScannerFeedbackInfoGuard<B> {
    fn drop(&mut self) {
        // The browser context is already gone: nothing to clean up.
        let Some(browser_context) = self.browser_context.upgrade() else {
            return;
        };
        // The browser context's user data was cleared.
        let Some(data) = get_for_browser_context(browser_context.as_ref()) else {
            return;
        };
        data.borrow_mut().feedback_info_map.remove(&self.id);
    }
}

/// `SetScannerFeedbackInfoForBrowserContext`: stores `feedback_info` under `id`
/// in `browser_context`. The returned guard removes it when it is dropped.
///
/// As `std::map::insert` does, an entry that already exists under `id` is kept,
/// and `feedback_info` is dropped.
pub fn set_scanner_feedback_info_for_browser_context<B: SupportsUserData + 'static>(
    browser_context: &Rc<B>,
    id: UnguessableToken,
    feedback_info: ScannerFeedbackInfo,
) -> ScannerFeedbackInfoGuard<B> {
    let data = create_or_get_for_browser_context(browser_context.as_ref());
    data.borrow_mut()
        .feedback_info_map
        .entry(id)
        .or_insert(feedback_info);
    ScannerFeedbackInfoGuard {
        browser_context: Rc::downgrade(browser_context),
        id,
    }
}

/// `GetScannerFeedbackInfoForBrowserContext`: calls `use_info` with the info
/// stored under `id`, and returns what it returns. Returns `None` when there is
/// no info under `id`.
///
/// The C++ returns a pointer into the map. The reference is only valid inside
/// the closure here, because the map sits behind a `RefCell`.
pub fn with_scanner_feedback_info_for_browser_context<B: SupportsUserData, R>(
    browser_context: &B,
    id: UnguessableToken,
    use_info: impl FnOnce(&mut ScannerFeedbackInfo) -> R,
) -> Option<R> {
    let data = get_for_browser_context(browser_context)?;
    let mut data = data.borrow_mut();
    let info = data.feedback_info_map.get_mut(&id)?;
    Some(use_info(info))
}

/// `TakeScannerFeedbackInfoForBrowserContext`: removes the info under `id` and
/// returns it. Returns `None` when there is no info under `id`.
pub fn take_scanner_feedback_info_for_browser_context<B: SupportsUserData>(
    browser_context: &B,
    id: UnguessableToken,
) -> Option<ScannerFeedbackInfo> {
    let data = get_for_browser_context(browser_context)?;
    let removed = data.borrow_mut().feedback_info_map.remove(&id);
    removed
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A browser context with user data, and a flag that tells whether it is
    /// still alive for the guard.
    #[derive(Default)]
    struct FakeBrowserContext {
        user_data: RefCell<BTreeMap<TypeId, Rc<dyn Any>>>,
    }

    impl SupportsUserData for FakeBrowserContext {
        fn get_user_data(&self, key: TypeId) -> Option<Rc<dyn Any>> {
            self.user_data.borrow().get(&key).cloned()
        }
        fn set_user_data(&self, key: TypeId, data: Rc<dyn Any>) {
            self.user_data.borrow_mut().insert(key, data);
        }
    }

    fn info(text: &str) -> ScannerFeedbackInfo {
        ScannerFeedbackInfo {
            action_details: text.to_owned(),
            screenshot: None,
        }
    }

    fn token(low: u64) -> UnguessableToken {
        UnguessableToken::deserialize(1, low).expect("non-zero")
    }

    #[test]
    fn set_then_get_then_take() {
        let context = Rc::new(FakeBrowserContext::default());
        let _guard = set_scanner_feedback_info_for_browser_context(&context, token(1), info("a"));
        let seen = with_scanner_feedback_info_for_browser_context(&*context, token(1), |i| {
            i.action_details.clone()
        });
        assert_eq!(seen.as_deref(), Some("a"));
        let taken = take_scanner_feedback_info_for_browser_context(&*context, token(1));
        assert_eq!(taken.map(|i| i.action_details), Some("a".to_owned()));
        assert!(
            with_scanner_feedback_info_for_browser_context(&*context, token(1), |_| ()).is_none()
        );
    }

    #[test]
    fn missing_id_and_missing_data_give_none() {
        let context = FakeBrowserContext::default();
        assert!(
            with_scanner_feedback_info_for_browser_context(&context, token(1), |_| ()).is_none()
        );
        assert!(take_scanner_feedback_info_for_browser_context(&context, token(1)).is_none());
    }

    #[test]
    fn existing_entry_is_kept_on_a_second_set() {
        let context = Rc::new(FakeBrowserContext::default());
        let _first =
            set_scanner_feedback_info_for_browser_context(&context, token(1), info("first"));
        let _second =
            set_scanner_feedback_info_for_browser_context(&context, token(1), info("second"));
        let taken = take_scanner_feedback_info_for_browser_context(&*context, token(1));
        assert_eq!(taken.map(|i| i.action_details), Some("first".to_owned()));
    }

    #[test]
    fn dropping_the_guard_removes_the_entry() {
        let context = Rc::new(FakeBrowserContext::default());
        {
            let _guard =
                set_scanner_feedback_info_for_browser_context(&context, token(2), info("b"));
        }
        assert!(take_scanner_feedback_info_for_browser_context(&*context, token(2)).is_none());
    }

    #[test]
    fn dropping_the_guard_after_the_context_is_gone_does_nothing() {
        let context = Rc::new(FakeBrowserContext::default());
        let guard = set_scanner_feedback_info_for_browser_context(&context, token(3), info("c"));
        drop(context);
        drop(guard);
    }

    #[test]
    fn a_closure_can_change_the_stored_info() {
        let context = Rc::new(FakeBrowserContext::default());
        let _guard = set_scanner_feedback_info_for_browser_context(&context, token(4), info("d"));
        with_scanner_feedback_info_for_browser_context(&*context, token(4), |i| {
            i.action_details.push('!');
        });
        let taken = take_scanner_feedback_info_for_browser_context(&*context, token(4));
        assert_eq!(taken.map(|i| i.action_details), Some("d!".to_owned()));
    }
}
