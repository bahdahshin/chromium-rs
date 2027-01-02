// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui::ResourceHandle`: a source of resources by id, such as a data pack.
//!
//! The C++ virtual methods are the methods of this trait. The check for
//! duplicate resources is only compiled with `DCHECK_IS_ON()`, so it is not
//! ported.

use std::rc::Rc;

use ui_gfx_s1::resource_scale_factor::ResourceScaleFactor;

/// `ResourceHandle::TextEncodingType`: what encoding the text resources use.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextEncodingType {
    /// `BINARY`.
    Binary,
    /// `UTF8`.
    Utf8,
    /// `UTF16`.
    Utf16,
}

/// `ui::ResourceHandle`.
pub trait ResourceHandle {
    /// `HasResource(resource_id)`: true if the handle holds a resource with
    /// that id.
    fn has_resource(&self, resource_id: u16) -> bool;

    /// `GetStringView(resource_id)`: the bytes of the resource, or `None` when
    /// the id is not found. The data belongs to the handle and must not be
    /// changed. The bytes are not necessarily UTF-8.
    fn get_string_view(&self, resource_id: u16) -> Option<&[u8]>;

    /// `GetStaticMemory(resource_id)`: like [`ResourceHandle::get_string_view`],
    /// but the caller gets a shared owner of the bytes.
    fn get_static_memory(&self, resource_id: u16) -> Option<Rc<[u8]>>;

    /// `GetTextEncodingType()`: the encoding of the text resources.
    fn get_text_encoding_type(&self) -> TextEncodingType;

    /// `GetResourceScaleFactor()`: the scale of the images in this handle,
    /// relative to the images of the 1x resource pack.
    fn get_resource_scale_factor(&self) -> ResourceScaleFactor;
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A handle with a fixed set of resources, which the tests use as a
    /// stand-in for a data pack.
    struct FakeHandle {
        resources: Vec<(u16, Rc<[u8]>)>,
        encoding: TextEncodingType,
        scale: ResourceScaleFactor,
    }

    impl ResourceHandle for FakeHandle {
        fn has_resource(&self, resource_id: u16) -> bool {
            self.resources.iter().any(|(id, _)| *id == resource_id)
        }

        fn get_string_view(&self, resource_id: u16) -> Option<&[u8]> {
            self.resources
                .iter()
                .find(|(id, _)| *id == resource_id)
                .map(|(_, data)| &data[..])
        }

        fn get_static_memory(&self, resource_id: u16) -> Option<Rc<[u8]>> {
            self.resources
                .iter()
                .find(|(id, _)| *id == resource_id)
                .map(|(_, data)| Rc::clone(data))
        }

        fn get_text_encoding_type(&self) -> TextEncodingType {
            self.encoding
        }

        fn get_resource_scale_factor(&self) -> ResourceScaleFactor {
            self.scale
        }
    }

    #[test]
    fn lookups_find_the_bytes_that_were_stored() {
        // The second resource is not UTF-8, and its bytes stay as they are.
        let handle = FakeHandle {
            resources: vec![
                (1, Rc::from(&b"text"[..])),
                (2, Rc::from(&[0xff_u8, 0x00, 0x80][..])),
            ],
            encoding: TextEncodingType::Binary,
            scale: ResourceScaleFactor::K100Percent,
        };
        assert!(handle.has_resource(2));
        assert!(!handle.has_resource(3));
        assert_eq!(handle.get_string_view(2), Some(&[0xff_u8, 0x00, 0x80][..]));
        assert_eq!(handle.get_string_view(3), None);
        assert_eq!(handle.get_static_memory(1).as_deref(), Some(&b"text"[..]));
        assert_eq!(handle.get_static_memory(3), None);
        assert_eq!(handle.get_text_encoding_type(), TextEncodingType::Binary);
    }
}
