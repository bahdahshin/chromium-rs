// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ash/webui/eche_app_ui/system_info.{h,cc}`.

use google_apis_gaia_s1::gaia_id::GaiaId;

/// `eche_app::SystemInfo`: information about this device, built with
/// [`SystemInfoBuilder`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SystemInfo {
    device_name: String,
    board_name: String,
    gaia_id: GaiaId,
    device_type: String,
    os_version: String,
    channel: String,
}

/// `SystemInfo::Builder`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SystemInfoBuilder {
    board_name: String,
    device_name: String,
    gaia_id: GaiaId,
    device_type: String,
    os_version: String,
    channel: String,
}

impl SystemInfoBuilder {
    /// `Builder()`.
    pub fn new() -> Self {
        Self::default()
    }

    /// `Build`: copies the values into a new `SystemInfo`. The builder keeps
    /// its values, so it can build again.
    pub fn build(&self) -> Box<SystemInfo> {
        Box::new(SystemInfo {
            device_name: self.device_name.clone(),
            board_name: self.board_name.clone(),
            gaia_id: self.gaia_id.clone(),
            device_type: self.device_type.clone(),
            os_version: self.os_version.clone(),
            channel: self.channel.clone(),
        })
    }

    /// `SetBoardName`.
    pub fn set_board_name(&mut self, board_name: &str) -> &mut Self {
        self.board_name = board_name.to_owned();
        self
    }

    /// `SetDeviceName`.
    pub fn set_device_name(&mut self, device_name: &str) -> &mut Self {
        self.device_name = device_name.to_owned();
        self
    }

    /// `SetGaiaId`.
    pub fn set_gaia_id(&mut self, gaia_id: &GaiaId) -> &mut Self {
        self.gaia_id = gaia_id.clone();
        self
    }

    /// `SetDeviceType`.
    pub fn set_device_type(&mut self, device_type: &str) -> &mut Self {
        self.device_type = device_type.to_owned();
        self
    }

    /// `SetOsVersion`.
    pub fn set_os_version(&mut self, os_version: &str) -> &mut Self {
        self.os_version = os_version.to_owned();
        self
    }

    /// `SetChannel`.
    pub fn set_channel(&mut self, channel: &str) -> &mut Self {
        self.channel = channel.to_owned();
        self
    }
}

impl SystemInfo {
    /// `GetDeviceName`.
    pub fn get_device_name(&self) -> String {
        self.device_name.clone()
    }

    /// `GetBoardName`.
    pub fn get_board_name(&self) -> String {
        self.board_name.clone()
    }

    /// `GetGaiaId`.
    pub fn get_gaia_id(&self) -> GaiaId {
        self.gaia_id.clone()
    }

    /// `GetDeviceType`.
    pub fn get_device_type(&self) -> String {
        self.device_type.clone()
    }

    /// `GetOsVersion`.
    pub fn get_os_version(&self) -> String {
        self.os_version.clone()
    }

    /// `GetChannel`.
    pub fn get_channel(&self) -> String {
        self.channel.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builder_sets_every_field() {
        let gaia_id = GaiaId::new("1234".to_string());
        let mut builder = SystemInfoBuilder::new();
        builder
            .set_device_name("Pixel")
            .set_board_name("board")
            .set_gaia_id(&gaia_id)
            .set_device_type("CHROMEBOOK")
            .set_os_version("120.0")
            .set_channel("stable");
        let info = builder.build();
        assert_eq!("Pixel", info.get_device_name());
        assert_eq!("board", info.get_board_name());
        assert_eq!(gaia_id, info.get_gaia_id());
        assert_eq!("CHROMEBOOK", info.get_device_type());
        assert_eq!("120.0", info.get_os_version());
        assert_eq!("stable", info.get_channel());
    }

    #[test]
    fn built_info_is_a_copy_of_the_builder_values() {
        let mut builder = SystemInfoBuilder::new();
        builder.set_device_name("first");
        let first = builder.build();
        builder.set_device_name("second");
        let second = builder.build();
        assert_eq!("first", first.get_device_name());
        assert_eq!("second", second.get_device_name());
        assert_eq!("", first.get_channel());
    }
}
