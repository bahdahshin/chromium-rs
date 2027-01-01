// Copyright 2023 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ui/toolbar/chrome_labs/chrome_labs_model.{h,cc}`.
//!
//! `std::u16string` is `Vec<u16>`, and `version_info::Channel` is
//! [`Channel`]. The C++ lab list is empty in this tree, and the test data of
//! `ScopedChromeLabsModelDataForTesting` is process-global in C++. Here it is
//! per thread, so that tests on several threads do not see each other's data.
//! `GetLabInfo()` returns the labs by value, since the test data cannot be
//! borrowed out of a thread-local.

use std::cell::RefCell;

use components_variations_s2::channel::Channel;

/// `std::u16string`.
pub type U16String = Vec<u16>;

/// `LabInfo`: one experiment in the Chrome Labs menu.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LabInfo {
    /// The name of the feature in the flags list.
    pub internal_name: String,
    /// The name that is shown.
    pub visible_name: U16String,
    /// The description that is shown.
    pub visible_description: U16String,
    /// The name of the feedback category.
    pub feedback_category_name: String,
    /// Channels that are less stable than `allowed_channel` are also allowed.
    /// For example, if BETA is given, the feature is also shown on CANARY and
    /// DEV.
    pub allowed_channel: Channel,
    /// The descriptions of the variations, translated. The C++ default is an
    /// empty list.
    pub translated_feature_variation_descriptions: Vec<U16String>,
}

impl LabInfo {
    /// The constructor of `LabInfo`.
    pub fn new(
        internal_name: impl Into<String>,
        visible_name: U16String,
        visible_description: U16String,
        feedback_category_name: impl Into<String>,
        allowed_channel: Channel,
        translated_feature_variation_descriptions: Vec<U16String>,
    ) -> Self {
        Self {
            internal_name: internal_name.into(),
            visible_name,
            visible_description,
            feedback_category_name: feedback_category_name.into(),
            allowed_channel,
            translated_feature_variation_descriptions,
        }
    }
}

thread_local! {
    /// `GetTestData()`: the labs that a test set. Empty when no test set any.
    static TEST_DATA: RefCell<Vec<LabInfo>> = const { RefCell::new(Vec::new()) };
}

/// `GetData()` without test data: the labs of the product. There are none in
/// this tree.
fn production_data() -> Vec<LabInfo> {
    Vec::new()
}

/// `ChromeLabsModel`: the labs that the Chrome Labs menu shows.
#[derive(Debug, Default)]
pub struct ChromeLabsModel;

impl ChromeLabsModel {
    /// `ChromeLabsModel()`.
    pub fn new() -> Self {
        Self
    }

    /// `GetInstance()`: the one model of the process.
    pub fn get_instance() -> &'static ChromeLabsModel {
        static INSTANCE: ChromeLabsModel = ChromeLabsModel;
        &INSTANCE
    }

    /// `GetLabInfo()`: the test data if a test set it, else the labs of the
    /// product.
    pub fn get_lab_info(&self) -> Vec<LabInfo> {
        let test_data = TEST_DATA.with(|data| data.borrow().clone());
        if !test_data.is_empty() {
            return test_data;
        }
        production_data()
    }
}

/// `ScopedChromeLabsModelDataForTesting`: gives the model test labs until it is
/// destroyed.
#[derive(Debug, Default)]
pub struct ScopedChromeLabsModelDataForTesting {
    test_feature_info: Vec<LabInfo>,
}

impl ScopedChromeLabsModelDataForTesting {
    /// `ScopedChromeLabsModelDataForTesting()`.
    pub fn new() -> Self {
        Self::default()
    }

    /// `SetModelDataForTesting()`: the labs that `GetLabInfo()` returns.
    pub fn set_model_data_for_testing(&mut self, test_feature_info: &[LabInfo]) {
        self.test_feature_info = test_feature_info.to_vec();
        let copy = self.test_feature_info.clone();
        TEST_DATA.with(|data| *data.borrow_mut() = copy);
    }
}

impl Drop for ScopedChromeLabsModelDataForTesting {
    /// Removes the test data.
    fn drop(&mut self) {
        TEST_DATA.with(|data| data.borrow_mut().clear());
    }
}
