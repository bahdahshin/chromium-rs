//! Port of `components/metrics/machine_id_provider.h`.
//!
//! The C++ class has two virtual methods, `HasId()` and `GetMachineId()`, whose
//! platform implementations are in `machine_id_provider.cc`, which is not in
//! any slice. The interface is a trait, and the caller supplies the platform
//! implementation. The Windows-only `ParseSerialNumberForTesting` is not
//! ported.

/// `metrics::MachineIdProvider`. `get_machine_id` must not be called if
/// `has_id` returns false on this platform.
pub trait MachineIdProvider {
    /// Returns true if this platform provides a non-empty `get_machine_id()`.
    /// This is useful to avoid an async call to `get_machine_id()` on
    /// platforms with no implementation.
    fn has_id(&self) -> bool;

    /// Returns a string containing machine characteristics, to be used as a
    /// machine id. The return value should not be stored to disk or
    /// transmitted. Should not be called if `has_id()` returns false.
    fn get_machine_id(&self) -> String;
}
