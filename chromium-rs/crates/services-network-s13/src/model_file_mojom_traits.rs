// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `services/on_device_model/public/cpp/model_file_mojom_traits.h` and `.cc`.
//!
//! The C++ `UnionTraits` for `on_device_model::ModelFile`. The mojom union is
//! the `mojom::ModelFile` enum of `chromium-mojom`, and the value is the
//! `ModelFile` of `services-on-device-model-s1`.
//!
//! A mojom `File` holds a handle, and turning a handle into a `base::File` is
//! the job of the mojo bindings. It is the trait [`FileFromHandle`] here, which
//! the caller supplies.

use std::path::PathBuf;

use chromium_mojom::mojo::public::mojom::base::file::File as MojomFile;
use chromium_mojom::services::on_device_model::public::mojom::on_device_model_service::ModelFile as MojomModelFile;
use services_on_device_model_s1::model_assets::{BaseFile, ModelFile};

/// The tag of the union, `mojom::ModelFileDataView::Tag`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ModelFileTag {
    /// `kFile`.
    File,
    /// `kPath`.
    Path,
}

/// Turns the handle of a mojom `File` into a `base::File`, as
/// `mojo::FileTraits` does.
pub trait FileFromHandle {
    /// `None` where `ReadFile` fails, for example when the handle is invalid.
    fn file_from_handle(&self, file: MojomFile) -> Option<BaseFile>;
}

/// `UnionTraits::file()`: the file, which moves out of the value. The C++
/// `std::get` throws when the value holds a path, and this returns `None`.
pub fn file(file: ModelFile) -> Option<BaseFile> {
    match file {
        ModelFile::File(file) => Some(file),
        ModelFile::Path(_) => None,
    }
}

/// `UnionTraits::path()`: the path, which moves out of the value. `None` where
/// the C++ `std::get` throws, as for [`file`].
pub fn path(file: ModelFile) -> Option<PathBuf> {
    match file {
        ModelFile::Path(path) => Some(path),
        ModelFile::File(_) => None,
    }
}

/// `UnionTraits::Read()`: converts a mojom value. `None` where the C++ returns
/// false: the file cannot be read. The caller must then reject the message.
/// A path that is empty is accepted, as in C++.
pub fn read(data: MojomModelFile, files: &dyn FileFromHandle) -> Option<ModelFile> {
    match data {
        MojomModelFile::File(file) => files.file_from_handle(file).map(ModelFile::from_file),
        MojomModelFile::Path(path) => Some(ModelFile::from_path(PathBuf::from(path.path))),
    }
}

/// `UnionTraits::GetTag()`.
pub fn get_tag(file: &ModelFile) -> ModelFileTag {
    match file {
        ModelFile::File(_) => ModelFileTag::File,
        ModelFile::Path(_) => ModelFileTag::Path,
    }
}
