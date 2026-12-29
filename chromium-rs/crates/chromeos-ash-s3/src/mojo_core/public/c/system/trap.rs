// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/mojo_proxy/mojo_core/public/c/system/trap.h`.
//!
//! The constants, the structs and the handler type are ported, and so are the
//! four `Mojo*` functions as the trait [`TrapFunctions`], which the core
//! implements.

use chromeos_ash_s1::mojo_types::{
    MojoHandle, MojoHandleSignals, MojoHandleSignalsState, MojoResult,
};

/// `MojoTrapEventFlags`.
pub type MojoTrapEventFlags = u32;
/// `MOJO_LEGACY_TRAP_EVENT_FLAG_NONE`.
pub const MOJO_LEGACY_TRAP_EVENT_FLAG_NONE: MojoTrapEventFlags = 0;
/// `MOJO_LEGACY_TRAP_EVENT_FLAG_WITHIN_API_CALL`.
pub const MOJO_LEGACY_TRAP_EVENT_FLAG_WITHIN_API_CALL: MojoTrapEventFlags = 1 << 0;

/// `struct MojoTrapEvent`: the event that a trap handler receives.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MojoTrapEvent {
    /// `struct_size`.
    pub struct_size: u32,
    /// `flags`.
    pub flags: MojoTrapEventFlags,
    /// `trigger_context`: the context of the trigger, as `uintptr_t`.
    pub trigger_context: usize,
    /// `result`.
    pub result: MojoResult,
    /// `signals_state`.
    pub signals_state: MojoHandleSignalsState,
}

/// `MojoTriggerCondition`.
pub type MojoTriggerCondition = u32;
/// `MOJO_LEGACY_TRIGGER_CONDITION_SIGNALS_UNSATISFIED`.
pub const MOJO_LEGACY_TRIGGER_CONDITION_SIGNALS_UNSATISFIED: MojoTriggerCondition = 0;
/// `MOJO_LEGACY_TRIGGER_CONDITION_SIGNALS_SATISFIED`.
pub const MOJO_LEGACY_TRIGGER_CONDITION_SIGNALS_SATISFIED: MojoTriggerCondition = 1;

/// `MojoCreateTrapFlags`.
pub type MojoCreateTrapFlags = u32;
/// `MOJO_LEGACY_CREATE_TRAP_FLAG_NONE`.
pub const MOJO_LEGACY_CREATE_TRAP_FLAG_NONE: MojoCreateTrapFlags = 0;

/// `struct MojoCreateTrapOptions`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MojoCreateTrapOptions {
    /// `struct_size`.
    pub struct_size: u32,
    /// `flags`.
    pub flags: MojoCreateTrapFlags,
}

/// `MojoAddTriggerFlags`.
pub type MojoAddTriggerFlags = u32;
/// `MOJO_LEGACY_ADD_TRIGGER_FLAG_NONE`.
pub const MOJO_LEGACY_ADD_TRIGGER_FLAG_NONE: MojoAddTriggerFlags = 0;

/// `struct MojoAddTriggerOptions`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MojoAddTriggerOptions {
    /// `struct_size`.
    pub struct_size: u32,
    /// `flags`.
    pub flags: MojoAddTriggerFlags,
}

/// `MojoRemoveTriggerFlags`.
pub type MojoRemoveTriggerFlags = u32;
/// `MOJO_LEGACY_REMOVE_TRIGGER_FLAG_NONE`.
pub const MOJO_LEGACY_REMOVE_TRIGGER_FLAG_NONE: MojoRemoveTriggerFlags = 0;

/// `struct MojoRemoveTriggerOptions`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MojoRemoveTriggerOptions {
    /// `struct_size`.
    pub struct_size: u32,
    /// `flags`.
    pub flags: MojoRemoveTriggerFlags,
}

/// `MojoArmTrapFlags`.
pub type MojoArmTrapFlags = u32;
/// `MOJO_LEGACY_ARM_TRAP_FLAG_NONE`.
pub const MOJO_LEGACY_ARM_TRAP_FLAG_NONE: MojoArmTrapFlags = 0;

/// `struct MojoArmTrapOptions`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MojoArmTrapOptions {
    /// `struct_size`.
    pub struct_size: u32,
    /// `flags`.
    pub flags: MojoArmTrapFlags,
}

/// `MojoTrapEventHandler`: called with the event of a trap.
pub type MojoTrapEventHandler = fn(event: &MojoTrapEvent);

/// The `Mojo*` trap functions. The core implements them.
pub trait TrapFunctions {
    /// `MojoCreateTrap`.
    fn mojo_create_trap(
        &self,
        handler: MojoTrapEventHandler,
        options: Option<&MojoCreateTrapOptions>,
    ) -> Result<MojoHandle, MojoResult>;

    /// `MojoAddTrigger`.
    fn mojo_add_trigger(
        &self,
        trap_handle: MojoHandle,
        handle: MojoHandle,
        signals: MojoHandleSignals,
        condition: MojoTriggerCondition,
        context: usize,
        options: Option<&MojoAddTriggerOptions>,
    ) -> Result<(), MojoResult>;

    /// `MojoRemoveTrigger`.
    fn mojo_remove_trigger(
        &self,
        trap_handle: MojoHandle,
        context: usize,
        options: Option<&MojoRemoveTriggerOptions>,
    ) -> Result<(), MojoResult>;

    /// `MojoArmTrap`. Returns the result and the blocking events, which the C
    /// function returns even when the result is an error.
    fn mojo_arm_trap(
        &self,
        trap_handle: MojoHandle,
        options: Option<&MojoArmTrapOptions>,
    ) -> (MojoResult, Vec<MojoTrapEvent>);
}
