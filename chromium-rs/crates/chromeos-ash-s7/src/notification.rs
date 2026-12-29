// Copyright 2020 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/phonehub/notification.{h,cc}`: a notification
//! generated on the phone, whose contents are transferred to Chrome OS over a
//! Phone Hub connection, and the description of the app that generated it.
//!
//! ## Differences from the C++
//! - `std::u16string` is a `String`, as in the other Phone Hub ports. The names
//!   come from UTF-8 values, so an unpaired UTF-16 surrogate cannot occur here.
//! - `base::flat_map` is a `BTreeMap`, which keeps the keys in the same order.
//! - `AppMetadata::from_value` returns `None` where the C++ `DCHECK`s fail, or
//!   where the C++ dereferences a missing value. The C++ reads `nullptr` there.
//! - A PNG that is not valid is an empty image, as `gfx::Image` does here.
//! - `base::Time` has no stream form in this crate, so the `operator<<` of
//!   `Notification` prints the timestamp with `Debug`.
//! - The `operator<<` functions are `Display` implementations.
//! - `operator<` of `Notification` is `PartialOrd`, which compares the timestamp
//!   and then the id, as in the C++.
//! - Colour components outside 0 to 255 are truncated to their low 8 bits, as the
//!   C++ `U8CPU` parameters do.
//! - The user id is read from a double with `as i64`: values out of the `i64`
//!   range saturate, and NaN becomes 0.

use std::collections::BTreeMap;
use std::fmt;

use chromium_base::strings::{base64_decode, base64_encode};
use chromium_base::time::Time;
use chromium_base::value::{Dict, Value};
use chromium_proto::chromeos::ash::components::phonehub::proto::phonehub_api::AppStreamabilityStatus;
use third_party_api::skia::{color_get_b, color_get_g, color_get_r, color_set_rgb, Color};
use ui_gfx_s1::image::Image;

// Keys of the dictionary that `AppMetadata::to_value` writes.
const K_VISIBLE_APP_NAME: &str = "visible_app_name";
const K_PACKAGE_NAME: &str = "package_name";
const K_USER_ID: &str = "user_id";
const K_APP_STREAMABILITY_STATUS: &str = "app_streamability_status";
const K_COLOR_ICON: &str = "icon";
const K_ICON_COLOR_R: &str = "icon_color_r";
const K_ICON_COLOR_G: &str = "icon_color_g";
const K_ICON_COLOR_B: &str = "icon_color_b";
const K_ICON_IS_MONOCHROME: &str = "icon_is_monochrome";
const K_MONOCHROME_ICON_MASK: &str = "monochrome_icon_mask";

/// `Notification::AppMetadata`: describes the app which generates a notification.
#[derive(Clone, Default)]
pub struct AppMetadata {
    pub visible_app_name: String,
    pub package_name: String,
    /// The icon with its original colour.
    pub color_icon: Image,
    /// The icon as a mask for a monochrome or system theme icon.
    pub monochrome_icon_mask: Option<Image>,
    /// Colour for a monochrome icon. `None` uses the system theme default.
    pub icon_color: Option<Color>,
    /// Whether the icon image is just a mask used to generate a monochrome icon.
    pub icon_is_monochrome: bool,
    pub user_id: i64,
    pub app_streamability_status: AppStreamabilityStatus,
}

