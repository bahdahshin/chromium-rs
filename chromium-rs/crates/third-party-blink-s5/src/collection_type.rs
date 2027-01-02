// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports `core/html/collection_type.h`: the kinds of HTMLCollection and
//! NodeList. The order of the variants is the order of the C++ enum, and the
//! classification functions depend on it.

/// `CollectionType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum CollectionType {
    // Unnamed HTMLCollection types cached in the document.
    /// All <img> elements in the document.
    DocImages,
    /// Empty; the legacy filter matched Java-applet <object>s.
    DocApplets,
    /// All <embed> elements.
    DocEmbeds,
    /// All <form> elements.
    DocForms,
    /// All <a> _and_ <area> elements with a value for href.
    DocLinks,
    /// All <a> elements with a value for name.
    DocAnchors,
    /// All <script> elements.
    DocScripts,
    /// "all" elements (IE).
    DocAll,
    // Unnamed HTMLCollection types cached in elements.
    /// First-level children (ParentNode DOM interface).
    NodeChildren,
    /// All <tbody> elements in this table.
    TableTBodies,
    /// All row elements in this table section.
    TSectionRows,
    TableRows,
    /// All cells in this row.
    TRCells,
    SelectOptions,
    SelectedOptions,
    DataListOptions,
    MapAreas,
    FormControls,
    PopoverInvokers,
    CommandInvokers,
    // Named HTMLCollection types cached in the document.
    WindowNamedItems,
    DocumentNamedItems,
    DocumentAllNamedItems,
    // Named HTMLCollection types cached in elements.
    ClassCollectionType,
    TagCollectionType,
    HTMLTagCollectionType,
    TagCollectionNSType,
    // Live NodeList.
    NameNodeListType,
    RadioNodeListType,
    RadioImgNodeListType,
    LabelsNodeListType,
}

/// `kFirstNamedCollectionType`.
pub const FIRST_NAMED_COLLECTION_TYPE: CollectionType = CollectionType::WindowNamedItems;
/// `kFirstLiveNodeListType`.
pub const FIRST_LIVE_NODE_LIST_TYPE: CollectionType = CollectionType::NameNodeListType;

/// `IsUnnamedHTMLCollectionType`.
pub fn is_unnamed_html_collection_type(collection_type: CollectionType) -> bool {
    collection_type < FIRST_NAMED_COLLECTION_TYPE
}

/// `IsHTMLCollectionType`.
pub fn is_html_collection_type(collection_type: CollectionType) -> bool {
    collection_type < FIRST_LIVE_NODE_LIST_TYPE
}

/// `IsLiveNodeListType`.
pub fn is_live_node_list_type(collection_type: CollectionType) -> bool {
    collection_type >= FIRST_LIVE_NODE_LIST_TYPE
}
