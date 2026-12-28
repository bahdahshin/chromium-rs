// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of services/on_device_model/public/cpp/model_assets_mojom_traits.{h,cc}.
//!
//! The `StructTraits` for `on_device_model::ModelAssets`. The C++ getters move
//! each field out of the value, which is `std::mem::take` here, and leave the
//! default value behind. `Read()` converts a mojom value.
//!
//! The mojom `File` handles are turned into files by the caller, through
//! [`FileFromHandle`], as the `ModelFile` traits in `services-network-s13` do.

use std::path::PathBuf;

use chromium_mojom::mojo::public::mojom::base::file::File as MojomFile;
use chromium_mojom::services::on_device_model::public::mojom::on_device_model_service::ModelAssets as MojomModelAssets;
use services_network_s13::model_file_mojom_traits::{read as read_model_file, FileFromHandle};
use services_on_device_model_s1::model_assets::{BaseFile, ModelAssets, ModelFile};

/// `StructTraits::weights()`: moves the weights out of `assets`.
pub fn weights(assets: &mut ModelAssets) -> ModelFile {
    std::mem::take(&mut assets.weights)
}

/// `StructTraits::sp_model_path()`: moves the path out of `assets`.
pub fn sp_model_path(assets: &mut ModelAssets) -> PathBuf {
    std::mem::take(&mut assets.sp_model_path)
}

/// `StructTraits::cache()`: moves the cache file out of `assets`.
pub fn cache(assets: &mut ModelAssets) -> BaseFile {
    std::mem::take(&mut assets.cache)
}

/// `StructTraits::encoder_cache()`.
pub fn encoder_cache(assets: &mut ModelAssets) -> BaseFile {
    std::mem::take(&mut assets.encoder_cache)
}

/// `StructTraits::adapter_cache()`.
pub fn adapter_cache(assets: &mut ModelAssets) -> BaseFile {
    std::mem::take(&mut assets.adapter_cache)
}

/// `StructTraits::program_cache()`.
pub fn program_cache(assets: &mut ModelAssets) -> BaseFile {
    std::mem::take(&mut assets.program_cache)
}

/// `StructTraits::encoder_program_cache()`.
pub fn encoder_program_cache(assets: &mut ModelAssets) -> BaseFile {
    std::mem::take(&mut assets.encoder_program_cache)
}

/// `StructTraits::adapter_program_cache()`.
pub fn adapter_program_cache(assets: &mut ModelAssets) -> BaseFile {
    std::mem::take(&mut assets.adapter_program_cache)
}

/// `StructTraits::mtp_drafter_cache()`.
pub fn mtp_drafter_cache(assets: &mut ModelAssets) -> BaseFile {
    std::mem::take(&mut assets.mtp_drafter_cache)
}

/// `StructTraits::mtp_drafter_program_cache()`.
pub fn mtp_drafter_program_cache(assets: &mut ModelAssets) -> BaseFile {
    std::mem::take(&mut assets.mtp_drafter_program_cache)
}

/// Reads one nullable mojom file. An absent file is the default (invalid)
/// file. A handle that cannot be turned into a file makes the whole read fail.
fn read_file(data: Option<MojomFile>, files: &dyn FileFromHandle) -> Option<BaseFile> {
    match data {
        None => Some(BaseFile::default()),
        Some(file) => files.file_from_handle(file),
    }
}

/// `StructTraits::Read()`. Returns `None` where the C++ returns false: a field
/// cannot be read, and the caller must reject the message. Nothing is returned
/// for a partly read value.
///
/// `sp_model_path` is optional in the mojom value. When it is absent, the
/// path of the result is left empty, as C++ leaves it unchanged.
pub fn read(data: MojomModelAssets, files: &dyn FileFromHandle) -> Option<ModelAssets> {
    let weights = read_model_file(data.weights, files)?;
    let cache = read_file(data.cache, files)?;
    let encoder_cache = read_file(data.encoder_cache, files)?;
    let adapter_cache = read_file(data.adapter_cache, files)?;
    let program_cache = read_file(data.program_cache, files)?;
    let encoder_program_cache = read_file(data.encoder_program_cache, files)?;
    let adapter_program_cache = read_file(data.adapter_program_cache, files)?;
    let mtp_drafter_cache = read_file(data.mtp_drafter_cache, files)?;
    let mtp_drafter_program_cache = read_file(data.mtp_drafter_program_cache, files)?;
    let sp_model_path = data
        .sp_model_path
        .map(|path| PathBuf::from(path.path))
        .unwrap_or_default();
    Some(ModelAssets {
        weights,
        sp_model_path,
        cache,
        encoder_cache,
        adapter_cache,
        program_cache,
        encoder_program_cache,
        adapter_program_cache,
        mtp_drafter_cache,
        mtp_drafter_program_cache,
    })
}
