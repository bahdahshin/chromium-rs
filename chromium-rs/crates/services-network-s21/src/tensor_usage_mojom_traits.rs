// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/webnn/public/mojom/tensor_usage_mojom_traits.h`:
//! `StructTraits<webnn::mojom::TensorUsageDataView, webnn::MLTensorUsage>`.
//!
//! The mojom struct is `TensorUsage` in `chromium-mojom`, with the three
//! booleans of the data view. `MLTensorUsage` is a set of flags.

use chromium_mojom::services::webnn::public::mojom::webnn_tensor::TensorUsage;
use services_on_device_model_s1::ml_tensor_usage::{MLTensorUsage, MLTensorUsageFlags};

/// `StructTraits::web_gpu_interop`.
pub fn web_gpu_interop(usage: &MLTensorUsage) -> bool {
    usage.contains(&MLTensorUsageFlags::WebGpuInterop)
}

/// `StructTraits::write`.
pub fn write(usage: &MLTensorUsage) -> bool {
    usage.contains(&MLTensorUsageFlags::Write)
}

/// `StructTraits::read`.
pub fn read(usage: &MLTensorUsage) -> bool {
    usage.contains(&MLTensorUsageFlags::Read)
}

/// `StructTraits::Read`. Clears `out` and sets the flags whose fields are set.
/// Every value of the struct is valid, so this always succeeds.
pub fn from_mojom(data: &TensorUsage, out: &mut MLTensorUsage) -> bool {
    out.clear();
    if data.web_gpu_interop {
        out.insert(MLTensorUsageFlags::WebGpuInterop);
    }
    if data.read {
        out.insert(MLTensorUsageFlags::Read);
    }
    if data.write {
        out.insert(MLTensorUsageFlags::Write);
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_each_flag() {
        let mut out = MLTensorUsage::new();
        out.insert(MLTensorUsageFlags::Read);
        let data = TensorUsage {
            web_gpu_interop: true,
            read: false,
            write: true,
        };
        assert!(from_mojom(&data, &mut out));
        assert!(web_gpu_interop(&out));
        assert!(!read(&out));
        assert!(write(&out));
    }

    #[test]
    fn empty_usage_reads_as_all_false() {
        let mut out = MLTensorUsage::new();
        out.insert(MLTensorUsageFlags::Write);
        assert!(from_mojom(&TensorUsage::default(), &mut out));
        assert!(out.is_empty());
    }
}
