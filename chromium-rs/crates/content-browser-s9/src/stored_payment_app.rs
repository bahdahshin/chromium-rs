// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/public/browser/stored_payment_app.h` and `.cc`.
//!
//! The C++ copy constructor of `StoredPaymentApp` makes a new `SkBitmap` for
//! the icon, so the copy does not share the pixels. `Bitmap` is `Clone`, and
//! `Option<Box<Bitmap>>` clones it the same way, so the derived `Clone` does
//! what the C++ copy constructor does.

use content_public_s9::supported_delegations::SupportedDelegations;
use third_party_api::skia::Bitmap;
use url_s2::gurl::GURL;

/// `content::StoredRelatedApplication`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StoredRelatedApplication {
    pub platform: String,
    pub id: String,
}

/// `content::StoredCapabilities`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StoredCapabilities {
    /// A list of `::payments::mojom::BasicCardNetwork`.
    pub supported_card_networks: Vec<i32>,
}

/// `content::StoredPaymentApp`.
#[derive(Clone, Debug, Default)]
pub struct StoredPaymentApp {
    /// Id of the service worker registration this app is associated with.
    pub registration_id: i64,
    /// Scope of the service worker that implements this payment app.
    pub scope: GURL,
    /// Label for this payment app.
    pub name: String,
    /// Decoded icon for this payment app. `None` for the C++ null pointer.
    pub icon: Option<Box<Bitmap>>,
    /// A list of one or more enabled payment methods in this payment app.
    pub enabled_methods: Vec<String>,
    /// Whether this app has explicitly verified payment methods, like being
    /// listed as default application or supported origin in the payment
    /// methods' manifest.
    pub has_explicitly_verified_methods: bool,
    /// A list of capabilities in this payment app. It is non-empty only if
    /// `enabled_methods` contains "basic-card", and the capabilities apply only
    /// to the "basic-card" instrument.
    pub capabilities: Vec<StoredCapabilities>,
    /// Whether the app prefers the related applications.
    pub prefer_related_applications: bool,
    /// A list of stored related applications.
    pub related_applications: Vec<StoredRelatedApplication>,
    /// User hint for this payment app.
    pub user_hint: String,
    /// List of supported delegations for this payment app.
    pub supported_delegations: SupportedDelegations,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_app_has_the_default_values() {
        let app = StoredPaymentApp::default();
        assert_eq!(app.registration_id, 0);
        assert!(app.scope.spec().is_empty());
        assert!(app.name.is_empty());
        assert!(app.icon.is_none());
        assert!(app.enabled_methods.is_empty());
        assert!(!app.has_explicitly_verified_methods);
        assert!(app.capabilities.is_empty());
        assert!(!app.prefer_related_applications);
        assert!(app.related_applications.is_empty());
        assert!(app.user_hint.is_empty());
        assert_eq!(app.supported_delegations, SupportedDelegations::default());
    }

    #[test]
    fn copy_has_its_own_icon_and_the_same_fields() {
        let app = StoredPaymentApp {
            registration_id: 42,
            name: "Pay".to_owned(),
            icon: Some(Box::new(Bitmap::default())),
            enabled_methods: vec!["basic-card".to_owned()],
            capabilities: vec![StoredCapabilities {
                supported_card_networks: vec![1, 2],
            }],
            related_applications: vec![StoredRelatedApplication {
                platform: "play".to_owned(),
                id: "com.example".to_owned(),
            }],
            ..Default::default()
        };
        let copy = app.clone();
        assert_eq!(copy.registration_id, 42);
        assert_eq!(copy.name, "Pay");
        assert_eq!(copy.enabled_methods, vec!["basic-card".to_owned()]);
        assert_eq!(copy.capabilities[0].supported_card_networks, vec![1, 2]);
        assert_eq!(copy.related_applications[0].id, "com.example");
        assert_eq!(app.icon, copy.icon);
        // The copy owns its own bitmap, so the two pointers differ.
        let original_pixels: *const Bitmap = app.icon.as_deref().map_or(std::ptr::null(), |b| b);
        let copy_pixels: *const Bitmap = copy.icon.as_deref().map_or(std::ptr::null(), |b| b);
        assert_ne!(original_pixels, copy_pixels);
    }
}
