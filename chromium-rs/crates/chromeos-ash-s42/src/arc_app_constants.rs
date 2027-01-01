// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/experiences/arc/app/arc_app_constants.h`.

/// The Play Store activity that opens the app browser.
pub const PLAY_STORE_ACTIVITY: &str = "com.android.vending.AssetBrowserActivity";
/// The Play Store package.
pub const PLAY_STORE_PACKAGE: &str = "com.android.vending";
/// Android Contacts app ID.
pub const ANDROID_CONTACTS_APP_ID: &str = "kipfkokfekalckplgaikemhghlbkgpfl";
/// Gmail app ID.
pub const GMAIL_APP_ID: &str = "hhkfkjpmacfncmbapfohfocpjpdnobjg";
/// Google Calendar app ID.
pub const GOOGLE_CALENDAR_APP_ID: &str = "decaoeahkmjpajbmlbpogjjkjbjokeed";
/// Google Duo app ID.
pub const GOOGLE_DUO_APP_ID: &str = "djkcbcmkefiiphjkonbeknmcgiheajce";
/// Google Maps app ID.
pub const GOOGLE_MAPS_APP_ID: &str = "gmhipfhgnoelkiiofcnimehjnpaejiel";
/// Google Photos app ID.
pub const GOOGLE_PHOTOS_APP_ID: &str = "fdbkkojdbojonckghlanfaopfakedeca";
/// Google TV app ID.
pub const GOOGLE_TV_APP_ID: &str = "kadljooblnjdohjelobhphgeimdbcpbo";
/// Infinite Painter app ID.
pub const INFINITE_PAINTER_APP_ID: &str = "afihfgfghkmdmggakhkgnfhlikhdpima";
/// Lightroom app ID.
pub const LIGHT_ROOM_APP_ID: &str = "fpegfnbgomakooccabncdaelhfppceni";
/// Package Installer app ID.
pub const PACKAGE_INSTALLER_APP_ID: &str = "jegcgkleafemmaabigncnldhlhnddfkf";
/// Play Books app ID.
pub const PLAY_BOOKS_APP_ID: &str = "cafegjnmmjpfibnlddppihpnkbkgicbg";
/// Play Games app ID.
pub const PLAY_GAMES_APP_ID: &str = "nplnnjkbeijcggmpdcecpabgbjgeiedc";
/// Play Movies app ID.
pub const PLAY_MOVIES_APP_ID: &str = "dbbihmicnlldbflflckpafphlekmjfnm";
/// Play Music app ID.
pub const PLAY_MUSIC_APP_ID: &str = "ophbaopahelaolbjliokocojjbgfadfn";
/// Play Store app ID.
pub const PLAY_STORE_APP_ID: &str = "cnbgggchhmkkdmeppjobngjoejnihlei";
/// Settings app ID.
pub const SETTINGS_APP_ID: &str = "mconboelelhjpkbdhhiijkgcimoangdj";
/// YouTube app ID.
pub const YOUTUBE_APP_ID: &str = "aniolghapcdkoolpkffememnhpphmjkl";
/// YouTube Music app ID.
pub const YOUTUBE_MUSIC_APP_ID: &str = "hpdkdmlckojaocbedhffglopeafcgggc";
/// YouTube Music web APK app ID.
pub const YOUTUBE_MUSIC_WEB_APK_APP_ID: &str = "jcmmigapnpnikbmnjknhcoageaeinihi";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn package_and_activity_names() {
        assert_eq!(PLAY_STORE_PACKAGE, "com.android.vending");
        assert_eq!(
            PLAY_STORE_ACTIVITY,
            "com.android.vending.AssetBrowserActivity"
        );
    }

    #[test]
    fn app_ids_have_chrome_extension_id_shape() {
        for id in [
            ANDROID_CONTACTS_APP_ID,
            GMAIL_APP_ID,
            YOUTUBE_MUSIC_WEB_APK_APP_ID,
            SETTINGS_APP_ID,
        ] {
            assert_eq!(id.len(), 32);
            assert!(id.bytes().all(|b| (b'a'..=b'p').contains(&b)));
        }
    }
}
