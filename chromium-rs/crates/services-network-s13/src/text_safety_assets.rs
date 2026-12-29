// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `services/on_device_model/public/cpp/text_safety_assets.h` and `.cc`.
//!
//! `LoadTextSafetyParams` returns the mojom struct whose files are
//! `base::File`s. Here the files stay `BaseFile`s. The mojo handle that the
//! serialization makes from each file is not in this crate.

use std::fs;
use std::path::PathBuf;

use services_on_device_model_s1::model_assets::BaseFile;

/// `on_device_model::TextSafetyAssetPaths`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TextSafetyAssetPaths {
    pub model: PathBuf,
}

/// `on_device_model::LanguageDetectionAssetPaths`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LanguageDetectionAssetPaths {
    pub model: PathBuf,
}

/// `on_device_model::TextSafetyLoaderParams`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TextSafetyLoaderParams {
    pub ts_paths: Option<TextSafetyAssetPaths>,
    pub language_paths: Option<LanguageDetectionAssetPaths>,
}

/// The `mojom::TextSafetyModelParams` that `LoadTextSafetyParams` returns.
#[derive(Debug, Default)]
pub struct TextSafetyModelParams {
    pub language_model: Option<BaseFile>,
    pub safety_model: Option<BaseFile>,
}

/// `base::File(path, FLAG_OPEN | FLAG_READ)`. An invalid file when the open
/// fails.
fn open_read_only(path: &std::path::Path) -> BaseFile {
    match fs::File::open(path) {
        Ok(file) => BaseFile::from_std(file),
        Err(_) => BaseFile::invalid(),
    }
}

/// `LoadTextSafetyParams()`. A file is opened only for the paths that are set.
pub fn load_text_safety_params(params: TextSafetyLoaderParams) -> TextSafetyModelParams {
    let mut result = TextSafetyModelParams::default();
    if let Some(language_paths) = &params.language_paths {
        result.language_model = Some(open_read_only(&language_paths.model));
    }
    if let Some(ts_paths) = &params.ts_paths {
        result.safety_model = Some(open_read_only(&ts_paths.model));
    }
    result
}
