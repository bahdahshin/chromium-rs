// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of the C++ files of this slice of Chromium: the disk cache
//! storage blocks and indexes, WebSocket events and predictors, cookie change
//! events, the QUIC task runner, the HLS tag names, the Direct3D 11 format
//! check and some media constants.
//!
//! ## C++ files covered
//!
//! - `net/disk_cache/blockfile/storage_block.h` and `storage_block-inl.h` as
//!   [`blockfile::storage_block`]
//! - `net/disk_cache/simple/post_operation_waiter.{h,cc}` as
//!   [`simple::post_operation_waiter`]
//! - `net/disk_cache/simple/simple_index_delegate.h` as
//!   [`simple::simple_index_delegate`]
//! - `net/disk_cache/sql/indexed_pair_set.h` as [`sql::indexed_pair_set`]
//! - `net/disk_cache/sql/sql_persistent_store_in_memory_index.{h,cc}` as
//!   [`sql::sql_persistent_store_in_memory_index`]
//! - `net/disk_cache/sql/sql_write_buffer_memory_monitor.{h,cc}` as
//!   [`sql::sql_write_buffer_memory_monitor`]
//! - `net/quic/quic_task_runner.{h,cc}` as [`quic::quic_task_runner`]
//! - `net/dns/address_sorter.h` as [`dns::address_sorter`]
//! - `net/dns/address_sorter_posix.{h,cc}` as [`dns::address_sorter_posix`],
//!   which defines `AddressSorter::CreateAddressSorter` for POSIX
//! - `net/cookies/cookie_change_dispatcher.{h,cc}` as
//!   [`cookies::cookie_change_dispatcher`]
//! - `net/websockets/websocket_deflate_predictor.h` as
//!   [`websockets::websocket_deflate_predictor`]
//! - `net/websockets/websocket_deflate_predictor_impl.{h,cc}` as
//!   [`websockets::websocket_deflate_predictor_impl`]
//! - `net/websockets/websocket_event_interface.h` as
//!   [`websockets::websocket_event_interface`]
//! - `media/formats/hls/tag_name.{h,cc}` as [`media::formats::hls::tag_name`]
//! - `media/formats/mp4/parse_result.h` as [`media::formats::mp4::parse_result`]
//! - `media/formats/mpeg/adts_constants.h` as
//!   [`media::formats::mpeg::adts_constants`]
//! - `media/gpu/macros.h` as [`media::gpu::macros`]
//! - `media/gpu/windows/d3d11_video_device_format_support.{h,cc}` as
//!   [`media::gpu::windows::d3d11_video_device_format_support`]
//!
//! ## Not ported
//!
//! - `net/dns/address_sorter_posix.cc`, the Android branch of
//!   `CreateAddressSorter` (`AddressSorterAndroid`), and the Apple and BSD
//!   branch of `AddressSorterPosix::OnIPAddressChanged`, which reads
//!   `getifaddrs()`. Only the Linux and ChromeOS side is ported.
//! - `net/dns/connect_predictor.{h,cc}`: the class is not ported. The sorter
//!   takes the two methods it calls as [`dns::address_sorter_posix::ConnectPredictor`].
//!   The C++ `Create()` gives no predictor on Linux by default, so
//!   [`dns::address_sorter_posix::create_address_sorter`] gives none.
//! - `ClientSocketFactory::GetDefaultFactory()` is not in this tree. The
//!   platform sockets come from the caller, so `create_address_sorter` takes
//!   the socket factory, the histogram recorder and the clock as parameters.
//! - The logs: `LOG`, `DLOG`, `DVLOG` and `DLOG_IF`. The `DLOG(ERROR)` of the
//!   MP4 macro and the `DVLOG_IF` of `media/gpu/macros.h` are not written.
//! - The sequence checks, `SEQUENCE_CHECKER` and `DCHECK_CALLED_ON_VALID_SEQUENCE`.
//!   The types are not `Send`, which keeps them on one thread.
//! - `StorageBlock::Load` and `Store` with a callback are ported, but the
//!   callbacks run when the net-disk-cache-s1 file posts them. See the
//!   differences below.
//!
//! ## Tests not ported
//!
//! The C++ `AddressSorterTest.Sort` is ported with a fake socket factory in
//! place of the platform one, and its expected result is still OK. The
//! `AddressSorterPosixTargetNetworkTest.PassesTargetNetworkToSocketFactory`
//! test is ported too. Both are in the `tests` module of
//! `dns::address_sorter_posix`.
//!
//! The other tests of the `*_unittest.cc` files of this slice are ported in the
//! `tests` modules of their files.
//! `media/gpu/windows/d3d11_video_device_format_support_unittest.cc` uses gmock
//! mocks of the Direct3D 11 objects. Its four tests are ported against fakes of
//! the traits of the Direct3D 11 calls, with the same outcomes.
//! `net/websockets/websocket_deflate_predictor_impl_test.cc` is ported too,
//! though it is not in the list of tests of the slice.
//!
//! ## Differences from the C++
//!
//! - [`blockfile::storage_block::StorageBlock`] keeps its data as a `Vec<T>` in
//!   an `Rc<RefCell<_>>`, since safe Rust cannot give a byte view of a typed
//!   value. [`blockfile::storage_block::StorageBlock::data`] returns a `RefMut`
//!   to the first element, in place of the `T*`. The guard must be dropped
//!   before a call that loads, stores or discards the same data, or the call
//!   panics.
//! - The `FileBlock` view of a block, `as_span`, is the on-disk image of the
//!   data, not the typed data. Loading copies the image into the data, and
//!   storing copies the data into the image.
//! - Sharing data is sharing the `Rc`. `set_data` takes an `Option` of it. An
//!   empty vector is no data, as an empty C++ span is: the block allocates its
//!   own data on the next use.
//! - `verify_hash` and `calculate_hash` panic when there is no data.
//! - The asynchronous `load_with_callback` and `store_with_callback` run the
//!   read or write of `net-disk-cache-s1` now, and its reply is posted. The
//!   data is copied when the read or write is done, which is before the
//!   callback runs.
//! - `base::PersistentHash` is a copy of the private function of
//!   `net-disk-cache-s2`, since that one is not public.
//! - [`sql::indexed_pair_set::IndexedPairSet`] uses `std::collections::HashMap`,
//!   so the order of `for_each` differs from the C++ order. The queries take
//!   references. `contains` and `contains_pair` are the two C++ `Contains`
//!   overloads. `get` and `get_mut` are the two C++ `Get` overloads.
//! - [`sql::sql_persistent_store_in_memory_index::SqlPersistentStoreInMemoryIndex::new`]
//!   takes the `FeatureList` to read the consolidated-index feature from, in
//!   place of the global feature list.
//! - The `(size, hints)` bit-fields of the consolidated entry are one `u32`, with
//!   the 30-bit size in the low bits and the 2-bit hints above, as in C++.
//! - A `double` time that does not fit in `uint32_t` saturates in Rust, and so
//!   does the stored last-used time.
//! - The test that uses `base::Time::Now()` uses a fixed time with a fraction
//!   of a second, since no wall clock is ported here.
//! - [`sql::sql_write_buffer_memory_monitor::ScopedReservation::assign`] does
//!   not give back the bytes of the reservation it replaces, as the C++ move
//!   assignment does not. The monitor is kept with a `Weak` reference, in place
//!   of the `WeakPtr`.
//! - [`simple::post_operation_waiter::SimplePostOperationWaiterTable`] takes the
//!   callbacks out of the table before it runs them, so a callback may use the
//!   table. A caller that shares the table in a `RefCell` must not hold a borrow
//!   while it calls `on_operation_complete`.
//! - `media::hls::TagName` lookups search the table in order, not by binary
//!   search. The results are the same. `get_tag_kind` and `tag_name_to_string`
//!   return `None` where the C++ `NOTREACHED()` is.
//! - The Direct3D 11 calls are traits, and a failed call is `None`. The
//!   constants are not checked against the Windows SDK headers, which are not
//!   in this source tree.
//! - `SafeArrayMemcpy` is one function for a Rust array, since the C++ overloads
//!   for a C array and a `std::array` are the same type in Rust.
//! - The `WebSocketEventInterface` methods take `&mut self`, since the C++
//!   methods are not `const`. `base::RepeatingCallback` is `Rc<dyn Fn>`, and
//!   `base::OnceCallback` is `Box<dyn FnOnce>`.
//! - `CookieChangeInfo::new` checks its debug conditions with `debug_assert!`.
//! - [`dns::address_sorter_posix::AddressSorterPosix`] is not thread-safe. Its
//!   state is in `Rc` and `RefCell`, so it stays on one thread. Its sort
//!   contexts hold the sorter weakly. A sort with no endpoints never runs its
//!   callback.
//! - The sorter sorts with an insertion sort, which is stable, in place of
//!   `std::stable_sort`. The order of RFC 3484 rule 9 is not transitive across
//!   IPv4 and IPv6 addresses, and for such lists the two may give different
//!   orders. With a transitive order the results are the same.
//! - An address that is neither IPv4 nor IPv6 has scope `SCOPE_UNDEFINED`, and
//!   the policy value zero, where the C++ code hits `NOTREACHED()`.

pub mod blockfile;
pub mod cookies;
pub mod dns;
pub mod media;
pub mod quic;
pub mod simple;
pub mod sql;
pub mod websockets;
