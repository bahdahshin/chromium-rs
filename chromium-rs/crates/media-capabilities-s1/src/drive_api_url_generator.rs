// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `google_apis/drive/drive_api_url_generator.h` and `.cc`.
//!
//! The C++ `base::StringPrintf` formats are `format!` strings, and the values
//! that the C++ escapes with `base::EscapePath` are escaped with the same
//! function. The copy constructor and the destructor are the derived `Clone`
//! and `Drop` of Rust. The `base_download_url_` member of the C++ class is
//! never set or read, so it is not kept.

use chromium_base::escape::escape_path;
use net_base_s1::url_util::append_or_replace_query_parameter;
use url_s2::gurl::GURL;

use crate::url_deps::UrlDeps;

/// The base URL for the thumbnail download server for production. The C++
/// `DriveApiUrlGenerator::kBaseThumbnailUrlForProduction`.
pub const BASE_THUMBNAIL_URL_FOR_PRODUCTION: &str = "https://lh3.googleusercontent.com";

/// Which files are listed. The C++ `google_apis::FilesListCorpora`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FilesListCorpora {
    /// `'default': The user's subscribed items.`
    Default,
    /// `'teamDrives': A Team Drive.`
    TeamDrive,
    /// `'default,allTeamDrives': All Team Drives and the user's subscribed items.`
    AllTeamDrives,
}

const DRIVE_V2_ABOUT_URL: &str = "drive/v2/about";
const DRIVE_V2_CHANGELIST_URL: &str = "drive/v2/changes";
const DRIVE_V2_START_PAGE_TOKEN_URL: &str = "drive/v2/changes/startPageToken";
const DRIVE_V2_FILES_URL: &str = "drive/v2/files";
const DRIVE_V2_FILE_URL_PREFIX: &str = "drive/v2/files/";
const DRIVE_V2_UPLOAD_NEW_FILE_URL: &str = "upload/drive/v2/files";
const DRIVE_V2_UPLOAD_EXISTING_FILE_URL_PREFIX: &str = "upload/drive/v2/files/";
const DRIVE_V2_BATCH_UPLOAD_URL: &str = "upload/drive";
const DRIVE_V2_TEAM_DRIVES_URL: &str = "drive/v2/teamdrives";
const INCLUDE_TEAM_DRIVE_ITEMS: &str = "includeTeamDriveItems";
const SUPPORTS_TEAM_DRIVES: &str = "supportsTeamDrives";
const CORPORA: &str = "corpora";
const CORPORA_ALL_TEAM_DRIVES: &str = "default,allTeamDrives";
const CORPORA_DEFAULT: &str = "default";
const CORPORA_TEAM_DRIVE: &str = "teamDrive";
const TEAM_DRIVE_ID: &str = "teamDriveId";

/// `AppendOrReplaceQueryParameter(url, name, value)`.
fn append(url: &GURL, name: &str, value: &str) -> GURL {
    append_or_replace_query_parameter(&UrlDeps, url, name, Some(value))
}

/// `AddResumableUploadParam()`.
fn add_resumable_upload_param(url: &GURL) -> GURL {
    append(url, "uploadType", "resumable")
}

/// `AddMultipartUploadParam()`.
fn add_multipart_upload_param(url: &GURL) -> GURL {
    append(url, "uploadType", "multipart")
}

/// `GetCorporaString()`.
fn get_corpora_string(corpora: FilesListCorpora) -> &'static str {
    match corpora {
        FilesListCorpora::Default => CORPORA_DEFAULT,
        FilesListCorpora::TeamDrive => CORPORA_TEAM_DRIVE,
        FilesListCorpora::AllTeamDrives => CORPORA_ALL_TEAM_DRIVES,
    }
}

/// Generates the URLs of the Drive API. The C++ `google_apis::DriveApiUrlGenerator`.
#[derive(Debug, Clone)]
pub struct DriveApiUrlGenerator {
    base_url: GURL,
    base_thumbnail_url: GURL,
}

impl DriveApiUrlGenerator {
    /// `DriveApiUrlGenerator(base_url, base_thumbnail_url)`. `base_url` is the
    /// path to the target drive api server. It is an injection point for a
    /// testing server.
    pub fn new(base_url: GURL, base_thumbnail_url: GURL) -> Self {
        Self {
            base_url,
            base_thumbnail_url,
        }
    }

    /// Returns a URL to invoke "About: get" method.
    pub fn get_about_get_url(&self) -> GURL {
        self.base_url
            .resolve(&UrlDeps, DRIVE_V2_ABOUT_URL.as_bytes())
    }

