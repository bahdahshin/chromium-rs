// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of the C++ files of `chromeos/ash/components/growth`,
//! `chromeos/ash/components/login/auth`,
//! `chromeos/ash/components/mojo_proxy/mojo_core` and
//! `chromeos/ash/components/proximity_auth/messenger_observer.h`.
//!
//! The files of this crate:
//! - `growth/campaigns_logger.h`, `growth/campaigns_logger.cc`: [`campaigns_logger`]
//! - `growth/campaigns_utils.h`, `growth/campaigns_utils.cc`: [`campaigns_utils`]
//! - `login/auth/public/challenge_response_key.h` and `.cc`: [`challenge_response_key`]
//! - `login/auth/challenge_response/key_label_utils.h` and `.cc`: [`key_label_utils`]
//! - `login/auth/safe_mode_delegate.h`: [`safe_mode_delegate`]
//! - `mojo_core/core/atomic_flag.h` and `.cc`: [`mojo_core::atomic_flag`]
//! - `mojo_core/core/embedder/process_error_callback.h`: [`mojo_core::embedder`]
//! - `mojo_core/public/c/system/platform_handle.h`, `invitation.h`, `buffer.h`,
//!   `message_pipe.h`, `quota.h` and `trap.h`: [`mojo_core::public::c::system`]
//! - `mojo_core/public/cpp/platform/platform_handle.h` and `.cc`:
//!   [`mojo_core::public::cpp::platform::platform_handle`]
//! - `mojo_core/core/platform_handle_utils.h` and `.cc`: [`mojo_core::platform_handle_utils`]
//! - `mojo_core/core/platform_shared_memory_mapping.h` and `.cc`: [`mojo_core::platform_shared_memory_mapping`]
//! - `mojo_core/core/ports/user_message.h` and `.cc`, `message_filter.h`,
//!   `user_data.h`: [`mojo_core::ports`]
//! - `proximity_auth/messenger_observer.h`: [`messenger_observer`]
//!
//! The C entry points of `mojo_core/public/c/system/` are the traits
//! `PlatformHandleFunctions`, `QuotaFunctions`, `TrapFunctions`,
//! `BufferFunctions`, `MessagePipeFunctions` and `InvitationFunctions`. The core
//! implements them, and the caller supplies the implementation.
//!
//! The directory `mojo_core/core/` is flattened, so its files are in
//! `mojo_core` directly, and `mojo_core/public/` keeps its layout.
//!
//! ## Not ported
//!
//! - `mojo_core/public/c/system/buffer.h`: `MojoMapBuffer` and `MojoUnmapBuffer`
//!   give a pointer into the mapped memory, which the core owns until
//!   `MojoUnmapBuffer` is called. They are not in [`BufferFunctions`].
//! - `mojo_core/public/c/system/message_pipe.h`: `MojoAppendMessageData` and
//!   `MojoGetMessageData` give a buffer into the message, which the caller uses
//!   after the call returns. They are not in [`MessagePipeFunctions`].
//! - `public/cpp/platform/platform_handle.h` and `.cc`: the Windows, Fuchsia and
//!   Apple functions are not ported, since the crate is for Linux and ChromeOS.
//!   They are marked `other-system` in `PORTED.tsv`.
//! - `mojo_core/core/ports/message_filter.h`: the `UserMessageEvent` type is in
//!   another file, so the filter names it as an associated type.
//!
//! No C++ test is in this slice, so no test is left out.
//!
//! ## Differences from the C++
//!
//! - Singletons: `CampaignsLogger` is per thread. [`campaigns_logger::CampaignsLogger::get`]
//!   panics where the C++ `CHECK` fails, and the logger is gone when its owner
//!   is dropped.
//! - `LOG(ERROR)`, `SYSLOG(INFO)` and `VLOG(2)` are written by the caller's
//!   [`campaigns_logger::LogSink`].
//! - `base::Location` is [`campaigns_logger::Location`]. The file name is the
//!   path given to `file!()`, not the path with the source-root prefix removed.
//! - `base::Time` is written with the UTC format of `operator<<`, computed here
//!   from the Unix time.
//! - `GetHistogramMaxCampaignId` saturates at `i32::MAX` for large ids.
//! - `ChallengeResponseKey` has public fields in place of getters and setters.
//!   Its `==` ignores the extension id, as in C++.
//! - Binary data is `Vec<u8>`: the SPKI DER of a key.
//! - `GenerateChallengeResponseKeyLabel` returns `None` for an empty list.
//! - `PlatformHandle` holds an `OwnedFd`, so an invalid descriptor cannot be held.
//!   A handle made from one, a clone of an empty handle, or a duplicate that fails
//!   is empty (`PlatformHandleType::None`), where the C++ gives a `kFd` handle.
//!   `Clone` uses `OwnedFd::try_clone`, which sets close-on-exec, while C++ `dup`
//!   does not.
//! - `FromMojoPlatformHandle` takes an `adopt_fd` function, since taking ownership
//!   of a raw descriptor needs `unsafe` code. A negative value gives an empty
//!   handle.
//! - `PlatformSharedMemoryMapping` does not map memory itself. The region calls
//!   (deserialize, map and serialize, for each mode) are supplied by the caller
//!   through [`mojo_core::platform_shared_memory_mapping::PlatformSharedMemoryRegionOps`].
//!   `get_base` returns the mapped bytes as a slice, where C++ returns a
//!   `void*`. An empty mapping gives an empty slice, where C++ gives `nullptr`.
//! - `MojoArmTrap` and `MojoUnwrapPlatformSharedMemoryRegion` have no capacity
//!   argument in their traits: the blocking events and the platform handles are
//!   returned as a `Vec`. So the C error `MOJO_LEGACY_RESULT_INVALID_ARGUMENT`
//!   for a region storage that is too small does not happen here, and the trait
//!   does not limit the blocking events of the trap.
//! - `MojoSetDefaultProcessErrorHandler` takes `None` where the C handler is null.
//!   `MojoSendInvitation` and `MojoAcceptInvitation` take `None` for null
//!   options. The pointer fields of the invitation structs are slices.
//! - `AtomicFlag` has `get` and `set`. The C++ implicit `bool` conversion is not
//!   ported, since Rust has no implicit conversions.
//! - `UnwrapAndClonePlatformProcessHandle` returns the process id as
//!   `Option<i32>`, where `None` is `base::Process()`.
//! - `MessengerObserver` names `RemoteStatusUpdate` as an associated type, since
//!   `messenger.h` is in another crate.

pub mod campaigns_logger;
pub mod campaigns_utils;
pub mod challenge_response_key;
pub mod key_label_utils;
pub mod messenger_observer;
pub mod mojo_core;
pub mod safe_mode_delegate;
