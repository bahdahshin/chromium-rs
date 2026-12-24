// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of the signaling helpers in `remoting/signaling/`.
//!
//! C++ files covered (`remoting/signaling/`):
//!   * `signaling_id_util.{h,cc}` -> [`signaling_id_util`]
//!   * `signaling_address.{h,cc}` -> [`signaling_address`]
//!   * `message_tracker.{h,cc}` -> [`message_tracker`]
//!   * `signaling_tracker.h` -> [`signaling_tracker`]
//!   * `xmpp_constants.{h,cc}` -> [`xmpp_constants`]
//!
//! ## Not ported
//!   * `jingle_message_xml_converter.{h,cc}`: converts between libjingle XML
//!     elements and `JingleMessage`, `JingleMessageReply`,
//!     `JingleTransportInfo` and `ContentDescription`. Those types are in
//!     `jingle_data_structures.h` and `content_description.h`, which are not
//!     in this slice, and the XML tree is libjingle's `XmlElement`. Porting it
//!     here would copy those types.
//!   * `signal_strategy.{h,cc}`: the `SignalStrategy` interface and its
//!     `Listener` use `JingleMessage` and `JingleMessageReply`. `ParseStanzaXml()`
//!     depends on the XML converter above and on libjingle parsing.
//!   * `message_channel.{h,cc}`: the stream state machine depends on
//!     `HttpStatus`, `ScopedProtobufHttpRequest`, `net::BackoffEntry`, the
//!     base delay timer and the backoff policy of `FtlServicesContext`. None of
//!     these is in this slice, and the slice has no unit test for it.
//!   * `message_channel_strategy.h`: an interface whose methods use
//!     `HttpStatus`, `ScopedProtobufHttpRequest` and the callback types of
//!     those classes. It has no logic of its own.
//!   * `registration_manager.h`: an interface whose callback uses
//!     `HttpStatus`. It has no logic of its own.
//!
//! ## Tests not ported
//!   * `jingle_message_xml_converter_unittest.cc` (26 tests): depends on the
//!     XML converter above.
//!   * The XML parts of `signaling_address_unittest.cc` are not ported. The
//!     tests `ParseAddress`, `ParseEmptySignalingId`, `ParseMissingSignalingId`,
//!     and the four `SetInMessage*` tests are ported in adapted form. See
//!     "Differences".
//!   * `signaling_id_util_unittest.cc`, `message_tracker_unittest.cc`: all
//!     tests are ported.
//!
//! ## Differences from the C++
//!   * There is no XML element type. [`signaling_address::SignalingAddress::parse`]
//!     takes the value of the `from` or `to` attribute, and an empty string
//!     stands for a missing attribute. [`signaling_address::SignalingAddress::attribute_for_message`]
//!     returns the attribute name and value that the caller writes.
//!   * `SplitSignalingIdResource()` takes `Option<&mut String>` for its
//!     outputs. The C++ code takes nullable pointers. Its outputs are
//!     written only on the same paths as in C++.
//!   * `GetFtlInfo()` returns `Option<(email, registration_id)>`. It returns
//!     `None` where the C++ returns false. It also returns `None` for an FTL
//!     address whose ID has no resource, or whose resource is shorter than
//!     the FTL prefix. Such an address is only made by
//!     `create_ftl_system_address()`. Here nothing is written in that case.
//!   * The C++ DCHECKs for an empty address, and for an address without a
//!     `/` in `GetFtlInfo()`, are not checked here. Release builds do not
//!     check them either. An empty address gives an empty CORP address.
//!   * `MessageTracker` takes a [`chromium_base::task::TaskQueue`]. The queue
//!     is the clock and the timer. The C++ class uses the global clock and
//!     task runner. The C++ timer is destroyed with the tracker, so here
//!     `Drop` cancels the pending cleanup task.
//!   * The canonical UUID check in `IsValidFtlSignalingId()` is a copy of
//!     `base::Uuid::ParseLowercase()` for the 36-character form. The base
//!     module is not in this slice.
//!   * `kCorpSignalingDomain` is copied from `corp_messaging_constants.cc`
//!     as [`signaling_address::CORP_SIGNALING_DOMAIN`].
//!   * `LOG()` calls are not ported. The behaviour they accompany is kept.
//!   * `NOTREACHED()` in the `SignalingAddress` constructor is not ported.
//!     Every `Channel` value is handled there.
//!   * Some tests are not in the C++ files. They are extra checks of the
//!     ported code: `uuid_must_be_lowercase_canonical` in
//!     `signaling_id_util`, `corp_domain_match_ignores_case` and
//!     `system_ftl_address_without_resource_is_not_ftl_info` in
//!     `signaling_address`, and `retracking_restarts_the_tracking_time` and
//!     `cleanup_timer_is_not_restarted_after_it_fires` in `message_tracker`.
//!     The last two have expected values derived from the C++ code.

pub mod message_tracker;
pub mod signaling_address;
pub mod signaling_id_util;
pub mod signaling_tracker;
pub mod xmpp_constants;
