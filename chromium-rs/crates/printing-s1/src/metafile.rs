// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `printing/metafile.h` and `printing/metafile.cc`.
//!
//! `MetafilePlayer` and `Metafile` are interfaces. The implementations (the
//! PDF and Skia recorders) are not in this slice. The shared behaviour of the
//! C++ `Metafile` overrides is in the `metafile_*` functions, which an
//! implementation calls from its `MetafilePlayer` methods.
//!
//! Three things are supplied by the caller, because the crates for them are not
//! in this slice: a file that can be written (`base::File`), and read-only
//! shared memory with a writable mapping (`base::MappedReadOnlyRegion`).
//!
//! On Linux and ChromeOS, `SafePlayback`, `Playback` and `RenderPage` are not
//! compiled, and `SaveToFileDescriptor` is for Android only.

use ui_gfx_s1::geometry::Size;
use ui_gfx_s2::geometry::Rect;

use chromium_mojom::printing::mojom::print::{MetafileDataType, PageOrientation};

use crate::native_drawing_context::NativeDrawingContext;

/// The file that a metafile is saved to: `base::File` with the parts that
/// `Metafile::SaveTo` uses.
pub trait MetafileFile {
    /// `base::File::IsValid`.
    fn is_valid(&self) -> bool;
    /// `base::File::WriteAtCurrentPosAndCheck`: writes all of `data` at the
    /// current position. Returns false on failure.
    fn write_at_current_pos_and_check(&mut self, data: &[u8]) -> bool;
}

/// Creates read-only shared memory with a writable mapping of it, and fills the
/// mapping. This stands for `base::ReadOnlySharedMemoryRegion::Create` with the
/// mapping of `base::MappedReadOnlyRegion`.
pub trait ReadOnlyRegionMaker {
    /// The read-only region that is returned to the caller.
    type Region;

    /// Creates a region of `size` bytes, maps it writable, and calls `fill`
    /// with the mapping, which is `size` bytes long. Returns the region if the
    /// region was created and `fill` returned true. Otherwise returns `None`,
    /// which is an invalid `MappedReadOnlyRegion` in C++.
    fn create_filled(
        &mut self,
        size: u32,
        fill: &mut dyn FnMut(&mut [u8]) -> bool,
    ) -> Option<Self::Region>;
}

/// `printing::MetafilePlayer`: data that can be played back and saved.
pub trait MetafilePlayer {
    /// The region type of `get_data_as_shared_memory_region`.
    type SharedRegion;

    /// Populates `buffer` with the underlying data. Only valid after the
    /// metafile is closed. Returns true if writing succeeded.
    fn get_data_as_vector(&self, buffer: &mut Vec<u8>) -> bool;

    /// Generates a read-only shared memory region for the underlying data. Only
    /// valid after the metafile is closed. Returns `None` if there is an error.
    fn get_data_as_shared_memory_region(
        &self,
        maker: &mut dyn ReadOnlyRegionMaker<Region = Self::SharedRegion>,
    ) -> Option<Self::SharedRegion>;

    /// Whether a copy of the data should be made before operating on the
    /// metafile data, since shared memory can be written by the sender.
    fn should_copy_shared_memory_region_data(&self) -> bool;

    /// Identifies the type of the encapsulated data.
    fn get_data_type(&self) -> MetafileDataType;

    /// Saves the underlying data to the given file. Only valid after the
    /// metafile is closed. Returns true if writing succeeded.
    fn save_to(&self, file: &mut dyn MetafileFile) -> bool;
}

/// `printing::Metafile`: a metafile that is rendered page by page.
pub trait Metafile: MetafilePlayer {
    /// Initializes a fresh new metafile for rendering. Returns false on failure.
    fn init(&mut self) -> bool;

    /// Initializes the metafile with `data`. Returns true on success.
    fn init_from_data(&mut self, data: &[u8]) -> bool;

    /// Prepares a context for rendering a new page with the given `page_size`,
    /// `content_area` and a `scale_factor`. The units are in points.
    fn start_page(
        &mut self,
        page_size: Size,
        content_area: Rect,
        scale_factor: f32,
        page_orientation: PageOrientation,
    );

    /// Closes the current page and destroys the context used to render it.
    /// Returns true on success.
    fn finish_page(&mut self) -> bool;

    /// Closes the metafile. No further rendering is allowed.
    fn finish_document(&mut self) -> bool;

    /// The size of the underlying data stream. Only valid after the metafile
    /// is closed.
    fn get_data_size(&self) -> u32;

    /// Copies the first `dst_buffer.len()` bytes of the underlying data stream
    /// into `dst_buffer`. Only valid after the metafile is closed. Returns true
    /// if the copy succeeds.
    fn get_data(&self, dst_buffer: &mut [u8]) -> bool;

    fn get_page_bounds(&self, page_number: u32) -> Rect;

    fn get_page_count(&self) -> u32;

    fn context(&self) -> NativeDrawingContext;
}

/// `Metafile::GetDataAsVector`. Resizes `buffer` to the data size, and fills it.
/// Returns false if there is no data.
pub fn metafile_get_data_as_vector<M: Metafile + ?Sized>(
    metafile: &M,
    buffer: &mut Vec<u8>,
) -> bool {
    buffer.resize(metafile.get_data_size() as usize, 0);
    if buffer.is_empty() {
        return false;
    }
    metafile.get_data(buffer)
}

