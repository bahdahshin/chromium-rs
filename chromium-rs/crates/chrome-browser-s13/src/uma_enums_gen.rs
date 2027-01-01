// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ash/file_manager/uma_enums.gen.{h,cc}`.
//!
//! The C++ file is generated from `enums.xml`. The entries and their order are
//! copied from the generated `.cc` file.

use std::path::Path;

/// `ViewFileType`: the extensions recorded in UMA, in the order of enums.xml.
#[allow(clippy::upper_case_acronyms)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ViewFileType {
    KOther,
    K3Ga,
    K3Gp,
    KAac,
    KAlac,
    KAsf,
    KAvi,
    KBmp,
    KCsv,
    KDoc,
    KDocx,
    KFlac,
    KGif,
    KJpeg,
    KJpg,
    KLog,
    KM3U,
    KM3U8,
    KM4A,
    KM4V,
    KMid,
    KMkv,
    KMov,
    KMp3,
    KMp4,
    KMpg,
    KOdf,
    KOdp,
    KOds,
    KOdt,
    KOga,
    KOgg,
    KOgv,
    KPdf,
    KPng,
    KPpt,
    KPptx,
    KRa,
    KRam,
    KRar,
    KRm,
    KRtf,
    KWav,
    KWebm,
    KWebp,
    KWma,
    KWmv,
    KXls,
    KXlsx,
    KCrdownload,
    KCrx,
    KDmg,
    KExe,
    KHtml,
    KHtm,
    KJar,
    KPs,
    KTorrent,
    KTxt,
    KZip,
    KDirectory,
    KNoExtension,
    KUnknownExtension,
    KMhtml,
    KGdoc,
    KGsheet,
    KGslides,
    KArw,
    KCr2,
    KDng,
    KNef,
    KNrw,
    KOrf,
    KRaf,
    KRw2,
    KTini,
    K7Z,
    KApk,
    KApng,
    KAvif,
    KBz2,
    KC,
    KCrswap,
    KCss,
    KDat,
    KEmail,
    KEml,
    KEps,
    KGz,
    KIco,
    KIcs,
    KIso,
    KJava,
    KJxl,
    KMpeg,
    KMsg,
    KMsi,
    KPps,
    KPpsx,
    KPsd,
    KPy,
    KSh,
    KSvg,
    KSvgz,
    KTar,
    KTgz,
    KTif,
    KTiff,
    KVcf,
    KXml,
    KXz,
}

/// The extension (or name) of each entry, in the order of the enum.
pub(crate) const VIEW_FILE_TYPE_NAMES: [&str; 111] = [
    "other",
    ".3ga",
    ".3gp",
    ".aac",
    ".alac",
    ".asf",
    ".avi",
    ".bmp",
    ".csv",
    ".doc",
    ".docx",
    ".flac",
    ".gif",
    ".jpeg",
    ".jpg",
    ".log",
    ".m3u",
    ".m3u8",
    ".m4a",
    ".m4v",
    ".mid",
    ".mkv",
    ".mov",
    ".mp3",
    ".mp4",
    ".mpg",
    ".odf",
    ".odp",
    ".ods",
    ".odt",
    ".oga",
    ".ogg",
    ".ogv",
    ".pdf",
    ".png",
    ".ppt",
    ".pptx",
    ".ra",
    ".ram",
    ".rar",
    ".rm",
    ".rtf",
    ".wav",
    ".webm",
    ".webp",
    ".wma",
    ".wmv",
    ".xls",
    ".xlsx",
    ".crdownload",
    ".crx",
    ".dmg",
    ".exe",
    ".html",
    ".htm",
    ".jar",
    ".ps",
    ".torrent",
    ".txt",
    ".zip",
    "directory",
    "no extension",
    "unknown extension",
    ".mhtml",
    ".gdoc",
    ".gsheet",
    ".gslides",
    ".arw",
    ".cr2",
    ".dng",
    ".nef",
    ".nrw",
    ".orf",
    ".raf",
    ".rw2",
    ".tini",
    ".7z",
    ".apk",
    ".apng",
    ".avif",
    ".bz2",
    ".c",
    ".crswap",
    ".css",
    ".dat",
    ".email",
    ".eml",
    ".eps",
    ".gz",
    ".ico",
    ".ics",
    ".iso",
    ".java",
    ".jxl",
    ".mpeg",
    ".msg",
    ".msi",
    ".pps",
    ".ppsx",
    ".psd",
    ".py",
    ".sh",
    ".svg",
    ".svgz",
    ".tar",
    ".tgz",
    ".tif",
    ".tiff",
    ".vcf",
    ".xml",
    ".xz",
];

