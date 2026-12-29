// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/webnn/public/cpp/webgpu_context_properties.h`.
//!
//! The C++ holds raw pointers to the Dawn device and proc table. Here the
//! caller chooses the types `Device` and `Procs`, and a null pointer is `None`.

use std::rc::Rc;

/// `webnn::WebGpuContextProperties`.
#[derive(Clone)]
pub struct WebGpuContextProperties<Device, Procs> {
    /// Runs to flush command buffer IPC across the Dawn Wire channel during
    /// buffer readback. It also keeps the underlying handles alive for as long
    /// as the WebNN context lives.
    pub webgpu_flush: Option<Rc<dyn Fn()>>,
    pub wgpu_device: Option<Device>,
    pub dawn_procs: Option<Procs>,
}

impl<Device, Procs> WebGpuContextProperties<Device, Procs> {
    /// `IsValid()`: all three fields are set.
    pub fn is_valid(&self) -> bool {
        self.wgpu_device.is_some() && self.dawn_procs.is_some() && self.webgpu_flush.is_some()
    }
}

impl<Device, Procs> Default for WebGpuContextProperties<Device, Procs> {
    fn default() -> Self {
        Self {
            webgpu_flush: None,
            wgpu_device: None,
            dawn_procs: None,
        }
    }
}

/// `webnn::WebGpuContextHelperOnceCallback`.
pub type WebGpuContextHelperOnceCallback<Device, Procs> =
    Box<dyn FnOnce(WebGpuContextProperties<Device, Procs>)>;

/// `webnn::WebGPUContextHelperCallback`. `TaskRunner` is the single-thread task
/// runner type.
pub type WebGpuContextHelperCallback<TaskRunner, Device, Procs> =
    Rc<dyn Fn(TaskRunner, WebGpuContextHelperOnceCallback<Device, Procs>)>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn valid_only_with_device_procs_and_flush() {
        let mut props: WebGpuContextProperties<u32, u32> = WebGpuContextProperties::default();
        assert!(!props.is_valid());
        props.wgpu_device = Some(1);
        props.dawn_procs = Some(2);
        assert!(!props.is_valid());
        props.webgpu_flush = Some(Rc::new(|| {}));
        assert!(props.is_valid());
        props.dawn_procs = None;
        assert!(!props.is_valid());
    }
}
