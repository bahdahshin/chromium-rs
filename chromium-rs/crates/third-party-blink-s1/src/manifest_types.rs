// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The enums of the blink manifest mojom files, which are not in `chromium-mojom`:
//! `third_party/blink/public/mojom/manifest/display_mode.mojom`,
//! `manifest.mojom`, `manifest_launch_handler.mojom` and
//! `manifest_migration_behavior.mojom`. The values are those of the mojom
//! files, in their order. Also the value types that the manifest uses for
//! `std::u16string`, `base::i18n::LanguageTag` and `SkColor`.

/// `blink::mojom::DisplayMode`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum DisplayMode {
    #[default]
    Undefined = 0,
    Browser = 1,
    MinimalUi = 2,
    Standalone = 3,
    Fullscreen = 4,
    WindowControlsOverlay = 5,
    Tabbed = 6,
    Unframed = 7,
    PictureInPicture = 8,
}

/// `blink::mojom::Manifest_TextDirection`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum TextDirection {
    #[default]
    Auto = 0,
    Ltr = 1,
    Rtl = 2,
}

/// `blink::mojom::ManifestImageResource_Purpose`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum ImagePurpose {
    #[default]
    Any = 0,
    Monochrome = 1,
    Maskable = 2,
}

/// `blink::mojom::ManifestScreenshot_FormFactor`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum ScreenshotFormFactor {
    #[default]
    Unknown = 0,
    Wide = 1,
    Narrow = 2,
}

/// `blink::mojom::ManifestFileHandler_LaunchType`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum FileHandlerLaunchType {
    #[default]
    SingleClient = 0,
    MultipleClients = 1,
}

/// `blink::mojom::ManifestShareTarget_Method`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum ShareTargetMethod {
    #[default]
    Get = 0,
    Post = 1,
}

/// `blink::mojom::ManifestShareTarget_Enctype`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum ShareTargetEnctype {
    #[default]
    FormUrlEncoded = 0,
    MultipartFormData = 1,
}

/// `blink::mojom::ManifestLaunchHandler_ClientMode`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum LaunchHandlerClientMode {
    #[default]
    Auto = 0,
    NavigateNew = 1,
    NavigateExisting = 2,
    FocusExisting = 3,
}

/// `blink::mojom::ManifestMigrationBehavior`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum ManifestMigrationBehavior {
    #[default]
    Suggest = 0,
    Force = 1,
}

/// `blink::mojom::TabStripMemberVisibility`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum TabStripMemberVisibility {
    #[default]
    Auto = 0,
    Absent = 1,
}

/// `std::u16string`: text in UTF-16 code units, which need not be valid text.
pub type String16 = Vec<u16>;

/// `SkColor`: 0xAARRGGBB, not premultiplied.
pub type SkColor = u32;

/// `base::i18n::LanguageTag`. Only the tag text is kept here. The validation
/// and the canonical form are in `base/i18n/language_tag.cc`, outside this
/// port.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct LanguageTag(pub String);
