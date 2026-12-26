// Copyright 2012 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/proxy_resolution/pac_file_data.h` and `pac_file_data.cc`.
//!
//! `scoped_refptr<PacFileData>` is an `Arc<PacFileData>` here. The C++ DCHECKs
//! in the accessors are `Option` results.

use std::sync::Arc;

use url_s2::gurl::GURL;

/// `PacFileData::Type`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PacFileDataType {
    /// The script is given as text.
    ScriptContents,
    /// The script is at a URL.
    ScriptUrl,
    /// The script is found by auto detection.
    AutoDetect,
}

/// `net::PacFileData`: where a PAC script comes from.
#[derive(Clone, Debug)]
pub struct PacFileData {
    ty: PacFileDataType,
    url: GURL,
    utf16: Vec<u16>,
}

impl PacFileData {
    /// `PacFileData::FromUTF8`: the script text. UTF-8 is always valid in a
    /// `str`, so the conversion to UTF-16 keeps every character.
    pub fn from_utf8(utf8: &str) -> Arc<PacFileData> {
        Arc::new(PacFileData {
            ty: PacFileDataType::ScriptContents,
            url: GURL::default(),
            utf16: utf8.encode_utf16().collect(),
        })
    }

    /// `PacFileData::FromUTF16`: the script text.
    pub fn from_utf16(utf16: &[u16]) -> Arc<PacFileData> {
        Arc::new(PacFileData {
            ty: PacFileDataType::ScriptContents,
            url: GURL::default(),
            utf16: utf16.to_vec(),
        })
    }

    /// `PacFileData::FromURL`: a PAC script at `url`.
    pub fn from_url(url: GURL) -> Arc<PacFileData> {
        Arc::new(PacFileData {
            ty: PacFileDataType::ScriptUrl,
            url,
            utf16: Vec::new(),
        })
    }

    /// `PacFileData::ForAutoDetect`: auto detection of the PAC URL.
    pub fn for_auto_detect() -> Arc<PacFileData> {
        Arc::new(PacFileData {
            ty: PacFileDataType::AutoDetect,
            url: GURL::default(),
            utf16: Vec::new(),
        })
    }

    /// `type()`.
    pub fn ty(&self) -> PacFileDataType {
        self.ty
    }

    /// `utf16()`: the script text. `None` unless the type is `ScriptContents`.
    pub fn utf16(&self) -> Option<&[u16]> {
        (self.ty == PacFileDataType::ScriptContents).then_some(self.utf16.as_slice())
    }

    /// `url()`: the script URL. `None` unless the type is `ScriptUrl`.
    pub fn url(&self) -> Option<&GURL> {
        (self.ty == PacFileDataType::ScriptUrl).then_some(&self.url)
    }

    /// `Equals`: true if `other` is the same kind of script, with the same
    /// text or URL. Two auto-detect datas are equal.
    pub fn equals(&self, other: &PacFileData) -> bool {
        if self.ty != other.ty {
            return false;
        }
        match self.ty {
            PacFileDataType::ScriptContents => self.utf16 == other.utf16,
            PacFileDataType::ScriptUrl => self.url == other.url,
            PacFileDataType::AutoDetect => true,
        }
    }
}
