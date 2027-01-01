// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/components/cdm_factory_daemon/remote_cdm_context.h` and
//! `.cc`.
//!
//! [`RemoteCdmContext`] is the CDM context of out-of-process video decoding. It
//! proxies the `media::CdmContext` calls back through a
//! `CdmContextForOOPVD` pipe. The pipe is bound on first use.
//!
//! Differences from the C++:
//! - The context is a handle: clones share one state, as the C++ uses
//!   `scoped_refptr`. The handle is not `Send`, so it stays on one sequence, and
//!   the C++ `DeleteOnCorrectSequence` is not needed.
//! - The event callbacks are `Rc`, so the registration that
//!   `register_event_cb` returns cannot hold them: it is `Send`, as
//!   `media-base-s10` requires. It only clears a flag when it is dropped. The
//!   callback is released at the next registration or event, not at the drop.
//! - The event callbacks are posted to the task queue, as the C++
//!   `CallbackRegistry` posts them.
//! - The decoder buffer converter and the decrypt config converter are those of
//!   `media-mojo-s1`. The converter of the decoder configs is passed in as
//!   [`MojomTypeTraits`], as no crate has a production implementation of it.
//! - `mojo::PlatformHandle` of a secure buffer is an `Option<OwnedFd>`. The
//!   generated `Handle` is a number, so its descriptor is taken through
//!   [`HandleFds`]. A reply without a handle runs the callback with `None`. A
//!   reply whose handle is not a descriptor does not run the callback.
//! - A decrypt reply that cannot be converted closes the pipe, as the C++
//!   `mojo::ReportBadMessage` does, and its callback is not run. The `DCHECK`
//!   and `CHECK` on the message dispatch are left out.
//! - `LOG` calls are left out.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::os::fd::OwnedFd;
use std::rc::{Rc, Weak};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use chromium_base::task::TaskQueue;
use chromium_mojom::bindings::{pipe, Handle, PendingRemote, Receiver, Remote};
use chromium_mojom::media::mojo::mojom::cdm_context_for_oopvd::{
    CdmContextEvent, CdmContextEventCallback, CdmContextForOOPVD, DecryptStatus,
};
use chromium_mojom::media::mojo::mojom::media_types::DecoderBuffer as MojomDecoderBuffer;
use chromium_mojom::ui::gfx::geometry::mojom::geometry::Size as MojomSize;
use media_base_s10::callback_registry::CallbackRegistration;
use media_base_s10::cdm_context::{
    CdmContext, CdmContextRef, CdmEvent, ChromeOsCdmContext as MediaChromeOsCdmContext, EventCb,
};
use media_base_s10::decryptor::{
    AudioDecodeCb, DecoderInitCb, DecryptCb, Decryptor, DecryptorStatus, StreamType, VideoDecodeCb,
};
use media_base_s4::audio_decoder_config::AudioDecoderConfig;
use media_base_s5::decoder_buffer::DecoderBuffer;
use media_base_s5::decrypt_config::DecryptConfig;
use media_base_s5::video_decoder_config::VideoDecoderConfig;
use media_mojo_s1::media_type_converters::{
    decoder_buffer_to_mojom, decrypt_config_to_mojom, MojomTypeTraits,
};
use media_mojo_s1::validation_utils::validate_and_convert_mojo_decoder_buffer;
use ui_gfx_s1::geometry::size::Size;

use crate::chromeos_cdm_context::{
    AllocateSecureBufferCb, ChromeOsCdmContext, GetHwConfigDataCb, GetHwKeyDataCb,
    GetScreenResolutionsCb, ParseEncryptedSliceHeaderCb,
};

/// Takes the file descriptor of a handle that a mojo reply carries, as
/// `mojo::PlatformHandle` of a secure buffer is an `OwnedFd` here.
pub trait HandleFds {
    /// The descriptor of `handle`, or `None` if the handle is not one.
    fn take_fd(&self, handle: &Handle) -> Option<OwnedFd>;
}

/// `chromeos.cdm.mojom.DecryptStatus` of the reply, as `media::Decryptor::Status`.
fn decryptor_status_from_mojom(status: DecryptStatus) -> DecryptorStatus {
    match status {
        DecryptStatus::kSuccess => DecryptorStatus::Success,
        DecryptStatus::kNoKey => DecryptorStatus::NoKey,
        DecryptStatus::kFailure => DecryptorStatus::Error,
    }
}

