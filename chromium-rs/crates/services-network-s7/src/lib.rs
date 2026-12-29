// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of the `services/network/public/cpp` files of the network service
//! client library: `simple_url_loader`, `initiator_lock_compatibility`,
//! `loading_params`, and the `service_main` entry type.
//!
//! Covered files:
//! - `services/network/public/cpp/initiator_lock_compatibility.{h,cc}`
//! - `services/network/public/cpp/loading_params.{h,cc}`
//! - `services/service_manager/public/cpp/service_executable/service_main.h`
//! - `services/network/public/cpp/simple_url_loader.{h,cc}`, in
//!   [`simple_url_loader`] with its body handlers, the body reader, and the
//!   upload data pipe getter. The watcher that C++ takes from `mojo::SimpleWatcher`
//!   is the [`simple_watcher`] trait, which the caller supplies.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! - `CrossOriginRedirectStripsAuthorizationHeader`, in
//!   `SimpleURLLoaderAuthorizationRedirectTest`. It runs through
//!   `net::test_server::EmbeddedTestServer` (`net/test/embedded_test_server/`),
//!   `NetworkContext` (`services/network/network_context.cc`) and
//!   `CorsURLLoaderFactory` (`services/network/cors/cors_url_loader_factory.cc`).
//!   None of these files is in `crates/INDEX.tsv`, so the test cannot run
//!   against this port. The scripted server here does not open sockets.
//! - The feature lookup of `kSimpleURLLoaderUseReadAndDiscardBodyOption`. The
//!   caller sets it with `SimpleURLLoader::set_read_and_discard_body_enabled`.
//! - Converting a `ResourceRequest` to the mojom `URLRequest`. This goes through
//!   [`simple_url_loader::SimpleUrlLoaderEnvironment`], which the network service
//!   sets per thread.
//!
//! ## Tests ported
//!
//! The tests of `simple_url_loader_unittest.cc` are in these modules. Each runs
//! the C++ test for the same parameter sets, through the scripted server:
//!
//! - `simple_url_loader::matrix_tests` (40): the tests that answer each URL
//!   with the responses of the C++ `EmbeddedTestServer`. They run for the five
//!   download types and the three read-and-discard settings, and with and
//!   without adoption of an in-progress load.
//! - `simple_url_loader::upload_tests` (14).
//! - `simple_url_loader::event_tests` (16): the event sequences of
//!   `simple_url_loader::mock_loader`, a port of `MockURLLoaderFactory`.
//! - `simple_url_loader::progress_tests` (6).
//! - `simple_url_loader::retry_tests` (3).
//! - `simple_url_loader::stream_tests` (4).
//! - `simple_url_loader::destroy_tests` (2).
//! - `simple_url_loader::timeout_tests` (7): the mock-clock tests.
//!
//! Those 92 tests are the C++ tests minus `CrossOriginRedirectStripsAuthorizationHeader`.
//! Each C++ test name has a Rust test of the same name, in one of these modules.
//! The inputs and expected values of all 92 were compared with the C++ test
//! bodies. In `upload_tests`, `UploadFileRange` and the other file uploads use
//! a stand-in for `services/test/data/title1.html`, which is not in the source
//! tree; their expected bytes are the stand-in's, not the real file's.
//!
//! `simple_url_loader::tests` (23) has the loader's own tests: the adopted pipe,
//! the created-from location, the weak pointer, and the task priority of each
//! request priority. `simple_url_loader::body` (8), `body_reader` (2),
//! `string_upload` (1) and `file_errors` (2) test their own modules. The tests of
//! `initiator_lock_compatibility_unittest.cc` are in
//! `initiator_lock_compatibility::tests` (2). `loading_params` (3) has no C++
//! unit test.
//!
//! `GzipBody` sets an encoded length of 20 bytes in the scripted response. The
//! loader does not decode bodies, so the test only checks that the encoded length
//! is smaller than the decoded one.
//!
//! ## Differences from the C++
//!
//! - `SetTimeoutTickClockForTest` takes an `Rc<dyn Clock>` (chromium-base
//!   `time::Clock`) and is per thread. The timer is posted on the queue with the
//!   delay that is left on the queue's clock until `timeout` after the hook
//!   clock's time. With no hook, the delay is the timeout, as C++ `Now()`. The
//!   mock-time tests set the hook to their queue, so the two clocks are equal
//!   there. chromium-base's `TaskQueue::post_delayed` has no clock argument, so
//!   a clock that moves apart from the queue is only approximated.
//! - Scripted server (accepted difference). The tests use
//!   [`simple_url_loader::scripted_server`], a scripted `URLLoaderFactory`, not
//!   the C++ `EmbeddedTestServer` and not a network service. Only the messages
//!   the C++ server produces are scripted.
//! - The response code is read from the serialized header block of the
//!   `URLResponseHead`, as the C++ mojom traits make the headers: the status
//!   line is parsed with `net_http_s1::HttpResponseHeaders::new`, which gives
//!   the code that the C++ parser gives (200 for a status line without a
//!   number). A response without headers is not HTTP (as a file URL), and its
//!   code is 200. That parser also takes the date and
//!   content-type parts of the headers, which the loader does not use, so the
//!   loader gives them no-op dependencies, and it records no
//!   `Net.HttpResponseCode2` histogram.
//! - The `SetFileUploadEventCallbacks` callbacks, the environment, and the
//!   `kSimpleURLLoaderUseReadAndDiscardBodyOption` setting are per thread. C++
//!   keeps the upload callbacks in one process-wide static.
//! - The six `AttachStringForUpload` overloads are one function, which takes the
//!   body as `Vec<u8>` and an optional content type. The two `AttachFileForUpload`
//!   overloads are one function with the offset and length. The default
//!   arguments of C++ are not used.
//! - `SimpleURLLoader` is one struct with shared state, not an abstract class
//!   with a `SimpleURLLoaderImpl`. Callbacks are taken out of the state before
//!   they run, so no borrow is held during user code.
//! - The URLLoaderClient receiver holds a `Weak` to the state, so dropping the
//!   loader cancels the request, as the C++ destructor does.
//! - `get_weak_ptr` returns a `SimpleURLLoaderWeakPtr`, which only answers
//!   whether the loader is alive (`is_alive`). It cannot reach the loader,
//!   because the loader is owned by its caller, not by the weak handle.
//! - `created_from` is the place that called `create` or `create_adopting`,
//!   taken with `#[track_caller]` and `std::panic::Location`.
//! - `get_task_priority` returns a `TaskPriority` computed as C++
//!   `GetTaskPriority` does. The file work of `SaveToFile` runs on the loader's
//!   queue, so the value does not change how the work is scheduled.
//! - `FileWriter::destroy` takes the writer and drops it on the loader's queue.
//!   C++ posts the destruction to the file sequence; here the queue is that
//!   sequence. A partly downloaded file is deleted before the writer is dropped,
//!   as C++ does, and a finished file is kept.
//! - Upload strings over `K_MAX_UPLOAD_STRING_SIZE_TO_COPY` (256 KiB, as
//!   `kMaxUploadStringSizeToCopy`) are streamed through a
//!   `StringUploadDataPipeGetter`. Smaller ones are copied into the request.
//! - Data-pipe readiness is not a Mojo signal. The caller provides a
//!   [`simple_watcher::SimpleWatcherFactory`], because Rust data pipes have no
//!   readiness watch.
//! - Retries reuse the `Rc<dyn URLLoaderFactory>` that was passed in, instead of
//!   cloning it.
//! - `OnReceiveRedirect` follows the redirect by default, as C++ does. A message
//!   without the native `net::RedirectInfo` fails the request with
//!   `ERR_UNEXPECTED`. `set_redirect_callback` takes the C++ callback with the
//!   redirect info. `set_on_redirect_callback` keeps the older signature, without
//!   the info.
//! - Some C++ `CHECK`s become `ERR_UNEXPECTED`: a null URLLoaderFactory in
//!   `Start`, a missing annotation tag, and an unexpected response in the
//!   receive callbacks. C++ `CHECK`s on the adopted endpoints in the constructor
//!   are not repeated, because Rust pipe types have no invalid state.
//! - The `DCHECK`s for a GET or HEAD upload are `debug_assert`s. The `DCHECK`s
//!   for data-pipe elements in a retry, and for file or bytes elements in the
//!   constructor, are not ported.
//! - The `GetTempDir` failure path of C++ is not modelled, because
//!   `std::env::temp_dir` always returns a path.
//! - Named download files are created with mode 0600. On ChromeOS (the
//!   `chromeos` feature of this crate) they get mode 0644, as
//!   `base::File::DoInitialize` gives them.
//! - Errors of a download file follow C++. Creating the file maps the errno with
//!   `base::File::OSErrorToFileError` and `net::FileErrorToNetError`, and the
//!   temporary file the same way. If that gives `OK`, `net::MapSystemError` is
//!   used. The errno tables were compared with `base/files/file_posix.cc` and
//!   `net/base/net_errors_posix.cc`. The errno values are those of the generic
//!   numbering, as x86-64 and AArch64 have them. They were checked against the
//!   system headers `asm-generic/errno-base.h` and `asm-generic/errno.h`, not the
//!   source tree. `ENOTSUP` is not in those headers; its value 95 is `EOPNOTSUPP`.
//!   The other architectures are not checked.
//! - The open of a named file uses `O_NOFOLLOW` in the open itself, so a link
//!   cannot be followed between a check and the open. A symbolic link fails the
//!   download. `O_NOFOLLOW` is 0100000 on Arm and PowerPC, 32-bit and 64-bit, and
//!   0400000 on the other architectures. The values were compared with those of
//!   the `libc` crate.
//! - Temporary download files get a random name that differs from the C++ one.
//! - The file work of a download (create, write, delete) runs on the loader's
//!   queue, when the body is read. C++ runs it on a file sequence. A file that
//!   cannot be created is reported at once, not in a posted task.
//! - A string upload that is streamed fails its read with `ERR_FAILED` when no
//!   environment is set. C++ has no such case, since its watchers always exist.
//! - `MAX_BYTES_TO_SNIFF` is `kMaxBytesToSniff` of `net/base/mime_sniffer.h`,
//!   which is 1024 in that header.
//! - No `unsafe` code in this crate.
//!
pub mod initiator_lock_compatibility;
pub mod loading_params;
pub mod service_main;
pub mod simple_url_loader;
pub mod simple_watcher;
