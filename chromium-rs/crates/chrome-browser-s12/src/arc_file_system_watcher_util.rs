// Copyright 2019 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ash/arc/file_system_watcher/arc_file_system_watcher_util.{h,cc}`.
//!
//! Maps ChromeOS file paths to the paths that ARC sees, and tells whether
//! Android's media scanner supports a file by its extension.
//!
//! `base::FilePath` is [`storage_browser_s1::file_path::FilePath`], which keeps
//! the bytes of the path as they are. `base::FilePath::Extension()` is not in
//! that crate, so [`extension`] is ported here from `base/files/file_path.cc`.

use storage_browser_s1::file_path::FilePath;

/// `kCrosRemovableMediaDir`: the removable media path in ChromeOS. This is the
/// actual directory to be watched.
pub const CROS_REMOVABLE_MEDIA_DIR: &[u8] = b"/media/removable";

/// `kRemovableMediaLabelPrefix`: the prefix for a device label in Android
/// paths for removable media. A device mounted at `/media/removable/UNTITLED`
/// is mounted at `/storage/removable_UNTITLED` in Android.
pub const REMOVABLE_MEDIA_LABEL_PREFIX: &[u8] = b"removable_";

/// `kAndroidSupportedMediaExtensions`: the media file extensions supported by
/// Android MediaScanner, lower-case and sorted for binary search.
const ANDROID_SUPPORTED_MEDIA_EXTENSIONS: &[&[u8]] = &[
    b".323",
    b".3g2",
    b".3ga",
    b".3gp",
    b".3gp2",
    b".3gpp",
    b".3gpp2",
    b".a52",
    b".aac",
    b".ac3",
    b".adt",
    b".adts",
    b".aif",
    b".aifc",
    b".aiff",
    b".amr",
    b".appcache",
    b".art",
    b".arw",
    b".asc",
    b".asf",
    b".asx",
    b".au",
    b".avi",
    b".avif",
    b".awb",
    b".axa",
    b".axv",
    b".bib",
    b".bmp",
    b".boo",
    b".brf",
    b".c",
    b".c++",
    b".cc",
    b".cdr",
    b".cdt",
    b".cls",
    b".cpp",
    b".cpt",
    b".cr2",
    b".crw",
    b".csd",
    b".csh",
    b".css",
    b".csv",
    b".cur",
    b".cxx",
    b".d",
    b".dfxp",
    b".dif",
    b".diff",
    b".djv",
    b".djvu",
    b".dl",
    b".dng",
    b".doc",
    b".docx",
    b".dot",
    b".dotx",
    b".dv",
    b".epub",
    b".erf",
    b".etx",
    b".f4a",
    b".f4b",
    b".f4p",
    b".f4v",
    b".fl",
    b".flac",
    b".fli",
    b".flv",
    b".gcd",
    b".gif",
    b".gl",
    b".gsm",
    b".h",
    b".h++",
    b".heic",
    b".heics",
    b".heif",
    b".heifs",
    b".hh",
    b".hif",
    b".hpp",
    b".hs",
    b".htc",
    b".htm",
    b".html",
    b".hxx",
    b".ico",
    b".ics",
    b".icz",
    b".ief",
    b".imy",
    b".jad",
    b".java",
    b".jng",
    b".jp2",
    b".jpe",
    b".jpeg",
    b".jpf",
    b".jpg",
    b".jpg2",
    b".jpm",
    b".jpx",
    b".kar",
    b".lhs",
    b".lrc",
    b".lsf",
    b".lsx",
    b".ltx",
    b".ly",
    b".m1v",
    b".m2t",
    b".m2ts",
    b".m2v",
    b".m3u",
    b".m3u8",
    b".m4a",
    b".m4b",
    b".m4p",
    b".m4r",
    b".m4v",
    b".markdown",
    b".md",
    b".mid",
    b".midi",
    b".mka",
    b".mkv",
    b".mml",
    b".mng",
    b".moc",
    b".mov",
    b".movie",
    b".mp1",
    b".mp1v",
    b".mp2",
    b".mp2v",
    b".mp3",
    b".mp4",
    b".mp4v",
    b".mpa",
    b".mpe",
    b".mpeg",
    b".mpeg1",
    b".mpeg2",
    b".mpeg4",
    b".mpega",
    b".mpg",
    b".mpga",
    b".mpv",
    b".mpv1",
    b".mpv2",
    b".mts",
    b".mxmf",
    b".mxu",
    b".nef",
    b".nrw",
    b".odb",
    b".odc",
    b".odf",
    b".odg",
    b".odm",
    b".odp",
    b".ods",
    b".odt",
    b".oga",
    b".ogg",
    b".ogv",
    b".opus",
    b".orc",
    b".orf",
    b".ota",
    b".otg",
    b".oth",
    b".otp",
    b".ots",
    b".ott",
    b".p",
    b".pas",
    b".pat",
    b".patch",
    b".pbm",
    b".pcx",
    b".pdf",
    b".pef",
    b".pgm",
    b".phps",
    b".pl",
    b".pls",
    b".pm",
    b".png",
    b".pnm",
    b".po",
    b".pot",
    b".potx",
    b".ppm",
    b".pps",
    b".ppsx",
    b".ppt",
    b".pptx",
    b".psd",
    b".py",
    b".qt",
    b".ra",
    b".raf",
    b".ram",
    b".ras",
    b".rgb",
    b".rm",
    b".rtf",
    b".rtttl",
    b".rtx",
    b".rw2",
    b".scala",
    b".sco",
    b".sct",
    b".sd2",
    b".sda",
    b".sdc",
    b".sdd",
    b".sdp",
    b".sds",
    b".sdw",
    b".sfv",
    b".sgl",
    b".sh",
    b".shtml",
    b".sid",
    b".smf",
    b".smi",
    b".smil",
    b".snd",
    b".spx",
    b".srt",
    b".srw",
    b".stc",
    b".std",
    b".sti",
    b".sty",
    b".svg",
    b".svgz",
    b".sxc",
    b".sxd",
    b".sxg",
    b".sxi",
    b".sxm",
    b".sxw",
    b".tcl",
    b".tex",
    b".text",
    b".tif",
    b".tiff",
    b".tk",
    b".tm",
    b".ts",
    b".tsv",
    b".ttl",
    b".ttml",
    b".txt",
    b".uls",
    b".vcard",
    b".vcf",
    b".vcs",
    b".vor",
    b".wav",
    b".wax",
    b".wbmp",
    b".webm",
    b".webp",
    b".wm",
    b".wma",
    b".wml",
    b".wmls",
    b".wmv",
    b".wmx",
    b".wpl",
    b".wrf",
    b".wsc",
    b".wvx",
    b".xbm",
    b".xlb",
    b".xls",
    b".xlsx",
    b".xlt",
    b".xltx",
    b".xmf",
    b".xml",
    b".xpm",
    b".xspf",
    b".xwd",
    b".yt",
];

