// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of Chromium's `components/zucchini/patch_reader.{h,cc}`,
//! `components/zucchini/patch_writer.{h,cc}`, `components/zucchini/zucchini.h`,
//! and `components/update_client/utils.{h,cc}` (the Linux and ChromeOS side).
//!
//! The modules are [`patch_reader`], [`patch_writer`], [`zucchini`] and
//! [`utils`].
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## C++ files covered
//!
//! - `components/zucchini/patch_reader.h`, `patch_reader.cc`: [`patch_reader`].
//! - `components/zucchini/patch_writer.h`, `patch_writer.cc`: [`patch_writer`].
//! - `components/zucchini/zucchini.h`: [`zucchini`]. The declarations only: the
//!   functions are in `zucchini_gen.cc` and `zucchini_apply.cc`, which are in
//!   no crate, so they are the methods of the trait [`zucchini::Zucchini`].
//! - `components/update_client/utils.h`, `utils.cc`: [`utils`], without the
//!   Windows branches.
//!
//! ## Not ported
//!
//! - `components/zucchini/zucchini.h`: the implementations of `GenerateBuffer`
//!   and `ApplyBuffer`, which are in `zucchini_gen.cc` and `zucchini_apply.cc`.
//!   Those files are in no crate.
//! - `components/update_client/utils.cc`, Windows: `UTF8ToStringType` and
//!   `StringTypeToUTF8` (the `std::wstring` conversions), and the
//!   `OSInfo::IsWowX86OnARM64` check in `GetArchitecture`.
//! - `components/update_client/utils_unittest.cc`, `VerifyFileHash256`: the
//!   first check uses `jebgalgnebhfojomionfpkfelancnnkf.crx`, which is not in the
//!   source tree. The other checks use an empty file that the test writes.
//! - `components/update_client/utils_unittest.cc`, `RetryFileOperation`: the
//!   part that launches `cmd.exe` and `CleanupDirectoriesOlderThan`'s Windows
//!   test are Windows-only.
//! - `components/crx_file/id_util.h` and `components/update_client/update_client.h`
//!   are in no crate. See "Differences from the C++".
//!
//! ## Tests not ported
//!
//! - `components/update_client/utils_unittest.cc`, `CleanupDirectoriesOlderThan`
//!   and the Windows part of `RetryFileOperation`: compiled for Windows only.
//! - `components/update_client/utils_unittest.cc`, `VerifyFileHash256`: see
//!   "Not ported".
//!
//! The other tests of `utils_unittest.cc` are ported, including the POSIX
//! symbolic link tests.
//!
//! ## Differences from the C++
//!
//! - Methods that need `crypto::hash::Sha256` take a `&dyn Primitives` from
//!   `crypto-s1`, as the crypto crate requires. The C++ uses BoringSSL directly.
//! - `zucchini::Zucchini`: the trait's default methods are the deprecated
//!   overloads of the header. Each sets the options that the header comment
//!   gives.
//! - Patch reading and writing take `&dyn Disassemblers` (from
//!   `components-zucchini-s1`), since `DisassemblerVersionOfType` is a
//!   function of the list of disassemblers, which the caller provides.
//! - `EnsemblePatchWriter::from_images` returns `None` where the C++
//!   `checked_cast` would `CHECK`. `EnsemblePatchWriter::add_element` returns
//!   `false` if the element does not fit, and adds nothing.
//! - `PatchElementWriter::set_target_sink` keeps an existing sink for the same
//!   pool, as `std::map::emplace` does in C++, although the C++ comment says it
//!   replaces it.
//! - The default `Element` has the `Unknown` executable type.
//! - The packed C++ structs `PatchHeader` and `PatchElementHeader` are read and
//!   written as byte images, with `from_ne_bytes` and `to_ne_bytes`, from
//!   `chrome-installer-s2`.
//! - `base::CheckedNumeric<offset_t>` is `Option<OffsetT>`, with `None` for an
//!   invalid value. The sum is computed exactly and checked against `OffsetT`.
//! - `utils`: the `base::FilePath` is `PathBuf` and `StringType` is `String`.
//!   The UTF-8 conversions are the identity, as on Linux.
//! - `utils`: `CrxComponent` and `CrxInstallerResult` are stand-ins with only
//!   the fields that these functions use. The C++ types are in
//!   `update_client.h`, which is in no crate.
//! - `utils`: `crx_file::id_util` is the trait [`utils::CrxIdUtil`], which the
//!   caller implements. That file is in no crate.
//! - `utils`: `ElapsedMillisecondsSince`, `CleanupDirectoriesOlderThan` take a
//!   `&dyn Clock` (from `chromium-base`), so that the time can be controlled.
//!   [`utils::SystemClock`] is the real clock.
//! - `utils`: `RetryFileOperation` takes `&mut dyn FnMut`. The loop is the C++
//!   loop, so a `tries` of 0 wraps on a failure, and a first success with 0 gives
//!   false, as in C++.
//! - `utils`: `GetArchitecture` is the architecture of the build, from
//!   `std::env::consts::ARCH`, not `uname`. The values for x86 and x86_64 are the
//!   same. Other machines may give other names.
//! - `utils`: `CreateTempDirectory` makes its names from a counter and the time,
//!   not from the `mkdtemp` template. Directory creation is exclusive, so a
//!   name that is in use is tried again. The directory has mode 0700, as the
//!   `mkdtemp` directory has.
//! - `utils`: `CleanupDirectoriesOlderThan` uses the status-change time as the
//!   creation time, as the C++ `File::Info` does on Linux.
//! - `utils`: the ChromeOS branches are behind the cargo feature `chromeos`.
//! - `utils::VerifyFileHash256` opens with `O_NOFOLLOW` on Linux. The value of
//!   `O_NOFOLLOW` depends on the processor architecture. Its value was not
//!   compared with a kernel header in the source tree.
//! - Test temporary directories are made under `std::env::temp_dir()`, with a
//!   prefix of the test. The C++ test changes the current directory for
//!   `CleanupStalePartialDownloadsEmptyCacheRootDoesNothing`. The port does not,
//!   since the tests run in parallel.
//! - The patch round trip tests in `patch_roundtrip_tests` are the crate's own:
//!   `patch_read_write_unittest.cc` is not in this slice.

pub mod patch_reader;
#[cfg(test)]
mod patch_roundtrip_tests;
pub mod patch_writer;
pub mod utils;
pub mod zucchini;
