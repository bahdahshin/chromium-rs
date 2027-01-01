// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/translate/core/browser/translate_driver.{h,cc}`.
//!
//! `translate::LanguageDetectionDetails` is not in any crate. It is the type
//! parameter `D` of the observer, so the caller supplies it.

use std::rc::Rc;

use chromium_base::observers::ObserverList;
use services_metrics_s1::ukm_source_id::SourceId;
use url_s2::gurl::GURL;

/// `translate::TranslateDriver::LanguageDetectionObserver`.
pub trait LanguageDetectionObserver<D: ?Sized> {
    /// Called when the observed driver is being destroyed, so that observers
    /// can reset their pointers to it. The driver is not passed in Rust: the
    /// destructor of [`TranslateDriverBase`] runs with no trait object of it.
    fn on_translate_driver_destroyed(&self) {}

    /// Called when the page language has been detected.
    fn on_language_determined(&self, _details: &D) {}
}

/// The state that `translate::TranslateDriver` has in C++: the observer list,
/// and the destructor that tells the observers that the driver is gone.
///
/// A driver is a type that holds a `TranslateDriverBase<D>` and implements
/// [`TranslateDriver`].
pub struct TranslateDriverBase<D: ?Sized + 'static> {
    language_detection_observers: ObserverList<dyn LanguageDetectionObserver<D>>,
}

impl<D: ?Sized + 'static> Default for TranslateDriverBase<D> {
    fn default() -> Self {
        Self {
            language_detection_observers: ObserverList::default(),
        }
    }
}

impl<D: ?Sized + 'static> TranslateDriverBase<D> {
    /// The observers, as `language_detection_observers()` of the C++ class.
    pub fn language_detection_observers(&self) -> &ObserverList<dyn LanguageDetectionObserver<D>> {
        &self.language_detection_observers
    }
}

impl<D: ?Sized + 'static> Drop for TranslateDriverBase<D> {
    /// Tells every observer that the driver is destroyed. The C++ destructor
    /// passes `this`, which the Rust version cannot pass (see the trait).
    fn drop(&mut self) {
        self.language_detection_observers
            .notify(|observer| observer.on_translate_driver_destroyed());
    }
}

/// `translate::TranslateDriver`: the interface between Translate's core code
/// and the driver, which the browser implements.
pub trait TranslateDriver<D: ?Sized + 'static> {
    /// The state that the driver keeps.
    fn base(&self) -> &TranslateDriverBase<D>;

    /// Adds an observer. Adding one again has no effect.
    fn add_language_detection_observer(&self, observer: &Rc<dyn LanguageDetectionObserver<D>>) {
        self.base().language_detection_observers.add(observer);
    }

    /// Removes an observer.
    fn remove_language_detection_observer(&self, observer: &Rc<dyn LanguageDetectionObserver<D>>) {
        self.base().language_detection_observers.remove(observer);
    }

    /// Whether the current page was navigated to through a link.
    fn is_link_navigation(&mut self) -> bool;

    /// Called when Translate is enabled or disabled.
    fn on_translate_enabled_changed(&mut self);

    /// Called when the "translated" state of the page changed.
    fn on_is_page_translated_changed(&mut self);

    /// Called when a translation starts. A driver can prepare here.
    fn prepare_to_translate_page(
        &mut self,
        _page_seq_no: i32,
        _original_source_lang: &str,
        _target_lang: &str,
        _triggered_from_menu: bool,
    ) {
    }

    /// Translates the page contents from `source_lang` to `target_lang`.
    fn translate_page(
        &mut self,
        page_seq_no: i32,
        translate_script: &str,
        source_lang: &str,
        target_lang: &str,
    );

    /// Reverts the page to its original language.
    fn revert_translation(&mut self, page_seq_no: i32);

    /// Whether the user is in incognito mode.
    fn is_incognito(&self) -> bool;

    /// The MIME type of the current page.
    fn get_contents_mime_type(&mut self) -> &str;

    /// The last committed URL, or an empty `GURL` when there is none.
    fn get_last_committed_url(&self) -> &GURL;

    /// The visible URL, or an empty `GURL` when there is none.
    fn get_visible_url(&mut self) -> &GURL;

    /// The UKM source id of the associated WebContents.
    fn get_ukm_source_id(&mut self) -> SourceId;

    /// Whether the driver has access to the current page.
    fn has_current_page(&self) -> bool;
}
