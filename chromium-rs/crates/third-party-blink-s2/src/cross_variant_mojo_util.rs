// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `third_party/blink/public/platform/cross_variant_mojo_util.h`.
//!
//! Mojo generates one interface for each variant of a type, and the variants
//! share a base. These wrappers carry a pending endpoint of one variant across
//! an API that names only the base, without their type.
//!
//! The C++ wrappers hold a `mojo::ScopedMessagePipeHandle` (or
//! `ScopedInterfaceEndpointHandle`) and, for remotes, the version. The Rust
//! bindings of `chromium_mojom::bindings` do not split an endpoint into a
//! handle and do not carry a version. So the calls that the C++ makes on the
//! endpoints are the trait [`PendingEndpoint`], which the caller implements for
//! its endpoints. The wrappers are generic over it, and keep every check of the
//! C++ (`VariantOf`, validity, the version order of the conversions).

use std::marker::PhantomData;

/// A message pipe or interface endpoint handle, without its interface type.
/// Stands for `mojo::ScopedMessagePipeHandle` and
/// `mojo::ScopedInterfaceEndpointHandle`.
pub trait EndpointHandle: Sized {
    /// A handle that holds nothing, as a default-constructed C++ handle.
    fn invalid() -> Self;
    /// `is_valid()`.
    fn is_valid(&self) -> bool;
}

/// `VariantInterface::Base_`: marks an interface variant whose base is `Base`.
/// The C++ templates check `std::is_same<VariantInterface::Base_, Interface>`.
/// The caller implements this for each variant.
pub trait VariantOf<Base: ?Sized> {}

/// The calls that the wrappers make on a pending endpoint of the variant `V`:
/// `PassPipe()` or `PassHandle()`, `version()`, and the constructors of
/// `mojo::PendingRemote<V>` and `mojo::PendingReceiver<V>` from a handle.
pub trait PendingEndpoint<V: ?Sized>: Sized {
    /// The handle that the endpoint is split into.
    type Handle: EndpointHandle;

    /// `version()`. A receiver has no version, so it returns 0.
    fn version(&self) -> u32;

    /// `PassPipe()` or `PassHandle()`. The endpoint is not valid afterwards.
    fn take_handle(self) -> Self::Handle;

    /// Rebuilds the endpoint from a valid handle. For a receiver the version is
    /// not used.
    fn from_handle(handle: Self::Handle, version: u32) -> Self;

    /// The endpoint that `mojo::NullReceiver`, `mojo::NullRemote` and the other
    /// null types convert from.
    fn null() -> Self;
}

/// `blink::CrossVariantMojoReceiver<Interface>`: a pending receiver without
/// its variant. It keeps the handle only. The C++ default constructor gives an
/// invalid handle.
pub struct CrossVariantMojoReceiver<Interface: ?Sized, H: EndpointHandle> {
    handle: H,
    _interface: PhantomData<fn() -> Interface>,
}

impl<Interface: ?Sized, H: EndpointHandle> Default for CrossVariantMojoReceiver<Interface, H> {
    fn default() -> Self {
        Self {
            handle: H::invalid(),
            _interface: PhantomData,
        }
    }
}

impl<Interface: ?Sized, H: EndpointHandle> CrossVariantMojoReceiver<Interface, H> {
    /// The converting constructor from a pending receiver of a variant whose
    /// base is `Interface`.
    pub fn from_pending<V, P>(endpoint: P) -> Self
    where
        V: ?Sized + VariantOf<Interface>,
        P: PendingEndpoint<V, Handle = H>,
    {
        Self {
            handle: endpoint.take_handle(),
            _interface: PhantomData,
        }
    }

    /// `explicit operator bool()`: whether the handle is valid.
    pub fn is_valid(&self) -> bool {
        self.handle.is_valid()
    }

    /// `PendingReceiverConverter::To`: the pending receiver of the variant `V`.
    /// An invalid handle gives the null receiver, as in C++.
    pub fn into_pending<V, P>(self) -> P
    where
        V: ?Sized + VariantOf<Interface>,
        P: PendingEndpoint<V, Handle = H>,
    {
        if self.handle.is_valid() {
            P::from_handle(self.handle, 0)
        } else {
            P::null()
        }
    }
}

/// `blink::CrossVariantMojoRemote<Interface>`: a pending remote without its
/// variant. It keeps the version and the handle. The version is read before the
/// handle is taken, as in the C++ member order.
pub struct CrossVariantMojoRemote<Interface: ?Sized, H: EndpointHandle> {
    version: u32,
    handle: H,
    _interface: PhantomData<fn() -> Interface>,
}

impl<Interface: ?Sized, H: EndpointHandle> Default for CrossVariantMojoRemote<Interface, H> {
    fn default() -> Self {
        Self {
            version: 0,
            handle: H::invalid(),
            _interface: PhantomData,
        }
    }
}

