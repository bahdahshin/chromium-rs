// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files of one slice of Chromium's segmentation platform database.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## C++ files covered
//!
//! - `components/segmentation_platform/internal/database/segment_info_cache.{h,cc}`
//!   as [`segmentation_platform::internal::database::segment_info_cache`]
//! - `components/segmentation_platform/internal/database/segment_info_database.{h,cc}`
//!   as [`segmentation_platform::internal::database::segment_info_database`]
//! - `components/segmentation_platform/internal/stats.{h,cc}` as
//!   [`segmentation_platform::internal::stats`]
//! - `components/leveldb_proto/internal/shared_proto_database_provider.{h,cc}` as
//!   [`leveldb_proto::internal::shared_proto_database_provider`]
//! - `components/leveldb_proto/public/proto_database_provider.{h,cc}` as
//!   [`leveldb_proto::public::proto_database_provider`]
//! - `chrome/updater/certificate_tag_internal.h` as
//!   [`chrome::updater::certificate_tag_internal`]
//!
//! The enum `SegmentResultProvider::ResultState` from
//! `components/segmentation_platform/internal/selection/segment_result_provider.h`
//! is ported as [`segmentation_platform::internal::selection::segment_result_provider`],
//! because `stats` needs it. The rest of that header is not ported.
//!
//! ## Not ported
//!
//! - `ProtoDatabaseImpl`, `SharedProtoDatabase` and the proto database test
//!   fake `leveldb_proto::test::FakeDB`. They are not in any crate. The provider
//!   takes them through [`leveldb_proto::public::proto_database_provider::ProtoDatabaseFactory`]
//!   and [`leveldb_proto::internal::shared_proto_database_provider::SharedProtoDatabase`].
//!   The database tests have a fake of their own, which is a port of the
//!   behaviour of `FakeDB` that those tests use.
//! - `GetMsiBinary` of `chrome/updater/certificate_tag_internal.h`. It is defined
//!   in `chrome/updater/certificate_tag_unittest.cc`, a helper of that test file,
//!   which is not in this slice. The test module of `certificate_tag_internal.rs`
//!   has a copy, but the checker does not count it as a port.
//! - `CreatePEBinary` and `CreateMSIBinary` of `chrome/updater/certificate_tag.cc`.
//!   They are two calls to `PeBinary::parse` and `MsiBinary::parse`, and are not
//!   in this slice.
//! - The unit tests of `chrome/updater/certificate_tag_unittest.cc`. They are not
//!   in this slice. No test of this crate parses or builds a PE or MSI image,
//!   because no implementation of the BoringSSL traits is in the workspace.
//! - `DCHECK_CALLED_ON_VALID_SEQUENCE` and `SEQUENCE_CHECKER`. Each object runs
//!   on one thread.
//! - `VLOG` and `LOG` messages.
//! - The `SHARED_PROTO_DATABASE` storage. Databases are in memory of the fake, so
//!   no LevelDB file is read or written by this crate.
//! - `ThreadPool::CreateSequencedTaskRunner`: the background recorder uses a
//!   [`chromium_base::task::TaskQueue`] that the caller runs.
//!
//! ## Tests not ported
//!
//! No test is left out. All 6 TEST_F of `segment_info_cache_unittest.cc`, all
//! 9 TEST_F of `segment_info_database_unittest.cc` and all 11 TEST_F of
//! `stats_unittest.cc` (10 `StatsTest` and `BackgroundRecorderTest.Recording`)
//! have a port with the same expected values. The `stats` tests are in the test
//! module of `stats.rs`.
//!
//! ## Differences from the C++
//!
//! See the module documentation of each file. The main ones:
//! - Lists of segment infos are copies, not pointers into the cache.
//! - Callbacks are posted to a [`chromium_base::task::TaskQueue`].
//! - The histograms are the per-thread [`chromium_base::metrics::Histograms`].
//! - `PeBinary` and `MsiBinary` are generic over [`chrome::updater::certificate_tag_internal::Bssl`],
//!   which gives the BoringSSL `CBS` and `CBB` calls as the traits `Cbs` and `Cbb`.
//!   `PeBinary` borrows the input binary, as the C++ keeps spans of it.
//! - Every read of a length or a sector number from the file is checked. A
//!   chain of FAT or DIFAT sectors that loops stops after as many steps as the
//!   FAT has entries, and a DIFAT count above the number of sectors in the
//!   file is an error.
//! - `BuildBinary` returns an empty vector where the C++ has `CHECK_GT`.
//!   `MsiBinary::set_tag` returns it as a value, as the C++ does.
//! - The packed structures are read and written field by field, little endian.
//! - `ReadStream` does not take the stream name, which the C++ uses only for
//!   its messages.

pub mod chrome {
    pub mod updater {
        pub mod certificate_tag_internal;
    }
}

pub mod leveldb_proto {
    pub mod internal {
        pub mod shared_proto_database_provider;
    }
    pub mod public {
        pub mod proto_database_provider;
    }
}

pub mod segmentation_platform {
    pub mod internal {
        pub mod database {
            pub mod segment_info_cache;
            pub mod segment_info_database;
        }
        pub mod selection {
            pub mod segment_result_provider;
        }
        pub mod stats;
    }
}
