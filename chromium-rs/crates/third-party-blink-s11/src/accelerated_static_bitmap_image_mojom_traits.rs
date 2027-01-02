// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `third_party/blink/public/common/messaging/accelerated_static_bitmap_image_mojom_traits.h`
//! and `third_party/blink/common/messaging/accelerated_static_bitmap_image_mojom_traits.cc`:
//! how a `blink::AcceleratedImageInfo` is sent and read as
//! `blink::mojom::AcceleratedStaticBitmapImage`.
//!
//! The header `accelerated_image_info.h` is not in any other crate, so
//! [`AcceleratedImageInfo`] is here, with the four fields that the traits use.
//!
//! The release callback of C++ is a `base::OnceCallback` that runs when the
//! remote calls `Release`. The C++ `MakeSelfOwnedReceiver` keeps the receiver
//! alive until the pipe closes. Here the receiver is added to the
//! [`ReceiverSet`] that the caller gives, which keeps it in the same way.
//!
//! The C++ `base::BindOnce(&Release, ...)` of `Read` is a boxed closure. The
//! `Release` function posts its call to the remote on the task queue of the
//! caller.

use std::cell::RefCell;
use std::rc::Rc;

use ash_webui_s3::bitmap_skbitmap_mojom_traits::alpha_type_from_mojom;
use chromium_base::task::TaskQueue;
use chromium_mojom::bindings::{self, PendingRemote, ReceiverSet};
use chromium_mojom::gpu::ipc::common::exported_shared_image::{
    ExportedSharedImage, SharedImageExportResult,
};
use chromium_mojom::gpu::ipc::common::sync_token::SyncToken;
use chromium_mojom::third_party::blink::public::mojom::messaging::static_bitmap_image::{
    AcceleratedStaticBitmapImage, ImageReleaseCallback,
};
use third_party_api::skia::AlphaType;

/// The release callback of an accelerated image: runs once with the result of
/// `Release`.
pub type ReleaseCallback = Box<dyn FnOnce(SharedImageExportResult)>;

/// `blink::AcceleratedImageInfo`: a shared image on the GPU, with the sync token
/// and the alpha type, and the callback that the reader calls when it is done.
pub struct AcceleratedImageInfo {
    /// `shared_image`.
    pub shared_image: ExportedSharedImage,
    /// `sync_token`.
    pub sync_token: SyncToken,
    /// `alpha_type`.
    pub alpha_type: AlphaType,
    /// `release_callback`. `None` when it is null, or once it has been moved.
    pub release_callback: Option<ReleaseCallback>,
}

/// `ReleaseCallbackImpl`: the receiver side of the release callback. Its
/// callback runs once, with the result of `Release`.
struct ReleaseCallbackImpl {
    callback: RefCell<Option<ReleaseCallback>>,
}

impl ImageReleaseCallback for ReleaseCallbackImpl {
    fn release(&self, export_result: SharedImageExportResult) {
        // The callback is taken out before it runs, so that it may call back
        // into this receiver without a borrow held.
        let callback = self.callback.borrow_mut().take();
        match callback {
            Some(callback) => callback(export_result),
            None => panic!("the release callback runs once"),
        }
    }
}

/// `Release(pending_remote, export_result)`: calls `Release` on the remote, and
/// drops it afterwards.
fn release(
    pending_remote: PendingRemote<dyn ImageReleaseCallback>,
    export_result: SharedImageExportResult,
) {
    let remote = pending_remote.bind();
    remote.call(move |callback| callback.release(export_result));
}

/// `StructTraits::release_callback(input)`: a pending remote whose `Release`
/// runs `input`'s callback. The callback is moved out of `input`.
///
/// `queue` is the queue that the pipe delivers the calls on, and `receivers`
/// keeps the receiver alive, as `MakeSelfOwnedReceiver` does.
pub fn release_callback(
    input: &mut AcceleratedImageInfo,
    queue: &TaskQueue,
    receivers: &ReceiverSet<dyn ImageReleaseCallback>,
) -> PendingRemote<dyn ImageReleaseCallback> {
    let (callback, receiver) = bindings::pipe::<dyn ImageReleaseCallback>(queue);
    let implementation = ReleaseCallbackImpl {
        callback: RefCell::new(input.release_callback.take()),
    };
    receivers.add(Rc::new(implementation), receiver);
    callback
}