/// The variants, in the order of the enum.
pub(crate) const VIEW_FILE_TYPES: [ViewFileType; 111] = [
    ViewFileType::KOther,
    ViewFileType::K3Ga,
    ViewFileType::K3Gp,
    ViewFileType::KAac,
    ViewFileType::KAlac,
    ViewFileType::KAsf,
    ViewFileType::KAvi,
    ViewFileType::KBmp,
    ViewFileType::KCsv,
    ViewFileType::KDoc,
    ViewFileType::KDocx,
    ViewFileType::KFlac,
    ViewFileType::KGif,
    ViewFileType::KJpeg,
    ViewFileType::KJpg,
    ViewFileType::KLog,
    ViewFileType::KM3U,
    ViewFileType::KM3U8,
    ViewFileType::KM4A,
    ViewFileType::KM4V,
    ViewFileType::KMid,
    ViewFileType::KMkv,
    ViewFileType::KMov,
    ViewFileType::KMp3,
    ViewFileType::KMp4,
    ViewFileType::KMpg,
    ViewFileType::KOdf,
    ViewFileType::KOdp,
    ViewFileType::KOds,
    ViewFileType::KOdt,
    ViewFileType::KOga,
    ViewFileType::KOgg,
    ViewFileType::KOgv,
    ViewFileType::KPdf,
    ViewFileType::KPng,
    ViewFileType::KPpt,
    ViewFileType::KPptx,
    ViewFileType::KRa,
    ViewFileType::KRam,
    ViewFileType::KRar,
    ViewFileType::KRm,
    ViewFileType::KRtf,
    ViewFileType::KWav,
    ViewFileType::KWebm,
    ViewFileType::KWebp,
    ViewFileType::KWma,
    ViewFileType::KWmv,
    ViewFileType::KXls,
    ViewFileType::KXlsx,
    ViewFileType::KCrdownload,
    ViewFileType::KCrx,
    ViewFileType::KDmg,
    ViewFileType::KExe,
    ViewFileType::KHtml,
    ViewFileType::KHtm,
    ViewFileType::KJar,
    ViewFileType::KPs,
    ViewFileType::KTorrent,
    ViewFileType::KTxt,
    ViewFileType::KZip,
    ViewFileType::KDirectory,
    ViewFileType::KNoExtension,
    ViewFileType::KUnknownExtension,
    ViewFileType::KMhtml,
    ViewFileType::KGdoc,
    ViewFileType::KGsheet,
    ViewFileType::KGslides,
    ViewFileType::KArw,
    ViewFileType::KCr2,
    ViewFileType::KDng,
    ViewFileType::KNef,
    ViewFileType::KNrw,
    ViewFileType::KOrf,
    ViewFileType::KRaf,
    ViewFileType::KRw2,
    ViewFileType::KTini,
    ViewFileType::K7Z,
    ViewFileType::KApk,
    ViewFileType::KApng,
    ViewFileType::KAvif,
    ViewFileType::KBz2,
    ViewFileType::KC,
    ViewFileType::KCrswap,
    ViewFileType::KCss,
    ViewFileType::KDat,
    ViewFileType::KEmail,
    ViewFileType::KEml,
    ViewFileType::KEps,
    ViewFileType::KGz,
    ViewFileType::KIco,
    ViewFileType::KIcs,
    ViewFileType::KIso,
    ViewFileType::KJava,
    ViewFileType::KJxl,
    ViewFileType::KMpeg,
    ViewFileType::KMsg,
    ViewFileType::KMsi,
    ViewFileType::KPps,
    ViewFileType::KPpsx,
    ViewFileType::KPsd,
    ViewFileType::KPy,
    ViewFileType::KSh,
    ViewFileType::KSvg,
    ViewFileType::KSvgz,
    ViewFileType::KTar,
    ViewFileType::KTgz,
    ViewFileType::KTif,
    ViewFileType::KTiff,
    ViewFileType::KVcf,
    ViewFileType::KXml,
    ViewFileType::KXz,
];

