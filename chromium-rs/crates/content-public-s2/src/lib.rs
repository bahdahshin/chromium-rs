// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files from Chromium's `content/public/browser` and
//! `content/public/common` directories: the enums, IDs, referrer, navigation
//! handle, navigation throttles and navigation interfaces.
//!
//! ## Files ported
//!
//! Every function of these files is in Rust, except where the list says so.
//! `PORTED.tsv` has the state of each file.
//!
//! - `content/public/browser/frame_type.h`, in [`frame_type`].
//! - `content/public/browser/global_request_id.h`, in [`global_request_id`],
//!   except the `.cc` tracing method below.
//! - `content/public/browser/initiator_navigation_state.{h,cc}`, in
//!   [`initiator_navigation_state`].
//! - `content/public/browser/invalidate_type.h`, in [`invalidate_type`].
//! - `content/public/browser/navigation_discard_reason.h`, in
//!   [`navigation_discard_reason`].
//! - `content/public/common/referrer.{h,cc}`, in [`referrer`].
//! - `content/public/browser/navigation_handle_timing.{h,cc}`, in
//!   [`navigation_handle_timing`].
//! - `content/public/browser/navigation_throttle_registry.h`, in
//!   [`navigation_throttle_registry`].
//! - `content/public/browser/preloading_trigger_type.h`, in
//!   [`preloading_trigger_type`].
//! - `content/public/browser/prerender_host_id.h`, in [`prerender_host_id`].
//! - `content/public/browser/reload_type.h`, in [`reload_type`].
//! - `content/public/browser/restore_type.h`, in [`restore_type`].
//! - `content/public/browser/web_exposed_isolation_level.h`, in
//!   [`web_exposed_isolation_level`].
//! - `content/public/common/bindings_policy.h`, in [`bindings_policy`].
//! - `content/public/common/isolated_world_ids.h`, in [`isolated_world_ids`].
//! - `content/public/browser/save_page_type.h`, in [`save_page_type`].
//! - `content/public/browser/visibility.h`, in [`visibility`].
//! - `content/public/browser/web_contents_capability_type.h`, in
//!   [`web_contents_capability_type`].
//! - `content/public/common/stop_find_action.h`, in [`stop_find_action`].
//! - `content/public/browser/page_navigator.h`, in [`page_navigator`]: the
//!   interface and `OpenURLParams`, without the fields listed below.
//! - `content/public/browser/navigation_ui_data.cc`, in [`navigation_ui_data`].
//!
//! These files are ported in part. Their missing functions and types are
//! marked `missing` in `PORTED.tsv`:
//!
//! - `content/public/browser/navigation_handle.h` and `.cc`, in
//!   [`navigation_handle`]: the methods listed under "Not ported" below.
//! - `content/public/browser/navigation_throttle.{h,cc}`, in
//!   [`navigation_throttle`]: the throttle does not hold its registry.
//! - `content/public/browser/navigation_ui_data.h`, in [`navigation_ui_data`]:
//!   `operator*` is not ported.
//! - `content/public/browser/navigation_entry.h`, in [`navigation_entry`]: the
//!   methods whose types are in this port.
//! - `content/public/browser/browser_context.h`, in [`browser_context`]: every
//!   method is in the trait or in the module, except the `impl()` accessor,
//!   which has no Rust counterpart, and `WriteIntoTrace`. The methods of
//!   `content/browser/browser_context.cc` that the header declares are in the
//!   same module.
//! - `content/public/browser/render_widget_host_view.h`, in
//!   [`render_widget_host_view`]: the methods whose types are in this port.
//!
//! ## Not ported
//!
//! - `content/public/browser/render_frame_host.h`: not ported in this crate.
//!   Its 146 methods need the embedder types of other slices.
//! - `content/public/browser/navigation_handle.h`: the methods that return or
//!   take `WebContents`, `RenderFrameHost`, `SiteInstance`, `NavigationEntry`,
//!   `ProcessSelectionUserData`, `network::ResourceRequestBody`,
//!   `base::SafeRef`, the commit-deferring condition, the Java handle, the
//!   content settings, the runtime feature state, the LCPP hint, the
//!   declarative performance observer policy, the transferable URL loader, the
//!   response body callback, and the `BeforeUnloadExecutionMode` enum. The
//!   static `SetBypassRedirectChecksForNextRedirect` is not ported either.
//! - `content/public/browser/navigation_handle.cc`: `GetWebContents`, which
//!   needs `NavigationRequest`.
//! - `content/public/browser/global_request_id.cc`: `WriteIntoTrace`, which is
//!   tracing and is left out.
//! - `content/public/browser/navigation_throttle.h`: `navigation_handle()`, which
//!   needs the handle of the registry, and the constructor of
//!   `NavigationThrottle`, which does not hold the registry.
//! - `content/public/browser/navigation_throttle.h`: `SANITIZED_OBJECT()` is a
//!   debugging macro, and it is left out.
//! - `content/public/browser/navigation_ui_data.h`: `operator*` of
//!   `CloneableNavigationUIDataPtr`, which is replaced by `get`.
//! - `content/public/browser/page_navigator.h`: the fields `source_site_instance`,
//!   `post_data` and `blob_url_loader_factory`, and `triggering_event_info` of
//!   `OpenURLParams`, which need types of other slices. The `OpenURL` method
//!   returns `WebContents`, which is the associated type `WebContents`.
//! - `content/public/browser/page_navigator.cc`: `OpenURLParams::Valid`, which is
//!   compiled only with `DCHECK_IS_ON()` and is left out.
//! - `content/public/browser/navigation_entry.h`: `Create`, and the methods
//!   that use `FaviconStatus`, `SSLStatus`, `PageState`,
//!   `network::ResourceRequestBody` or `ReplacedNavigationEntryData`.
//! - `content/public/browser/browser_context.h`: the `impl()` accessor, which
//!   returns the private `BrowserContextImpl`. Rust has no such pointer: the
//!   calls that the C++ makes on it are the `impl_*` methods of
//!   [`browser_context::BrowserContext`].
//! - `content/public/browser/browser_context.h` and
//!   `content/browser/browser_context.cc`: `WriteIntoTrace`, which is tracing
//!   and is left out, and the constructor and destructor, which the
//!   implementor of the trait does.
//! - `content/public/browser/render_widget_host_view.h`: the methods that use
//!   native view, accessibility, pointer and keyboard lock, screen capture and
//!   text input types, which are not in this port.
//!
//! ## Tests not ported
//!
//! - `content/browser/browser_context_impl_unittest.cc`: `TEST(BrowserContextImplDeathTest,
//!   ShutdownStoragePartitionsBeforeNotifyWillBeDestroyedIsRejected)` runs the
//!   class `BrowserContextImpl`, whose implementation file
//!   `content/browser/browser_context_impl.cc` is in no slice. This slice has
//!   only the interface of the class.
//! - Other C++ test files use a `BrowserContext` as a fixture. They test other
//!   classes, and they are not ported here.
//!
//! ## Differences from the C++
//!
//! - Interfaces are traits, and their methods take `&self`. An implementation
//!   keeps its state in cells.
//! - `content::Referrer`'s blink conversions take the `UrlFunctions` value,
//!   because a `GURL` is parsed from its spec. A `GURL` spec that is not valid
//!   ASCII is replaced by `U+FFFD` when it is written to the mojom `Url`
//!   string, because the mojom holds a `String`.
//! - `blink::ReferrerUtils` and `network::ReferrerPolicyForUrlRequest` are not
//!   in the crates of this port: they are the trait
//!   [`referrer::ReferrerPolicyDefaults`], which the caller supplies.
//! - `GlobalRequestID::MakeBrowserInitiated` uses a process-wide atomic counter.
//! - `NavigationThrottle` is a trait, and the registry is passed to
//!   [`navigation_throttle::resume`] and
//!   [`navigation_throttle::cancel_deferred_navigation`] instead of being held
//!   by each throttle.
//! - `BindingsPolicySet` is a bit set, as `base::EnumSet` is.
//! - `PrerenderHostId` is a 64-bit ID with the invalid value -1.
//! - `StopFindAction` values are written out, since no Rust version of
//!   `blink::mojom::StopFindAction` exists.
//! - `BrowserContext` is a trait. Its embedder objects are associated types,
//!   and the calls on the private `BrowserContextImpl` are `impl_*` methods.
//!   Methods that the C++ may return as null return `Option`.
//! - `BrowserContext::FromUniqueToken` looks the token up among the contexts
//!   that the caller passes ([`browser_context::from_unique_token`]), and does
//!   not return a context whose shutdown has started. The C++ uses a
//!   process-wide registry.
//! - The three `GetFederatedIdentity...PermissionContext` methods have no
//!   default body. The C++ default reads the private `BrowserContextImpl`,
//!   which this trait cannot reach, so the embedder implements them.
//! - `CreateMemoryBackedBlob` and `CreateTempFileBackedBlob` of the blob
//!   context call their callback later, on the caller's sequence, as the C++
//!   posts them: the implementation of the trait does this.
//! - `BrowserContext::GetWeakPtr` is [`browser_context::get_weak_ptr`], which
//!   downgrades the `Rc` that owns the context.
//! - Sizes and buffers: `base::ByteSize` is an `i64` of bytes, the blob data
//!   of `RefCountedMemory` is `Rc<[u8]>`, and thread checks (`CHECK_CURRENTLY_ON`)
//!   are left out, as the crate has no threads.
//! - `GetExtraHeadersForUrl` is compiled only for Android, and is not ported.

#![allow(non_camel_case_types, non_upper_case_globals)]

pub mod bindings_policy;
pub mod browser_context;
pub mod frame_type;
pub mod global_request_id;
pub mod initiator_navigation_state;
pub mod invalidate_type;
pub mod isolated_world_ids;
pub mod navigation_discard_reason;
pub mod navigation_entry;
pub mod navigation_handle;
pub mod navigation_handle_timing;
pub mod navigation_throttle;
pub mod navigation_throttle_registry;
pub mod navigation_ui_data;
pub mod page_navigator;
pub mod preloading_trigger_type;
pub mod prerender_host_id;
pub mod referrer;
pub mod reload_type;
pub mod render_widget_host_view;
pub mod restore_type;
pub mod save_page_type;
pub mod stop_find_action;
pub mod visibility;
pub mod web_contents_capability_type;
pub mod web_exposed_isolation_level;