impl<Interface: ?Sized, H: EndpointHandle> CrossVariantMojoRemote<Interface, H> {
    /// The converting constructor from a pending remote of a variant whose base
    /// is `Interface`.
    pub fn from_pending<V, P>(endpoint: P) -> Self
    where
        V: ?Sized + VariantOf<Interface>,
        P: PendingEndpoint<V, Handle = H>,
    {
        let version = endpoint.version();
        Self {
            version,
            handle: endpoint.take_handle(),
            _interface: PhantomData,
        }
    }

    /// `explicit operator bool()`: whether the handle is valid.
    pub fn is_valid(&self) -> bool {
        self.handle.is_valid()
    }

    /// The version of the remote.
    pub fn version(&self) -> u32 {
        self.version
    }

    /// `PendingRemoteConverter::To`: the pending remote of the variant `V`. An
    /// invalid handle gives the null remote, as in C++.
    pub fn into_pending<V, P>(self) -> P
    where
        V: ?Sized + VariantOf<Interface>,
        P: PendingEndpoint<V, Handle = H>,
    {
        if self.handle.is_valid() {
            P::from_handle(self.handle, self.version)
        } else {
            P::null()
        }
    }
}

/// `blink::CrossVariantMojoAssociatedReceiver<Interface>`. The C++ class has
/// the same behaviour as the receiver; the handle is an associated endpoint
/// handle, which is the type parameter `H`.
pub type CrossVariantMojoAssociatedReceiver<Interface, H> = CrossVariantMojoReceiver<Interface, H>;

/// `blink::CrossVariantMojoAssociatedRemote<Interface>`. The same behaviour as
/// [`CrossVariantMojoRemote`], with an associated endpoint handle `H`.
pub type CrossVariantMojoAssociatedRemote<Interface, H> = CrossVariantMojoRemote<Interface, H>;

/// `ToCrossVariantMojoType(mojo::PendingReceiver<VariantBase>&&)`: the
/// cross-variant receiver of the base `Base`.
pub fn to_cross_variant_mojo_receiver<Base, V, P>(
    input: P,
) -> CrossVariantMojoReceiver<Base, P::Handle>
where
    Base: ?Sized,
    V: ?Sized + VariantOf<Base>,
    P: PendingEndpoint<V>,
{
    CrossVariantMojoReceiver::from_pending::<V, P>(input)
}

/// `ToCrossVariantMojoType(mojo::PendingRemote<VariantBase>&&)`: the
/// cross-variant remote of the base `Base`.
pub fn to_cross_variant_mojo_remote<Base, V, P>(input: P) -> CrossVariantMojoRemote<Base, P::Handle>
where
    Base: ?Sized,
    V: ?Sized + VariantOf<Base>,
    P: PendingEndpoint<V>,
{
    CrossVariantMojoRemote::from_pending::<V, P>(input)
}

/// `ToCrossVariantMojoType(mojo::PendingAssociatedReceiver<VariantBase>&&)`.
pub fn to_cross_variant_mojo_associated_receiver<Base, V, P>(
    input: P,
) -> CrossVariantMojoAssociatedReceiver<Base, P::Handle>
where
    Base: ?Sized,
    V: ?Sized + VariantOf<Base>,
    P: PendingEndpoint<V>,
{
    CrossVariantMojoAssociatedReceiver::from_pending::<V, P>(input)
}