/// `base::FilePath::FinalExtension` for the final component of `path`: the
/// extension with its dot, or nothing. "." and ".." have no extension.
fn final_extension(path: &Path) -> &[u8] {
    let Some(base) = path.file_name() else {
        return &[];
    };
    let bytes = base.as_encoded_bytes();
    if bytes == b"." || bytes == b".." {
        return &[];
    }
    match bytes.iter().rposition(|&b| b == b'.') {
        Some(dot) => bytes.get(dot..).unwrap_or(&[]),
        None => &[],
    }
}

/// `GetViewFileType`: the entry whose name equals the lower-cased final
/// extension of `path`, or `ViewFileType::KOther`.
pub fn get_view_file_type(path: &Path) -> ViewFileType {
    let extension = final_extension(path).to_ascii_lowercase();
    VIEW_FILE_TYPE_NAMES
        .iter()
        .position(|name| name.as_bytes() == extension.as_slice())
        .and_then(|index| VIEW_FILE_TYPES.get(index).copied())
        .unwrap_or(ViewFileType::KOther)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn table_matches_enum() {
        assert_eq!(111, VIEW_FILE_TYPE_NAMES.len());
        assert_eq!(VIEW_FILE_TYPE_NAMES.len(), VIEW_FILE_TYPES.len());
        assert_eq!(VIEW_FILE_TYPE_NAMES.first(), Some(&"other"));
        assert_eq!(VIEW_FILE_TYPE_NAMES.last(), Some(&".xz"));
        assert_eq!(VIEW_FILE_TYPES.first(), Some(&ViewFileType::KOther));
        assert_eq!(VIEW_FILE_TYPES.last(), Some(&ViewFileType::KXz));
    }

    #[test]
    fn known_extensions() {
        assert_eq!(ViewFileType::KPdf, get_view_file_type(Path::new("a/b.pdf")));
        assert_eq!(
            ViewFileType::KJpg,
            get_view_file_type(Path::new("photo.JPG"))
        );
        assert_eq!(ViewFileType::KM3U8, get_view_file_type(Path::new("x.m3u8")));
        assert_eq!(
            ViewFileType::KTgz,
            get_view_file_type(Path::new("x.tar.tgz"))
        );
    }

    #[test]
    fn unknown_and_missing_extensions_are_other() {
        assert_eq!(ViewFileType::KOther, get_view_file_type(Path::new("")));
        assert_eq!(
            ViewFileType::KOther,
            get_view_file_type(Path::new("README"))
        );
        assert_eq!(
            ViewFileType::KOther,
            get_view_file_type(Path::new("a.unknown"))
        );
        assert_eq!(ViewFileType::KOther, get_view_file_type(Path::new(".")));
        assert_eq!(ViewFileType::KOther, get_view_file_type(Path::new("..")));
        // A name that is the entry "other" is not an extension.
        assert_eq!(ViewFileType::KOther, get_view_file_type(Path::new("other")));
    }

    #[test]
    fn dot_file_is_its_own_extension() {
        // `.bashrc` has the extension `.bashrc`, as in base::FilePath.
        assert_eq!(
            ViewFileType::KOther,
            get_view_file_type(Path::new(".bashrc"))
        );
        assert_eq!(b".bashrc", final_extension(Path::new(".bashrc")));
        assert_eq!(b".", final_extension(Path::new("foo.")));
    }
}
