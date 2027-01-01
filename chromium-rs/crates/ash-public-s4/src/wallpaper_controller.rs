// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The interface that Chrome uses to set the wallpaper shown by ash, from
//! `ash/public/cpp/wallpaper/wallpaper_controller.h` and `.cc`.
//!
//! [`WallpaperController`] is a trait: every method of the C++ class is pure
//! virtual. The implementation lives in ash. The C++ singleton `Get()` is
//! [`get_wallpaper_controller`]. An implementation registers itself with
//! [`register_wallpaper_controller`] when it is created, as the C++ constructor
//! does.
//!
//! Two interfaces that this header uses are in other files of the tree that are
//! not in this slice: `WallpaperControllerObserver`
//! (`wallpaper_controller_observer.h`) and `WallpaperDriveFsDelegate`
//! (`wallpaper_drivefs_delegate.h`). Their methods are written here, with the
//! same names and defaults.

use std::any::Any;
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::{Rc, Weak};

use chromium_base::time::{Time, TimeDelta};
use components_user_manager_s1::account_id::AccountId;
use components_user_manager_s1::user_type::UserType;
use ui_gfx_s1::image_skia::ImageSkia;

use crate::google_photos_wallpaper_params::GooglePhotosWallpaperParams;
use crate::online_wallpaper_params::OnlineWallpaperParams;
use crate::wallpaper_controller_client::WallpaperControllerClient;
use crate::wallpaper_info::WallpaperInfo;
use crate::wallpaper_types::WallpaperLayout;

/// `SetWallpaperCallback`: called with whether the wallpaper was set.
pub type SetWallpaperCallback = Box<dyn FnOnce(bool)>;

/// `SetTimeOfDayWallpaperCallback`: called with the unit id of the selected
/// wallpaper, and whether the operation succeeded.
pub type SetTimeOfDayWallpaperCallback = Box<dyn FnOnce(u64, bool)>;

/// `LoadPreviewImageCallback`: called with the encoded preview image.
pub type LoadPreviewImageCallback = Box<dyn FnOnce(Rc<[u8]>)>;

/// `RefreshWallpaperCallback`. The C++ default `base::DoNothing()` is passed
/// explicitly here, as Rust has no default arguments.
pub type RefreshWallpaperCallback = Box<dyn FnOnce(bool)>;

/// `WallpaperControllerObserver`: an object that is told about wallpaper
/// changes. Every method does nothing unless an observer overrides it.
pub trait WallpaperControllerObserver {
    fn on_online_wallpaper_set(&self, _params: &OnlineWallpaperParams) {}
    fn on_wallpaper_changing(&self) {}
    fn on_wallpaper_changed(&self) {}
    fn on_wallpaper_resized(&self) {}
    fn on_wallpaper_colors_changed(&self) {}
    fn on_wallpaper_blur_changed(&self) {}
    fn on_wallpaper_preview_started(&self) {}
    fn on_wallpaper_preview_ended(&self) {}
    fn on_first_wallpaper_shown(&self) {}
    fn on_user_set_wallpaper(&self, _account_id: &AccountId) {}
    fn on_daily_refresh_checkpoint_changed(&self) {}
}

/// `WallpaperDriveFsDelegate`: reads and writes the wallpaper files of Google
/// Drive.
pub trait WallpaperDriveFsDelegate {
    fn get_wallpaper_path(&self, account_id: &AccountId) -> PathBuf;

    fn save_wallpaper(
        &self,
        account_id: &AccountId,
        source: &Path,
        callback: Box<dyn FnOnce(bool)>,
    );

    fn get_wallpaper_modification_time(
        &self,
        account_id: &AccountId,
        callback: Box<dyn FnOnce(Time)>,
    );

    fn wait_for_wallpaper_change(&self, account_id: &AccountId, callback: Box<dyn FnOnce(bool)>);

    /// The callback is `ImageDownloader::DownloadCallback`, which takes the
    /// decoded image.
    fn download_and_decode_wallpaper(
        &self,
        account_id: &AccountId,
        callback: Box<dyn FnOnce(&ImageSkia)>,
    );
}

/// Used by Chrome to set the wallpaper displayed by ash.
///
/// The C++ methods that are `const` take `&self`. The others take `&self` too,
/// because the controller is shared through `Rc`: an implementation keeps its
/// state behind `RefCell` or `Cell`.
pub trait WallpaperController {
    /// `base::HashingLRUCacheSet<uint32_t>`: the recently shown daily Google
    /// Photos photos, as hashed ids. The type is chosen by the implementation.
    type DailyGooglePhotosIdCache;

    /// Sets the client interface, used to show the wallpaper picker, etc.
    fn set_client(&self, client: Weak<dyn WallpaperControllerClient>);

    fn set_drive_fs_delegate(&self, drivefs_delegate: Box<dyn WallpaperDriveFsDelegate>);

    /// Whether the user with `account_id` can set wallpaper. Users may be
    /// disallowed from setting wallpaper based on enterprise policy or if the
    /// device is running in kiosk mode.
    fn can_set_user_wallpaper(&self, account_id: &AccountId) -> bool;