/// `CdmContextEvent` as `media::CdmContext::Event`.
fn cdm_event_from_mojom(event: CdmContextEvent) -> CdmEvent {
    match event {
        CdmContextEvent::kHasAdditionalUsableKey => CdmEvent::HasAdditionalUsableKey,
        CdmContextEvent::kHardwareContextReset => CdmEvent::HardwareContextReset,
    }
}

/// One event callback of the registry.
struct EventEntry {
    /// Cleared when the registration is dropped.
    active: Arc<AtomicBool>,
    callback: EventCb,
}

/// `media::CallbackRegistry<EventCB>`, for the callbacks that run on the queue.
struct EventRegistry {
    queue: Rc<TaskQueue>,
    next_id: u32,
    entries: BTreeMap<u32, EventEntry>,
}

/// The registration that `register_event_cb` returns. It is `Send`, so it holds
/// only the flag that its entry reads.
struct EventRegistration {
    active: Arc<AtomicBool>,
}

impl Drop for EventRegistration {
    fn drop(&mut self) {
        self.active.store(false, Ordering::Release);
    }
}

impl CallbackRegistration for EventRegistration {}

impl EventRegistry {
    /// Adds `callback`, after the entries of dropped registrations are removed.
    fn register(&mut self, callback: EventCb) -> Box<dyn CallbackRegistration> {
        self.prune();
        self.next_id = self.next_id.wrapping_add(1);
        let active = Arc::new(AtomicBool::new(true));
        self.entries.insert(
            self.next_id,
            EventEntry {
                active: active.clone(),
                callback,
            },
        );
        Box::new(EventRegistration { active })
    }

    /// Removes the entries whose registration was dropped.
    fn prune(&mut self) {
        self.entries
            .retain(|_, entry| entry.active.load(Ordering::Acquire));
    }
}

/// Posts `event` to every registered callback, in the order of their
/// registration. No borrow is held while the queue is used.
fn notify_event(registry: &RefCell<EventRegistry>, event: CdmEvent) {
    let (queue, callbacks) = {
        let mut registry = registry.borrow_mut();
        registry.prune();
        let callbacks: Vec<EventCb> = registry
            .entries
            .values()
            .map(|entry| entry.callback.clone())
            .collect();
        (registry.queue.clone(), callbacks)
    };
    for callback in callbacks {
        let _posted = queue.post(move || (*callback)(event));
    }
}

/// Serves the `CdmContextEventCallback` calls. It holds a weak pointer to the
/// registry, which is reached through the state that holds the receiver.
struct EventCallbackTarget {
    registry: Weak<RefCell<EventRegistry>>,
}

impl CdmContextEventCallback for EventCallbackTarget {
    fn event_callback(&self, event: CdmContextEvent) {
        if let Some(registry) = self.registry.upgrade() {
            notify_event(&registry, cdm_event_from_mojom(event));
        }
    }
}

/// `RemoteCdmContext::MojoSequenceState`: the state that is bound to the pipe.
struct MojoSequenceState {
    queue: Rc<TaskQueue>,
    traits: Rc<dyn MojomTypeTraits>,
    fds: Rc<dyn HandleFds>,
    /// `pending_cdm_context_for_oopvd_`: bound on first use.
    pending_cdm_context_for_oopvd: Option<PendingRemote<dyn CdmContextForOOPVD>>,
    /// `cdm_context_for_oopvd_`.
    cdm_context_for_oopvd: Option<Remote<dyn CdmContextForOOPVD>>,
    /// `event_callback_receiver_`: bound on the first registration.
    event_callback_receiver: Option<Receiver<dyn CdmContextEventCallback>>,
    event_callbacks: Rc<RefCell<EventRegistry>>,
}

impl MojoSequenceState {
    /// `GetCdmContextForOOPVD()`: binds the pending pipe on first use. `None`
    /// once the pipe is closed.
    fn cdm_context_for_oopvd(&mut self) -> Option<&Remote<dyn CdmContextForOOPVD>> {
        if self.cdm_context_for_oopvd.is_none() {
            if let Some(pending) = self.pending_cdm_context_for_oopvd.take() {
                self.cdm_context_for_oopvd = Some(pending.bind());
            }
        }
        self.cdm_context_for_oopvd.as_ref()
    }