/// `base::FilePath::Extension()` for POSIX: the extension of the base name,
/// including the dot. A double extension such as `.tar.gz` or `.user.js` is
/// kept whole.
pub fn extension(path: &FilePath) -> Vec<u8> {
    let base = path.base_name();
    let base = base.value();
    match extension_separator_position(base) {
        Some(dot) => base.get(dot..).unwrap_or_default().to_vec(),
        None => Vec::new(),
    }
}

const COMMON_DOUBLE_EXTENSION_SUFFIXES: &[&[u8]] = &[
    b"bz", b"bz2", b"gz", b"lz", b"lzma", b"lzo", b"xz", b"z", b"zst",
];
const COMMON_DOUBLE_EXTENSIONS: &[&[u8]] = &[b"user.js"];

/// `FinalExtensionSeparatorPosition`.
fn final_extension_separator_position(path: &[u8]) -> Option<usize> {
    if path == b"." || path == b".." {
        return None;
    }
    path.iter().rposition(|&b| b == b'.')
}

/// `ExtensionSeparatorPosition`, for a base name (which has no separators).
fn extension_separator_position(path: &[u8]) -> Option<usize> {
    let last_dot = final_extension_separator_position(path)?;
    if last_dot == 0 {
        return Some(last_dot);
    }
    let penultimate_dot = path
        .get(..last_dot)
        .and_then(|head| head.iter().rposition(|&b| b == b'.'));
    let Some(penultimate_dot) = penultimate_dot else {
        return Some(last_dot);
    };
    let double_extension = path.get(penultimate_dot + 1..).unwrap_or_default();
    if COMMON_DOUBLE_EXTENSIONS
        .iter()
        .any(|ext| double_extension.eq_ignore_ascii_case(ext))
    {
        return Some(penultimate_dot);
    }
    let last_extension = path.get(last_dot + 1..).unwrap_or_default();
    for suffix in COMMON_DOUBLE_EXTENSION_SUFFIXES {
        if last_extension.eq_ignore_ascii_case(suffix)
            && last_dot - penultimate_dot <= 5
            && last_dot - penultimate_dot > 1
        {
            return Some(penultimate_dot);
        }
    }
    Some(last_dot)
}

