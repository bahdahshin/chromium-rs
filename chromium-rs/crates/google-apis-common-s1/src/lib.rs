// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of the files of Chromium's `google_apis/common` and of
//! `media/formats/mp4/avc`, slice `google-apis-common-s1`.
//!
//! Covered files:
//! - `google_apis/common/api_error_codes.{h,cc}` in [`api_error_codes`].
//! - `google_apis/common/base_requests.{h,cc}` in [`base_requests`].
//! - `google_apis/common/time_util.{h,cc}` in [`time_util`].
//! - `google_apis/common/task_util.{h,cc}` in [`task_util`], which
//!   `base_requests.cc` needs. The file is in no other crate.
//! - `google_apis/credentials_mode.{h,cc}` in [`credentials_mode`].
//! - `media/formats/mp4/avc.{h,cc}` in [`avc`]. The same file is ported in
//!   `media-formats-mp4-1`, which uses the shared helpers of that crate. This
//!   crate has its own copy of the functions, with the same tests, so that the
//!   slice counts. The helper types (bit reader, subsample entry, video codec,
//!   media log and the bitstream converter trait) are used from
//!   `media-formats-mp4-1`.
//!
//! ## State
//!
//! This crate has not been accepted, because the handling of encrypted video
//! data in `avc` is not ported, three of its C++ tests are weaker than the
//! original, and five files were not compared with the C++.
//!
//! ## Not ported
//!
//! - `base_requests.cc`: the branch of `WriteFileData` for systems other than
//!   POSIX, which creates the file with `base::File`. Only the POSIX branch is
//!   here, and it is used on Linux and ChromeOS.
//! - Logging (`DVLOG`, `DLOG`, `LOG`) in all files. The messages are not sent
//!   anywhere. The message of a JSON parse error is therefore not read.
//! - `avc.cc`: encrypted streams in `analyze_annexb` and
//!   `insert_param_sets_annexb`. Both return
//!   [`avc::AvcError::EncryptedStreamNotSupported`] when given subsamples,
//!   because `h264-parser` has no encrypted-stream support.
//! - `avc.cc`: `AVCBitstreamConverter::convert_and_analyze_frame` returns
//!   `false` for an encrypted frame, for the same reason.
//! - `request_sender.h`: this is in no crate. [`base_requests::RequestSender`]
//!   has only the methods that `base_requests.cc` calls.
//!
//! ## Tests not ported
//!
//! - `base_requests_unittest.cc`: `UrlFetchRequestBaseResponseCodeOverride`,
//!   `CrossOriginRedirectFailsRequest`, `AuthorizationHeaderKeptOnSameOriginRedirect`
//!   and `ExtraCorsExemptRequestHeadersSent` start the request through
//!   `RequestSender::StartRequestWithAuthRetry`, which is in
//!   `google_apis/common/request_sender.cc`. That file is in no slice. The tests
//!   also need `net::EmbeddedTestServer` and the network service.
//! - `avc_unittest.cc`: `ConvertAndAnalyzeFrameSkipsParamSetsForSEIRecoveryInEncryptedContent`
//!   needs encrypted analysis, which `h264-parser` does not provide.
//! - `avc_unittest.cc`: `StringConversionFunctions`, `ReservedNalUnitsIgnored`
//!   and `InsertParamSetsAnnexB` are ported on clear content only. The C++
//!   helper `AvcStringToAnnexB` also writes encrypted subsamples, and C++ marks
//!   the subsample boundaries with spaces in the expected strings. The Rust
//!   helper writes no subsamples, so `StringConversionFunctions` compares the
//!   names with spaces, which is what C++ gives when each name is its own
//!   subsample. The two `InsertParamSetsAnnexB` cases whose C++ expected string
//!   has a space at a subsample boundary, `AUD I` (`AUD SPS,SPS,PPS,I`) and
//!   `AUD,SEI I` (`AUD,SPS,SPS,PPS,SEI I`), are not ported until the encrypted
//!   analysis exists. The other cases are ported with the C++ expected values.
//!
//! Ported here: `base_requests_unittest.cc` `ParseValidJson`, `ParseInvalidJson`
//! and `BaseRequestsHttpRequestMethodEnumTest::ConvertsToString`; the tests of
//! `time_util_unittest.cc` (all six); and the other tests of `avc_unittest.cc`,
//! including the `TEST_P` cases, which run for each length size.
//!
//! ## Differences from the C++
//!
//! - `UrlFetchRequestBase` is a handle to shared state. The subclass is an
//!   `Rc<dyn UrlFetchRequestHooks>` with `&self` methods, so no `RefCell` borrow
//!   is held while a hook runs. Callbacks given to the URL loader hold a `Weak`.
//! - The blocking task runner is taken from [`base_requests::RequestSender`].
//!   The file work runs on it, and the reply runs on the sender's task runner,
//!   as `PostTaskAndReply` does.
//! - `ParseJson` and `MapJsonErrorToReason` take bytes and return `Option`. Text
//!   that is not UTF-8 is not valid JSON.
//! - `ApiErrorCode` is a newtype, because the code of a response can be any
//!   HTTP status. Values that are not listed keep their number.
//! - Header lines of the subclass are `String`s. Bodies and upload contents are
//!   `Vec<u8>`, because C++ `std::string` may hold any bytes.
//! - `GetContentCallback` gets the bytes, not a `unique_ptr<std::string>`.
//! - The response code of a response head is read with
//!   `net_http_s1::http_response_headers::HttpResponseHeaders`. Its time and
//!   content-type helpers are stubs that return nothing, because the request
//!   reads only the response code and the raw header block. A head without
//!   headers gives -1.
//! - `Authorization: Bearer <token>` stops the token at its first NUL byte, as
//!   `%s` does in C.
//! - A negative upload offset or length in `GetContentFile` is passed as 0,
//!   because the loader takes unsigned values.
//! - The output file is opened with `O_CREAT | O_TRUNC | O_WRONLY | O_NOFOLLOW`
//!   and mode 0600. `O_NOFOLLOW` is 0400000, the value of the generic Linux
//!   numbering, which x86, x86-64, Arm and AArch64 use. On other systems no
//!   `O_NOFOLLOW` is passed, so a symbolic link is followed there. The value
//!   was not compared with a kernel header, since none is in the source tree.
//! - The request id of [`base_requests::UrlFetchRequestBase::id`] is the address of the
//!   shared state. It is not in C++.
//! - `OnRetry` is `NOTREACHED` in C++. Here it is a `debug_assert` and the
//!   retry is dropped.
//! - Local time in `time_util` is given by a [`time_util::LocalTimeZone`].
//!   [`time_util::get_time_from_string`] and the other functions without a zone
//!   use UTC, because Rust's standard library has no system time zone.
//! - `base::Time` has no calendar conversion in `chromium-base`. The
//!   `Exploded` type and the conversions are in [`time_util`].
//! - The pieces of `task_util.h` are generic over one argument tuple, since
//!   Rust has no variadic templates.

pub mod api_error_codes;
pub mod avc;
pub mod base_requests;
pub mod credentials_mode;
pub mod task_util;
pub mod time_util;