    /// Closes the pipe. Later calls are dropped, as calls on a closed remote are.
    fn close_pipe(&mut self) {
        let remote = self.cdm_context_for_oopvd.take();
        drop(remote);
        let pending = self.pending_cdm_context_for_oopvd.take();
        drop(pending);
    }
}

/// `chromeos::RemoteCdmContext`. Clones share the same state.
#[derive(Clone)]
pub struct RemoteCdmContext {
    state: Rc<RefCell<MojoSequenceState>>,
}

/// The `CdmContextRef` of a [`RemoteCdmContext`], which keeps it alive.
struct RemoteCdmContextRef {
    cdm_context: RemoteCdmContext,
}

impl CdmContextRef for RemoteCdmContextRef {
    fn get_cdm_context(&mut self) -> &mut dyn CdmContext {
        &mut self.cdm_context
    }
}

/// Closes the pipe of `state`, if it still exists.
fn close_pipe(state: &Weak<RefCell<MojoSequenceState>>) {
    if let Some(state) = state.upgrade() {
        state.borrow_mut().close_pipe();
    }
}

/// `RemoteCdmContext::OnDecryptVideoBufferDone`.
fn on_decrypt_video_buffer_done(
    state: &Weak<RefCell<MojoSequenceState>>,
    traits: &dyn MojomTypeTraits,
    decrypt_cb: DecryptCb,
    status: DecryptStatus,
    decoder_buffer: Option<MojomDecoderBuffer>,
    bytes: Vec<u8>,
) {
    let status = decryptor_status_from_mojom(status);
    let media_decoder_buffer = match decoder_buffer {
        None => None,
        Some(mojo_buffer) => {
            let Some(mut buffer) =
                validate_and_convert_mojo_decoder_buffer(Some(mojo_buffer), traits)
            else {
                // ReportBadMessage: the pipe is closed, and the callback is not run.
                close_pipe(state);
                return;
            };
            assert_eq!(bytes.len(), buffer.size());
            let Some(writable) = Rc::get_mut(&mut buffer) else {
                panic!("a buffer that was just converted is not shared");
            };
            writable.writable_data().copy_from_slice(&bytes);
            Some(buffer)
        }
    };
    decrypt_cb(status, media_decoder_buffer);
}

impl RemoteCdmContext {
    /// `RemoteCdmContext(PendingRemote)`. The calls are made on `queue`, which
    /// is also where the event callbacks are posted.
    pub fn new(
        cdm_context_for_oopvd: PendingRemote<dyn CdmContextForOOPVD>,
        queue: Rc<TaskQueue>,
        traits: Rc<dyn MojomTypeTraits>,
        fds: Rc<dyn HandleFds>,
    ) -> Self {
        let event_callbacks = Rc::new(RefCell::new(EventRegistry {
            queue: queue.clone(),
            next_id: 0,
            entries: BTreeMap::new(),
        }));
        Self {
            state: Rc::new(RefCell::new(MojoSequenceState {
                queue,
                traits,
                fds,
                pending_cdm_context_for_oopvd: Some(cdm_context_for_oopvd),
                cdm_context_for_oopvd: None,
                event_callback_receiver: None,
                event_callbacks,
            })),
        }
    }

