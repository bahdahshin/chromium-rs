// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ash/file_suggest/file_suggest_util.h` and `.cc`.
//!
//! The C++ `std::string` fields hold bytes, so they are `Vec<u8>`. The C++
//! `std::u16string` is `Vec<u16>`.

use chromium_base::time::{Time, TimeDelta};
use std::path::{Path, PathBuf};

/// The prefix of a drive file suggestion id.
const DRIVE_FILE_SUGGESTION_PREFIX: &[u8] = b"zero_state_drive://";

/// The prefix of a local file suggestion id.
const LOCAL_FILE_SUGGESTION_PREFIX: &[u8] = b"zero_state_file://";

/// The number of days within which a file must be modified, or viewed, to be
/// a file suggestion.
const DEFAULT_MAX_RECENCY_IN_DAYS: i64 = 30;

/// Outcome of a call to `FileSuggestKeyedService::GetSuggestFileData()`. The
/// numbers are persisted to logs, so they are not reused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DriveSuggestValidationStatus {
    Ok = 0,
    DriveFsNotMounted = 1,
    NoResults = 2,
    PathLocationFailed = 3,
    AllFilesErrored = 4,
    DriveDisabled = 5,
}

impl DriveSuggestValidationStatus {
    /// The last status.
    pub const MAX_VALUE: Self = Self::DriveDisabled;
}

/// The types of the file suggestion data, in decreasing order of precedence.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileSuggestionType {
    /// The drive file suggestion.
    DriveFile,
    /// The local file suggestion.
    LocalFile,
}

/// The reason why a file is suggested.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileSuggestionJustificationType {
    /// The user recently viewed the file.
    Viewed,
    /// The file was recently modified, usually by another user.
    Modified,
    /// The file was recently modified by the current user.
    ModifiedByCurrentUser,
    /// The file was shared with the current user.
    Shared,
}

/// The callback that gets the suggestions, or `None` if there are none.
pub type GetSuggestFileDataCallback = Box<dyn FnOnce(&Option<Vec<FileSuggestData>>)>;

/// Returns the maximum time since a file was modified or viewed for the file to
/// be a file suggestion.
pub fn get_max_file_suggestion_recency() -> TimeDelta {
    TimeDelta::from_days(DEFAULT_MAX_RECENCY_IN_DAYS)
}

/// The data of one file suggested by `FileSuggestKeyedService`.
#[derive(Clone, Debug, PartialEq)]
pub struct FileSuggestData {
    /// The type of the suggested file, for example a drive file.
    pub r#type: FileSuggestionType,
    /// The path to the suggested file.
    pub file_path: PathBuf,
    /// The title of the file. It can contain path separators, which is why it
    /// is used instead of the file name in `file_path`.
    pub title: Option<Vec<u8>>,
    /// The suggestion id. It is calculated from `type` and `file_path`.
    pub id: Vec<u8>,
    /// The reason why the file is suggested.
    pub prediction_reason: Option<Vec<u16>>,
    /// When the file was last modified by the user.
    pub modified_time: Option<Time>,
    /// When the file was last viewed by the user.
    pub viewed_time: Option<Time>,
    /// When the file was shared with the user.
    pub shared_time: Option<Time>,
    /// Only set when `type` is [`FileSuggestionType::LocalFile`].
    pub score: Option<f32>,
    /// The drive file id of the file.
    pub drive_file_id: Option<Vec<u8>>,
    /// The custom icon url of the file.
    pub icon_url: Option<Vec<u8>>,
}

impl FileSuggestData {
    /// Creates the data. The id is calculated from `type` and `file_path`.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        new_type: FileSuggestionType,
        new_file_path: &Path,
        title: Option<Vec<u8>>,
        new_prediction_reason: Option<Vec<u16>>,
        modified_time: Option<Time>,
        viewed_time: Option<Time>,
        shared_time: Option<Time>,
        new_score: Option<f32>,
        drive_file_id: Option<Vec<u8>>,
        icon_url: Option<Vec<u8>>,
    ) -> Self {
        Self {
            r#type: new_type,
            file_path: new_file_path.to_path_buf(),
            title,
            id: calculate_suggestion_id(new_type, new_file_path),
            prediction_reason: new_prediction_reason,
            modified_time,
            viewed_time,
            shared_time,
            score: new_score,
            drive_file_id,
            icon_url,
        }
    }
}

/// Calculates the id of the file suggestion that `type` and `file_path` name:
/// the prefix of the type, then the bytes of the path.
pub fn calculate_suggestion_id(
    file_suggestion_type: FileSuggestionType,
    file_path: &Path,
) -> Vec<u8> {
    let prefix = match file_suggestion_type {
        FileSuggestionType::DriveFile => DRIVE_FILE_SUGGESTION_PREFIX,
        FileSuggestionType::LocalFile => LOCAL_FILE_SUGGESTION_PREFIX,
    };
    let mut id = prefix.to_vec();
    id.extend_from_slice(file_path.as_os_str().as_encoded_bytes());
    id
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn max_recency_is_thirty_days() {
        assert_eq!(get_max_file_suggestion_recency(), TimeDelta::from_days(30));
    }

    #[test]
    fn suggestion_id_has_prefix_and_path() {
        assert_eq!(
            calculate_suggestion_id(FileSuggestionType::DriveFile, Path::new("/a/b.txt")),
            b"zero_state_drive:///a/b.txt".to_vec()
        );
        assert_eq!(
            calculate_suggestion_id(FileSuggestionType::LocalFile, Path::new("/a/b.txt")),
            b"zero_state_file:///a/b.txt".to_vec()
        );
    }

    #[test]
    fn constructor_calculates_the_id() {
        let data = FileSuggestData::new(
            FileSuggestionType::LocalFile,
            Path::new("/home/user/doc"),
            Some(b"Doc title/with slash".to_vec()),
            Some(vec![u16::from(b'r')]),
            None,
            None,
            None,
            Some(0.5),
            None,
            None,
        );
        assert_eq!(data.id, b"zero_state_file:///home/user/doc".to_vec());
        assert_eq!(data.r#type, FileSuggestionType::LocalFile);
        assert_eq!(data.file_path, PathBuf::from("/home/user/doc"));
        assert_eq!(
            data.title.as_deref(),
            Some(b"Doc title/with slash".as_slice())
        );
        assert_eq!(data.score, Some(0.5));
        assert_eq!(data.prediction_reason, Some(vec![u16::from(b'r')]));

        let copy = data.clone();
        assert_eq!(copy, data);
    }

    #[test]
    fn validation_status_max_is_last() {
        assert_eq!(
            DriveSuggestValidationStatus::MAX_VALUE,
            DriveSuggestValidationStatus::DriveDisabled
        );
        assert_eq!(DriveSuggestValidationStatus::Ok as i32, 0);
        assert_eq!(DriveSuggestValidationStatus::DriveDisabled as i32, 5);
    }

    #[test]
    fn justification_types_are_distinct() {
        let all = [
            FileSuggestionJustificationType::Viewed,
            FileSuggestionJustificationType::Modified,
            FileSuggestionJustificationType::ModifiedByCurrentUser,
            FileSuggestionJustificationType::Shared,
        ];
        for (index, first) in all.iter().enumerate() {
            for (other_index, second) in all.iter().enumerate() {
                assert_eq!(first == second, index == other_index);
            }
        }
    }
}
