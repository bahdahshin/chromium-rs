// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/paint_preview/common/file_utils.{h,cc}`: writes and
//! reads a `PaintPreviewProto` file.

use std::path::Path;

use chromium_proto::components::paint_preview::common::proto::paint_preview::PaintPreviewProto;
use chromium_proto::wire::Message;

/// `WriteProtoToFile`. Returns false if the proto cannot be serialized (a
/// required field is missing) or if the file cannot be written. The file is
/// replaced in one write, as `base::WriteFile` does.
pub fn write_proto_to_file(file_path: &Path, proto: &PaintPreviewProto) -> bool {
    if !proto.is_initialized() {
        return false;
    }
    std::fs::write(file_path, proto.encode()).is_ok()
}

/// `ReadProtoFromFile`. Returns `None` if the file cannot be read or the bytes
/// do not parse as a complete `PaintPreviewProto` (a required field is missing).
pub fn read_proto_from_file(file_path: &Path) -> Option<Box<PaintPreviewProto>> {
    let data = std::fs::read(file_path).ok()?;
    PaintPreviewProto::decode(&data).ok().map(Box::new)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_path(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join("components-autofill-s17-file-utils");
        std::fs::create_dir_all(&dir).expect("create test directory");
        dir.join(name)
    }

    #[test]
    fn round_trip_default_proto() {
        let path = temp_path("round_trip_default.pb");
        let proto = PaintPreviewProto::default();
        assert!(write_proto_to_file(&path, &proto));
        assert_eq!(read_proto_from_file(&path).as_deref(), Some(&proto));
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn missing_file_is_none() {
        let path = temp_path("does_not_exist.pb");
        let _ = std::fs::remove_file(&path);
        assert!(read_proto_from_file(&path).is_none());
    }
}