/// `Metafile::GetDataAsSharedMemoryRegion`. Returns `None` if there is no data,
/// or if the region cannot be created or filled.
pub fn metafile_get_data_as_shared_memory_region<M: Metafile + ?Sized>(
    metafile: &M,
    maker: &mut dyn ReadOnlyRegionMaker<Region = <M as MetafilePlayer>::SharedRegion>,
) -> Option<<M as MetafilePlayer>::SharedRegion> {
    let data_size = metafile.get_data_size();
    if data_size == 0 {
        return None;
    }
    maker.create_filled(data_size, &mut |mapping: &mut [u8]| {
        metafile.get_data(mapping)
    })
}

/// `Metafile::SaveTo`, for platforms other than Android. Returns false if the
/// file is not valid, if there is no data, or if the write fails.
pub fn metafile_save_to<M: Metafile + ?Sized>(metafile: &M, file: &mut dyn MetafileFile) -> bool {
    if !file.is_valid() {
        return false;
    }
    let mut buffer = Vec::new();
    if !metafile_get_data_as_vector(metafile, &mut buffer) {
        return false;
    }
    file.write_at_current_pos_and_check(&buffer)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ptr::null_mut;

    /// A metafile whose data is a byte vector.
    #[derive(Default)]
    struct FakeMetafile {
        data: Vec<u8>,
    }

    impl MetafilePlayer for FakeMetafile {
        type SharedRegion = Vec<u8>;

        fn get_data_as_vector(&self, buffer: &mut Vec<u8>) -> bool {
            metafile_get_data_as_vector(self, buffer)
        }

        fn get_data_as_shared_memory_region(
            &self,
            maker: &mut dyn ReadOnlyRegionMaker<Region = Vec<u8>>,
        ) -> Option<Vec<u8>> {
            metafile_get_data_as_shared_memory_region(self, maker)
        }

        fn should_copy_shared_memory_region_data(&self) -> bool {
            true
        }

        fn get_data_type(&self) -> MetafileDataType {
            MetafileDataType::kPDF
        }

        fn save_to(&self, file: &mut dyn MetafileFile) -> bool {
            metafile_save_to(self, file)
        }
    }

    impl Metafile for FakeMetafile {
        fn init(&mut self) -> bool {
            true
        }

        fn init_from_data(&mut self, data: &[u8]) -> bool {
            self.data = data.to_vec();
            true
        }

        fn start_page(&mut self, _: Size, _: Rect, _: f32, _: PageOrientation) {}

        fn finish_page(&mut self) -> bool {
            true
        }

        fn finish_document(&mut self) -> bool {
            true
        }

        fn get_data_size(&self) -> u32 {
            self.data.len() as u32
        }

        fn get_data(&self, dst_buffer: &mut [u8]) -> bool {
            match self.data.get(..dst_buffer.len()) {
                Some(source) => {
                    dst_buffer.copy_from_slice(source);
                    true
                }
                None => false,
            }
        }

        fn get_page_bounds(&self, _: u32) -> Rect {
            Rect::default()
        }

        fn get_page_count(&self) -> u32 {
            1
        }

        fn context(&self) -> NativeDrawingContext {
            null_mut()
        }
    }

    /// Creates regions in memory, and fills them.
    struct Maker;

    impl ReadOnlyRegionMaker for Maker {
        type Region = Vec<u8>;

        fn create_filled(
            &mut self,
            size: u32,
            fill: &mut dyn FnMut(&mut [u8]) -> bool,
        ) -> Option<Vec<u8>> {
            let mut mapping = vec![0u8; size as usize];
            if fill(&mut mapping) {
                Some(mapping)
            } else {
                None
            }
        }
    }

    #[derive(Default)]
    struct Sink {
        valid: bool,
        written: Vec<u8>,
    }

    impl MetafileFile for Sink {
        fn is_valid(&self) -> bool {
            self.valid
        }

        fn write_at_current_pos_and_check(&mut self, data: &[u8]) -> bool {
            self.written.extend_from_slice(data);
            true
        }
    }

    fn metafile_with(data: &[u8]) -> FakeMetafile {
        let mut metafile = FakeMetafile::default();
        assert!(metafile.init_from_data(data));
        metafile
    }

    #[test]
    fn get_data_as_vector() {
        let metafile = metafile_with(&[1, 2, 3]);
        let mut buffer = Vec::new();
        assert!(metafile.get_data_as_vector(&mut buffer));
        assert_eq!(buffer, vec![1, 2, 3]);

        // No data: the buffer is empty and the result is false.
        let empty = FakeMetafile::default();
        let mut buffer = vec![9];
        assert!(!empty.get_data_as_vector(&mut buffer));
        assert!(buffer.is_empty());
    }

    #[test]
    fn get_data_as_shared_memory_region() {
        let metafile = metafile_with(&[4, 5]);
        let mut maker = Maker;
        assert_eq!(
            metafile.get_data_as_shared_memory_region(&mut maker),
            Some(vec![4, 5])
        );
        // No data: no region.
        let empty = FakeMetafile::default();
        assert_eq!(empty.get_data_as_shared_memory_region(&mut maker), None);
    }

    #[test]
    fn save_to() {
        let metafile = metafile_with(&[7, 8]);

        let mut invalid = Sink::default();
        assert!(!metafile.save_to(&mut invalid));
        assert!(invalid.written.is_empty());

        let mut valid = Sink {
            valid: true,
            written: Vec::new(),
        };
        assert!(metafile.save_to(&mut valid));
        assert_eq!(valid.written, vec![7, 8]);

        // No data: nothing is written and the result is false.
        let empty = FakeMetafile::default();
        let mut valid = Sink {
            valid: true,
            written: Vec::new(),
        };
        assert!(!empty.save_to(&mut valid));
        assert!(valid.written.is_empty());
    }
}
