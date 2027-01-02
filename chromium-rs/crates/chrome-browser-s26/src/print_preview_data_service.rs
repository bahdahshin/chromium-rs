// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/printing/print_preview_data_service.{h,cc}`.
//!
//! `base::RefCountedMemory` is an immutable, shared byte buffer: `Rc<[u8]>`
//! here. The `base::Singleton` is a per-thread instance.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use chromeos_ash_s12::printing_utils::looks_like_pdf;
use chromium_base::token::UnguessableToken;
use printing_s1::print_job_constants::{COMPLETE_PREVIEW_DOCUMENT_INDEX, FIRST_PAGE_INDEX};

/// `base::RefCountedMemory`: shared, immutable bytes.
pub type RefCountedMemory = Rc<[u8]>;

/// `PrintPreviewDataStore`: the preview data of one PrintPreviewUI, by page index.
#[derive(Debug, Default)]
struct PrintPreviewDataStore {
    /// Key: page index, zero-based, or `COMPLETE_PREVIEW_DOCUMENT_INDEX`.
    page_data_map: BTreeMap<i32, RefCountedMemory>,
}

impl PrintPreviewDataStore {
    /// `IsValidData`: the data looks like a PDF.
    fn is_valid_data(data: &[u8]) -> bool {
        looks_like_pdf(data)
    }

    /// `IsInvalidIndex`.
    fn is_invalid_index(index: i32) -> bool {
        index != COMPLETE_PREVIEW_DOCUMENT_INDEX && index < FIRST_PAGE_INDEX
    }

    /// `GetPreviewDataForIndex`: the page data, or `None` if it is not there.
    fn get_preview_data_for_index(&self, index: i32) -> Option<RefCountedMemory> {
        if Self::is_invalid_index(index) {
            return None;
        }
        self.page_data_map.get(&index).cloned()
    }

    /// `SetPreviewDataForIndex`. A valid index with no data is a CHECK failure.
    ///
    /// # Panics
    ///
    /// Panics if `index` is valid and `data` is `None`, as the CHECK does.
    /// In debug builds, also panics if the data does not look like a PDF.
    fn set_preview_data_for_index(&mut self, index: i32, data: Option<RefCountedMemory>) {
        if Self::is_invalid_index(index) {
            return;
        }
        let Some(data) = data else {
            panic!("CHECK failed: data");
        };
        if cfg!(debug_assertions) {
            assert!(Self::is_valid_data(&data), "CHECK failed: IsValidData");
        }
        self.page_data_map.insert(index, data);
    }
}

/// `PrintPreviewDataService`: the preview data of every PrintPreviewUI, by
/// the UI's unguessable id.
#[derive(Debug, Default)]
pub struct PrintPreviewDataService {
    /// 1:1 relationship between PrintPreviewUI and data store object.
    data_store_map: RefCell<BTreeMap<UnguessableToken, PrintPreviewDataStore>>,
}

thread_local! {
    static INSTANCE: Rc<PrintPreviewDataService> = Rc::new(PrintPreviewDataService::default());
}

impl PrintPreviewDataService {
    /// `GetInstance()`: the instance of the current thread.
    pub fn get_instance() -> Rc<PrintPreviewDataService> {
        INSTANCE.with(Rc::clone)
    }

    /// `GetDataEntry`: the data of the page `index`, or `None` if the requested
    /// page is not yet available.
    pub fn get_data_entry(
        &self,
        preview_ui_id: &UnguessableToken,
        index: i32,
    ) -> Option<RefCountedMemory> {
        let map = self.data_store_map.borrow();
        map.get(preview_ui_id)
            .and_then(|store| store.get_preview_data_for_index(index))
    }

    /// `SetDataEntry`: sets or updates the data of the page `index`.
    /// A store is made for `preview_ui_id` if there is none.
    ///
    /// # Panics
    ///
    /// See [`PrintPreviewDataStore::set_preview_data_for_index`].
    pub fn set_data_entry(
        &self,
        preview_ui_id: &UnguessableToken,
        index: i32,
        data_bytes: Option<RefCountedMemory>,
    ) {
        let mut map = self.data_store_map.borrow_mut();
        let store = map.entry(*preview_ui_id).or_default();
        store.set_preview_data_for_index(index, data_bytes);
    }

    /// `RemoveEntry`: removes the store of the PrintPreviewUI.
    pub fn remove_entry(&self, preview_ui_id: &UnguessableToken) {
        self.data_store_map.borrow_mut().remove(preview_ui_id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pdf_bytes() -> RefCountedMemory {
        // The header and enough bytes for `looks_like_pdf`.
        let mut data = b"%PDF-1.7\n".to_vec();
        data.resize(64, b' ');
        Rc::from(data)
    }

    #[test]
    fn get_set_remove_round_trip() {
        let service = PrintPreviewDataService::default();
        let id = UnguessableToken::deserialize(1, 2).expect("not zero");
        assert!(service.get_data_entry(&id, 0).is_none());
        service.set_data_entry(&id, 0, Some(pdf_bytes()));
        assert_eq!(
            service.get_data_entry(&id, 0).as_deref(),
            Some(&pdf_bytes()[..])
        );
        assert!(service.get_data_entry(&id, 1).is_none());
        service.remove_entry(&id);
        assert!(service.get_data_entry(&id, 0).is_none());
    }

    #[test]
    fn invalid_index_is_ignored_on_set_and_get() {
        let service = PrintPreviewDataService::default();
        let id = UnguessableToken::deserialize(1, 2).expect("not zero");
        // `None` data is not checked when the index is invalid.
        service.set_data_entry(&id, FIRST_PAGE_INDEX - 2, None);
        assert!(service.get_data_entry(&id, FIRST_PAGE_INDEX - 2).is_none());
        service.set_data_entry(&id, COMPLETE_PREVIEW_DOCUMENT_INDEX, Some(pdf_bytes()));
        assert!(service
            .get_data_entry(&id, COMPLETE_PREVIEW_DOCUMENT_INDEX)
            .is_some());
    }

    #[test]
    #[should_panic(expected = "CHECK failed: data")]
    fn null_data_for_valid_index_fails_the_check() {
        let service = PrintPreviewDataService::default();
        let id = UnguessableToken::deserialize(1, 2).expect("not zero");
        service.set_data_entry(&id, 0, None);
    }
}
