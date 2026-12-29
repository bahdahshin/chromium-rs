// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/phonehub/camera_roll_manager.h` and `.cc`: manages
//! the camera roll items that the connected Android device sends.

use std::cell::{Cell, Ref, RefCell};
use std::rc::Rc;

use chromeos_ash_s7::camera_roll_item::CameraRollItem;
use chromium_base::observers::ObserverList;
use chromium_proto::chromeos::ash::components::phonehub::proto::phonehub_api::CameraRollItemMetadata;

/// `CameraRollManager::Observer`. The default methods do nothing, as in C++.
pub trait Observer {
    /// The camera view needs to be refreshed, the access state of the feature
    /// changed, or the current items changed.
    fn on_camera_roll_view_ui_state_updated(&self) {}

    /// There was an error in the download process.
    fn on_camera_roll_download_error(
        &self,
        _error_type: DownloadErrorType,
        _metadata: &CameraRollItemMetadata,
    ) {
    }
}

/// `CameraRollManager::Observer::DownloadErrorType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DownloadErrorType {
    GenericError,
    InsufficientStorage,
    NetworkConnection,
}

/// `CameraRollManager::CameraRollUiState`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CameraRollUiState {
    /// The feature is not supported, or is enabled but has not received any items.
    #[default]
    ShouldHide,
    /// The feature is enabled on the phone, but storage access permission was
    /// rejected on the Android device. The UI is hidden, and the settings toggle is
    /// shown grayed out.
    NoStoragePermission,
    /// There are items that can be displayed.
    ItemsVisible,
}

/// The state that every camera roll manager has: the C++ members of the base class.
#[derive(Default)]
pub struct CameraRollManagerBase {
    current_items: RefCell<Vec<CameraRollItem>>,
    ui_state: Cell<CameraRollUiState>,
    observer_list: ObserverList<dyn Observer>,
}

/// `phonehub::CameraRollManager`. The implementation keeps its state in
/// [`CameraRollManagerBase`], returned by [`Self::base`].
pub trait CameraRollManager {
    fn base(&self) -> &CameraRollManagerBase;

    /// Downloads a full-quality photo or video from the connected Android device, to
    /// the Downloads folder.
    fn download_item(&self, item_metadata: &CameraRollItemMetadata);

    /// Recomputes `ui_state` after the items changed.
    fn compute_and_update_ui_state(&self);

    /// `AddObserver`.
    fn add_observer(&self, observer: &Rc<dyn Observer>) {
        self.base().observer_list.add(observer);
    }

    /// `RemoveObserver`.
    fn remove_observer(&self, observer: &Rc<dyn Observer>) {
        self.base().observer_list.remove(observer);
    }

    /// `ui_state()`.
    fn ui_state(&self) -> CameraRollUiState {
        self.base().ui_state.get()
    }

    /// Sets the UI state. C++ implementations write the protected `ui_state_`.
    fn set_ui_state(&self, ui_state: CameraRollUiState) {
        self.base().ui_state.set(ui_state);
    }

    /// `current_items()`: the camera roll items, in the order they are displayed.
    fn current_items(&self) -> Ref<'_, Vec<CameraRollItem>> {
        self.base().current_items.borrow()
    }

    /// `SetCurrentItems`.
    fn set_current_items(&self, items: &[CameraRollItem]) {
        *self.base().current_items.borrow_mut() = items.to_vec();
        self.compute_and_update_ui_state();
    }

    /// `ClearCurrentItems`.
    fn clear_current_items(&self) {
        self.base().current_items.borrow_mut().clear();
        self.compute_and_update_ui_state();
    }

    /// `NotifyCameraRollViewUiStateUpdated`.
    fn notify_camera_roll_view_ui_state_updated(&self) {
        self.base()
            .observer_list
            .notify(|observer| observer.on_camera_roll_view_ui_state_updated());
    }

    /// `NotifyCameraRollDownloadError`.
    fn notify_camera_roll_download_error(
        &self,
        error_type: DownloadErrorType,
        metadata: &CameraRollItemMetadata,
    ) {
        self.base().observer_list.notify(|observer| {
            observer.on_camera_roll_download_error(error_type, metadata);
        });
    }
}
