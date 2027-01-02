// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `chrome/browser/ash/policy/dlp/dlp_file_destination.{h,cc}`: the
//! destination of a file for the Data Leak Prevention rules: a URL, a data
//! controls component, or MyFiles (neither).
//!
//! ## Differences from the C++
//! - The C++ `CHECK(url_->is_valid())` in the URL constructor is an `assert!`
//!   here, see [`DlpFileDestination::new_url`].
//! - The comparison operators are methods: [`DlpFileDestination::less_than`]
//!   and the three that the C++ derives from it.

use components_enterprise_s1::data_controls_component::Component;
use url_s2::gurl::GURL;

/// `policy::DlpFileDestination`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DlpFileDestination {
    // Destination url or destination path.
    url: Option<GURL>,
    // Destination component.
    component: Option<Component>,
}

impl DlpFileDestination {
    /// `DlpFileDestination()`: MyFiles.
    pub fn new() -> Self {
        Self::default()
    }

    /// `DlpFileDestination(const GURL& url)`.
    ///
    /// # Panics
    ///
    /// Panics if `url` is not valid, as the C++ `CHECK` does.
    pub fn new_url(url: GURL) -> Self {
        assert!(url.is_valid(), "the destination URL must be valid");
        Self {
            url: Some(url),
            component: None,
        }
    }

    /// `DlpFileDestination(const data_controls::Component component)`.
    pub fn new_component(component: Component) -> Self {
        Self {
            url: None,
            component: Some(component),
        }
    }

    /// `operator<`.
    pub fn less_than(&self, other: &Self) -> bool {
        if let (Some(component), Some(other_component)) = (self.component, other.component) {
            return (component as i32) < (other_component as i32);
        }
        if self.component.is_some() {
            return true;
        }
        if other.component.is_some() {
            return false;
        }
        if let (Some(url), Some(other_url)) = (&self.url, &other.url) {
            return url < other_url;
        }
        if self.url.is_some() {
            return true;
        }
        if other.url.is_some() {
            return false;
        }
        false
    }

    /// `operator<=`: `*this == other || *this < other`.
    pub fn less_than_or_equal(&self, other: &Self) -> bool {
        self == other || self.less_than(other)
    }

    /// `operator>`: `!(*this <= other)`.
    pub fn greater_than(&self, other: &Self) -> bool {
        !self.less_than_or_equal(other)
    }

    /// `operator>=`: `!(*this < other)`.
    pub fn greater_than_or_equal(&self, other: &Self) -> bool {
        !self.less_than(other)
    }

    /// `url()`.
    pub fn url(&self) -> Option<&GURL> {
        self.url.as_ref()
    }

    /// `component()`.
    pub fn component(&self) -> Option<Component> {
        self.component
    }

    /// `IsFileSystem()`: any data controls destination or MyFiles.
    pub fn is_file_system(&self) -> bool {
        self.url.is_none()
    }

    /// `IsMyFiles()`.
    pub fn is_my_files(&self) -> bool {
        self.url.is_none() && self.component.is_none()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const URL1: &str = "https://1.example.com";
    const URL2: &str = "https://2.example.com";

    fn url(text: &str) -> GURL {
        url_parse_s1::gurl(text)
    }

    #[test]
    fn comparison_with_different_urls() {
        let file1 = DlpFileDestination::new_url(url(URL1));
        let file2 = DlpFileDestination::new_url(url(URL2));

        assert!(file1 != file2);
        assert!(file1.less_than(&file2));
        assert!(file1.less_than_or_equal(&file2));
        assert!(!file1.greater_than(&file2));
        assert!(!file1.greater_than_or_equal(&file2));
    }

    #[test]
    fn comparison_with_url_and_component() {
        let file1 = DlpFileDestination::new_url(url(URL1));
        let file2 = DlpFileDestination::new_component(Component::Arc);

        assert!(file1 != file2);
        assert!(file1.greater_than(&file2));
    }

    #[test]
    fn comparison_with_empty_destination() {
        let file1 = DlpFileDestination::new_url(url(URL1));
        let file2 = DlpFileDestination::new();

        assert!(file1 != file2);
        assert!(file1.less_than(&file2));
    }

    #[test]
    fn comparison_with_same_values() {
        let mut file1 = DlpFileDestination::new_url(url(URL1));
        let mut file2 = DlpFileDestination::new_url(url(URL1));

        assert!(file1 == file2);
        assert!(!(file1 != file2));

        file1 = DlpFileDestination::new_component(Component::Drive);
        file2 = DlpFileDestination::new_component(Component::Drive);

        assert!(file1 == file2);
        assert!(!(file1 != file2));
    }

    #[test]
    fn comparison_after_assignement() {
        let mut file1 = DlpFileDestination::new_component(Component::Drive);
        let file2 = DlpFileDestination::new_component(Component::OneDrive);
        assert!(file1 != file2);

        file1 = file2.clone();
        assert!(file1 == file2);
    }
}
