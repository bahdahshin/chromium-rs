// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/audio/public/cpp/audio_system_to_service_adapter.{h,cc}`.
//!
//! [`AudioSystemToServiceAdapter`] implements [`AudioSystem`] on top of the
//! `audio.mojom.SystemInfo` interface. When the connection to the audio service
//! is lost, the reply callbacks run with empty values, as in C++.
//!
//! Differences from the C++:
//!
//! - The adapter lives on the thread of its [`TaskQueue`], since the pipes and
//!   callbacks are `Rc` based. The C++ `SEQUENCE_CHECKER` is therefore not
//!   needed.
//! - The C++ `mojo::Remote::reset_on_idle_timeout` is written out here: the
//!   idle timer is a delayed task of the queue. It starts when the last reply
//!   of a call has run, and it is cancelled by the next call. When it fires,
//!   the remote is reset, which closes the pipe. The disconnect handler of the
//!   adapter does not run then, as in mojo.
//! - `mojo::WrapCallbackWithDefaultInvokeIfNotRun` is written out as the
//!   [`Reply`] guard: its callback runs with the default values when the guard
//!   is dropped without a reply.
//! - A reply whose mojom value cannot be read closes the pipe, as in C++, where
//!   the message is rejected. The callback then runs with the default values.
//! - The `TRACE_EVENT` calls and the Perfetto tracks of the C++ are left out.
//!   Tracing is not ported in this crate.
//! - The localized device names come from the [`LocalizedAudioStrings`] that the
//!   caller gives, instead of the built in strings.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use chromium_base::task::{TaskId, TaskQueue};
use chromium_base::time::TimeDelta;
use chromium_mojom::bindings::{pipe, PendingReceiver, Remote};
use chromium_mojom::media::mojo::mojom::audio_parameters::AudioParameters as MojomAudioParameters;
use chromium_mojom::services::audio::public::mojom::audio_device_description::AudioDeviceDescription as MojomAudioDeviceDescription;
use chromium_mojom::services::audio::public::mojom::system_info::SystemInfo;
use media_base_s1::audio_parameters::AudioParameters;
use media_base_s10::audio_system::{
    wrap_callback_with_device_name_localization, AudioSystem, OnAudioParamsCallback,
    OnBoolCallback, OnDeviceDescriptionsCallback, OnDeviceIdCallback, OnInputDeviceInfoCallback,
};
use net_url_request_s2::audio_device_description::{
    AudioDeviceDescriptions, LocalizedAudioStrings,
};

use crate::audio_device_description_mojom_traits::from_mojom as device_description_from_mojom;
use crate::audio_parameters_mojom_traits::audio_parameters_from_mojom;

/// A callback which gives a new `SystemInfo` receiver, which is bound lazily as
/// needed. `base::RepeatingCallback<void(mojo::PendingReceiver<SystemInfo>)>`.
pub type SystemInfoBinder = Box<dyn Fn(PendingReceiver<dyn SystemInfo>)>;

/// The two results of `GetInputDeviceInfo`, as one value.
type InputDeviceInfo = (Option<AudioParameters>, Option<String>);

/// The state that the pipes and the callbacks of the adapter share.
struct Shared {
    queue: TaskQueue,
    system_info_binder: SystemInfoBinder,
    /// Zero means that the adapter never disconnects.
    disconnect_timeout: TimeDelta,
    strings: Rc<dyn LocalizedAudioStrings>,
    /// `system_info_`. Shared, so that a call can use it while a callback that
    /// runs during the call uses the adapter again.
    system_info: RefCell<Option<Rc<Remote<dyn SystemInfo>>>>,
    /// The calls whose reply has not run yet.
    pending_replies: Cell<usize>,
    /// The idle timer, when armed.
    idle_timer: Cell<Option<TaskId>>,
}

/// `media::AudioSystem` on top of the audio service.
pub struct AudioSystemToServiceAdapter {
    shared: Rc<Shared>,
}

impl AudioSystemToServiceAdapter {
    /// `AudioSystemToServiceAdapter(system_info_binder, disconnect_timeout)`.
    /// If `disconnect_timeout` is positive, the adapter disconnects from the
    /// audio service after that long without a call in flight, and connects
    /// again on the next call.
    pub fn new(
        queue: TaskQueue,
        system_info_binder: SystemInfoBinder,
        disconnect_timeout: TimeDelta,
        strings: Rc<dyn LocalizedAudioStrings>,
    ) -> Self {
        Self {
            shared: Rc::new(Shared {
                queue,
                system_info_binder,
                disconnect_timeout,
                strings,
                system_info: RefCell::new(None),
                pending_replies: Cell::new(0),
                idle_timer: Cell::new(None),
            }),
        }
    }

