// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/subresource_filter/tools/rule_parser/rule_options.h`:
//! the type masks of the rule options and the names of the element and
//! activation types that a rule may list.
//!
//! `url_pattern_index/url_pattern_index.h` is not ported in this crate, so
//! `kDefaultProtoElementTypesMask` is copied from that header: it is
//! `proto::ELEMENT_TYPE_ALL & ~proto::ELEMENT_TYPE_POPUP`.

use chromium_proto::components::url_pattern_index::proto::rules::{ActivationType, ElementType};

/// `TypeMask`: `uint32_t`.
pub type TypeMask = u32;

pub const ACTIVATION_TYPES_SHIFT: u32 = 24;
pub const ACTIVATION_TYPES_BITS: u32 = TypeMask::BITS - ACTIVATION_TYPES_SHIFT;

const _: () = assert!(
    ACTIVATION_TYPES_SHIFT <= TypeMask::BITS,
    "TypeMask layout is broken"
);
const _: () = assert!(
    ElementType::ELEMENT_TYPE_MAX.0 < (1 << ACTIVATION_TYPES_SHIFT),
    "TypeMask layout is broken"
);
const _: () = assert!(
    ActivationType::ACTIVATION_TYPE_MAX.0 < (1 << ACTIVATION_TYPES_BITS),
    "TypeMask layout is broken"
);

/// `type_mask_for(ElementType)`.
pub const fn type_mask_for_element(element_type: ElementType) -> TypeMask {
    element_type.0 as TypeMask
}

/// `type_mask_for(ActivationType)`.
pub const fn type_mask_for_activation(activation_type: ActivationType) -> TypeMask {
    (activation_type.0 as TypeMask) << ACTIVATION_TYPES_SHIFT
}

pub const ALL_ELEMENT_TYPES: TypeMask = type_mask_for_element(ElementType::ELEMENT_TYPE_ALL);
pub const ALL_ACTIVATION_TYPES: TypeMask =
    type_mask_for_activation(ActivationType::ACTIVATION_TYPE_ALL);

/// `url_pattern_index::kDefaultProtoElementTypesMask`, from
/// `url_pattern_index.h`.
pub const DEFAULT_PROTO_ELEMENT_TYPES_MASK: TypeMask =
    (ElementType::ELEMENT_TYPE_ALL.0 & !ElementType::ELEMENT_TYPE_POPUP.0) as TypeMask;

pub const DEFAULT_ELEMENT_TYPES: TypeMask = DEFAULT_PROTO_ELEMENT_TYPES_MASK;

/// `kElementTypes`: the element types and their names in rule options.
pub const ELEMENT_TYPES: [(ElementType, &str); 15] = [
    (ElementType::ELEMENT_TYPE_OTHER, "other"),
    (ElementType::ELEMENT_TYPE_SCRIPT, "script"),
    (ElementType::ELEMENT_TYPE_IMAGE, "image"),
    (ElementType::ELEMENT_TYPE_STYLESHEET, "stylesheet"),
    (ElementType::ELEMENT_TYPE_OBJECT, "object"),
    (ElementType::ELEMENT_TYPE_XMLHTTPREQUEST, "xmlhttprequest"),
    (
        ElementType::ELEMENT_TYPE_OBJECT_SUBREQUEST,
        "object-subrequest",
    ),
    (ElementType::ELEMENT_TYPE_SUBDOCUMENT, "subdocument"),
    (ElementType::ELEMENT_TYPE_PING, "ping"),
    (ElementType::ELEMENT_TYPE_MEDIA, "media"),
    (ElementType::ELEMENT_TYPE_FONT, "font"),
    (ElementType::ELEMENT_TYPE_POPUP, "popup"),
    (ElementType::ELEMENT_TYPE_WEBSOCKET, "websocket"),
    // This is currently not used by EasyList. If EasyList adds blocking support
    // for webtransport or webbundle, make sure it is compatible with this
    // spelling.
    (ElementType::ELEMENT_TYPE_WEBTRANSPORT, "webtransport"),
    (ElementType::ELEMENT_TYPE_WEBBUNDLE, "webbundle"),
];

/// `kDeprecatedElementTypes`: old names and the element type each one maps to.
pub const DEPRECATED_ELEMENT_TYPES: [(&str, ElementType); 3] = [
    ("background", ElementType::ELEMENT_TYPE_IMAGE),
    ("xbl", ElementType::ELEMENT_TYPE_OTHER),
    ("dtd", ElementType::ELEMENT_TYPE_OTHER),
];

/// `kActivationTypes`: the activation types and their names in rule options.
pub const ACTIVATION_TYPES: [(ActivationType, &str); 4] = [
    (ActivationType::ACTIVATION_TYPE_DOCUMENT, "document"),
    (ActivationType::ACTIVATION_TYPE_ELEMHIDE, "elemhide"),
    (ActivationType::ACTIVATION_TYPE_GENERICHIDE, "generichide"),
    (ActivationType::ACTIVATION_TYPE_GENERICBLOCK, "genericblock"),
];