impl AppMetadata {
    /// The C++ constructor. The C++ default of `app_streamability_status` is
    /// `STREAMABLE`, which callers pass here.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        visible_app_name: &str,
        package_name: &str,
        color_icon: Image,
        monochrome_icon_mask: Option<Image>,
        icon_color: Option<Color>,
        icon_is_monochrome: bool,
        user_id: i64,
        app_streamability_status: AppStreamabilityStatus,
    ) -> Self {
        Self {
            visible_app_name: visible_app_name.to_string(),
            package_name: package_name.to_string(),
            color_icon,
            monochrome_icon_mask,
            icon_color,
            icon_is_monochrome,
            user_id,
            app_streamability_status,
        }
    }

    /// `ToValue()`: the dictionary form of this app, as the C++ writes it.
    pub fn to_value(&self) -> Dict {
        let mut val = Dict::new();
        val.insert(
            K_VISIBLE_APP_NAME.to_string(),
            Value::String(self.visible_app_name.clone()),
        );
        val.insert(
            K_PACKAGE_NAME.to_string(),
            Value::String(self.package_name.clone()),
        );
        val.insert(K_USER_ID.to_string(), Value::Double(self.user_id as f64));
        val.insert(
            K_COLOR_ICON.to_string(),
            Value::String(base64_encode(&self.color_icon.as_1x_png_bytes())),
        );
        if let Some(mask) = &self.monochrome_icon_mask {
            val.insert(
                K_MONOCHROME_ICON_MASK.to_string(),
                Value::String(base64_encode(&mask.as_1x_png_bytes())),
            );
        }
        val.insert(
            K_ICON_IS_MONOCHROME.to_string(),
            Value::Bool(self.icon_is_monochrome),
        );
        if let Some(color) = self.icon_color {
            val.insert(
                K_ICON_COLOR_R.to_string(),
                Value::Int(color_get_r(color) as i32),
            );
            val.insert(
                K_ICON_COLOR_G.to_string(),
                Value::Int(color_get_g(color) as i32),
            );
            val.insert(
                K_ICON_COLOR_B.to_string(),
                Value::Int(color_get_b(color) as i32),
            );
        }
        val.insert(
            K_APP_STREAMABILITY_STATUS.to_string(),
            Value::Int(self.app_streamability_status.0),
        );
        val
    }

    /// `FromValue(value)`. Returns `None` where the C++ requires a value that is
    /// missing or of the wrong type. The C++ checks these with `DCHECK`s and then
    /// dereferences them.
    pub fn from_value(value: &Dict) -> Option<Self> {
        let visible_app_name = value.get(K_VISIBLE_APP_NAME)?.as_str()?.to_string();
        let package_name = value.get(K_PACKAGE_NAME)?.as_str()?.to_string();
        let user_id = value.get(K_USER_ID)?.as_double()? as i64;
        let color_icon_b64 = value.get(K_COLOR_ICON)?.as_str()?;

        let icon_is_monochrome = match value.get(K_ICON_IS_MONOCHROME) {
            Some(Value::Bool(b)) => *b,
            _ => false,
        };

        let icon_color = if value.contains_key(K_ICON_COLOR_R) {
            let r = value.get(K_ICON_COLOR_R)?.as_int()?;
            let g = value.get(K_ICON_COLOR_G)?.as_int()?;
            let b = value.get(K_ICON_COLOR_B)?.as_int()?;
            Some(color_set_rgb(r as u8, g as u8, b as u8))
        } else {
            None
        };

        let color_icon = Image::create_from_1x_png_bytes(&decode_or_empty(color_icon_b64));

        let monochrome_icon_mask = if value.contains_key(K_MONOCHROME_ICON_MASK) {
            let mask_b64 = value.get(K_MONOCHROME_ICON_MASK)?.as_str()?;
            Some(Image::create_from_1x_png_bytes(&decode_or_empty(mask_b64)))
        } else {
            None
        };

        let app_streamability_status = match value.get(K_APP_STREAMABILITY_STATUS) {
            Some(Value::Int(status)) => AppStreamabilityStatus(*status),
            _ => AppStreamabilityStatus::STREAMABLE,
        };

        Some(Self {
            visible_app_name,
            package_name,
            color_icon,
            monochrome_icon_mask,
            icon_color,
            icon_is_monochrome,
            user_id,
            app_streamability_status,
        })
    }
}

/// `base::Base64Decode`, then the bytes of the PNG. Input that does not decode
/// gives no bytes, so the image is empty.
fn decode_or_empty(text: &str) -> Vec<u8> {
    base64_decode(text).unwrap_or_default()
}

impl PartialEq for AppMetadata {
    /// `operator==`: compares the name, the package, the colour icon and the user.
    fn eq(&self, other: &Self) -> bool {
        self.visible_app_name == other.visible_app_name
            && self.package_name == other.package_name
            && self.color_icon == other.color_icon
            && self.user_id == other.user_id
    }
}

/// `Notification::InteractionBehavior`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum InteractionBehavior {
    /// Default value. No interactions available.
    #[default]
    None,
    /// Notification can be opened.
    Openable,
}

/// `Notification::ActionType`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum ActionType {
    /// Default value. No interactions available.
    #[default]
    None,
    InlineReply,
    Answer,
    Decline,
    Hangup,
}

/// `Notification::Category`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Category {
    #[default]
    None,
    Conversation,
    IncomingCall,
    OngoingCall,
    ScreenCall,
}

/// `Notification::Importance`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Importance {
    #[default]
    Unspecified,
    None,
    Min,
    Low,
    Default,
    High,
}