    /// Sets the wallpaper from a local file and updates the saved wallpaper info
    /// for the user.
    fn set_custom_wallpaper(
        &self,
        account_id: &AccountId,
        file_path: &Path,
        layout: WallpaperLayout,
        preview_mode: bool,
        callback: SetWallpaperCallback,
    );

    /// Sets the wallpaper from an image that is already decoded, and updates the
    /// saved wallpaper info for the user. `file_path` is the path of the image
    /// file that `image` was decoded from.
    #[allow(clippy::too_many_arguments)]
    fn set_decoded_custom_wallpaper(
        &self,
        account_id: &AccountId,
        file_name: &str,
        layout: WallpaperLayout,
        preview_mode: bool,
        callback: SetWallpaperCallback,
        file_path: &str,
        image: &ImageSkia,
    );

    /// Sets the wallpaper of `params` as the active wallpaper for the user of
    /// `params.account_id`. The first call downloads the wallpaper and caches it
    /// on disk. If `params.preview_mode` is true, the visible background changes
    /// but preferences do not; call `confirm_preview_wallpaper` or
    /// `cancel_preview_wallpaper` to finish.
    fn set_online_wallpaper(&self, params: &OnlineWallpaperParams, callback: SetWallpaperCallback);

    /// Selects, loads, and shows the OOBE wallpaper.
    fn show_oobe_wallpaper(&self);

    /// Sets the Google Photos photo with id `params.id` as the active wallpaper.
    fn set_google_photos_wallpaper(
        &self,
        params: &GooglePhotosWallpaperParams,
        callback: SetWallpaperCallback,
    );

    /// Sets and stores the album id used to refresh Google Photos wallpapers.
    /// `album_id` is empty if daily refresh is not enabled.
    fn set_google_photos_daily_refresh_album_id(&self, account_id: &AccountId, album_id: &str);

    /// The Google Photos daily refresh album id. Empty if the current wallpaper
    /// type is not `DailyGooglePhotos`.
    fn get_google_photos_daily_refresh_album_id(&self, account_id: &AccountId) -> String;

    /// Stores the cache of hashed ids of recently shown daily Google Photos
    /// photos. The cache is kept in local preferences, and is not synced.
    fn set_daily_google_photos_wallpaper_id_cache(
        &self,
        account_id: &AccountId,
        ids: &Self::DailyGooglePhotosIdCache,
    ) -> bool;

    fn get_daily_google_photos_wallpaper_id_cache(
        &self,
        account_id: &AccountId,
        ids_out: &mut Self::DailyGooglePhotosIdCache,
    ) -> bool;

    /// Downloads and sets a time of day wallpaper as the active wallpaper. The
    /// callback gets the unit id of the selected wallpaper.
    fn set_time_of_day_wallpaper(
        &self,
        account_id: &AccountId,
        callback: SetTimeOfDayWallpaperCallback,
    );

    /// Sets the user's wallpaper to the default wallpaper. Different user types
    /// may have different default wallpapers. If `show_wallpaper` is false, the
    /// new wallpaper is not shown now, only cached.
    fn set_default_wallpaper(
        &self,
        account_id: &AccountId,
        show_wallpaper: bool,
        callback: SetWallpaperCallback,
    );

    /// The path to the default wallpaper file for `user_type`. Empty if this
    /// user or device has no recommended default wallpaper.
    fn get_default_wallpaper_path(&self, user_type: UserType) -> PathBuf;

    /// Sets the paths of the customized default wallpapers. If a default
    /// wallpaper is shown, the screen is updated. Guest and child accounts keep
    /// their default wallpaper.
    fn set_customized_default_wallpaper_paths(
        &self,
        customized_default_small_path: &Path,
        customized_default_large_path: &Path,
    );

    /// Sets the wallpaper from policy. If the user has logged in, the policy
    /// wallpaper is shown now, otherwise the next `show_user_wallpaper` shows it.
    /// This is not the device policy. `data` holds the encoded image.
    fn set_policy_wallpaper(&self, account_id: &AccountId, user_type: UserType, data: &[u8]);

    /// Sets the path of the device policy wallpaper. Empty if it was cleared.
    fn set_device_policy_wallpaper_path(&self, device_policy_wallpaper_path: &Path);

    /// Sets the wallpaper from a third-party app, such as an extension or
    /// Android. Returns whether the wallpaper may be shown on screen: false if
    /// the user may not change the wallpaper, or if the on-screen wallpaper may
    /// not be updated at the moment.
    fn set_third_party_wallpaper(
        &self,
        account_id: &AccountId,
        file_name: &str,
        layout: WallpaperLayout,
        image: &ImageSkia,
    ) -> bool;

    /// Sets `image_id` as the system wallpaper for the user with `account_id`.
    /// The image is expected on disk, and is loaded by the SeaPen wallpaper
    /// manager. `callback` gets whether it worked. It can fail if the user may
    /// not set a wallpaper, or if the image did not decode.
    fn set_sea_pen_wallpaper(
        &self,
        account_id: &AccountId,
        image_id: u32,
        preview_mode: bool,
        callback: SetWallpaperCallback,
    );