    /// Returns a URL to fetch a file metadata.
    pub fn get_files_get_url(&self, file_id: &str, embed_origin: &GURL) -> GURL {
        let mut url = self.resolve_file(file_id);
        url = append(&url, SUPPORTS_TEAM_DRIVES, "true");
        if !embed_origin.is_empty() {
            // Construct a valid serialized embed origin from an url, according to
            // WD-html5-20110525. Such string has to be built manually, since
            // GURL::spec() always adds the trailing slash. Moreover, ports are
            // currently not supported.
            debug_assert!(!embed_origin.has_port());
            debug_assert!(!embed_origin.has_path() || embed_origin.get_path() == b"/");
            // The canonical scheme and host of a valid URL are ASCII.
            let serialized_embed_origin = format!(
                "{}://{}",
                String::from_utf8_lossy(&embed_origin.get_scheme()),
                String::from_utf8_lossy(&embed_origin.get_host())
            );
            url = append(&url, "embedOrigin", &serialized_embed_origin);
        }
        url
    }

    /// Returns a URL to create a resource.
    pub fn get_files_insert_url(&self, visibility: &str) -> GURL {
        let mut url = self
            .base_url
            .resolve(&UrlDeps, DRIVE_V2_FILES_URL.as_bytes());
        url = append(&url, SUPPORTS_TEAM_DRIVES, "true");
        if !visibility.is_empty() {
            url = append(&url, "visibility", visibility);
        }
        url
    }

    /// Returns a URL to patch file metadata.
    pub fn get_files_patch_url(
        &self,
        file_id: &str,
        set_modified_date: bool,
        update_viewed_date: bool,
    ) -> GURL {
        let mut url = self.resolve_file(file_id);
        url = append(&url, SUPPORTS_TEAM_DRIVES, "true");
        // setModifiedDate is "false" by default.
        if set_modified_date {
            url = append(&url, "setModifiedDate", "true");
        }
        // updateViewedDate is "true" by default.
        if !update_viewed_date {
            url = append(&url, "updateViewedDate", "false");
        }
        url
    }

    /// Returns a URL to copy a resource specified by `file_id`.
    pub fn get_files_copy_url(&self, file_id: &str, visibility: &str) -> GURL {
        let mut url = self.base_url.resolve(
            &UrlDeps,
            format!("drive/v2/files/{}/copy", escape_path(file_id.as_bytes())).as_bytes(),
        );
        url = append(&url, SUPPORTS_TEAM_DRIVES, "true");
        if !visibility.is_empty() {
            url = append(&url, "visibility", visibility);
        }
        url
    }

    /// Returns a URL to fetch file list.
    pub fn get_files_list_url(
        &self,
        max_results: i32,
        page_token: &str,
        corpora: FilesListCorpora,
        team_drive_id: &str,
        q: &str,
    ) -> GURL {
        let mut url = self
            .base_url
            .resolve(&UrlDeps, DRIVE_V2_FILES_URL.as_bytes());
        url = append(&url, SUPPORTS_TEAM_DRIVES, "true");
        url = append(&url, INCLUDE_TEAM_DRIVE_ITEMS, "true");
        url = append(&url, CORPORA, get_corpora_string(corpora));
        if !team_drive_id.is_empty() {
            url = append(&url, TEAM_DRIVE_ID, team_drive_id);
        }
        // maxResults is 100 by default.
        if max_results != 100 {
            url = append(&url, "maxResults", &max_results.to_string());
        }
        if !page_token.is_empty() {
            url = append(&url, "pageToken", page_token);
        }
        if !q.is_empty() {
            url = append(&url, "q", q);
        }
        url
    }

    /// Returns a URL to delete a resource with the given `file_id`.
    pub fn get_files_delete_url(&self, file_id: &str) -> GURL {
        let url = self.resolve_file(file_id);
        append(&url, SUPPORTS_TEAM_DRIVES, "true")
    }

    /// Returns a URL to trash a resource with the given `file_id`.
    pub fn get_files_trash_url(&self, file_id: &str) -> GURL {
        let url = self.base_url.resolve(
            &UrlDeps,
            format!("drive/v2/files/{}/trash", escape_path(file_id.as_bytes())).as_bytes(),
        );
        append(&url, SUPPORTS_TEAM_DRIVES, "true")
    }

    /// Returns a URL to invoke "TeamDrives: list" method.
    pub fn get_team_drive_list_url(&self, max_results: i32, page_token: &str) -> GURL {
        let mut url = self
            .base_url
            .resolve(&UrlDeps, DRIVE_V2_TEAM_DRIVES_URL.as_bytes());
        // maxResults is 10 by default.
        if max_results != 10 {
            url = append(&url, "maxResults", &max_results.to_string());
        }
        if !page_token.is_empty() {
            url = append(&url, "pageToken", page_token);
        }
        url
    }