/// `ash::phonehub::Notification`.
#[derive(Clone, PartialEq)]
pub struct Notification {
    id: i64,
    app_metadata: AppMetadata,
    timestamp: Time,
    importance: Importance,
    category: Category,
    action_id_map: BTreeMap<ActionType, i64>,
    interaction_behavior: InteractionBehavior,
    title: Option<String>,
    text_content: Option<String>,
    shared_image: Option<Image>,
    contact_image: Option<Image>,
}

impl Notification {
    /// The C++ constructor, with its optional arguments as `Option`s.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        id: i64,
        app_metadata: AppMetadata,
        timestamp: Time,
        importance: Importance,
        category: Category,
        action_id_map: BTreeMap<ActionType, i64>,
        interaction_behavior: InteractionBehavior,
        title: Option<String>,
        text_content: Option<String>,
        shared_image: Option<Image>,
        contact_image: Option<Image>,
    ) -> Self {
        Self {
            id,
            app_metadata,
            timestamp,
            importance,
            category,
            action_id_map,
            interaction_behavior,
            title,
            text_content,
            shared_image,
            contact_image,
        }
    }

    pub fn id(&self) -> i64 {
        self.id
    }

    pub fn app_metadata(&self) -> &AppMetadata {
        &self.app_metadata
    }

    pub fn timestamp(&self) -> Time {
        self.timestamp
    }

    pub fn importance(&self) -> Importance {
        self.importance
    }

    pub fn category(&self) -> Category {
        self.category
    }

    pub fn action_id_map(&self) -> &BTreeMap<ActionType, i64> {
        &self.action_id_map
    }

    pub fn interaction_behavior(&self) -> InteractionBehavior {
        self.interaction_behavior
    }

    pub fn title(&self) -> Option<&str> {
        self.title.as_deref()
    }

    pub fn text_content(&self) -> Option<&str> {
        self.text_content.as_deref()
    }

    pub fn shared_image(&self) -> Option<&Image> {
        self.shared_image.as_ref()
    }

    pub fn contact_image(&self) -> Option<&Image> {
        self.contact_image.as_ref()
    }
}

impl PartialOrd for Notification {
    /// `operator<`: orders by the timestamp, then by the id.
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        (self.timestamp, self.id).partial_cmp(&(other.timestamp, other.id))
    }
}

impl fmt::Display for AppMetadata {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{{VisibleAppName: \"{}\", PackageName: \"{}\"}}",
            self.visible_app_name, self.package_name
        )
    }
}

impl fmt::Display for Importance {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text = match self {
            Importance::Unspecified => "[Unspecified]",
            Importance::None => "[None]",
            Importance::Min => "[Min]",
            Importance::Low => "[Low]",
            Importance::Default => "[Default]",
            Importance::High => "[High]",
        };
        f.write_str(text)
    }
}

impl fmt::Display for InteractionBehavior {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text = match self {
            InteractionBehavior::None => "[None]",
            InteractionBehavior::Openable => "[Openable]",
        };
        f.write_str(text)
    }
}

impl fmt::Display for Category {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text = match self {
            Category::None => "[None]",
            Category::Conversation => "[Conversation]",
            Category::IncomingCall => "[IncomingCall]",
            Category::OngoingCall => "[OngoingCall]",
            Category::ScreenCall => "[ScreenCall]",
        };
        f.write_str(text)
    }
}

impl fmt::Display for Notification {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{{Id: {}, App: {}, Timestamp: {:?}, Importance: {}, Category: {}, InteractionBehavior: {}}}",
            self.id,
            self.app_metadata,
            self.timestamp,
            self.importance,
            self.category,
            self.interaction_behavior
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn app_metadata_equality_ignores_mask_and_status() {
        let a = AppMetadata::new(
            "GPay",
            "com.fakeapp1",
            Image::default(),
            None,
            None,
            true,
            1,
            AppStreamabilityStatus::STREAMABLE,
        );
        let mut b = a.clone();
        b.icon_is_monochrome = false;
        b.app_streamability_status = AppStreamabilityStatus::BLOCK_LISTED;
        assert!(a == b);

        b.user_id = 2;
        assert!(a != b);
    }

    #[test]
    fn importance_and_category_display() {
        assert_eq!(Importance::High.to_string(), "[High]");
        assert_eq!(Importance::Unspecified.to_string(), "[Unspecified]");
        assert_eq!(InteractionBehavior::Openable.to_string(), "[Openable]");
        assert_eq!(Category::ScreenCall.to_string(), "[ScreenCall]");
    }
}