/// Appends `cros_path`'s relative path from `/media/removable` to
/// `android_path`, with the altered device label which is used in Android
/// removable media paths. Returns false if `cros_path` is not below
/// `/media/removable`, or has no device label component; `android_path` is
/// not changed then.
pub fn append_relative_path_for_removable_media(
    cros_path: &FilePath,
    android_path: &mut FilePath,
) -> bool {
    let parent_components =
        FilePath::from_bytes(CROS_REMOVABLE_MEDIA_DIR.to_vec()).get_components();
    let child_components = cros_path.get_components();
    let mut child_itr = child_components.iter();
    for parent_component in &parent_components {
        match child_itr.next() {
            Some(child) if child == parent_component => {}
            _ => return false,
        }
    }
    let Some(device_label) = child_itr.next() else {
        return false;
    };
    // The device label (e.g. "UNTITLED" for /media/removable/UNTITLED/foo.jpg)
    // becomes removable_UNTITLED, since the prefix "removable_" is appended to
    // paths for removable media in Android.
    let mut label = REMOVABLE_MEDIA_LABEL_PREFIX.to_vec();
    label.extend_from_slice(device_label);
    let mut result = android_path.append(&label);
    for component in child_itr {
        result = result.append(component);
    }
    *android_path = result;
    true
}

/// Returns the android file path for `cros_path` by replacing the `cros_dir`
/// prefix with `android_dir`. If `cros_dir` is the removable media directory,
/// the prefix `removable_` is appended to the device name. If the function
/// fails, i.e. [`append_relative_path_for_removable_media`] returns false, it
/// returns an empty path.
pub fn get_android_path(
    cros_path: &FilePath,
    cros_dir: &FilePath,
    android_dir: &FilePath,
) -> FilePath {
    let mut android_path = android_dir.clone();
    if cros_dir.value() == CROS_REMOVABLE_MEDIA_DIR {
        if !append_relative_path_for_removable_media(cros_path, &mut android_path) {
            return FilePath::new();
        }
    } else if cros_dir.is_parent(cros_path) {
        // AppendRelativePath: the components of `cros_path` below `cros_dir`.
        let skip = cros_dir.get_components().len();
        for component in cros_path.get_components().iter().skip(skip) {
            android_path = android_path.append(component);
        }
    }
    android_path
}

