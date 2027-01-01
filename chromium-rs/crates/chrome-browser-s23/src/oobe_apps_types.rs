// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `chrome/browser/ash/login/oobe_apps_service/oobe_apps_types.{h,cc}`: the
//! device use cases (tags) and apps that OOBE offers for optional install.
//!
//! The C++ classes are built from the `OOBEListResponse_Tag` and
//! `OOBEListResponse_App` messages of `oobe.proto`. That message is not in
//! `chromium-proto`, so the fields that these classes read are taken as the
//! plain structs [`OobeListResponseTag`] and [`OobeListResponseApp`], with the
//! same names and types as the proto fields.
//!
//! ## Differences from the C++
//! - `order` is a `u32` in the message and an `i32` in the class, as in C++.
//!   The conversion wraps, as the C++ integer conversion does.

use components_services_s2::app_types::PackageType;
use components_services_s3::package_id::PackageId;

/// `oobe::proto::OOBEListResponse_Tag`: the fields of one tag.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OobeListResponseTag {
    /// The tag's slug (identifier).
    pub tag: String,
    /// The name of the tag to display to the user.
    pub label: String,
    /// The order to display this tag to the user.
    pub order: u32,
    /// The URL for this tag's image.
    pub image_url: String,
    /// A description for this tag.
    pub description: String,
}

/// `oobe::proto::OOBEListResponse_App::Icon`: the icon fields the class reads.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OobeListResponseIcon {
    /// Url to query to get the icon binary image.
    pub url: String,
}

/// `oobe::proto::OOBEListResponse_App`: the fields of one app.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OobeListResponseApp {
    /// The AppGroup UUID that was used to derive this app.
    pub app_group_uuid: String,
    /// The App's PackageId, as text.
    pub package_id: String,
    /// The name of the app to display to the user.
    pub name: String,
    /// The Icon to display to the user.
    pub icon: OobeListResponseIcon,
    /// The tags for this AppGroup.
    pub tags: Vec<String>,
    /// The order of this App in the list.
    pub order: u32,
}

/// `ash::OOBEDeviceUseCase`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OobeDeviceUseCase {
    id: String,
    label: String,
    order: i32,
    image_url: String,
    description: String,
}

impl OobeDeviceUseCase {
    /// `OOBEDeviceUseCase(oobe::proto::OOBEListResponse_Tag)`.
    pub fn new(tag: OobeListResponseTag) -> Self {
        Self {
            id: tag.tag,
            label: tag.label,
            order: tag.order as i32,
            image_url: tag.image_url,
            description: tag.description,
        }
    }

    /// `GetID`.
    pub fn get_id(&self) -> &str {
        &self.id
    }

    /// `GetLabel`.
    pub fn get_label(&self) -> &str {
        &self.label
    }

    /// `GetOrder`.
    pub fn get_order(&self) -> i32 {
        self.order
    }

    /// `GetImageURL`.
    pub fn get_image_url(&self) -> &str {
        &self.image_url
    }

    /// `GetDescription`.
    pub fn get_description(&self) -> &str {
        &self.description
    }

    /// `operator<`: orders by `order` only, for sorting.
    pub fn less_than(&self, other: &Self) -> bool {
        self.order < other.order
    }
}

/// `ash::OOBEAppDefinition`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OobeAppDefinition {
    app_group_uuid: String,
    // Parsed from the package id text. `None` if the response was malformed:
    // the package type corresponds to no supported app type.
    package_id: Option<PackageId>,
    name: String,
    // Only the URL of the icon is stored: the icon is loaded by the WebView.
    icon_url: String,
    // The device use-case ids to which this app belongs.
    tags: Vec<String>,
    order: i32,
}

impl OobeAppDefinition {
    /// `OOBEAppDefinition(oobe::proto::OOBEListResponse_App)`.
    pub fn new(app: OobeListResponseApp) -> Self {
        Self {
            app_group_uuid: app.app_group_uuid,
            package_id: PackageId::from_string(&app.package_id),
            name: app.name,
            icon_url: app.icon.url,
            tags: app.tags,
            order: app.order as i32,
        }
    }

    /// `GetAppGroupUUID`.
    pub fn get_app_group_uuid(&self) -> &str {
        &self.app_group_uuid
    }

    /// `GetIconURL`.
    pub fn get_icon_url(&self) -> &str {
        &self.icon_url
    }

    /// `GetName`.
    pub fn get_name(&self) -> &str {
        &self.name
    }

    /// `GetOrder`.
    pub fn get_order(&self) -> i32 {
        self.order
    }

    /// `GetPackageId`.
    pub fn get_package_id(&self) -> Option<PackageId> {
        self.package_id.clone()
    }

    /// `GetPlatform`: the package type, or `Unknown` without a package id.
    pub fn get_platform(&self) -> PackageType {
        match &self.package_id {
            Some(package_id) => package_id.package_type(),
            None => PackageType::Unknown,
        }
    }

    /// `GetTags`.
    pub fn get_tags(&self) -> &[String] {
        &self.tags
    }
}
