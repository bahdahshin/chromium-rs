// Copyright 2023 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ui/webui/new_tab_page/foo/foo_handler.{h,cc}`.
//!
//! The mojo receiver is the caller's dispatch, which calls [`FooHandler::get_data`].
//! The data is the fixed dummy list of the C++ handler.

/// `foo::mojom::FooDataItem`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FooDataItem {
    pub label: String,
    pub value: String,
    pub image_url: String,
}

/// The tiles of `GetData()`: the label, the value and the image URL of each.
const TILE_DATA: [(&str, &str, &str); 4] = [
    ("item1", "foo",
        "https://lh4.googleusercontent.com/proxy/kFIJNnm2DMbS3B5LXaIdm2JKI6twGWwmzQbcJCfqTfuaH_ULD50v1Z3BGPEF32xTPRvgGLx492zcy_kcatCde2wmz-9ZYFqifbJRMl2DzyE=w170-h85-p-k-no-nd-mv"),
    ("item2", "bar",
        "https://lh6.googleusercontent.com/proxy/KyyCsF6dIQ783r3Znmvdo76QY2RgzcR5t4rnA5kKjsmrlpsb_pWGndQkyuAI4mv68X_9ZX2Edd-0FP4iQZRFm8UAW3oDX8Coqk3C85UNAX3H4Eh_5wGyDB0SY6HOQjOXVQ=w170-h85-p-k-no-nd-mv"),
    ("item3", "baz",
        "https://lh6.googleusercontent.com/proxy/4IP40Q18w6aDF4oS4WRnUj0MlCCKPK-vLHqSd4r-RfS6JxgblG5WJuRYpkJkoTzLMS0qv3Sxhf9wdaKkn3vHnyy6oe7Ah5y0=w170-h85-p-k-no-nd-mv"),
    ("item4", "foo",
        "https://lh3.googleusercontent.com/proxy/d_4gDNBtm9Ddv8zqqm0MVY93_j-_e5M-bGgH-bSAfIR65FYGacJTemvNp9fDT0eiIbi3bzrf7HMMsupe2QIIfm5H7BMHY3AI5rkYUpx-lQ=w170-h85-p-k-no-nd-mv"),
];

/// `FooHandler`.
#[derive(Debug, Default)]
pub struct FooHandler;

impl FooHandler {
    /// `FooHandler(PendingReceiver)`. The receiver is the caller's concern.
    pub fn new() -> Self {
        Self
    }

    /// `GetData`: the answer is given to `callback`.
    pub fn get_data(&self, callback: impl FnOnce(Vec<FooDataItem>)) {
        let data = TILE_DATA
            .iter()
            .map(|(label, value, image_url)| FooDataItem {
                label: label.to_string(),
                value: value.to_string(),
                image_url: image_url.to_string(),
            })
            .collect();
        callback(data);
    }
}