    /// Makes `call` on the remote, if the pipe is open. The call is posted.
    fn call_remote(&self, call: impl FnOnce(&(dyn CdmContextForOOPVD + 'static)) + 'static) {
        let mut state = self.state.borrow_mut();
        if let Some(remote) = state.cdm_context_for_oopvd() {
            remote.call(call);
        }
    }
}

impl CdmContext for RemoteCdmContext {
    fn register_event_cb(&mut self, event_cb: EventCb) -> Option<Box<dyn CallbackRegistration>> {
        let mut state = self.state.borrow_mut();
        if state.event_callback_receiver.is_none() {
            let (pending_remote, pending_receiver) =
                pipe::<dyn CdmContextEventCallback>(&state.queue);
            let target: Rc<dyn CdmContextEventCallback> = Rc::new(EventCallbackTarget {
                registry: Rc::downgrade(&state.event_callbacks),
            });
            state.event_callback_receiver = Some(pending_receiver.bind(target));
            if let Some(remote) = state.cdm_context_for_oopvd() {
                remote.call(move |remote| remote.register_event_callback(pending_remote));
            }
        }
        let registration = state.event_callbacks.borrow_mut().register(event_cb);
        Some(registration)
    }

    fn get_decryptor(&mut self) -> Option<&mut dyn Decryptor> {
        Some(self)
    }

    fn get_chrome_os_cdm_context(&mut self) -> Option<&mut dyn MediaChromeOsCdmContext> {
        Some(self)
    }
}

impl MediaChromeOsCdmContext for RemoteCdmContext {}

impl ChromeOsCdmContext for RemoteCdmContext {
    fn get_hw_key_data(
        &self,
        decrypt_config: Option<&DecryptConfig>,
        hw_identifier: &[u8],
        callback: GetHwKeyDataCb,
    ) {
        // CHECK(decrypt_config)
        let Some(decrypt_config) = decrypt_config else {
            panic!("CHECK(decrypt_config) failed");
        };
        let mojo_decrypt_config = decrypt_config_to_mojom(decrypt_config);
        let hw_identifier = hw_identifier.to_vec();
        let reply = Box::new(move |status: DecryptStatus, data: Vec<u8>| {
            callback(decryptor_status_from_mojom(status), data);
        });
        self.call_remote(move |remote| {
            remote.get_hw_key_data(mojo_decrypt_config, hw_identifier, reply);
        });
    }

    fn get_hw_config_data(&self, callback: GetHwConfigDataCb) {
        self.call_remote(move |remote| remote.get_hw_config_data(callback));
    }

    fn get_screen_resolutions(&self, callback: GetScreenResolutionsCb) {
        let reply = Box::new(move |sizes: Vec<MojomSize>| {
            let sizes: Vec<Size> = sizes
                .into_iter()
                .map(|size| Size::new(size.width, size.height))
                .collect();
            callback(sizes);
        });
        self.call_remote(move |remote| remote.get_screen_resolutions(reply));
    }

    fn get_cdm_context_ref(&self) -> Box<dyn CdmContextRef> {
        Box::new(RemoteCdmContextRef {
            cdm_context: self.clone(),
        })
    }

    fn using_arc_cdm(&self) -> bool {
        false
    }

    fn is_remote_cdm(&self) -> bool {
        true
    }

    fn allocate_secure_buffer(&self, size: u32, callback: AllocateSecureBufferCb) {
        let fds = self.state.borrow().fds.clone();
        let reply = Box::new(move |handle: Option<Handle>| match handle {
            // The reply has no handle: the callback gets no buffer, as the C++
            // callback gets an invalid `mojo::PlatformHandle`.
            None => callback(None),
            // A handle that is not a descriptor: the callback is not run.
            Some(handle) => {
                if let Some(fd) = fds.take_fd(&handle) {
                    callback(Some(fd));
                }
            }
        });
        self.call_remote(move |remote| remote.allocate_secure_buffer(size, reply));
    }

    fn parse_encrypted_slice_header(
        &self,
        secure_handle: u64,
        offset: u32,
        stream_data: &[u8],
        callback: ParseEncryptedSliceHeaderCb,
    ) {
        let stream_data = stream_data.to_vec();
        self.call_remote(move |remote| {
            remote.parse_encrypted_slice_header(secure_handle, offset, stream_data, callback);
        });
    }
}

impl Decryptor for RemoteCdmContext {
    fn decrypt(
        &mut self,
        stream_type: StreamType,
        encrypted: Rc<DecoderBuffer>,
        decrypt_cb: DecryptCb,
    ) {
        debug_assert!(matches!(stream_type, StreamType::Video));
        let traits = self.state.borrow().traits.clone();
        // CHECK(encrypted_mojo_buffer)
        let Some(mojo_buffer) = decoder_buffer_to_mojom(&encrypted, traits.as_ref()) else {
            panic!("CHECK(encrypted_mojo_buffer) failed");
        };
        let bytes = encrypted.subspan(0, encrypted.size()).to_vec();
        let state = Rc::downgrade(&self.state);
        let reply = Box::new(
            move |status: DecryptStatus,
                  decoder_buffer: Option<MojomDecoderBuffer>,
                  bytes: Vec<u8>| {
                on_decrypt_video_buffer_done(
                    &state,
                    traits.as_ref(),
                    decrypt_cb,
                    status,
                    decoder_buffer,
                    bytes,
                );
            },
        );
        self.call_remote(move |remote| {
            remote.decrypt_video_buffer(mojo_buffer, bytes, reply);
        });
    }

    fn cancel_decrypt(&mut self, _stream_type: StreamType) {
        // The C++ does nothing here: decryption is on another thread, so the
        // caller must handle the normal callback after a cancel anyway.
    }

    fn initialize_audio_decoder(&mut self, _config: &AudioDecoderConfig, init_cb: DecoderInitCb) {
        // RemoteCdmContext does not support audio decoding.
        init_cb(false);
    }

    fn initialize_video_decoder(&mut self, _config: &VideoDecoderConfig, init_cb: DecoderInitCb) {
        // RemoteCdmContext does not support video decoding.
        init_cb(false);
    }

    fn decrypt_and_decode_audio(
        &mut self,
        _encrypted: Rc<DecoderBuffer>,
        _audio_decode_cb: AudioDecodeCb,
    ) {
        panic!("RemoteCdmContext does not support audio decoding");
    }

    fn decrypt_and_decode_video(
        &mut self,
        _encrypted: Rc<DecoderBuffer>,
        _video_decode_cb: VideoDecodeCb,
    ) {
        panic!("RemoteCdmContext does not support video decoding");
    }

    fn reset_decoder(&mut self, _stream_type: StreamType) {
        panic!("RemoteCdmContext does not support decoding");
    }

    fn deinitialize_decoder(&mut self, _stream_type: StreamType) {
        // Nothing to do: the decoders are never initialized.
    }

    fn can_always_decrypt(&mut self) -> bool {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_mojom::media::mojo::mojom::media_types::{
        AudioDecoderConfig as MojomAudioDecoderConfig, DecryptConfig as MojomDecryptConfig,
        VideoDecoderConfig as MojomVideoDecoderConfig,
    };
    use chromium_mojom::ui::gfx::mojom::hdr_metadata::HDRMetadata as MojomHdrMetadataType;
    use ui_gfx_s5::hdr_metadata::HdrMetadata;

    /// The converters are not used by these tests: the decoder configs never
    /// cross the pipe here.
    struct UnusedTraits;

    impl MojomTypeTraits for UnusedTraits {
        fn audio_decoder_config_to_mojom(
            &self,
            _input: &AudioDecoderConfig,
        ) -> MojomAudioDecoderConfig {
            panic!("not used by these tests");
        }
        fn audio_decoder_config_from_mojom(
            &self,
            _input: &MojomAudioDecoderConfig,
        ) -> Option<AudioDecoderConfig> {
            panic!("not used by these tests");
        }
        fn video_decoder_config_to_mojom(
            &self,
            _input: &VideoDecoderConfig,
        ) -> MojomVideoDecoderConfig {
            panic!("not used by these tests");
        }
        fn video_decoder_config_from_mojom(
            &self,
            _input: &MojomVideoDecoderConfig,
        ) -> Option<VideoDecoderConfig> {
            panic!("not used by these tests");
        }
        fn hdr_metadata_to_mojom(&self, _input: &HdrMetadata) -> MojomHdrMetadataType {
            panic!("not used by these tests");
        }
        fn hdr_metadata_from_mojom(&self, _input: &MojomHdrMetadataType) -> Option<HdrMetadata> {
            panic!("not used by these tests");
        }
    }

    /// What the hardware config callback received.
    type Received = Rc<RefCell<Option<(bool, Vec<u8>)>>>;

    /// Takes no descriptors.
    struct NoFds;

    impl HandleFds for NoFds {
        fn take_fd(&self, _handle: &Handle) -> Option<OwnedFd> {
            None
        }
    }

    /// The CDM side of the `CdmContextForOOPVD` pipe. It keeps the event
    /// callback that the context registers, and answers the hardware config
    /// request with fixed data.
    #[derive(Default)]
    struct FakeCdm {
        event_callback: RefCell<Option<PendingRemote<dyn CdmContextEventCallback>>>,
    }

    impl CdmContextForOOPVD for FakeCdm {
        fn get_hw_key_data(
            &self,
            _decrypt_config: MojomDecryptConfig,
            _hw_identifier: Vec<u8>,
            _callback: Box<dyn FnOnce(DecryptStatus, Vec<u8>)>,
        ) {
            panic!("not used by these tests");
        }
        fn register_event_callback(&self, callback: PendingRemote<dyn CdmContextEventCallback>) {
            let previous = self.event_callback.replace(Some(callback));
            drop(previous);
        }
        fn get_hw_config_data(&self, callback: Box<dyn FnOnce(bool, Vec<u8>)>) {
            callback(true, vec![1, 2, 3]);
        }
        fn get_screen_resolutions(&self, _callback: Box<dyn FnOnce(Vec<MojomSize>)>) {
            panic!("not used by these tests");
        }
        fn allocate_secure_buffer(&self, _size: u32, callback: Box<dyn FnOnce(Option<Handle>)>) {
            callback(None);
        }
        fn parse_encrypted_slice_header(
            &self,
            _secure_handle: u64,
            _offset: u32,
            _stream_data: Vec<u8>,
            _callback: Box<dyn FnOnce(bool, Vec<u8>)>,
        ) {
            panic!("not used by these tests");
        }
        fn decrypt_video_buffer(
            &self,
            _buffer: MojomDecoderBuffer,
            _bytes: Vec<u8>,
            _callback: Box<dyn FnOnce(DecryptStatus, Option<MojomDecoderBuffer>, Vec<u8>)>,
        ) {
            panic!("not used by these tests");
        }
    }

    /// Connects a context to a fake CDM on `queue`. The returned receiver keeps
    /// the fake served.
    fn connect(
        queue: &Rc<TaskQueue>,
        fake: Rc<FakeCdm>,
    ) -> (RemoteCdmContext, Receiver<dyn CdmContextForOOPVD>) {
        let (pending_remote, pending_receiver) = pipe::<dyn CdmContextForOOPVD>(queue);
        let receiver = pending_receiver.bind(fake);
        let context = RemoteCdmContext::new(
            pending_remote,
            queue.clone(),
            Rc::new(UnusedTraits),
            Rc::new(NoFds),
        );
        (context, receiver)
    }

    #[test]
    fn get_hw_config_data_is_forwarded_to_the_cdm() {
        let queue = Rc::new(TaskQueue::default());
        let fake = Rc::new(FakeCdm::default());
        let (context, _receiver) = connect(&queue, fake);

        let received: Received = Rc::default();
        let sink = received.clone();
        context.get_hw_config_data(Box::new(move |ok, data| {
            *sink.borrow_mut() = Some((ok, data));
        }));
        queue.run_until_idle();

        assert_eq!(*received.borrow(), Some((true, vec![1, 2, 3])));
    }

    #[test]
    fn allocate_secure_buffer_without_a_handle_runs_the_callback_with_none() {
        let queue = Rc::new(TaskQueue::default());
        let fake = Rc::new(FakeCdm::default());
        let (context, _receiver) = connect(&queue, fake);

        let results: Rc<RefCell<Vec<bool>>> = Rc::default();
        let sink = results.clone();
        context
            .allocate_secure_buffer(16, Box::new(move |fd| sink.borrow_mut().push(fd.is_none())));
        queue.run_until_idle();

        assert_eq!(*results.borrow(), vec![true]);
    }

    #[test]
    fn registered_event_callback_gets_posted_events_until_the_registration_is_dropped() {
        let queue = Rc::new(TaskQueue::default());
        let fake = Rc::new(FakeCdm::default());
        let (mut context, _receiver) = connect(&queue, fake.clone());

        let events: Rc<RefCell<Vec<CdmEvent>>> = Rc::default();
        let sink = events.clone();
        let registration = context.register_event_cb(Rc::new(move |event| {
            sink.borrow_mut().push(event);
        }));
        queue.run_until_idle();

        let pending = fake.event_callback.borrow_mut().take();
        let Some(pending) = pending else {
            panic!("the event callback was not registered with the CDM");
        };
        let cdm_callback = pending.bind();
        cdm_callback
            .call(|callback| callback.event_callback(CdmContextEvent::kHardwareContextReset));
        queue.run_until_idle();
        assert_eq!(*events.borrow(), vec![CdmEvent::HardwareContextReset]);

        drop(registration);
        cdm_callback
            .call(|callback| callback.event_callback(CdmContextEvent::kHasAdditionalUsableKey));
        queue.run_until_idle();
        assert_eq!(*events.borrow(), vec![CdmEvent::HardwareContextReset]);
    }
}
