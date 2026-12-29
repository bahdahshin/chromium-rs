// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The D-Bus methods, properties and signals that the GDM classes call and
//! observe. The generated interface modules only have names and types as
//! constants. The specs are implemented here, on local marker types, since the
//! traits of `gdbus_connection_ref` and the markers are in different crates.

use remoting_host_s2::linux::dbus_interfaces::org_freedesktop_dbus_properties as dbus_properties;
use remoting_host_s7::linux::dbus_interfaces::org_freedesktop_dbus_object_manager as object_manager;
use remoting_host_s7::linux::dbus_interfaces::org_gnome_display_manager as gdm;
use remoting_host_s9::linux::gdbus_connection_ref::{MethodSpec, PropertySpec, SignalSpec};

/// `org_gnome_DisplayManager_RemoteDisplayFactory::CreateUserDisplay`.
pub struct CreateUserDisplay;

impl MethodSpec for CreateUserDisplay {
    const INTERFACE_NAME: &'static str =
        gdm::remote_display_factory::CreateUserDisplay::INTERFACE_NAME;
    const METHOD_NAME: &'static str = gdm::remote_display_factory::CreateUserDisplay::METHOD_NAME;
    const IN_TYPE: &'static str = gdm::remote_display_factory::CreateUserDisplay::IN_TYPE;
    const OUT_TYPE: &'static str = gdm::remote_display_factory::CreateUserDisplay::OUT_TYPE;
}

/// `org_gnome_DisplayManager_RemoteDisplayFactory::CreateRemoteDisplay`.
pub struct CreateRemoteDisplay;

impl MethodSpec for CreateRemoteDisplay {
    const INTERFACE_NAME: &'static str =
        gdm::remote_display_factory::CreateRemoteDisplay::INTERFACE_NAME;
    const METHOD_NAME: &'static str = gdm::remote_display_factory::CreateRemoteDisplay::METHOD_NAME;
    const IN_TYPE: &'static str = gdm::remote_display_factory::CreateRemoteDisplay::IN_TYPE;
    const OUT_TYPE: &'static str = gdm::remote_display_factory::CreateRemoteDisplay::OUT_TYPE;
}

/// `org_gnome_DisplayManager_RemoteDisplayFactory::CreateRemoteDisplay_PreGnome50`.
pub struct CreateRemoteDisplayPreGnome50;

impl MethodSpec for CreateRemoteDisplayPreGnome50 {
    const INTERFACE_NAME: &'static str =
        gdm::remote_display_factory::CreateRemoteDisplayPreGnome50::INTERFACE_NAME;
    const METHOD_NAME: &'static str =
        gdm::remote_display_factory::CreateRemoteDisplayPreGnome50::METHOD_NAME;
    const IN_TYPE: &'static str =
        gdm::remote_display_factory::CreateRemoteDisplayPreGnome50::IN_TYPE;
    const OUT_TYPE: &'static str =
        gdm::remote_display_factory::CreateRemoteDisplayPreGnome50::OUT_TYPE;
}

/// `org_freedesktop_DBus_ObjectManager::GetManagedObjects`.
pub struct GetManagedObjects;

impl MethodSpec for GetManagedObjects {
    const INTERFACE_NAME: &'static str = object_manager::GetManagedObjects::INTERFACE_NAME;
    const METHOD_NAME: &'static str = object_manager::GetManagedObjects::METHOD_NAME;
    const IN_TYPE: &'static str = object_manager::GetManagedObjects::IN_TYPE;
    const OUT_TYPE: &'static str = object_manager::GetManagedObjects::OUT_TYPE;
}

/// `org_gnome_DisplayManager_Manager::Version`.
pub struct ManagerVersion;

impl PropertySpec for ManagerVersion {
    const INTERFACE_NAME: &'static str = gdm::manager::Version::INTERFACE_NAME;
    const PROPERTY_NAME: &'static str = gdm::manager::Version::PROPERTY_NAME;
    const TYPE: &'static str = gdm::manager::Version::TYPE;
    const READABLE: bool = gdm::manager::Version::READABLE;
    const WRITABLE: bool = gdm::manager::Version::WRITABLE;
}

/// `org_gnome_DisplayManager_RemoteDisplay::RemoteId`.
pub struct RemoteId;

impl PropertySpec for RemoteId {
    const INTERFACE_NAME: &'static str = gdm::remote_display::RemoteId::INTERFACE_NAME;
    const PROPERTY_NAME: &'static str = gdm::remote_display::RemoteId::PROPERTY_NAME;
    const TYPE: &'static str = gdm::remote_display::RemoteId::TYPE;
    const READABLE: bool = gdm::remote_display::RemoteId::READABLE;
    const WRITABLE: bool = gdm::remote_display::RemoteId::WRITABLE;
}

/// `org_gnome_DisplayManager_RemoteDisplay::SessionId`.
pub struct SessionId;

impl PropertySpec for SessionId {
    const INTERFACE_NAME: &'static str = gdm::remote_display::SessionId::INTERFACE_NAME;
    const PROPERTY_NAME: &'static str = gdm::remote_display::SessionId::PROPERTY_NAME;
    const TYPE: &'static str = gdm::remote_display::SessionId::TYPE;
    const READABLE: bool = gdm::remote_display::SessionId::READABLE;
    const WRITABLE: bool = gdm::remote_display::SessionId::WRITABLE;
}

/// `org_freedesktop_DBus_ObjectManager::InterfacesAdded`.
pub struct InterfacesAdded;

impl SignalSpec for InterfacesAdded {
    const INTERFACE_NAME: &'static str = object_manager::InterfacesAdded::INTERFACE_NAME;
    const SIGNAL_NAME: &'static str = object_manager::InterfacesAdded::SIGNAL_NAME;
    const TYPE: &'static str = object_manager::InterfacesAdded::TYPE;
}

/// `org_freedesktop_DBus_ObjectManager::InterfacesRemoved`.
pub struct InterfacesRemoved;

impl SignalSpec for InterfacesRemoved {
    const INTERFACE_NAME: &'static str = object_manager::InterfacesRemoved::INTERFACE_NAME;
    const SIGNAL_NAME: &'static str = object_manager::InterfacesRemoved::SIGNAL_NAME;
    const TYPE: &'static str = object_manager::InterfacesRemoved::TYPE;
}

/// `org_freedesktop_DBus_Properties::PropertiesChanged`.
pub struct PropertiesChanged;

impl SignalSpec for PropertiesChanged {
    const INTERFACE_NAME: &'static str = dbus_properties::properties_changed::INTERFACE_NAME;
    const SIGNAL_NAME: &'static str = dbus_properties::properties_changed::SIGNAL_NAME;
    const TYPE: &'static str = dbus_properties::properties_changed::TYPE;
}
