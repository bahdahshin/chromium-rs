// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ids and manifest ids of the system web apps, from
//! `ash/constants/web_app_id_constants.h`.
//!
//! The C++ defines `kSampleSystemWebAppId` only when `OFFICIAL_BUILD` is not
//! defined. It is defined here.

pub const ADOBE_EXPRESS_APP_ID: &str = "jbgdhngddinepfilfcmbcioimbgcolma";
pub const CALCULATOR_APP_ID: &str = "oabkinaljpjeilageghcdlnekhphhphl";
pub const CAMERA_APP_ID: &str = "njfbnohfdkmbmnjapinfcopialeghnmh";
pub const CANVAS_APP_ID: &str = "ieailfmhaghpphfffooibmlghaeopach";
pub const CROSH_APP_ID: &str = "cgfnfgkafmcdkdgilmojlnaadileaach";
pub const CURSIVE_APP_ID: &str = "apignacaigpffemhdbhmnajajaccbckh";
pub const DIAGNOSTICS_APP_ID: &str = "keejpcfcpecjhmepmpcfgjemkmlicpam";
pub const FIRMWARE_UPDATE_APP_ID: &str = "nedcdcceagjbkiaecmdbpafcmlhkiifa";
pub const GEMINI_APP_ID: &str = "caidcmannjgahlnbpmidmiecjcoiiigg";
pub const GMAIL_APP_ID: &str = "fmgjjmmmlfnkbppncabfkddbjimcfncm";
pub const GMAIL_MANIFEST_ID: &str = "https://mail.google.com/mail/?usp=installed_webapp";
pub const GOOGLE_CALENDAR_APP_ID: &str = "kjbdgfilnfhdoflbpgamdcdgpehopbep";
pub const OLD_GOOGLE_CHAT_APP_ID: &str = "mdpkiolbdkhdjpekfbkbmhigcaggjagi";
pub const GOOGLE_CHAT_APP_ID: &str = "pommaclcbfghclhalboakcipcmmndhcj";
pub const GOOGLE_CLASSROOM_APP_ID: &str = "kjcjfjccmpngedeildfijeanhihmolck";
pub const GOOGLE_DOCS_APP_ID: &str = "mpnpojknpmmopombnjdcgaaiekajbnjb";
pub const GOOGLE_DOCS_MANIFEST_ID: &str = "https://docs.google.com/document/?usp=installed_webapp";
pub const GOOGLE_DRIVE_APP_ID: &str = "aghbiahbpaijignceidepookljebhfak";
pub const GOOGLE_DRIVE_MANIFEST_ID: &str = "https://drive.google.com/?lfhs=2";
pub const GOOGLE_KEEP_APP_ID: &str = "eilembjdkfgodjkcjnpgpaenohkicgjd";
pub const GOOGLE_MAPS_APP_ID: &str = "mnhkaebcjjhencmpkapnbdaogjamfbcj";
pub const GOOGLE_MEET_APP_ID: &str = "kjgfgldnnfoeklkmfkjfagphfepbbdan";
pub const GOOGLE_MOVIES_APP_ID: &str = "aiihaadhfoadjgjcegeomiajkajbjlcn";
pub const GOOGLE_NEWS_APP_ID: &str = "kfgapjallbhpciobgmlhlhokknljkgho";
pub const GOOGLE_SHEETS_APP_ID: &str = "fhihpiojkbmbpdjeoajapmgkhlnakfjf";
pub const GOOGLE_SHEETS_MANIFEST_ID: &str =
    "https://docs.google.com/spreadsheets/?usp=installed_webapp";
pub const GOOGLE_SLIDES_APP_ID: &str = "kefjledonklijopmnomlcbpllchaibag";
pub const GOOGLE_SLIDES_MANIFEST_ID: &str =
    "https://docs.google.com/presentation/?usp=installed_webapp";
pub const GRADUATION_APP_ID: &str = "dcmgllglecpogfcjmdkdncendnjphdcd";
pub const HELP_APP_ID: &str = "nbljnnecbjbmifnoehiemkgefbnpoeak";
pub const NOTEBOOK_LM_APP_ID: &str = "gjcmcplpgihbecacndmmbaenpfgimlec";
pub const MEDIA_APP_ID: &str = "jhdjimmaggjajfjphpljagpgkidjilnj";
pub const MESSAGES_APP_ID: &str = "hpfldicfbfomlpcikngkocigghgafkph";
pub const MESSAGES_DOGFOOD_DEPRECATED_APP_ID: &str = "gkgiochgbaoelfjibmnaomdepldjceib";
pub const MICROSOFT365_APP_ID: &str = "onhfoihkhodaeblmangmjjgfpfehnlkm";
pub const MOCK_SYSTEM_APP_ID: &str = "maphiehpiinjgiaepbljmopkodkadcbh";
pub const OS_FEEDBACK_APP_ID: &str = "iffgohomcomlpmkfikfffagkkoojjffm";
pub const OS_SETTINGS_APP_ID: &str = "odknhmnlageboeamepcngndbggdpaobj";
pub const PERSONALIZATION_APP_ID: &str = "glenkcidjgckcomnliblmkokolehpckn";
pub const PLAY_BOOKS_APP_ID: &str = "jglfhlbohpgcbefmhdmpancnijacbbji";
pub const PRINT_MANAGEMENT_APP_ID: &str = "fglkccnmnaankjodgccmiodmlkpaiodc";
pub const CHROME_UI_UNTRUSTED_PROJECTOR_SWA_APP_ID: &str = "hohmppfoilmflgicnofelkdablfahbnl";
pub const CHROME_UI_UNTRUSTED_PROJECTOR_PWA_URL: &str = "https://screencast.apps.chrome";
pub const RECORDER_APP_ID: &str = "aegafoechlhchmknlbhmofidaodfkhhk";
pub const SANITIZE_APP_ID: &str = "kochjemhjheifpfhkppkameonoheenjk";
pub const SCANNING_APP_ID: &str = "cdkahakpgkdaoffdmfgnhgomkelkocfo";
pub const SETTINGS_APP_ID: &str = "inogagmajamaleonmanpkpkkigmklfad";
pub const SHORTCUT_CUSTOMIZATION_APP_ID: &str = "ihgeegogifolehadhdgelgcnbnmemikp";
pub const SHIMLESS_RMA_APP_ID: &str = "ijolhdommgkkhpenofmpkkhlepahelcm";
pub const SHOWTIME_APP_ID: &str = "eoccpgmpiempcflglfokeengliildkag";
pub const VIDS_APP_ID: &str = "cfkjhppcnjbkjoclfcjjkphpicbpoaeg";
pub const YOUTUBE_APP_ID: &str = "agimnkijcaahngcdmfeangaknmldooml";
pub const YOUTUBE_MANIFEST_ID: &str = "https://www.youtube.com/?feature=ytca";
pub const YOUTUBE_MUSIC_APP_ID: &str = "cinhimbnkkaeohfgghhklpknlkffjgod";
pub const YOUTUBE_TV_APP_ID: &str = "kiemjbkkegajmpbobdfngbmjccjhnofh";
pub const SAMPLE_SYSTEM_WEB_APP_ID: &str = "jalmdcokfklmaoadompgacjlcomfckcf";
pub const PASSWORD_MANAGER_APP_ID: &str = "kajebgjangihfbkjfejcanhanjmmbcfd";