/// `ToCrossVariantMojoType(mojo::PendingAssociatedRemote<VariantBase>&&)`.
pub fn to_cross_variant_mojo_associated_remote<Base, V, P>(
    input: P,
) -> CrossVariantMojoAssociatedRemote<Base, P::Handle>
where
    Base: ?Sized,
    V: ?Sized + VariantOf<Base>,
    P: PendingEndpoint<V>,
{
    CrossVariantMojoAssociatedRemote::from_pending::<V, P>(input)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    use std::rc::Rc;

    /// A handle with an id. It is valid when the id is not zero.
    #[derive(Debug, Clone, PartialEq)]
    struct FakeHandle {
        id: u32,
    }

    impl EndpointHandle for FakeHandle {
        fn invalid() -> Self {
            FakeHandle { id: 0 }
        }
        fn is_valid(&self) -> bool {
            self.id != 0
        }
    }

    /// The base interface and two variants of it.
    trait Base {}
    trait BlinkVariant {}
    trait PlainVariant {}
    impl VariantOf<dyn Base> for dyn BlinkVariant {}
    impl VariantOf<dyn Base> for dyn PlainVariant {}

    /// An endpoint of the variant `V` with a fake handle. `taken` records the
    /// order of the calls: the version is read before the handle is taken.
    struct FakeEndpoint<V: ?Sized> {
        id: u32,
        version: u32,
        taken: Rc<Cell<bool>>,
        _variant: PhantomData<fn() -> V>,
    }

    impl<V: ?Sized> PendingEndpoint<V> for FakeEndpoint<V> {
        type Handle = FakeHandle;

        fn version(&self) -> u32 {
            assert!(!self.taken.get(), "version() after the handle was taken");
            self.version
        }

        fn take_handle(self) -> FakeHandle {
            self.taken.set(true);
            FakeHandle { id: self.id }
        }

        fn from_handle(handle: FakeHandle, version: u32) -> Self {
            FakeEndpoint {
                id: handle.id,
                version,
                taken: Rc::new(Cell::new(false)),
                _variant: PhantomData,
            }
        }

        fn null() -> Self {
            FakeEndpoint {
                id: 0,
                version: 0,
                taken: Rc::new(Cell::new(false)),
                _variant: PhantomData,
            }
        }
    }

    fn endpoint<V: ?Sized>(id: u32, version: u32) -> FakeEndpoint<V> {
        FakeEndpoint {
            id,
            version,
            taken: Rc::new(Cell::new(false)),
            _variant: PhantomData,
        }
    }

    #[test]
    fn default_is_invalid() {
        let receiver = CrossVariantMojoReceiver::<dyn Base, FakeHandle>::default();
        let remote = CrossVariantMojoRemote::<dyn Base, FakeHandle>::default();
        assert!(!receiver.is_valid());
        assert!(!remote.is_valid());
        assert_eq!(remote.version(), 0);
    }

    #[test]
    fn remote_keeps_the_version_and_the_handle() {
        let remote = CrossVariantMojoRemote::<dyn Base, FakeHandle>::from_pending::<
            dyn BlinkVariant,
            _,
        >(endpoint::<dyn BlinkVariant>(7, 3));
        assert!(remote.is_valid());
        assert_eq!(remote.version(), 3);
    }

    #[test]
    fn receiver_has_no_version() {
        let receiver = CrossVariantMojoReceiver::<dyn Base, FakeHandle>::from_pending::<
            dyn BlinkVariant,
            _,
        >(endpoint::<dyn BlinkVariant>(7, 3));
        assert!(receiver.is_valid());
        let plain: FakeEndpoint<dyn PlainVariant> = receiver.into_pending();
        assert_eq!(plain.id, 7);
        assert_eq!(plain.version, 0);
    }

    #[test]
    fn a_null_endpoint_is_not_valid() {
        let remote = CrossVariantMojoRemote::<dyn Base, FakeHandle>::from_pending::<
            dyn BlinkVariant,
            _,
        >(FakeEndpoint::<dyn BlinkVariant>::null());
        assert!(!remote.is_valid());
    }

    #[test]
    fn the_conversion_to_another_variant_keeps_the_handle_and_version() {
        let remote = CrossVariantMojoRemote::<dyn Base, FakeHandle>::from_pending::<
            dyn BlinkVariant,
            _,
        >(endpoint::<dyn BlinkVariant>(9, 5));
        let plain: FakeEndpoint<dyn PlainVariant> = remote.into_pending();
        assert_eq!(plain.id, 9);
        assert_eq!(plain.version, 5);
    }

    #[test]
    fn an_invalid_wrapper_converts_to_the_null_endpoint() {
        let receiver = CrossVariantMojoReceiver::<dyn Base, FakeHandle>::default();
        let plain: FakeEndpoint<dyn PlainVariant> = receiver.into_pending();
        assert_eq!(plain.id, 0);
        assert_eq!(plain.version, 0);
    }

    #[test]
    fn the_receiver_conversion_drops_the_version() {
        let receiver = CrossVariantMojoReceiver::<dyn Base, FakeHandle>::from_pending::<
            dyn BlinkVariant,
            _,
        >(endpoint::<dyn BlinkVariant>(4, 8));
        let plain: FakeEndpoint<dyn PlainVariant> = receiver.into_pending();
        assert_eq!(plain.id, 4);
        assert_eq!(plain.version, 0);
    }

    #[test]
    fn to_cross_variant_type_helpers_wrap_each_kind() {
        let receiver =
            to_cross_variant_mojo_receiver::<dyn Base, dyn BlinkVariant, _>(endpoint::<
                dyn BlinkVariant,
            >(1, 0));
        let remote = to_cross_variant_mojo_remote::<dyn Base, dyn BlinkVariant, _>(endpoint::<
            dyn BlinkVariant,
        >(2, 6));
        let associated_receiver = to_cross_variant_mojo_associated_receiver::<
            dyn Base,
            dyn BlinkVariant,
            _,
        >(endpoint::<dyn BlinkVariant>(3, 0));
        let associated_remote = to_cross_variant_mojo_associated_remote::<
            dyn Base,
            dyn BlinkVariant,
            _,
        >(endpoint::<dyn BlinkVariant>(4, 9));
        assert!(receiver.is_valid());
        assert_eq!(remote.version(), 6);
        assert!(associated_receiver.is_valid());
        assert_eq!(associated_remote.version(), 9);
    }

    #[test]
    fn the_version_is_read_before_the_handle_is_taken() {
        let taken = Rc::new(Cell::new(false));
        let source = FakeEndpoint::<dyn BlinkVariant> {
            id: 5,
            version: 2,
            taken: Rc::clone(&taken),
            _variant: PhantomData,
        };
        let remote = CrossVariantMojoRemote::<dyn Base, FakeHandle>::from_pending::<
            dyn BlinkVariant,
            _,
        >(source);
        assert!(taken.get());
        assert_eq!(remote.version(), 2);
    }
}
