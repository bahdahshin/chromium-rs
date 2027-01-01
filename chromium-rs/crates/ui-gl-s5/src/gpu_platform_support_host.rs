// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/ozone/public/gpu_platform_support_host.h` and `.cc`: the platform object
//! that supports a GPU process host.
//!
//! The C++ class has virtual methods, and it is a trait here. The message pipe
//! that the C++ passes as `mojo::ScopedMessagePipeHandle` is the type
//! parameter `P`, so that each caller uses its own pipe type.

/// The callback that binds an interface of the GPU service to a pipe.
pub type GpuHostBindInterfaceCallback<P> = Box<dyn Fn(&str, P)>;

/// `ui::GpuPlatformSupportHost`. The methods that C++ does not make pure have
/// the C++ default body.
pub trait GpuPlatformSupportHost<P> {
    /// Called when the HDR state changes or is first received. Does nothing
    /// by default, as the C++ does.
    fn on_hdr_enabled_changed(&self, _hdr_enabled: bool) {}

    /// Called when the GPU process is destroyed.
    fn on_channel_destroyed(&self, host_id: i32);

    /// Called when the GPU service is launched. `binder` receives the name of
    /// an interface and the pipe to bind it to. `terminate_callback` receives
    /// the message given when the GPU process is terminated.
    fn on_gpu_service_launched(
        &self,
        host_id: i32,
        binder: GpuHostBindInterfaceCallback<P>,
        terminate_callback: Box<dyn FnOnce(&str)>,
    );
}

/// `ui::StubGpuPlatformSupportHost`: does nothing with the messages.
pub struct StubGpuPlatformSupportHost;

impl<P> GpuPlatformSupportHost<P> for StubGpuPlatformSupportHost {
    fn on_channel_destroyed(&self, _host_id: i32) {}

    fn on_gpu_service_launched(
        &self,
        _host_id: i32,
        _binder: GpuHostBindInterfaceCallback<P>,
        _terminate_callback: Box<dyn FnOnce(&str)>,
    ) {
    }
}

/// `ui::CreateStubGpuPlatformSupportHost()`.
pub fn create_stub_gpu_platform_support_host<P: 'static>() -> Box<dyn GpuPlatformSupportHost<P>> {
    Box::new(StubGpuPlatformSupportHost)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    use std::rc::Rc;

    // A host that records which of its methods ran.
    struct Recording {
        calls: Rc<Cell<u32>>,
    }

    impl GpuPlatformSupportHost<u8> for Recording {
        fn on_channel_destroyed(&self, _host_id: i32) {
            self.calls.set(self.calls.get() + 1);
        }

        fn on_gpu_service_launched(
            &self,
            _host_id: i32,
            _binder: GpuHostBindInterfaceCallback<u8>,
            _terminate_callback: Box<dyn FnOnce(&str)>,
        ) {
            self.calls.set(self.calls.get() + 10);
        }
    }

    #[test]
    fn stub_ignores_every_call() {
        let host = create_stub_gpu_platform_support_host::<u8>();
        host.on_hdr_enabled_changed(true);
        host.on_channel_destroyed(1);
        host.on_gpu_service_launched(1, Box::new(|_, _| {}), Box::new(|_| {}));
    }

    #[test]
    fn default_hdr_hook_does_nothing() {
        let calls = Rc::new(Cell::new(0));
        let host = Recording {
            calls: calls.clone(),
        };
        host.on_hdr_enabled_changed(true);
        assert_eq!(0, calls.get());
        host.on_channel_destroyed(2);
        assert_eq!(1, calls.get());
    }
}
