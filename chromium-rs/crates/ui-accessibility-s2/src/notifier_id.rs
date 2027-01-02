// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ui/message_center/public/cpp/notifier_id.h` and `.cc`.
//!
//! The ChromeOS catalog name is kept in every build, and `None` stands for
//! "no catalog". The C++ Linux build has no such field, so there a comparison
//! of two system notifiers does not look at it.

use ash_constants_s3::notifier_catalogs::NotificationCatalogName;
use url_s2::gurl::GURL;

/// `message_center::NotifierType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum NotifierType {
    Application = 0,
    ArcApplication = 1,
    WebPage = 2,
    SystemComponent = 3,
    CrostiniApplication = 4,
    PhoneHub = 5,
}

impl NotifierType {
    /// `NotifierType::kMaxValue`.
    pub const MAX_VALUE: NotifierType = NotifierType::PhoneHub;
}

/// `message_center::NotifierId`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NotifierId {
    /// The type of the notifier.
    pub type_: NotifierType,
    /// The identifier in ARC notifications, which assigns notification groups.
    pub group_key: Option<String>,
    /// The identifier of the app notifier. It is empty for a web page.
    pub id: String,
    /// The catalog of a CrOS system notification.
    pub catalog_name: NotificationCatalogName,
    /// The URL pattern of the notifier.
    pub url: GURL,
    /// The title that the app identifier provides. It is shown for a web
    /// application, instead of the origin of `url`.
    pub title: Option<Vec<u16>>,
    /// The web app identifier of a web page.
    pub web_app_id: Option<String>,
    /// The profile where the notification is created. It can be empty.
    pub profile_id: String,
}

impl Default for NotifierId {
    /// `NotifierId::NotifierId()`: a system component with no id.
    fn default() -> Self {
        Self {
            type_: NotifierType::SystemComponent,
            group_key: None,
            id: String::new(),
            catalog_name: NotificationCatalogName::None,
            url: GURL::default(),
            title: None,
            web_app_id: None,
            profile_id: String::new(),
        }
    }
}

impl NotifierId {
    /// `NotifierId(type, id, catalog_name)`.
    ///
    /// # Panics
    ///
    /// Panics if the type is a web page or the id is empty, as the C++ `CHECK`s
    /// do. In debug builds, panics if a system component has no catalog.
    pub fn new(type_: NotifierType, id: &str, catalog_name: NotificationCatalogName) -> Self {
        if type_ == NotifierType::SystemComponent {
            debug_assert!(
                catalog_name != NotificationCatalogName::None,
                "System Notifications must include a `catalog_name`."
            );
        }
        assert!(type_ != NotifierType::WebPage, "a web page needs a GURL");
        assert!(!id.is_empty(), "a notifier needs an id");
        Self {
            type_,
            id: id.to_string(),
            catalog_name,
            ..Self::default()
        }
    }

    /// `NotifierId(type, id)`, the constructor of the Linux build: the catalog
    /// is `None`. The C++ has no `DCHECK` for a system component here, so
    /// neither does this function.
    ///
    /// # Panics
    ///
    /// Panics if the type is a web page or the id is empty.
    pub fn with_type_and_id(type_: NotifierType, id: &str) -> Self {
        assert!(type_ != NotifierType::WebPage, "a web page needs a GURL");
        assert!(!id.is_empty(), "a notifier needs an id");
        Self {
            type_,
            id: id.to_string(),
            ..Self::default()
        }
    }

    /// `NotifierId(const GURL& url)`: a web page.
    pub fn from_url(url: GURL) -> Self {
        Self::from_url_with(url, None, None)
    }

    /// `NotifierId(url, title, web_app_id)`: a web page. The title is only set
    /// when a trust relationship has been established.
    pub fn from_url_with(url: GURL, title: Option<Vec<u16>>, web_app_id: Option<String>) -> Self {
        Self {
            type_: NotifierType::WebPage,
            url,
            title,
            web_app_id,
            ..Self::default()
        }
    }

    /// `NotifierId::operator==`.
    pub fn equals(&self, other: &NotifierId) -> bool {
        if self.type_ != other.type_ {
            return false;
        }
        if self.profile_id != other.profile_id {
            return false;
        }
        if self.type_ == NotifierType::WebPage {
            return (&self.url, &self.web_app_id) == (&other.url, &other.web_app_id);
        }
        if self.type_ == NotifierType::ArcApplication {
            return (&self.id, &self.group_key) == (&other.id, &other.group_key);
        }
        if self.type_ == NotifierType::SystemComponent && self.catalog_name != other.catalog_name {
            return false;
        }
        self.id == other.id
    }

    /// `NotifierId::operator<`, which orders the ids in a map.
    pub fn less_than(&self, other: &NotifierId) -> bool {
        if self.type_ != other.type_ {
            return self.type_ < other.type_;
        }
        if self.profile_id != other.profile_id {
            return self.profile_id < other.profile_id;
        }
        if self.type_ == NotifierType::WebPage {
            return (&self.url, &self.web_app_id) < (&other.url, &other.web_app_id);
        }
        if self.type_ == NotifierType::ArcApplication {
            return (&self.id, &self.group_key) < (&other.id, &other.group_key);
        }
        self.id < other.id
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_is_a_system_component() {
        let id = NotifierId::default();
        assert_eq!(id.type_, NotifierType::SystemComponent);
        assert_eq!(id.catalog_name, NotificationCatalogName::None);
    }

    #[test]
    fn linux_constructor_allows_a_system_component_without_catalog() {
        // The Linux `NotifierId(type, id)` has no DCHECK on the catalog.
        let id = NotifierId::with_type_and_id(NotifierType::SystemComponent, "s");
        assert_eq!(id.type_, NotifierType::SystemComponent);
        assert_eq!(id.catalog_name, NotificationCatalogName::None);
        assert_eq!(id.id, "s");
    }

    #[test]
    fn app_ids_compare_by_type_profile_and_id() {
        let a = NotifierId::with_type_and_id(NotifierType::Application, "app");
        let mut b = a.clone();
        assert!(a.equals(&b));
        b.profile_id = "p".to_string();
        assert!(!a.equals(&b));
        assert!(a.less_than(&b));
        assert!(!b.less_than(&a));
    }

    #[test]
    fn arc_ids_compare_the_group_key() {
        let mut a = NotifierId::with_type_and_id(NotifierType::ArcApplication, "x");
        let mut b = a.clone();
        a.group_key = Some("g1".to_string());
        b.group_key = Some("g2".to_string());
        assert!(!a.equals(&b));
        assert!(a.less_than(&b));
    }

    #[test]
    fn system_components_compare_the_catalog() {
        let a = NotifierId::new(
            NotifierType::SystemComponent,
            "s",
            NotificationCatalogName::TestCatalogName,
        );
        let b = NotifierId::new(
            NotifierType::SystemComponent,
            "s",
            NotificationCatalogName::ManagementTransition,
        );
        assert!(!a.equals(&b));
        assert!(a.equals(&a.clone()));
    }

    #[test]
    fn web_pages_compare_the_url() {
        let a = NotifierId::from_url(GURL::default());
        assert_eq!(a.type_, NotifierType::WebPage);
        assert!(a.equals(&a.clone()));
        assert!(!a.less_than(&a.clone()));
    }

    #[test]
    #[should_panic]
    fn a_web_page_has_no_plain_constructor() {
        let _ = NotifierId::with_type_and_id(NotifierType::WebPage, "x");
    }
}
