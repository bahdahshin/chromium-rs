// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The client of the wallpaper controller, from
//! `ash/public/cpp/wallpaper/wallpaper_controller_client.h`.
//!
//! The C++ file is an interface: every method is pure virtual, and Chrome
//! implements it. The types it passes, `personalization_app::mojom::GooglePhotosPhoto`
//! and `backdrop::Image`, are generated from `.mojom` and `.proto` files that no
//! crate has. `GooglePhotosPhoto` is written here from
//! `ash/webui/personalization_app/mojom/personalization_app.mojom`.

use components_user_manager_s1::account_id::AccountId;

use crate::backdrop_wallpaper::Image;

/// `personalization_app::mojom::GooglePhotosPhoto`: the metadata of a Google
/// Photos photo. Written from the `.mojom` file: the fields are in its order.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GooglePhotosPhoto {
    /// Unique identifier for this photo.
    pub id: String,
    /// A string which uniquely identifies a Google Photos photo across albums.
    pub dedup_key: Option<String>,
    /// Display name of the photo, derived from the photo's server-side filename.
    pub name: String,
    /// Human-readable date of the photo. `mojo_base.mojom.String16`: UTF-16
    /// text, which may hold unpaired surrogates.
    pub date: Vec<u16>,
    /// URL of the image to be displayed in the UI.
    pub url: chromium_mojom::url::mojom::url::Url,
    /// Location from the photo's Google Photos metadata.
    pub location: Option<String>,
}

/// `DailyWallpaperUrlFetchedCallback`.
pub type DailyWallpaperUrlFetchedCallback = Box<dyn FnOnce(bool, Image)>;

/// `FetchImagesForCollectionCallback`.
pub type FetchImagesForCollectionCallback = Box<dyn FnOnce(bool, Vec<Image>)>;

/// `FetchGooglePhotosPhotoCallback`. The photo is absent when the fetch fails.
pub type FetchGooglePhotosPhotoCallback = Box<dyn FnOnce(Option<Box<GooglePhotosPhoto>>, bool)>;

/// `FetchGooglePhotosAccessTokenCallback`.
pub type FetchGooglePhotosAccessTokenCallback = Box<dyn FnOnce(Option<String>)>;

/// `WallpaperControllerClient`: implemented by Chrome, and used by the wallpaper
/// controller to open the picker and to fetch images.
pub trait WallpaperControllerClient {
    fn open_wallpaper_picker(&self);

    fn fetch_daily_refresh_wallpaper(
        &self,
        collection_id: &str,
        callback: DailyWallpaperUrlFetchedCallback,
    );

    /// `GetFilesId` is `const` in C++, so it takes `&self` here too.
    fn get_files_id(&self, account_id: &AccountId, files_id_callback: Box<dyn FnOnce(&str)>);

    fn fetch_images_for_collection(
        &self,
        collection_id: &str,
        callback: FetchImagesForCollectionCallback,
    );

    fn fetch_google_photos_photo(
        &self,
        account_id: &AccountId,
        id: &str,
        callback: FetchGooglePhotosPhotoCallback,
    );

    fn fetch_daily_google_photos_photo(
        &self,
        account_id: &AccountId,
        album_id: &str,
        callback: FetchGooglePhotosPhotoCallback,
    );

    fn fetch_google_photos_access_token(
        &self,
        account_id: &AccountId,
        callback: FetchGooglePhotosAccessTokenCallback,
    );
}
