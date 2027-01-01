// Copyright 2019 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of the reads of `ANGLEFeature` and `GpuExtraInfo`. The C++ file has no
//! unit test of its own.

use super::*;

struct FakeFeature {
    name: Option<String>,
    category: Option<String>,
    status: Option<String>,
}

impl AngleFeatureDataView for FakeFeature {
    fn read_name(&self) -> Option<String> {
        self.name.clone()
    }

    fn read_category(&self) -> Option<String> {
        self.category.clone()
    }

    fn read_status(&self) -> Option<String> {
        self.status.clone()
    }
}

fn feature(name: &str) -> FakeFeature {
    FakeFeature {
        name: Some(name.to_owned()),
        category: Some("Category".to_owned()),
        status: Some("enabled".to_owned()),
    }
}

struct FakeInfo(Option<Vec<FakeFeature>>);

impl GpuExtraInfoDataView for FakeInfo {
    type AngleFeature = FakeFeature;

    fn read_angle_features(&self) -> Option<Vec<FakeFeature>> {
        self.0.as_ref().map(|features| {
            features
                .iter()
                .map(|f| FakeFeature {
                    name: f.name.clone(),
                    category: f.category.clone(),
                    status: f.status.clone(),
                })
                .collect()
        })
    }
}

#[test]
fn angle_feature_reads_all_three_fields() {
    let read = read_angle_feature(&feature("Vulkan")).expect("valid feature");
    assert_eq!(name(&read), "Vulkan");
    assert_eq!(category(&read), "Category");
    assert_eq!(status(&read), "enabled");
}

#[test]
fn angle_feature_with_an_invalid_field_is_rejected() {
    let mut invalid = feature("Vulkan");
    invalid.status = None;
    assert!(read_angle_feature(&invalid).is_none());
}

#[test]
fn gpu_extra_info_reads_the_features_in_order() {
    let info =
        read_gpu_extra_info(&FakeInfo(Some(vec![feature("A"), feature("B")]))).expect("valid info");
    let names: Vec<&str> = angle_features(&info).iter().map(name).collect();
    assert_eq!(names, vec!["A", "B"]);
    assert!(!info.is_gmb_nv12_supported);
}

#[test]
fn gpu_extra_info_with_an_invalid_feature_is_rejected() {
    let mut bad = feature("B");
    bad.name = None;
    assert!(read_gpu_extra_info(&FakeInfo(Some(vec![feature("A"), bad]))).is_none());
    assert!(read_gpu_extra_info(&FakeInfo(None)).is_none());
}
