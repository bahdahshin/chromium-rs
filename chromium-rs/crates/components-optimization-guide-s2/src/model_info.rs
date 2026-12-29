// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/optimization_guide/core/delivery/model_info.h` and
//! `model_info.cc`.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use chromium_proto::components::optimization_guide::proto::common_types::Any;
use chromium_proto::components::optimization_guide::proto::models as proto;

use crate::model_util::{
    check_all_paths_exist, get_base_file_name_for_model_info, get_base_file_name_for_models,
    get_model_file_paths, parse_model_info_from_file, string_to_file_path,
};

/// Encapsulates information about a prediction model like its file path on
/// disk and other metadata.
#[derive(Clone, Debug, PartialEq)]
pub struct ModelInfo {
    /// The path of the model file.
    pub model_file_path: PathBuf,
    /// The paths of the additional files that were packaged with the model.
    pub additional_files: Vec<PathBuf>,
    /// The version of the model.
    pub version: i64,
    /// The model metadata, if the model info has any.
    pub model_metadata: Option<Any>,
}

impl ModelInfo {
    /// `ModelInfo::CreateFromProto`: creates a ModelInfo from the proto if it
    /// is valid. Returns `None` if the download URL is empty or the model info
    /// has no version.
    ///
    /// An additional file with an empty path is skipped. A relative additional
    /// path is kept as it is, where the C++ reaches `NOTREACHED()` for it.
    pub fn create_from_proto(model: &proto::PredictionModel) -> Option<ModelInfo> {
        let model_file_path = string_to_file_path(model.model().download_url())?;
        if !model.model_info().has_version() {
            return None;
        }
        let mut additional_files = Vec::new();
        for additional_file in &model.model_info().additional_files {
            let Some(additional_file_path) = string_to_file_path(additional_file.file_path())
            else {
                continue;
            };
            additional_files.push(additional_file_path);
        }
        let model_metadata = if model.model_info().has_model_metadata() {
            model.model_info().model_metadata.clone()
        } else {
            None
        };
        Some(ModelInfo {
            model_file_path,
            additional_files,
            version: model.model_info().version(),
            model_metadata,
        })
    }

    /// `GetAdditionalFileWithBaseName`: the first additional file whose base
    /// name is `base_name`.
    pub fn get_additional_file_with_base_name(&self, base_name: &OsStr) -> Option<PathBuf> {
        self.additional_files
            .iter()
            .find(|file| base_name_of(file) == base_name.as_encoded_bytes())
            .cloned()
    }
}

/// `FilePath::BaseName()` on Linux, as bytes: the text after the last
/// separator, once the trailing separators are removed. Unlike
/// [`Path::file_name`], a final `.` or `..` is kept, as in the C++.
fn base_name_of(path: &Path) -> &[u8] {
    let bytes = path.as_os_str().as_encoded_bytes();
    // Strip trailing separators, but keep at least one byte, as the root does.
    let mut end = bytes.len();
    while end > 1 && bytes[end - 1] == b'/' {
        end -= 1;
    }
    let trimmed = &bytes[..end];
    match trimmed.iter().rposition(|&byte| byte == b'/') {
        Some(separator) if separator + 1 < trimmed.len() => &trimmed[separator + 1..],
        _ => trimmed,
    }
}

/// `LoadAndVerifyModelOffThread`: loads the model, verifies that the model
/// files exist, and returns the ModelInfo. Returns `None` on any failure.
///
/// Blocking file I/O: call it on a thread that allows it.
pub fn load_and_verify_model_off_thread(
    optimization_target: proto::OptimizationTarget,
    base_model_dir: &Path,
) -> Option<ModelInfo> {
    let model_info =
        parse_model_info_from_file(&base_model_dir.join(get_base_file_name_for_model_info()))?;
    if !model_info.has_version() {
        return None;
    }
    debug_assert_eq!(optimization_target, model_info.optimization_target());

    // Make sure the model file, the full model info file and all additional
    // files still exist.
    let file_paths_to_check = get_model_file_paths(&model_info, base_model_dir);
    if !check_all_paths_exist(&file_paths_to_check) {
        return None;
    }

    let mut additional_files = Vec::new();
    for additional_file in &model_info.additional_files {
        let Some(mut additional_file_path) = string_to_file_path(additional_file.file_path())
        else {
            continue;
        };
        if !additional_file_path.is_absolute() {
            additional_file_path = base_model_dir.join(additional_file_path);
        }
        additional_files.push(additional_file_path);
    }

    let model_metadata = if model_info.has_model_metadata() {
        model_info.model_metadata.clone()
    } else {
        None
    };

    Some(ModelInfo {
        model_file_path: base_model_dir.join(get_base_file_name_for_models()),
        additional_files,
        version: model_info.version(),
        model_metadata,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn info_with_additional_files(files: &[&str]) -> ModelInfo {
        ModelInfo {
            model_file_path: PathBuf::from("/models/model.tflite"),
            additional_files: files.iter().map(PathBuf::from).collect(),
            version: 1,
            model_metadata: None,
        }
    }

    #[test]
    fn get_additional_file_with_base_name_finds_first_match() {
        let info = info_with_additional_files(&["a/vocab.txt", "b/vocab.txt", "other.bin"]);
        assert_eq!(
            Some(PathBuf::from("a/vocab.txt")),
            info.get_additional_file_with_base_name(OsStr::new("vocab.txt"))
        );
        assert_eq!(
            None,
            info.get_additional_file_with_base_name(OsStr::new("missing.txt"))
        );
    }

    #[test]
    fn base_name_matches_the_cpp_base_name() {
        // A trailing separator is removed first, so the base name is "b".
        assert_eq!(b"b", base_name_of(Path::new("a/b/")));
        assert_eq!(b"abc", base_name_of(Path::new("abc")));
        // Unlike Path::file_name, a final ".." or "." is kept.
        assert_eq!(b"..", base_name_of(Path::new("a/..")));
        assert_eq!(b".", base_name_of(Path::new("a/.")));
        assert_eq!(b"/", base_name_of(Path::new("/")));
        assert_eq!(b"", base_name_of(Path::new("")));
        let info = info_with_additional_files(&["x/.."]);
        assert_eq!(
            Some(PathBuf::from("x/..")),
            info.get_additional_file_with_base_name(OsStr::new(".."))
        );
    }
}
