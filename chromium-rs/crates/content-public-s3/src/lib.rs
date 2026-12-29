// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files from Chromium's `content/public/browser` and
//! `content/public/renderer` headers.
//!
//! ## Files ported
//!
//! - `content/public/browser/storage_partition_config.{h,cc}`, in
//!   [`storage_partition_config`].
//! - `content/public/browser/session_storage_namespace_handle.{h,cc}`, in
//!   [`session_storage_namespace_handle`].
//! - `content/public/browser/web_contents_user_data.h`, in
//!   [`web_contents_user_data`].
//! - `content/public/common/url_constants.h`, in [`url_constants`].
//! - `content/public/browser/web_contents.{h,cc}`, in [`web_contents`].
//! - `content/public/browser/web_contents_observer.{h,cc}`, in
//!   [`web_contents_observer`].
//! - `content/public/browser/render_process_host.h`, in [`render_process_host`].
//! - `content/public/renderer/render_frame.h`, in [`render_frame`].
//! - `content/public/renderer/render_frame_observer.{h,cc}`, in
//!   [`render_frame_observer`].
//!
//! ## Not ported
//!
//! - `content/public/browser/web_contents_user_data.h`: the macros
//!   `WEB_CONTENTS_USER_DATA_KEY_DECL` and `WEB_CONTENTS_USER_DATA_KEY_IMPL`.
//!   The key of each type is its `TypeId`, so no declaration is needed.
//! - `content/public/browser/storage_partition_config.h`: the friend function
//!   `CreateStoragePartitionConfigForTesting` is ported as
//!   [`storage_partition_config::create_storage_partition_config_for_testing`],
//!   so it is in the list of functions, not here.
//! - `content/public/browser/web_contents.h`, for Android only: the JNI traits
//!   `FromJniTrait` and `ToJniTrait`, `FromJavaWebContents`, `GetJavaWebContents`,
//!   `GetJavaCreatorLocation`, `ActivateNearestFindResult`,
//!   `RequestFindMatchRects`, `GetJavaInterfaces`, the importance functions
//!   `GetPrimaryMainFrameImportanceForTesting`,
//!   `GetPrimaryPageSubframeImportanceForTesting` and `SetPrimaryPageImportance`,
//!   and `SetSelectionPopupDelegate`. The `DidChooseColorInColorChooser` and
//!   `DidEndColorChooser` methods are Android and iOS only.
//! - `content/public/browser/web_contents.h`, for macOS only:
//!   `ForbidExternalPopupMenus`.
//! - `content/public/browser/render_process_host.h`, for Android only:
//!   `GraduateSpareToNormalRendererPriority`, `GetEffectiveImportance`,
//!   `GetEffectiveChildBindingState` and `DumpProcessStack`. For Fuchsia only:
//!   `BindMediaCodecProvider`.
//! - `content/public/browser/web_contents_observer.h`: the
//!   `base::CheckedObserver` base class, which checks at run time that an
//!   observer is not used after it is destroyed.
//! - `content/public/browser/render_process_host.h`: the functions that are
//!   declared here and defined in `render_process_host.cc`, which is not in
//!   this slice. They are required methods of the trait: `GetActiveViewCount`,
//!   `GetWebExposedIsolationLevel` and `PostTaskWhenProcessIsReady`.
//! - `content/public/browser/web_contents.h`: the static functions `Create`,
//!   `CreateWithSessionStorage`, `FromRenderViewHost`, `FromRenderFrameHost`,
//!   `FromFrameTreeNodeId` and `SetScreenOrientationDelegate` are required
//!   methods of the trait. They are defined in `web_contents_impl.cc`, which is
//!   not in this slice.
//! - `content/public/renderer/render_frame.h`: the static functions
//!   `FromWebFrame` and `ForEach` are required methods of the trait, as their
//!   bodies are in `render_frame_impl.cc`.
//!
//! ## Tests not ported
//!
//! - `content/browser/storage_partition_config_unittest.cc` is ported in
//!   [`storage_partition_config`]. It is the only test in that file, and the
//!   Rust test has the same inputs and expected values.
//! - `content/browser/web_contents/web_contents_user_data_unittest.cc` is
//!   ported in [`web_contents_user_data`]. The C++ test uses
//!   `RenderViewHostTestHarness`, which is not in Rust, so the Rust tests use
//!   a small store instead of real `WebContents`. The test cases are the same.
//! - The other C++ unit tests in `content/browser` and `content/renderer` test
//!   the implementations of these headers, such as `WebContentsImpl` and
//!   `RenderProcessHostImpl`, which are not in this crate.
//!
//! ## Differences from the C++
//!
//! - Interfaces are traits. Their methods take `&self`, and the implementation
//!   uses cells where it must change state.
//! - Non-owning C++ pointers are `Option<&T>` where they can be null, and
//!   `Weak<T>` where the object is kept by its creator and the C++ code stores
//!   the pointer for later calls, such as observers, listeners and priority
//!   clients.
//! - Types from other slices, and from mojo interfaces that the crate does not
//!   have, are associated types of the trait, named after the C++ type.
//! - The C++ overloads that differ only in `const` are one method. The
//!   overloads that take a different argument type, such as the two
//!   `DumpAccessibilityTree`, are two methods with suffixed names.
//! - `base::OnceCallback` is `Box<dyn FnOnce>` and `base::RepeatingCallback` is
//!   `Rc<dyn Fn>`. `base::FunctionRef` is `&mut dyn FnMut`.
//! - Observer registration: a [`web_contents_observer::WebContentsObserverBase`]
//!   calls `add_observer` and `remove_observer` on the contents, as
//!   `WebContentsObserver::Observe` does in C++. The contents keep their list of
//!   observers by [`base_stand_ins::ObserverId`]. C++ passes the observer
//!   itself. Here an implementation of the contents or the frame must connect
//!   the id with the observer object before it can notify it.
//! - `base::ScopedClosureRunner`, `base::CallbackListSubscription` and
//!   `base::PassKey` are small types in [`base_stand_ins`].
//! - `std::u16string` is `&[u16]`, because a UTF-16 string can hold unpaired
//!   surrogates, which `&str` cannot.
//! - `GetUniqueToken` and `WebContents::UniqueToken`: `base::TokenType` is a
//!   `chromium_base::token::Token`.
//! - The `WebContents::CreateParams::creator_location` is a
//!   `std::panic::Location`.
//! - `RenderProcessHost::FastShutdownIfPossible` and
//!   `GetCurrentRenderProcessCountForTesting` take all their arguments. The C++
//!   default values are in the documentation.
//! - `SkColor` is `Self::SkColorValue`, the C++ `uint32_t`.

pub mod base_stand_ins;
pub mod render_frame;
pub mod render_frame_observer;
pub mod render_process_host;
pub mod session_storage_namespace_handle;
pub mod storage_partition_config;
pub mod url_constants;
pub mod web_contents;
pub mod web_contents_observer;
pub mod web_contents_user_data;