/// Returns true if the file path has a media extension that Android supports.
pub fn has_android_supported_media_extension(path: &FilePath) -> bool {
    let lower = extension(path).to_ascii_lowercase();
    ANDROID_SUPPORTED_MEDIA_EXTENSIONS
        .binary_search(&lower.as_slice())
        .is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fp(path: &str) -> FilePath {
        FilePath::from_utf8_unsafe(path)
    }

    #[test]
    fn removable_media_paths() {
        let mut android_path = fp("/storage");
        assert!(append_relative_path_for_removable_media(
            &fp("/media/removable/UNTITLED/foo.jpg"),
            &mut android_path
        ));
        assert_eq!(android_path.value(), b"/storage/removable_UNTITLED/foo.jpg");

        android_path = fp("/storage");
        assert!(append_relative_path_for_removable_media(
            &fp("/media/removable/UNTITLED/foo/bar/baz.mp4"),
            &mut android_path
        ));
        assert_eq!(
            android_path.value(),
            b"/storage/removable_UNTITLED/foo/bar/baz.mp4"
        );

        android_path = fp("/");
        assert!(append_relative_path_for_removable_media(
            &fp("/media/removable/UNTITLED/foo.jpg"),
            &mut android_path
        ));
        assert_eq!(android_path.value(), b"/removable_UNTITLED/foo.jpg");

        // Error: |cros_path| is not under /media/removable.
        android_path = fp("/storage");
        assert!(!append_relative_path_for_removable_media(
            &fp("/foo/bar/UNTITLED/foo.jpg"),
            &mut android_path
        ));
        assert_eq!(android_path.value(), b"/storage");

        // Error: |cros_path| is a parent of /media/removable.
        android_path = fp("/storage");
        assert!(!append_relative_path_for_removable_media(
            &fp("/media"),
            &mut android_path
        ));
        assert_eq!(android_path.value(), b"/storage");

        // Error: |cros_path| does not contain a component for device label.
        android_path = fp("/storage");
        assert!(!append_relative_path_for_removable_media(
            &fp("/media/removable"),
            &mut android_path
        ));
        assert_eq!(android_path.value(), b"/storage");
    }

    #[test]
    fn android_paths() {
        // A nested removable media path.
        assert_eq!(
            get_android_path(
                &fp("/media/removable/UNTITLED/foo/bar/baz.mp4"),
                &fp("/media/removable"),
                &fp("/storage")
            )
            .value(),
            b"/storage/removable_UNTITLED/foo/bar/baz.mp4"
        );

        // A single top level file path for a removable media device.
        assert_eq!(
            get_android_path(
                &fp("/media/removable/UNTITLED/foo.jpg"),
                &fp("/media/removable"),
                &fp("/storage")
            )
            .value(),
            b"/storage/removable_UNTITLED/foo.jpg"
        );

        // An arbitrary chrome path to any Android path.
        assert_eq!(
            get_android_path(
                &fp("/cros/dir/foo/bar/baz.mp4"),
                &fp("/cros/dir"),
                &fp("/android/dir")
            )
            .value(),
            b"/android/dir/foo/bar/baz.mp4"
        );

        // |android_dir| is "/".
        assert_eq!(
            get_android_path(&fp("/cros/dir/foo/bar/baz.mp4"), &fp("/cros/dir"), &fp("/")).value(),
            b"/foo/bar/baz.mp4"
        );

        // |cros_dir| is "/".
        assert_eq!(
            get_android_path(&fp("/foo/bar/baz.mp4"), &fp("/"), &fp("/android/dir")).value(),
            b"/android/dir/foo/bar/baz.mp4"
        );

        // Both |cros_dir| and |android_dir| are "/".
        assert_eq!(
            get_android_path(&fp("/foo/bar/baz.mp4"), &fp("/"), &fp("/")).value(),
            b"/foo/bar/baz.mp4"
        );

        // Error: |cros_path| is not /media/removable.
        assert_eq!(
            get_android_path(
                &fp("/cros/path/foo/bar/baz.mp4"),
                &fp("/media/removable"),
                &fp("/storage")
            )
            .value(),
            b""
        );
    }

    #[test]
    fn supported_media_extensions() {
        assert!(has_android_supported_media_extension(&fp(
            "/tmp/kitten.3g2"
        )));
        assert!(has_android_supported_media_extension(&fp(
            "/tmp/kitten.jpg"
        )));
        assert!(has_android_supported_media_extension(&fp(
            "/tmp/kitten.png"
        )));
        assert!(has_android_supported_media_extension(&fp(
            "/tmp/kitten.xmf"
        )));
        assert!(has_android_supported_media_extension(&fp(
            "/tmp/kitten.nef"
        )));
        assert!(has_android_supported_media_extension(&fp(
            "/tmp/kitten.txt"
        )));
        assert!(has_android_supported_media_extension(&fp(
            "/tmp/kitten.pdf"
        )));
        assert!(has_android_supported_media_extension(&fp(
            "/tmp/kitten.JPEG"
        )));
        assert!(has_android_supported_media_extension(&fp(
            "/tmp/kitten.cute.jpg"
        )));
        assert!(has_android_supported_media_extension(&fp(
            "/tmp/.kitten.jpg"
        )));
        assert!(!has_android_supported_media_extension(&fp(
            "/tmp/kitten.zip"
        )));
        assert!(!has_android_supported_media_extension(&fp(
            "/tmp/kitten.jpg.exe"
        )));
        assert!(!has_android_supported_media_extension(&fp("/tmp/kitten")));
    }

    #[test]
    fn extension_keeps_common_double_extensions() {
        assert_eq!(extension(&fp("/tmp/foo.tar.gz")), b".tar.gz".to_vec());
        assert_eq!(extension(&fp("/tmp/foo.user.js")), b".user.js".to_vec());
        assert_eq!(extension(&fp("/tmp/foo.cute.jpg")), b".jpg".to_vec());
        assert_eq!(extension(&fp("/tmp/.")), Vec::<u8>::new());
    }
}