    /// Returns a URL to fetch a list of changes.
    pub fn get_changes_list_url(
        &self,
        include_deleted: bool,
        max_results: i32,
        page_token: &str,
        start_change_id: i64,
        team_drive_id: &str,
    ) -> GURL {
        debug_assert!(start_change_id >= 0);
        let mut url = self
            .base_url
            .resolve(&UrlDeps, DRIVE_V2_CHANGELIST_URL.as_bytes());
        url = append(&url, SUPPORTS_TEAM_DRIVES, "true");
        url = append(&url, INCLUDE_TEAM_DRIVE_ITEMS, "true");
        if !team_drive_id.is_empty() {
            url = append(&url, TEAM_DRIVE_ID, team_drive_id);
        }
        // includeDeleted is "true" by default.
        if !include_deleted {
            url = append(&url, "includeDeleted", "false");
        }
        // maxResults is "100" by default.
        if max_results != 100 {
            url = append(&url, "maxResults", &max_results.to_string());
        }
        if !page_token.is_empty() {
            url = append(&url, "pageToken", page_token);
        }
        if start_change_id > 0 {
            url = append(&url, "startChangeId", &start_change_id.to_string());
        }
        url
    }

    /// Returns a URL to add a resource to a directory with `file_id`.
    pub fn get_children_insert_url(&self, file_id: &str) -> GURL {
        let url = self.base_url.resolve(
            &UrlDeps,
            format!(
                "drive/v2/files/{}/children",
                escape_path(file_id.as_bytes())
            )
            .as_bytes(),
        );
        append(&url, SUPPORTS_TEAM_DRIVES, "true")
    }

    /// Returns a URL to remove a resource with `child_id` from a directory with
    /// `folder_id`.
    pub fn get_children_delete_url(&self, child_id: &str, folder_id: &str) -> GURL {
        self.base_url.resolve(
            &UrlDeps,
            format!(
                "drive/v2/files/{}/children/{}",
                escape_path(folder_id.as_bytes()),
                escape_path(child_id.as_bytes())
            )
            .as_bytes(),
        )
    }

    /// Returns a URL to initiate "resumable upload" of a new file that uploads
    /// chunked data by multiple HTTP posts.
    pub fn get_initiate_upload_new_file_url(&self, set_modified_date: bool) -> GURL {
        let mut url = add_resumable_upload_param(
            &self
                .base_url
                .resolve(&UrlDeps, DRIVE_V2_UPLOAD_NEW_FILE_URL.as_bytes()),
        );
        url = append(&url, SUPPORTS_TEAM_DRIVES, "true");
        // setModifiedDate is "false" by default.
        if set_modified_date {
            url = append(&url, "setModifiedDate", "true");
        }
        url
    }

    /// Returns a URL to initiate "resumable upload" of an existing file specified
    /// by `resource_id` that uploads chunked data by multiple HTTP posts.
    pub fn get_initiate_upload_existing_file_url(
        &self,
        resource_id: &str,
        set_modified_date: bool,
    ) -> GURL {
        let mut url = self.resolve_upload_existing_file(resource_id);
        url = add_resumable_upload_param(&url);
        url = append(&url, SUPPORTS_TEAM_DRIVES, "true");
        // setModifiedDate is "false" by default.
        if set_modified_date {
            url = append(&url, "setModifiedDate", "true");
        }
        url
    }

    /// Returns a URL for "multipart upload" of a new file that sends both metadata
    /// and file content in a single HTTP post.
    pub fn get_multipart_upload_new_file_url(
        &self,
        set_modified_date: bool,
        convert: bool,
    ) -> GURL {
        let mut url = add_multipart_upload_param(
            &self
                .base_url
                .resolve(&UrlDeps, DRIVE_V2_UPLOAD_NEW_FILE_URL.as_bytes()),
        );
        url = append(&url, SUPPORTS_TEAM_DRIVES, "true");
        // setModifiedDate is "false" by default.
        if set_modified_date {
            url = append(&url, "setModifiedDate", "true");
        }
        if convert {
            url = append(&url, "convert", "true");
        }
        url
    }

    /// Returns a URL for "multipart upload" of an existing file specified by
    /// `resource_id` that sends both metadata and file content in a single HTTP
    /// post.
    pub fn get_multipart_upload_existing_file_url(
        &self,
        resource_id: &str,
        set_modified_date: bool,
    ) -> GURL {
        let mut url = self.resolve_upload_existing_file(resource_id);
        url = add_multipart_upload_param(&url);
        url = append(&url, SUPPORTS_TEAM_DRIVES, "true");
        // setModifiedDate is "false" by default.
        if set_modified_date {
            url = append(&url, "setModifiedDate", "true");
        }
        url
    }

