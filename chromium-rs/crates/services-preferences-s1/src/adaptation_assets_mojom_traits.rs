// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/on_device_model/public/cpp/adaptation_assets_mojom_traits.h`
//! and `.cc`: the `StructTraits` of `on_device_model::AdaptationAssets`.
//!
//! A mojo handle is a number here (`bindings::Handle`), so turning the
//! weights handle into a file is done by the caller, through [`FileHandles`].

use std::path::PathBuf;

use chromium_mojom::bindings::Handle;
use chromium_mojom::services::on_device_model::public::mojom::on_device_model as mojom;
use services_on_device_model_s1::model_assets::{AdaptationAssets, BaseFile};

/// Takes the file of a mojo handle: the part of the mojo `base::File` traits
/// that needs the platform.
pub trait FileHandles {
    /// Takes ownership of the file of `handle`. Returns an invalid file if
    /// there is none.
    fn take_file(&self, handle: Handle) -> BaseFile;
}

/// `StructTraits<AdaptationAssetsDataView, AdaptationAssets>::weights`: moves
/// the weights out, and leaves an invalid file behind, as `std::move` does
/// with `base::File`.
pub fn weights(assets: &mut AdaptationAssets) -> BaseFile {
    std::mem::replace(&mut assets.weights, BaseFile::invalid())
}

/// `StructTraits<AdaptationAssetsDataView, AdaptationAssets>::weights_path`:
/// moves the path out and leaves it empty.
pub fn weights_path(assets: &mut AdaptationAssets) -> PathBuf {
    std::mem::take(&mut assets.weights_path)
}

/// `StructTraits<AdaptationAssetsDataView, AdaptationAssets>::Read`.
///
/// Both members are nullable in the mojom struct, so the read succeeds without
/// them. A missing weights file becomes an invalid file, and the caller decides
/// whether the assets are usable. The path is set only when the mojom struct
/// has one. Always returns true.
pub fn read(
    data: mojom::AdaptationAssets,
    handles: &dyn FileHandles,
    assets: &mut AdaptationAssets,
) -> bool {
    assets.weights = match data.weights {
        Some(weights) => handles.take_file(weights.fd),
        None => BaseFile::invalid(),
    };

    if let Some(weights_path) = data.weights_path {
        assets.weights_path = PathBuf::from(weights_path.path);
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Hands out an invalid file for every handle, as a fake of the platform.
    struct NoFiles;

    impl FileHandles for NoFiles {
        fn take_file(&self, _handle: Handle) -> BaseFile {
            BaseFile::invalid()
        }
    }

    fn data(weights: Option<u64>, path: Option<&str>) -> mojom::AdaptationAssets {
        mojom::AdaptationAssets {
            weights: weights.map(|fd| chromium_mojom::mojo::public::mojom::base::file::File {
                fd: Handle(fd),
                r#async: false,
            }),
            weights_path: path.map(|path| {
                chromium_mojom::mojo::public::mojom::base::file_path::FilePath {
                    path: path.to_owned(),
                }
            }),
        }
    }

    #[test]
    fn read_accepts_missing_weights() {
        let mut assets = AdaptationAssets::default();
        assert!(read(data(None, Some("a.bin")), &NoFiles, &mut assets));
        assert!(!assets.weights.is_valid());
        assert_eq!(assets.weights_path, PathBuf::from("a.bin"));
    }

    #[test]
    fn read_sets_the_path_only_when_present() {
        let mut assets = AdaptationAssets::default();
        assert!(read(data(Some(3), None), &NoFiles, &mut assets));
        assert_eq!(assets.weights_path, PathBuf::new());
        assert!(read(
            data(Some(4), Some("/models/w.bin")),
            &NoFiles,
            &mut assets
        ));
        assert_eq!(assets.weights_path, PathBuf::from("/models/w.bin"));
    }

    #[test]
    fn getters_move_the_values_out() {
        let mut assets = AdaptationAssets {
            weights: BaseFile::invalid(),
            weights_path: PathBuf::from("/models/w.bin"),
        };
        assert_eq!(weights_path(&mut assets), PathBuf::from("/models/w.bin"));
        assert_eq!(assets.weights_path, PathBuf::new());
        assert!(!weights(&mut assets).is_valid());
    }
}