    /// Confirms the wallpaper being previewed as the user wallpaper. Must be
    /// called in preview mode.
    fn confirm_preview_wallpaper(&self);

    /// Cancels the wallpaper preview and returns to the user wallpaper. Must be
    /// called in preview mode.
    fn cancel_preview_wallpaper(&self);

    /// Updates the layout of the user's current wallpaper and reloads it.
    fn update_current_wallpaper_layout(&self, account_id: &AccountId, layout: WallpaperLayout);

    fn show_user_wallpaper(&self, account_id: &AccountId);

    /// Shows the user wallpaper for a user of `user_type`. This is the overload
    /// of `ShowUserWallpaper` that takes a user type.
    fn show_user_wallpaper_for_type(&self, account_id: &AccountId, user_type: UserType);

    fn show_signin_wallpaper(&self);

    fn show_one_shot_wallpaper(&self, image: &ImageSkia);

    fn show_override_wallpaper(&self, image_path: &Path, always_on_top: bool);

    fn remove_override_wallpaper(&self);

    /// Removes the user wallpaper, then calls `on_removed`.
    fn remove_user_wallpaper(&self, account_id: &AccountId, on_removed: Box<dyn FnOnce()>);

    fn remove_policy_wallpaper(&self, account_id: &AccountId);

    fn set_animation_duration(&self, animation_duration: TimeDelta);

    fn open_wallpaper_picker_if_allowed(&self);

    fn minimize_inactive_windows(&self, user_id_hash: &str);

    fn restore_minimized_windows(&self, user_id_hash: &str);

    fn add_observer(&self, observer: &Rc<dyn WallpaperControllerObserver>);

    fn remove_observer(&self, observer: &Rc<dyn WallpaperControllerObserver>);

    fn get_wallpaper_image(&self) -> ImageSkia;

    fn load_preview_image(&self, callback: LoadPreviewImageCallback);

    fn is_wallpaper_blurred_for_lock_state(&self) -> bool;

    fn is_active_user_wallpaper_controlled_by_policy(&self) -> bool;

    fn is_wallpaper_controlled_by_policy(&self, account_id: &AccountId) -> bool;

    fn get_active_user_wallpaper_info(&self) -> Option<WallpaperInfo>;

    fn get_wallpaper_info_for_account_id(&self, account_id: &AccountId) -> Option<WallpaperInfo>;

    fn set_daily_refresh_collection_id(&self, account_id: &AccountId, collection_id: &str);

    fn get_daily_refresh_collection_id(&self, account_id: &AccountId) -> String;

    /// Updates the daily refresh wallpaper. The C++ default callback
    /// `base::DoNothing()` is passed as `Box::new(|_| {})`.
    fn update_daily_refresh_wallpaper(&self, callback: RefreshWallpaperCallback);

    fn sync_local_and_remote_prefs(&self, account_id: &AccountId);

    /// The account id of the user whose wallpaper is active.
    fn current_account_id(&self) -> &AccountId;
}

thread_local! {
    /// `g_instance`: the controller that the current thread uses. The slot does
    /// not keep the controller alive.
    static INSTANCE: RefCell<Option<Weak<dyn Any>>> = const { RefCell::new(None) };
}

/// The constructor of `WallpaperController`: makes `this` the instance that
/// [`get_wallpaper_controller`] returns.
///
/// # Panics
///
/// Debug builds check that no other controller is registered on this thread
/// (`DCHECK_EQ(nullptr, g_instance)`).
pub fn register_wallpaper_controller<C: WallpaperController + 'static>(this: &Rc<C>) {
    INSTANCE.with(|instance| {
        let mut slot = instance.borrow_mut();
        debug_assert!(
            match slot.as_ref() {
                Some(previous) => previous.strong_count() == 0,
                None => true,
            },
            "a WallpaperController is already registered"
        );
        *slot = Some(Rc::downgrade(this) as Weak<dyn Any>);
    });
}

/// The destructor of `WallpaperController`: clears the instance when `this` is
/// the registered one (`DCHECK_EQ(this, g_instance)`).
pub fn unregister_wallpaper_controller<C: WallpaperController + 'static>(this: &Rc<C>) {
    let current = get_wallpaper_controller::<C>();
    debug_assert!(current
        .as_ref()
        .is_some_and(|registered| Rc::ptr_eq(registered, this)));
    INSTANCE.with(|instance| {
        *instance.borrow_mut() = None;
    });
}

/// `WallpaperController::Get()`: the registered controller, or `None` when none
/// is alive. The C++ returns the base class pointer. Here the caller names the
/// concrete type of the implementation, and `None` is also returned when the
/// registered controller has another type.
pub fn get_wallpaper_controller<C: 'static>() -> Option<Rc<C>> {
    INSTANCE.with(|instance| {
        let slot = instance.borrow();
        let weak = slot.as_ref()?;
        weak.upgrade()?.downcast::<C>().ok()
    })
}
