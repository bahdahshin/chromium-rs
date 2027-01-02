// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/browser/download/save_types.{h,cc}`: the identifiers of
//! save packages and save items, and the create info of a save file.

use content_public_s4::id_type::IdType32;
use net_base_s6::file_path::FilePath;
use std::collections::HashMap;
use url_s2::gurl::GURL;

/// Tag of [`SavePackageId`]. `SavePackage` is a class of another slice.
#[derive(Debug)]
pub struct SavePackage;

/// Tag of [`SaveItemId`]. `SaveItem` is a class of another slice.
#[derive(Debug)]
pub struct SaveItem;

/// `base::IdType32<SavePackage>`.
pub type SavePackageId = IdType32<SavePackage>;

/// `base::IdType32<SaveItem>`.
pub type SaveItemId = IdType32<SaveItem>;

/// `FinalNamesMap`: the final file name of each save item. The C++ is an
/// unordered map, so the iteration order is not visible and a `HashMap` is
/// used.
pub type FinalNamesMap = HashMap<SaveItemId, FilePath>;

/// The `quarantine_callback` of [`SaveFileCreateInfo`], `base::OnceCallback<void(const GURL&)>`.
pub type QuarantineCallback = Box<dyn FnOnce(&GURL)>;

/// `SaveFileCreateInfo::SaveFileSource`, with the values of the C++ enum.
#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SaveFileSource {
    /// `SAVE_FILE_FROM_UNKNOWN`.
    Unknown = -1,
    /// `SAVE_FILE_FROM_NET`.
    FromNet = 0,
    /// `SAVE_FILE_FROM_DOM`.
    FromDom = 1,
}

/// `SaveFileCreateInfo`: what the browser needs to create a saved file.
pub struct SaveFileCreateInfo {
    pub path: FilePath,
    pub url: GURL,
    pub final_url: GURL,
    pub save_item_id: SaveItemId,
    pub save_package_id: SavePackageId,
    pub render_process_id: i32,
    pub render_frame_routing_id: i32,
    /// The `Content-Disposition` header. It is a header value, so it is kept
    /// as bytes.
    pub content_disposition: Vec<u8>,
    pub save_source: SaveFileSource,
    /// `quarantine_callback`. It is empty when the info is made, and a copy
    /// does not take it over.
    pub quarantine_callback: Option<QuarantineCallback>,
}

impl SaveFileCreateInfo {
    /// `SaveFileCreateInfo(path, url, ...)`: a file that is saved from the
    /// DOM or the network with a known path. `final_url` is `url`, and the
    /// content disposition is empty.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        path: FilePath,
        url: GURL,
        save_item_id: SaveItemId,
        save_package_id: SavePackageId,
        render_process_id: i32,
        render_frame_routing_id: i32,
        save_source: SaveFileSource,
    ) -> Self {
        Self {
            path,
            final_url: url.clone(),
            url,
            save_item_id,
            save_package_id,
            render_process_id,
            render_frame_routing_id,
            content_disposition: Vec::new(),
            save_source,
            quarantine_callback: None,
        }
    }

    /// `SaveFileCreateInfo(url, final_url, ..., content_disposition)`: a
    /// file that is fetched from the network. The path is empty and the
    /// source is `SaveFileSource::FromNet`.
    #[allow(clippy::too_many_arguments)]
    pub fn new_from_net(
        url: GURL,
        final_url: GURL,
        save_item_id: SaveItemId,
        save_package_id: SavePackageId,
        render_process_id: i32,
        render_frame_routing_id: i32,
        content_disposition: Vec<u8>,
    ) -> Self {
        Self {
            path: FilePath::default(),
            url,
            final_url,
            save_item_id,
            save_package_id,
            render_process_id,
            render_frame_routing_id,
            content_disposition,
            save_source: SaveFileSource::FromNet,
            quarantine_callback: None,
        }
    }
}

impl Clone for SaveFileCreateInfo {
    /// The copy constructor. It copies every field except
    /// `quarantine_callback`, which the copy leaves empty, as the C++ does.
    fn clone(&self) -> Self {
        Self {
            path: self.path.clone(),
            url: self.url.clone(),
            final_url: self.final_url.clone(),
            save_item_id: self.save_item_id,
            save_package_id: self.save_package_id,
            render_process_id: self.render_process_id,
            render_frame_routing_id: self.render_frame_routing_id,
            content_disposition: self.content_disposition.clone(),
            save_source: self.save_source,
            quarantine_callback: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn url(spec: &str) -> GURL {
        url_parse_s1::gurl(spec)
    }

    #[test]
    fn path_constructor_sets_final_url_to_url() {
        let info = SaveFileCreateInfo::new(
            FilePath::new(b"/tmp/a.html".to_vec()),
            url("https://a.com/"),
            SaveItemId::from_unsafe_value(3),
            SavePackageId::from_unsafe_value(4),
            5,
            6,
            SaveFileSource::FromDom,
        );
        assert_eq!(info.path.value(), b"/tmp/a.html");
        assert_eq!(info.url, info.final_url);
        assert_eq!(info.save_item_id.get_unsafe_value(), 3);
        assert_eq!(info.save_package_id.get_unsafe_value(), 4);
        assert_eq!(info.render_process_id, 5);
        assert_eq!(info.render_frame_routing_id, 6);
        assert!(info.content_disposition.is_empty());
        assert_eq!(info.save_source, SaveFileSource::FromDom);
        assert!(info.quarantine_callback.is_none());
    }

    #[test]
    fn net_constructor_keeps_both_urls_and_the_disposition() {
        let info = SaveFileCreateInfo::new_from_net(
            url("https://a.com/x"),
            url("https://b.com/y"),
            SaveItemId::from_unsafe_value(1),
            SavePackageId::from_unsafe_value(2),
            7,
            8,
            b"attachment; filename=\"f\"".to_vec(),
        );
        assert_eq!(info.path, FilePath::default());
        assert_eq!(info.url, url("https://a.com/x"));
        assert_eq!(info.final_url, url("https://b.com/y"));
        assert_eq!(info.save_source, SaveFileSource::FromNet);
        assert_eq!(
            info.content_disposition,
            b"attachment; filename=\"f\"".to_vec()
        );
    }

    #[test]
    fn copy_does_not_take_the_quarantine_callback() {
        let mut info = SaveFileCreateInfo::new_from_net(
            url("https://a.com/"),
            url("https://a.com/"),
            SaveItemId::from_unsafe_value(1),
            SavePackageId::from_unsafe_value(2),
            0,
            0,
            Vec::new(),
        );
        info.quarantine_callback = Some(Box::new(|_| {}));
        let copy = info.clone();
        assert!(copy.quarantine_callback.is_none());
        assert_eq!(copy.save_source, SaveFileSource::FromNet);
    }

    #[test]
    fn source_values_match_the_cpp_enum() {
        assert_eq!(SaveFileSource::Unknown as i32, -1);
        assert_eq!(SaveFileSource::FromNet as i32, 0);
        assert_eq!(SaveFileSource::FromDom as i32, 1);
    }
}