/// `StructTraits<AcceleratedStaticBitmapImageDataView, AcceleratedImageInfo>::Read`.
///
/// The shared image and the sync token are read first, then the alpha type,
/// which fails for a value that the `SkAlphaType` does not have. `out` keeps the fields that
/// were read before a failure, as in C++. The release callback is never
/// null here, since the mojom field is not nullable.
pub fn read_accelerated_image_info(
    data: AcceleratedStaticBitmapImage,
    out: &mut AcceleratedImageInfo,
) -> bool {
    out.shared_image = data.shared_image;
    out.sync_token = data.sync_token;
    let Some(alpha_type) = alpha_type_from_mojom(data.alpha_type) else {
        return false;
    };
    out.alpha_type = alpha_type;

    // The mojom field is not nullable, so the decoder has already rejected a
    // null remote, and the C++ `!callback` check has nothing to test here.
    let callback = data.release_callback;
    out.release_callback = Some(Box::new(move |export_result| {
        release(callback, export_result)
    }));
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use ash_webui_s3::bitmap_skbitmap_mojom_traits::alpha_type_to_mojom;
    use chromium_mojom::gpu::ipc::common::mailbox::Mailbox;
    use chromium_mojom::gpu::ipc::common::shared_image_metadata::SharedImageMetadata;
    use chromium_mojom::services::viz::public::mojom::compositing::internal::singleplanar_format::SingleplanarFormat;
    use chromium_mojom::services::viz::public::mojom::compositing::shared_image_format::SharedImageFormat;
    use std::cell::Cell;

    fn exported_image() -> ExportedSharedImage {
        ExportedSharedImage {
            mailbox: Mailbox::default(),
            metadata: SharedImageMetadata {
                format: SharedImageFormat::SingleplanarFormat(SingleplanarFormat::RGBA_8888),
                size: Default::default(),
                color_space: Default::default(),
                surface_origin: Default::default(),
                alpha_type: Default::default(),
                usage: 0,
                array_layers: 0,
            },
            creation_sync_token: SyncToken::default(),
            write_sync_token: SyncToken::default(),
            read_sync_tokens: Vec::new(),
            debug_label: String::new(),
            buffer_handle: None,
            buffer_usage: None,
            texture_target: 0,
            is_software: false,
        }
    }

    #[test]
    fn release_runs_the_callback_once_with_the_result() {
        let queue = TaskQueue::default();
        let receivers = ReceiverSet::<dyn ImageReleaseCallback>::default();
        let seen: Rc<Cell<Option<usize>>> = Rc::new(Cell::new(None));
        let seen_in_callback = seen.clone();
        let mut info = AcceleratedImageInfo {
            shared_image: exported_image(),
            sync_token: SyncToken::default(),
            alpha_type: AlphaType::Premul,
            release_callback: Some(Box::new(move |result: SharedImageExportResult| {
                seen_in_callback.set(Some(result.read_sync_tokens.len()));
            })),
        };

        let pending = release_callback(&mut info, &queue, &receivers);
        assert!(info.release_callback.is_none());
        let remote = pending.bind();
        remote.call(|callback| {
            callback.release(SharedImageExportResult {
                write_sync_token: SyncToken::default(),
                read_sync_tokens: vec![SyncToken::default(), SyncToken::default()],
            })
        });
        assert_eq!(seen.get(), None, "the call waits for the queue");
        queue.run_until_idle();
        assert_eq!(seen.get(), Some(2));
    }

    #[test]
    fn read_moves_the_callback_and_the_alpha_type() {
        let queue = TaskQueue::default();
        let (remote, _receiver) = bindings::pipe::<dyn ImageReleaseCallback>(&queue);
        let data = AcceleratedStaticBitmapImage {
            shared_image: exported_image(),
            sync_token: SyncToken::default(),
            alpha_type: chromium_mojom::skia::public::mojom::image_info::AlphaType::PREMUL,
            release_callback: remote,
        };
        let mut out = AcceleratedImageInfo {
            shared_image: exported_image(),
            sync_token: SyncToken::default(),
            alpha_type: AlphaType::Opaque,
            release_callback: None,
        };
        assert!(read_accelerated_image_info(data, &mut out));
        assert_eq!(out.alpha_type, AlphaType::Premul);
        assert!(out.release_callback.is_some());
        assert_eq!(
            alpha_type_to_mojom(out.alpha_type),
            chromium_mojom::skia::public::mojom::image_info::AlphaType::PREMUL
        );
    }
}