    /// Generates a URL for downloading a file.
    pub fn generate_download_file_url(&self, resource_id: &str) -> GURL {
        let url = self.base_url.resolve(
            &UrlDeps,
            format!(
                "drive/v2/files/{}?alt=media",
                escape_path(resource_id.as_bytes())
            )
            .as_bytes(),
        );
        append(&url, SUPPORTS_TEAM_DRIVES, "true")
    }

    /// Generates a URL for adding permissions.
    pub fn get_permissions_insert_url(&self, resource_id: &str) -> GURL {
        let url = self.base_url.resolve(
            &UrlDeps,
            format!(
                "drive/v2/files/{}/permissions",
                escape_path(resource_id.as_bytes())
            )
            .as_bytes(),
        );
        append(&url, SUPPORTS_TEAM_DRIVES, "true")
    }

    /// Generates a URL for a thumbnail with specified dimensions. `crop` is true
    /// to get a cropped thumbnail in the dimensions.
    pub fn get_thumbnail_url(
        &self,
        resource_id: &str,
        width: i32,
        height: i32,
        crop: bool,
    ) -> GURL {
        self.base_thumbnail_url.resolve(
            &UrlDeps,
            format!(
                "d/{}=w{}-h{}{}",
                escape_path(resource_id.as_bytes()),
                width,
                height,
                if crop { "-c" } else { "" }
            )
            .as_bytes(),
        )
    }

    /// Generates a URL for batch upload.
    pub fn get_batch_upload_url(&self) -> GURL {
        let url = self
            .base_url
            .resolve(&UrlDeps, DRIVE_V2_BATCH_UPLOAD_URL.as_bytes());
        append(&url, SUPPORTS_TEAM_DRIVES, "true")
    }

    /// Returns a URL for the start page token for a `team_drive`. `team_drive` may
    /// be empty, in which case the start page token is for the user's changes.
    pub fn get_start_page_token_url(&self, team_drive: &str) -> GURL {
        let mut url = self
            .base_url
            .resolve(&UrlDeps, DRIVE_V2_START_PAGE_TOKEN_URL.as_bytes());
        url = append(&url, SUPPORTS_TEAM_DRIVES, "true");
        if !team_drive.is_empty() {
            url = append(&url, TEAM_DRIVE_ID, team_drive);
        }
        url
    }

    /// `base_url_.Resolve(kDriveV2FileUrlPrefix + base::EscapePath(file_id))`.
    fn resolve_file(&self, file_id: &str) -> GURL {
        self.base_url.resolve(
            &UrlDeps,
            format!(
                "{DRIVE_V2_FILE_URL_PREFIX}{}",
                escape_path(file_id.as_bytes())
            )
            .as_bytes(),
        )
    }