    /// `AudioSystemToServiceAdapter(system_info_binder)`: the adapter does not
    /// disconnect.
    pub fn new_without_disconnect_timeout(
        queue: TaskQueue,
        system_info_binder: SystemInfoBinder,
        strings: Rc<dyn LocalizedAudioStrings>,
    ) -> Self {
        Self::new(queue, system_info_binder, TimeDelta::ZERO, strings)
    }
}

/// `mojo::WrapCallbackWithDefaultInvokeIfNotRun`, with the bookkeeping of the
/// adapter. The reply runs the callback once. If the reply is dropped without
/// running it, for example because the pipe was closed, the callback runs with
/// the default values. Either way the reply is counted as done.
struct Reply<A: 'static> {
    shared: Weak<Shared>,
    callback: Option<Box<dyn FnOnce(A)>>,
    default: Option<A>,
}

impl<A: 'static> Reply<A> {
    fn complete(&mut self, args: A) {
        if let Some(callback) = self.callback.take() {
            // The default is not needed any more.
            self.default = None;
            callback(args);
        }
    }
}

impl<A: 'static> Drop for Reply<A> {
    fn drop(&mut self) {
        if let (Some(callback), Some(default)) = (self.callback.take(), self.default.take()) {
            callback(default);
        }
        if let Some(shared) = self.shared.upgrade() {
            shared.on_reply_done();
        }
    }
}

/// Wraps `callback` in a reply for a mojom reply of type `M`. `convert` reads the
/// mojom value. `None` from `convert` is a value that the C++ mojo bindings
/// reject: the pipe is closed, and the callback runs with `default`.
fn reply<M: 'static, A: 'static>(
    shared: &Rc<Shared>,
    callback: Box<dyn FnOnce(A)>,
    default: A,
    convert: impl FnOnce(M) -> Option<A> + 'static,
) -> Box<dyn FnOnce(M)> {
    let weak = Rc::downgrade(shared);
    let mut reply = Reply {
        shared: Rc::downgrade(shared),
        callback: Some(callback),
        default: Some(default),
    };
    Box::new(move |message: M| match convert(message) {
        Some(args) => reply.complete(args),
        None => {
            if let Some(shared) = weak.upgrade() {
                shared.on_connection_error();
            }
        }
    })
}

impl Shared {
    /// `GetSystemInfo()`: binds the interface if it is not bound.
    fn system_info(self: &Rc<Self>) -> Rc<Remote<dyn SystemInfo>> {
        if let Some(remote) = self.system_info.borrow().as_ref() {
            return remote.clone();
        }
        let (pending, receiver) = pipe::<dyn SystemInfo>(&self.queue);
        (self.system_info_binder)(receiver);
        let remote = Rc::new(pending.bind());
        let weak = Rc::downgrade(self);
        remote.set_disconnect_handler(move || {
            if let Some(shared) = weak.upgrade() {
                shared.on_connection_error();
            }
        });
        *self.system_info.borrow_mut() = Some(remote.clone());
        remote
    }

    /// The start of a call: the interface is bound, and the idle timer stops.
    fn start_call(self: &Rc<Self>) -> Rc<Remote<dyn SystemInfo>> {
        let remote = self.system_info();
        self.pending_replies.set(self.pending_replies.get() + 1);
        self.cancel_idle_timer();
        remote
    }

    /// `OnConnectionError()`: the pipe is closed, so the next call binds again.
    fn on_connection_error(&self) {
        self.cancel_idle_timer();
        // Taken out first: dropping the remote can run the callbacks that wait
        // on it.
        let remote = self.system_info.borrow_mut().take();
        drop(remote);
    }

    fn on_reply_done(self: &Rc<Self>) {
        let pending = self.pending_replies.get().saturating_sub(1);
        self.pending_replies.set(pending);
        if pending == 0 && self.disconnect_timeout > TimeDelta::ZERO {
            self.arm_idle_timer();
        }
    }

    fn arm_idle_timer(self: &Rc<Self>) {
        self.cancel_idle_timer();
        let weak = Rc::downgrade(self);
        let id = self.queue.post_delayed(self.disconnect_timeout, move || {
            if let Some(shared) = weak.upgrade() {
                shared.on_idle_timeout();
            }
        });
        self.idle_timer.set(Some(id));
    }

    fn cancel_idle_timer(&self) {
        if let Some(id) = self.idle_timer.take() {
            self.queue.cancel(id);
        }
    }

    /// `mojo::Remote::reset_on_idle_timeout`: the remote is reset, which closes
    /// the pipe. Mojo does not run the disconnect handler for this reset.
    fn on_idle_timeout(&self) {
        self.idle_timer.set(None);
        if self.pending_replies.get() != 0 {
            return;
        }
        let remote = self.system_info.borrow_mut().take();
        drop(remote);
    }

