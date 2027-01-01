// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ui/gl/debug_utils.{h,cc}`: names Direct3D 11 and DXGI objects for
//! graphics debuggers.
//!
//! `SetPrivateData` of `ID3D11DeviceChild` and `IDXGIObject` is the
//! [`PrivateData`] trait, which the Windows side implements. It takes the data
//! only: the GUID is `WKPDID_D3DDebugObjectName`, a Windows SDK constant that
//! the implementation supplies. The `HRESULT` is an `i32`.

/// `HRESULT`.
pub type Hresult = i32;

/// `SetPrivateData(guid, size, data)` of a COM object, with the debug-name GUID
/// already chosen by the implementation.
pub trait PrivateData {
    /// Stores `data` as the private data of the object, and returns the
    /// `HRESULT` of the call.
    fn set_private_data(&self, data: &[u8]) -> Hresult;
}

/// `ID3D11DeviceChild`.
pub trait D3d11DeviceChild: PrivateData {}

/// `IDXGIObject`.
pub trait DxgiObject: PrivateData {}

/// `SetDebugNameInternal`: stores `debug_string` up to its first NUL, as
/// `strlen` counts it.
fn set_debug_name_internal<T: PrivateData + ?Sized>(object: &T, debug_string: &[u8]) -> Hresult {
    let length = debug_string
        .iter()
        .position(|&byte| byte == 0)
        .unwrap_or(debug_string.len());
    object.set_private_data(debug_string.get(..length).unwrap_or(debug_string))
}

/// `gl::SetDebugName(ID3D11DeviceChild*, const char*)`.
pub fn set_debug_name_device_child(
    d3d11_device_child: &dyn D3d11DeviceChild,
    debug_string: &[u8],
) -> Hresult {
    set_debug_name_internal(d3d11_device_child, debug_string)
}

/// `gl::SetDebugName(IDXGIObject*, const char*)`.
pub fn set_debug_name_dxgi_object(dxgi_object: &dyn DxgiObject, debug_string: &[u8]) -> Hresult {
    set_debug_name_internal(dxgi_object, debug_string)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    /// Records the data it is given, and returns `result`.
    struct RecordingObject {
        data: RefCell<Vec<Vec<u8>>>,
        result: Hresult,
    }

    impl PrivateData for RecordingObject {
        fn set_private_data(&self, data: &[u8]) -> Hresult {
            self.data.borrow_mut().push(data.to_vec());
            self.result
        }
    }

    struct Child(RecordingObject);

    impl PrivateData for Child {
        fn set_private_data(&self, data: &[u8]) -> Hresult {
            self.0.set_private_data(data)
        }
    }

    impl D3d11DeviceChild for Child {}

    struct Dxgi(RecordingObject);

    impl PrivateData for Dxgi {
        fn set_private_data(&self, data: &[u8]) -> Hresult {
            self.0.set_private_data(data)
        }
    }

    impl DxgiObject for Dxgi {}

    fn recording(result: Hresult) -> RecordingObject {
        RecordingObject {
            data: RefCell::new(Vec::new()),
            result,
        }
    }

    #[test]
    fn set_debug_name_stores_the_string_and_returns_the_result() {
        let child = Child(recording(-2147024809));
        let result = set_debug_name_device_child(&child, b"texture");
        assert_eq!(result, -2147024809);
        assert_eq!(*child.0.data.borrow(), vec![b"texture".to_vec()]);
    }

    #[test]
    fn set_debug_name_stops_at_the_first_nul() {
        let dxgi = Dxgi(recording(0));
        let result = set_debug_name_dxgi_object(&dxgi, b"swap\0chain\0");
        assert_eq!(result, 0);
        assert_eq!(*dxgi.0.data.borrow(), vec![b"swap".to_vec()]);
    }

    #[test]
    fn set_debug_name_of_empty_string_stores_nothing() {
        let child = Child(recording(0));
        set_debug_name_device_child(&child, b"");
        assert_eq!(*child.0.data.borrow(), vec![Vec::<u8>::new()]);
    }
}