    /// `base_url_.Resolve(kDriveV2UploadExistingFileUrlPrefix + base::EscapePath(resource_id))`.
    fn resolve_upload_existing_file(&self, resource_id: &str) -> GURL {
        self.base_url.resolve(
            &UrlDeps,
            format!(
                "{DRIVE_V2_UPLOAD_EXISTING_FILE_URL_PREFIX}{}",
                escape_path(resource_id.as_bytes())
            )
            .as_bytes(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BASE_URL_FOR_TESTING: &str = "https://www.example.com";
    const BASE_THUMBNAIL_URL_FOR_TESTING: &str = "https://thumbnail.example.com";

    fn generator() -> DriveApiUrlGenerator {
        DriveApiUrlGenerator::new(
            url_parse_s1::gurl(BASE_URL_FOR_TESTING),
            url_parse_s1::gurl(BASE_THUMBNAIL_URL_FOR_TESTING),
        )
    }

    fn spec(url: &GURL) -> String {
        String::from_utf8_lossy(url.spec()).into_owned()
    }

    #[test]
    fn get_about_get_url() {
        assert_eq!(
            spec(&generator().get_about_get_url()),
            "https://www.example.com/drive/v2/about"
        );
    }

    #[test]
    fn get_files_get_url() {
        let url_generator = generator();
        let no_origin = GURL::default();
        // |file_id| should be embedded into the url.
        assert_eq!(
            spec(&url_generator.get_files_get_url("0ADK06pfg", &no_origin)),
            "https://www.example.com/drive/v2/files/0ADK06pfg?supportsTeamDrives=true"
        );
        assert_eq!(
            spec(&url_generator.get_files_get_url("0Bz0bd074", &no_origin)),
            "https://www.example.com/drive/v2/files/0Bz0bd074?supportsTeamDrives=true"
        );
        assert_eq!(
            spec(&url_generator.get_files_get_url("file:file_id", &no_origin)),
            "https://www.example.com/drive/v2/files/file%3Afile_id?supportsTeamDrives=true"
        );
    }

    #[test]
    fn get_files_get_url_with_embed_origin() {
        let url_generator = generator();
        let origin = url_parse_s1::gurl("https://embed.example.com/");
        assert_eq!(
            spec(&url_generator.get_files_get_url("0ADK06pfg", &origin)),
            "https://www.example.com/drive/v2/files/0ADK06pfg\
             ?supportsTeamDrives=true&embedOrigin=https%3A%2F%2Fembed.example.com"
        );
    }

    #[test]
    fn get_files_insert_url() {
        let url_generator = generator();
        assert_eq!(
            spec(&url_generator.get_files_insert_url("")),
            "https://www.example.com/drive/v2/files?supportsTeamDrives=true"
        );
        assert_eq!(
            spec(&url_generator.get_files_insert_url("DEFAULT")),
            "https://www.example.com/drive/v2/files?supportsTeamDrives=true&visibility=DEFAULT"
        );
        assert_eq!(
            spec(&url_generator.get_files_insert_url("PRIVATE")),
            "https://www.example.com/drive/v2/files?supportsTeamDrives=true&visibility=PRIVATE"
        );
    }

    #[test]
    fn get_file_patch_url() {
        // (set_modified_date, update_viewed_date, expected query)
        let patterns = [
            (false, true, ""),
            (true, true, "&setModifiedDate=true"),
            (false, false, "&updateViewedDate=false"),
            (true, false, "&setModifiedDate=true&updateViewedDate=false"),
        ];
        let url_generator = generator();
        for (set_modified_date, update_viewed_date, expected_query) in patterns {
            assert_eq!(
                spec(&url_generator.get_files_patch_url(
                    "0ADK06pfg",
                    set_modified_date,
                    update_viewed_date
                )),
                format!(
                    "https://www.example.com/drive/v2/files/0ADK06pfg?supportsTeamDrives=true{expected_query}"
                )
            );
            assert_eq!(
                spec(&url_generator.get_files_patch_url(
                    "0Bz0bd074",
                    set_modified_date,
                    update_viewed_date
                )),
                format!(
                    "https://www.example.com/drive/v2/files/0Bz0bd074?supportsTeamDrives=true{expected_query}"
                )
            );
            assert_eq!(
                spec(&url_generator.get_files_patch_url(
                    "file:file_id",
                    set_modified_date,
                    update_viewed_date
                )),
                format!(
                    "https://www.example.com/drive/v2/files/file%3Afile_id?supportsTeamDrives=true{expected_query}"
                )
            );
        }
    }

    #[test]
    fn get_files_copy_url() {
        let url_generator = generator();
        assert_eq!(
            spec(&url_generator.get_files_copy_url("0ADK06pfg", "")),
            "https://www.example.com/drive/v2/files/0ADK06pfg/copy?supportsTeamDrives=true"
        );
        assert_eq!(
            spec(&url_generator.get_files_copy_url("0Bz0bd074", "")),
            "https://www.example.com/drive/v2/files/0Bz0bd074/copy?supportsTeamDrives=true"
        );
        assert_eq!(
            spec(&url_generator.get_files_copy_url("file:file_id", "")),
            "https://www.example.com/drive/v2/files/file%3Afile_id/copy?supportsTeamDrives=true"
        );
        assert_eq!(
            spec(&url_generator.get_files_copy_url("0Bz0bd074", "DEFAULT")),
            "https://www.example.com/drive/v2/files/0Bz0bd074/copy\
             ?supportsTeamDrives=true&visibility=DEFAULT"
        );
        assert_eq!(
            spec(&url_generator.get_files_copy_url("file:file_id", "PRIVATE")),
            "https://www.example.com/drive/v2/files/file%3Afile_id/copy\
             ?supportsTeamDrives=true&visibility=PRIVATE"
        );
    }

    #[test]
    fn get_files_list_url() {
        // (max_results, page_token, q, expected query)
        let patterns = [
            (100, "", "", ""),
            (150, "", "", "maxResults=150"),
            (10, "", "", "maxResults=10"),
            (100, "token", "", "pageToken=token"),
            (150, "token", "", "maxResults=150&pageToken=token"),
            (10, "token", "", "maxResults=10&pageToken=token"),
            (100, "", "query", "q=query"),
            (150, "", "query", "maxResults=150&q=query"),
            (10, "", "query", "maxResults=10&q=query"),
            (100, "token", "query", "pageToken=token&q=query"),
            (
                150,
                "token",
                "query",
                "maxResults=150&pageToken=token&q=query",
            ),
            (
                10,
                "token",
                "query",
                "maxResults=10&pageToken=token&q=query",
            ),
        ];
        let prefix = "https://www.example.com/drive/v2/files?supportsTeamDrives=true&\
                      includeTeamDriveItems=true&corpora=default%2CallTeamDrives";
        let url_generator = generator();
        for (max_results, page_token, q, expected_query) in patterns {
            let separator = if expected_query.is_empty() { "" } else { "&" };
            assert_eq!(
                spec(&url_generator.get_files_list_url(
                    max_results,
                    page_token,
                    FilesListCorpora::AllTeamDrives,
                    "",
                    q
                )),
                format!("{prefix}{separator}{expected_query}")
            );
        }
        assert_eq!(
            spec(&url_generator.get_files_list_url(
                100,
                "",
                FilesListCorpora::TeamDrive,
                "TheTeamDriveId",
                "query"
            )),
            "https://www.example.com/drive/v2/files?supportsTeamDrives=true&\
             includeTeamDriveItems=true&corpora=teamDrive&\
             teamDriveId=TheTeamDriveId&q=query"
        );
        // includeTeamDriveItems should be true for default corpora, so that a file
        // that is shared individually is listed for users who are not member of the
        // Team Drive which owns the file.
        assert_eq!(
            spec(&url_generator.get_files_list_url(100, "", FilesListCorpora::Default, "", "")),
            "https://www.example.com/drive/v2/files?supportsTeamDrives=true&\
             includeTeamDriveItems=true&corpora=default"
        );
    }

    #[test]
    fn get_files_delete_url() {
        let url_generator = generator();
        assert_eq!(
            spec(&url_generator.get_files_delete_url("0ADK06pfg")),
            "https://www.example.com/drive/v2/files/0ADK06pfg?supportsTeamDrives=true"
        );
        assert_eq!(
            spec(&url_generator.get_files_delete_url("0Bz0bd074")),
            "https://www.example.com/drive/v2/files/0Bz0bd074?supportsTeamDrives=true"
        );
        assert_eq!(
            spec(&url_generator.get_files_delete_url("file:file_id")),
            "https://www.example.com/drive/v2/files/file%3Afile_id?supportsTeamDrives=true"
        );
    }

    #[test]
    fn get_files_trash_url() {
        let url_generator = generator();
        assert_eq!(
            spec(&url_generator.get_files_trash_url("0ADK06pfg")),
            "https://www.example.com/drive/v2/files/0ADK06pfg/trash?supportsTeamDrives=true"
        );
        assert_eq!(
            spec(&url_generator.get_files_trash_url("0Bz0bd074")),
            "https://www.example.com/drive/v2/files/0Bz0bd074/trash?supportsTeamDrives=true"
        );
        assert_eq!(
            spec(&url_generator.get_files_trash_url("file:file_id")),
            "https://www.example.com/drive/v2/files/file%3Afile_id/trash?supportsTeamDrives=true"
        );
    }

    #[test]
    fn get_changes_list_url() {
        // (include_deleted, max_results, page_token, start_change_id, expected query)
        let patterns: [(bool, i32, &str, i64, &str); 24] = [
            (true, 100, "", 0, ""),
            (false, 100, "", 0, "includeDeleted=false"),
            (true, 150, "", 0, "maxResults=150"),
            (false, 150, "", 0, "includeDeleted=false&maxResults=150"),
            (true, 10, "", 0, "maxResults=10"),
            (false, 10, "", 0, "includeDeleted=false&maxResults=10"),
            (true, 100, "token", 0, "pageToken=token"),
            (
                false,
                100,
                "token",
                0,
                "includeDeleted=false&pageToken=token",
            ),
            (true, 150, "token", 0, "maxResults=150&pageToken=token"),
            (
                false,
                150,
                "token",
                0,
                "includeDeleted=false&maxResults=150&pageToken=token",
            ),
            (true, 10, "token", 0, "maxResults=10&pageToken=token"),
            (
                false,
                10,
                "token",
                0,
                "includeDeleted=false&maxResults=10&pageToken=token",
            ),
            (true, 100, "", 12345, "startChangeId=12345"),
            (
                false,
                100,
                "",
                12345,
                "includeDeleted=false&startChangeId=12345",
            ),
            (true, 150, "", 12345, "maxResults=150&startChangeId=12345"),
            (
                false,
                150,
                "",
                12345,
                "includeDeleted=false&maxResults=150&startChangeId=12345",
            ),
            (true, 10, "", 12345, "maxResults=10&startChangeId=12345"),
            (
                false,
                10,
                "",
                12345,
                "includeDeleted=false&maxResults=10&startChangeId=12345",
            ),
            (
                true,
                100,
                "token",
                12345,
                "pageToken=token&startChangeId=12345",
            ),
            (
                false,
                100,
                "token",
                12345,
                "includeDeleted=false&pageToken=token&startChangeId=12345",
            ),
            (
                true,
                150,
                "token",
                12345,
                "maxResults=150&pageToken=token&startChangeId=12345",
            ),
            (
                false,
                150,
                "token",
                12345,
                "includeDeleted=false&maxResults=150&pageToken=token&startChangeId=12345",
            ),
            (
                true,
                10,
                "token",
                12345,
                "maxResults=10&pageToken=token&startChangeId=12345",
            ),
            (
                false,
                10,
                "token",
                12345,
                "includeDeleted=false&maxResults=10&pageToken=token&startChangeId=12345",
            ),
        ];
        let prefix = "https://www.example.com/drive/v2/changes?\
                      supportsTeamDrives=true&includeTeamDriveItems=true";
        let url_generator = generator();
        for (include_deleted, max_results, page_token, start_change_id, expected_query) in patterns
        {
            let separator = if expected_query.is_empty() { "" } else { "&" };
            assert_eq!(
                spec(&url_generator.get_changes_list_url(
                    include_deleted,
                    max_results,
                    page_token,
                    start_change_id,
                    ""
                )),
                format!("{prefix}{separator}{expected_query}")
            );
        }
        assert_eq!(
            spec(&url_generator.get_changes_list_url(true, 100, "", 0, "TEAM_DRIVE_ID")),
            format!("{prefix}&teamDriveId=TEAM_DRIVE_ID")
        );
    }

    #[test]
    fn get_children_insert_url() {
        let url_generator = generator();
        assert_eq!(
            spec(&url_generator.get_children_insert_url("0ADK06pfg")),
            "https://www.example.com/drive/v2/files/0ADK06pfg/children?supportsTeamDrives=true"
        );
        assert_eq!(
            spec(&url_generator.get_children_insert_url("0Bz0bd074")),
            "https://www.example.com/drive/v2/files/0Bz0bd074/children?supportsTeamDrives=true"
        );
        assert_eq!(
            spec(&url_generator.get_children_insert_url("file:folder_id")),
            "https://www.example.com/drive/v2/files/file%3Afolder_id/children\
             ?supportsTeamDrives=true"
        );
    }

    #[test]
    fn get_children_delete_url() {
        let url_generator = generator();
        assert_eq!(
            spec(&url_generator.get_children_delete_url("0Bz0bd074", "0ADK06pfg")),
            "https://www.example.com/drive/v2/files/0ADK06pfg/children/0Bz0bd074"
        );
        assert_eq!(
            spec(&url_generator.get_children_delete_url("0ADK06pfg", "0Bz0bd074")),
            "https://www.example.com/drive/v2/files/0Bz0bd074/children/0ADK06pfg"
        );
        assert_eq!(
            spec(&url_generator.get_children_delete_url("file:child_id", "file:folder_id")),
            "https://www.example.com/drive/v2/files/file%3Afolder_id/children/file%3Achild_id"
        );
    }

    #[test]
    fn get_initiate_upload_new_file_url() {
        let url_generator = generator();
        assert_eq!(
            spec(&url_generator.get_initiate_upload_new_file_url(false)),
            "https://www.example.com/upload/drive/v2/files?uploadType=resumable\
             &supportsTeamDrives=true"
        );
        assert_eq!(
            spec(&url_generator.get_initiate_upload_new_file_url(true)),
            "https://www.example.com/upload/drive/v2/files?uploadType=resumable\
             &supportsTeamDrives=true&setModifiedDate=true"
        );
    }

    #[test]
    fn get_initiate_upload_existing_file_url() {
        let url_generator = generator();
        // |resource_id| should be embedded into the url.
        assert_eq!(
            spec(&url_generator.get_initiate_upload_existing_file_url("0ADK06pfg", false)),
            "https://www.example.com/upload/drive/v2/files/0ADK06pfg\
             ?uploadType=resumable&supportsTeamDrives=true"
        );
        assert_eq!(
            spec(&url_generator.get_initiate_upload_existing_file_url("0Bz0bd074", false)),
            "https://www.example.com/upload/drive/v2/files/0Bz0bd074\
             ?uploadType=resumable&supportsTeamDrives=true"
        );
        assert_eq!(
            spec(&url_generator.get_initiate_upload_existing_file_url("file:file_id", false)),
            "https://www.example.com/upload/drive/v2/files/file%3Afile_id\
             ?uploadType=resumable&supportsTeamDrives=true"
        );
        assert_eq!(
            spec(&url_generator.get_initiate_upload_existing_file_url("file:file_id", true)),
            "https://www.example.com/upload/drive/v2/files/file%3Afile_id\
             ?uploadType=resumable&supportsTeamDrives=true&setModifiedDate=true"
        );
    }

    #[test]
    fn get_multipart_upload_new_file_url() {
        let url_generator = generator();
        assert_eq!(
            spec(&url_generator.get_multipart_upload_new_file_url(false, false)),
            "https://www.example.com/upload/drive/v2/files?uploadType=multipart\
             &supportsTeamDrives=true"
        );
        assert_eq!(
            spec(&url_generator.get_multipart_upload_new_file_url(true, false)),
            "https://www.example.com/upload/drive/v2/files?uploadType=multipart&\
             supportsTeamDrives=true&setModifiedDate=true"
        );
        assert_eq!(
            spec(&url_generator.get_multipart_upload_new_file_url(false, true)),
            "https://www.example.com/upload/drive/v2/files?uploadType=multipart&\
             supportsTeamDrives=true&convert=true"
        );
        assert_eq!(
            spec(&url_generator.get_multipart_upload_new_file_url(true, true)),
            "https://www.example.com/upload/drive/v2/files?uploadType=multipart&\
             supportsTeamDrives=true&setModifiedDate=true&convert=true"
        );
    }

    #[test]
    fn get_multipart_upload_existing_file_url() {
        let url_generator = generator();
        // |resource_id| should be embedded into the url.
        assert_eq!(
            spec(&url_generator.get_multipart_upload_existing_file_url("0ADK06pfg", false)),
            "https://www.example.com/upload/drive/v2/files/0ADK06pfg\
             ?uploadType=multipart&supportsTeamDrives=true"
        );
        assert_eq!(
            spec(&url_generator.get_multipart_upload_existing_file_url("0Bz0bd074", false)),
            "https://www.example.com/upload/drive/v2/files/0Bz0bd074\
             ?uploadType=multipart&supportsTeamDrives=true"
        );
        assert_eq!(
            spec(&url_generator.get_multipart_upload_existing_file_url("file:file_id", false)),
            "https://www.example.com/upload/drive/v2/files/file%3Afile_id\
             ?uploadType=multipart&supportsTeamDrives=true"
        );
        assert_eq!(
            spec(&url_generator.get_multipart_upload_existing_file_url("file:file_id", true)),
            "https://www.example.com/upload/drive/v2/files/file%3Afile_id\
             ?uploadType=multipart&supportsTeamDrives=true&setModifiedDate=true"
        );
    }

    #[test]
    fn generate_download_file_url() {
        let url_generator = generator();
        assert_eq!(
            spec(&url_generator.generate_download_file_url("resourceId")),
            "https://www.example.com/drive/v2/files/resourceId?alt=media&supportsTeamDrives=true"
        );
        assert_eq!(
            spec(&url_generator.generate_download_file_url("file:resourceId")),
            "https://www.example.com/drive/v2/files/file%3AresourceId?alt=media\
             &supportsTeamDrives=true"
        );
    }

    #[test]
    fn generate_permissions_insert_url() {
        assert_eq!(
            spec(&generator().get_permissions_insert_url("0ADK06pfg")),
            "https://www.example.com/drive/v2/files/0ADK06pfg/permissions?supportsTeamDrives=true"
        );
    }

    #[test]
    fn generate_thumbnail_url() {
        let url_generator = generator();
        assert_eq!(
            spec(&url_generator.get_thumbnail_url("0ADK06pfg", 500, 480, false)),
            "https://thumbnail.example.com/d/0ADK06pfg=w500-h480"
        );
        assert_eq!(
            spec(&url_generator.get_thumbnail_url("0ADK06pfg", 360, 380, true)),
            "https://thumbnail.example.com/d/0ADK06pfg=w360-h380-c"
        );
    }

    #[test]
    fn batch_upload_url() {
        assert_eq!(
            spec(&generator().get_batch_upload_url()),
            "https://www.example.com/upload/drive?supportsTeamDrives=true"
        );
    }

    #[test]
    fn generate_team_drive_list_url() {
        let url_generator = generator();
        assert_eq!(
            spec(&url_generator.get_team_drive_list_url(10, "")),
            "https://www.example.com/drive/v2/teamdrives"
        );
        assert_eq!(
            spec(&url_generator.get_team_drive_list_url(100, "")),
            "https://www.example.com/drive/v2/teamdrives?maxResults=100"
        );
        assert_eq!(
            spec(&url_generator.get_team_drive_list_url(100, "theToken")),
            "https://www.example.com/drive/v2/teamdrives?maxResults=100&pageToken=theToken"
        );
    }

    #[test]
    fn generate_start_page_token_url() {
        let url_generator = generator();
        assert_eq!(
            spec(&url_generator.get_start_page_token_url("")),
            "https://www.example.com/drive/v2/changes/startPageToken?supportsTeamDrives=true"
        );
        assert_eq!(
            spec(&url_generator.get_start_page_token_url("team_drive_id")),
            "https://www.example.com/drive/v2/changes/startPageToken?supportsTeamDrives=true\
             &teamDriveId=team_drive_id"
        );
    }
}