    fn stream_parameters(
        self: &Rc<Self>,
        for_input: bool,
        device_id: &str,
        on_params_callback: OnAudioParamsCallback,
    ) {
        let remote = self.start_call();
        let reply = reply(
            self,
            on_params_callback,
            None,
            |params: Option<MojomAudioParameters>| -> Option<Option<AudioParameters>> {
                match params {
                    None => Some(None),
                    Some(params) => audio_parameters_from_mojom(&params).map(Some),
                }
            },
        );
        let device_id = device_id.to_owned();
        remote.call(move |system_info| {
            if for_input {
                system_info.get_input_stream_parameters(device_id, reply);
            } else {
                system_info.get_output_stream_parameters(device_id, reply);
            }
        });
    }

    fn has_devices(self: &Rc<Self>, for_input: bool, on_has_devices_callback: OnBoolCallback) {
        let remote = self.start_call();
        let reply = reply(self, on_has_devices_callback, false, |answer: bool| {
            Some(answer)
        });
        remote.call(move |system_info| {
            if for_input {
                system_info.has_input_devices(reply);
            } else {
                system_info.has_output_devices(reply);
            }
        });
    }

    fn device_descriptions(
        self: &Rc<Self>,
        for_input: bool,
        on_descriptions_callback: OnDeviceDescriptionsCallback,
    ) {
        let remote = self.start_call();
        // The localization runs before the callback, also for the default.
        let localized = wrap_callback_with_device_name_localization(
            self.strings.clone(),
            on_descriptions_callback,
        );
        let reply = reply(
            self,
            localized,
            AudioDeviceDescriptions::new(),
            |descriptions: Vec<MojomAudioDeviceDescription>| {
                Some(
                    descriptions
                        .iter()
                        .map(device_description_from_mojom)
                        .collect(),
                )
            },
        );
        remote.call(move |system_info| {
            if for_input {
                system_info.get_input_device_descriptions(reply);
            } else {
                system_info.get_output_device_descriptions(reply);
            }
        });
    }

    fn associated_output_device_id(
        self: &Rc<Self>,
        input_device_id: &str,
        on_device_id_callback: OnDeviceIdCallback,
    ) {
        let remote = self.start_call();
        let reply = reply(
            self,
            on_device_id_callback,
            None,
            |answer: Option<String>| Some(answer),
        );
        let input_device_id = input_device_id.to_owned();
        remote.call(move |system_info| {
            system_info.get_associated_output_device_id(input_device_id, reply);
        });
    }

    fn input_device_info(
        self: &Rc<Self>,
        input_device_id: &str,
        on_input_device_info_callback: OnInputDeviceInfoCallback,
    ) {
        let remote = self.start_call();
        // The two results are one value for the reply, and two arguments for
        // the callback.
        let callback: Box<dyn FnOnce(InputDeviceInfo)> = Box::new(move |(params, device_id)| {
            on_input_device_info_callback(params, device_id);
        });
        let reply = reply(
            self,
            callback,
            (None, None),
            |(params, device_id): (Option<MojomAudioParameters>, Option<String>)| {
                let params = match params {
                    None => None,
                    Some(params) => Some(audio_parameters_from_mojom(&params)?),
                };
                Some((params, device_id))
            },
        );
        let input_device_id = input_device_id.to_owned();
        remote.call(move |system_info| {
            system_info.get_input_device_info(
                input_device_id,
                Box::new(move |params, device_id| reply((params, device_id))),
            );
        });
    }
}

impl AudioSystem for AudioSystemToServiceAdapter {
    fn get_input_stream_parameters(
        &mut self,
        device_id: &str,
        on_params_cb: OnAudioParamsCallback,
    ) {
        self.shared.stream_parameters(true, device_id, on_params_cb);
    }

    fn get_output_stream_parameters(
        &mut self,
        device_id: &str,
        on_params_cb: OnAudioParamsCallback,
    ) {
        self.shared
            .stream_parameters(false, device_id, on_params_cb);
    }

    fn has_input_devices(&mut self, on_has_devices_cb: OnBoolCallback) {
        self.shared.has_devices(true, on_has_devices_cb);
    }

    fn has_output_devices(&mut self, on_has_devices_cb: OnBoolCallback) {
        self.shared.has_devices(false, on_has_devices_cb);
    }

    fn get_device_descriptions(
        &mut self,
        for_input: bool,
        on_descriptions_cb: OnDeviceDescriptionsCallback,
    ) {
        self.shared
            .device_descriptions(for_input, on_descriptions_cb);
    }

    fn get_associated_output_device_id(
        &mut self,
        input_device_id: &str,
        on_device_id_cb: OnDeviceIdCallback,
    ) {
        self.shared
            .associated_output_device_id(input_device_id, on_device_id_cb);
    }

    fn get_input_device_info(
        &mut self,
        input_device_id: &str,
        on_input_device_info_cb: OnInputDeviceInfoCallback,
    ) {
        self.shared
            .input_device_info(input_device_id, on_input_device_info_cb);
    }
}
