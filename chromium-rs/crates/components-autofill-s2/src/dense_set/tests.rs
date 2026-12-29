// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

use super::*;
use std::collections::BTreeSet;

// Ports of the tests of dense_set_unittest.cc.

fn previous_bit_index_test<W: BitWord>() {
    let bits = W::BITS;
    let max_index = bits - 1;
    assert_eq!(previous_bit_index(0b1101_0101u8 as u64, 5), 4);
    assert_eq!(previous_bit_index(0b1101_0101u8 as u64, 4), 4);
    assert_eq!(previous_bit_index(W::zero(), 0), -1);
    assert_eq!(previous_bit_index(W::zero(), max_index), -1);
    for bit in 0..bits {
        let word = W::bit(bit);
        // The one is found when the search starts at or to the right of it.
        for index in bit..bits {
            assert_eq!(previous_bit_index(word, index), bit as i64);
        }
        // It is not found when the search starts to the left of it.
        for index in 0..bit {
            assert_eq!(previous_bit_index(word, index), -1);
        }
    }
}

#[test]
fn previous_bit_index_test_u8() {
    previous_bit_index_test::<u8>();
}

#[test]
fn previous_bit_index_test_u16() {
    previous_bit_index_test::<u16>();
}

#[test]
fn previous_bit_index_test_u32() {
    previous_bit_index_test::<u32>();
}

#[test]
fn previous_bit_index_test_u64() {
    previous_bit_index_test::<u64>();
}

fn next_bit_index_test<W: BitWord>() {
    let bits = W::BITS;
    let max_index = bits - 1;
    assert_eq!(next_bit_index(0b1000_1011u8 as u64, 1), 1);
    assert_eq!(next_bit_index(0b1000_1011u8 as u64, 2), 3);
    assert_eq!(next_bit_index(W::zero(), 0), bits);
    assert_eq!(next_bit_index(W::zero(), max_index), bits);
    for bit in 0..bits {
        let word = W::bit(bit);
        // The one is found when the search starts at or to the left of it.
        for index in 0..=bit {
            assert_eq!(next_bit_index(word, index), bit);
        }
        // It is not found when the search starts to the right of it.
        for index in (bit + 1)..bits {
            assert_eq!(next_bit_index(word, index), bits);
        }
    }
}

#[test]
fn next_bit_index_test_u8() {
    next_bit_index_test::<u8>();
}

#[test]
fn next_bit_index_test_u16() {
    next_bit_index_test::<u16>();
}

#[test]
fn next_bit_index_test_u32() {
    next_bit_index_test::<u32>();
}

#[test]
fn next_bit_index_test_u64() {
    next_bit_index_test::<u64>();
}

fn bitset_set_bit<const N: usize, W: BitWord>() {
    let bits = N * W::BITS;
    let mut b = Bitset::<W, N>::default();
    assert_eq!(b.num_set_bits(), 0);
    assert!(!b.get_bit(0));
    assert!(!b.get_bit(bits - 1));

    b.set_bit(0);
    assert_eq!(b.num_set_bits(), 1);
    assert!(b.get_bit(0));
    assert!(!b.get_bit(bits - 1));

    b.set_bit(0);
    assert_eq!(b.num_set_bits(), 1);
    assert!(b.get_bit(0));
    assert!(!b.get_bit(bits - 1));

    b.set_bit(bits - 1);
    assert_eq!(b.num_set_bits(), 2);
    assert!(b.get_bit(0));
    assert!(b.get_bit(bits - 1));
}

fn bitset_set_bit_at_boundary<const N: usize, W: BitWord>() {
    let bits = N * W::BITS;
    let mut b = Bitset::<W, N>::default();
    assert_eq!(b.num_set_bits(), 0);
    assert!(!b.get_bit(bits / 2 - 1));
    assert!(!b.get_bit(bits / 2));

    b.set_bit(bits / 2 - 1);
    assert_eq!(b.num_set_bits(), 1);
    assert!(b.get_bit(bits / 2 - 1));
    assert!(!b.get_bit(bits / 2));

    b.set_bit(bits / 2);
    assert_eq!(b.num_set_bits(), 2);
    assert!(b.get_bit(bits / 2 - 1));
    assert!(b.get_bit(bits / 2));
}

fn bitset_unset_bit<const N: usize, W: BitWord>() {
    let mut b = Bitset::<W, N>::default();
    assert!(!b.get_bit(3));
    b.set_bit(3);
    assert!(b.get_bit(3));
    b.unset_bit(3);
    assert!(!b.get_bit(3));
}

fn bitset_previous_set_bit<const N: usize, W: BitWord>() {
    let bits = N * W::BITS;
    let last = bits as i64 - 1;
    {
        let mut b = Bitset::<W, N>::default();
        b.set_bit(2);
        assert_eq!(b.previous_set_bit(0), -1);
        assert_eq!(b.previous_set_bit(1), -1);
        assert_eq!(b.previous_set_bit(2), 2);
        assert_eq!(b.previous_set_bit(3), 2);
        assert_eq!(b.previous_set_bit(4), 2);
        assert_eq!(b.previous_set_bit(bits / 2 - 1), 2);
        assert_eq!(b.previous_set_bit(bits / 2), 2);
        assert_eq!(b.previous_set_bit(bits - 1), 2);
    }
    {
        let mut b = Bitset::<W, N>::default();
        b.set_bit(0);
        assert_eq!(b.previous_set_bit(0), 0);
        assert_eq!(b.previous_set_bit(1), 0);
        assert_eq!(b.previous_set_bit(2), 0);
        assert_eq!(b.previous_set_bit(3), 0);
        assert_eq!(b.previous_set_bit(4), 0);
        assert_eq!(b.previous_set_bit(bits / 2 - 1), 0);
        assert_eq!(b.previous_set_bit(bits / 2), 0);
        assert_eq!(b.previous_set_bit(bits - 1), 0);
    }
    {
        let mut b = Bitset::<W, N>::default();
        b.set_bit(bits - 1);
        assert_eq!(b.previous_set_bit(0), -1);
        assert_eq!(b.previous_set_bit(1), -1);
        assert_eq!(b.previous_set_bit(2), -1);
        assert_eq!(b.previous_set_bit(3), -1);
        assert_eq!(b.previous_set_bit(4), -1);
        assert_eq!(b.previous_set_bit(bits / 2 - 1), -1);
        assert_eq!(b.previous_set_bit(bits / 2), -1);
        assert_eq!(b.previous_set_bit(bits - 1), last);
    }
}

fn bitset_next_set_bit<const N: usize, W: BitWord>() {
    let bits = N * W::BITS;
    {
        let mut b = Bitset::<W, N>::default();
        b.set_bit(2);
        assert_eq!(b.next_set_bit(0), 2);
        assert_eq!(b.next_set_bit(1), 2);
        assert_eq!(b.next_set_bit(2), 2);
        assert_eq!(b.next_set_bit(3), bits);
        assert_eq!(b.next_set_bit(4), bits);
        assert_eq!(b.next_set_bit(bits / 2 - 1), bits);
        assert_eq!(b.next_set_bit(bits / 2), bits);
        assert_eq!(b.next_set_bit(bits - 1), bits);
    }
    {
        let mut b = Bitset::<W, N>::default();
        b.set_bit(0);
        assert_eq!(b.next_set_bit(0), 0);
        assert_eq!(b.next_set_bit(1), bits);
        assert_eq!(b.next_set_bit(2), bits);
        assert_eq!(b.next_set_bit(3), bits);
        assert_eq!(b.next_set_bit(4), bits);
        assert_eq!(b.next_set_bit(bits / 2 - 1), bits);
        assert_eq!(b.next_set_bit(bits / 2), bits);
        assert_eq!(b.next_set_bit(bits - 1), bits);
    }
    {
        let mut b = Bitset::<W, N>::default();
        b.set_bit(bits - 1);
        assert_eq!(b.next_set_bit(0), bits - 1);
        assert_eq!(b.next_set_bit(1), bits - 1);
        assert_eq!(b.next_set_bit(2), bits - 1);
        assert_eq!(b.next_set_bit(3), bits - 1);
        assert_eq!(b.next_set_bit(4), bits - 1);
        assert_eq!(b.next_set_bit(bits / 2 - 1), bits - 1);
        assert_eq!(b.next_set_bit(bits / 2), bits - 1);
        assert_eq!(b.next_set_bit(bits - 1), bits - 1);
    }
}

fn bitset_operators<const N: usize, W: BitWord>() {
    let bits = N * W::BITS;
    let mut b = Bitset::<W, N>::default();
    b.set_bit(0);
    b.set_bit(1);
    b.set_bit(4);

    let mut c = Bitset::<W, N>::default();
    c.set_bit(4);
    c.set_bit(7);

    let same = b;
    assert_eq!(b, same);
    assert_ne!(b, c);

    assert_eq!((b & c).num_set_bits(), 1);
    assert!((b & c).get_bit(4));
    {
        let mut d = b;
        d &= c;
        assert_eq!(b & c, d);
    }
    {
        let mut d = b;
        d |= c;
        let mut e = Bitset::<W, N>::default();
        e.set_bit(0);
        e.set_bit(1);
        e.set_bit(4);
        e.set_bit(7);
        assert_eq!(d, e);
    }
    assert_eq!((!b).num_set_bits(), bits - b.num_set_bits());
    {
        let mut d = Bitset::<W, N>::default();
        d = !d;
        d.unset_bit(0);
        d.unset_bit(1);
        d.unset_bit(4);
        assert_eq!(!b, d);
    }
    assert_eq!(!!b, b);
}

macro_rules! bitset_tests {
    ($($name:ident: $n:literal, $w:ty;)*) => {
        $(
            mod $name {
                use super::*;

                #[test]
                fn set_bit() {
                    bitset_set_bit::<$n, $w>();
                }

                #[test]
                fn set_bit_at_boundary() {
                    bitset_set_bit_at_boundary::<$n, $w>();
                }

                #[test]
                fn unset_bit() {
                    bitset_unset_bit::<$n, $w>();
                }

                #[test]
                fn previous_set_bit() {
                    bitset_previous_set_bit::<$n, $w>();
                }

                #[test]
                fn next_set_bit() {
                    bitset_next_set_bit::<$n, $w>();
                }

                #[test]
                fn operators() {
                    bitset_operators::<$n, $w>();
                }
            }
        )*
    };
}

bitset_tests! {
    u8_x1: 1, u8;
    u8_x2: 2, u8;
    u8_x3: 3, u8;
    u16_x1: 1, u16;
    u16_x2: 2, u16;
    u16_x3: 3, u16;
    u32_x1: 1, u32;
    u32_x2: 2, u32;
    u32_x3: 3, u32;
    u64_x1: 1, u64;
    u64_x2: 2, u64;
    u64_x3: 3, u64;
}

#[test]
fn bitset_data() {
    let mut b = Bitset::<u8, 3>::default();
    b.set_bit(1);
    b.set_bit(8 + 2);
    b.set_bit(2 * 8 + 3);
    assert_eq!(b.data(), &[1u8 << 1, 1 << 2, 1 << 3]);
}

// The enum of the range -1 to 5 that has a variant for every value in between.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Te {
    MinusOne = -1,
    Zero = 0,
    One = 1,
    Two = 2,
    Three = 3,
    Four = 4,
    Five = 5,
}

impl DenseEnum for Te {
    const MIN: i128 = -1;
    const MAX: i128 = 5;
    fn to_i128(self) -> i128 {
        self as i128
    }
    fn from_i128(x: i128) -> Self {
        [
            Te::MinusOne,
            Te::Zero,
            Te::One,
            Te::Two,
            Te::Three,
            Te::Four,
            Te::Five,
        ]
        .into_iter()
        .find(|v| v.to_i128() == x)
        .unwrap_or(Te::Zero)
    }
}

// The enums of the examples.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum MyEnum {
    Foo = -1,
    Bar = 0,
    Qux = 1,
}

impl DenseEnum for MyEnum {
    const MIN: i128 = -1;
    const MAX: i128 = 1;
    fn to_i128(self) -> i128 {
        self as i128
    }
    fn from_i128(x: i128) -> Self {
        match x {
            -1 => MyEnum::Foo,
            0 => MyEnum::Bar,
            _ => MyEnum::Qux,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum NoMin {
    Foo = 0,
    Bar = 1,
    Qux = 2,
}

impl DenseEnum for NoMin {
    const MAX: i128 = 2;
    fn to_i128(self) -> i128 {
        self as i128
    }
    fn from_i128(x: i128) -> Self {
        match x {
            0 => NoMin::Foo,
            1 => NoMin::Bar,
            _ => NoMin::Qux,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Plain {
    Foo = 0,
    Bar = 1,
    Qux = 2,
}

impl DenseEnum for Plain {
    const MAX: i128 = 2;
    fn to_i128(self) -> i128 {
        self as i128
    }
    fn from_i128(x: i128) -> Self {
        match x {
            0 => Plain::Foo,
            1 => Plain::Bar,
            _ => Plain::Qux,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum MyEnum4 {
    Foo = 0,
    Qux = 2,
}

impl DenseEnum for MyEnum4 {
    const MAX: i128 = 2;
    fn to_i128(self) -> i128 {
        self as i128
    }
    fn from_i128(x: i128) -> Self {
        if x == 0 {
            MyEnum4::Foo
        } else {
            MyEnum4::Qux
        }
    }
}

// Invalid values are excluded by these bounds: the value 1 is not valid.
struct MyEnum4Bounds;

impl DenseSetBounds<MyEnum4> for MyEnum4Bounds {
    const MIN: i128 = 0;
    const MAX: i128 = 2;
    fn to_underlying(x: MyEnum4) -> i128 {
        x.to_i128()
    }
    fn from_underlying(x: i128) -> MyEnum4 {
        MyEnum4::from_i128(x)
    }
    fn is_valid(x: MyEnum4) -> bool {
        x.to_i128() != 1
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct MyStruct5 {
    x: i32,
}

struct MyStruct5Bounds;

impl DenseSetBounds<MyStruct5> for MyStruct5Bounds {
    const MIN: i128 = -5;
    const MAX: i128 = 5;
    const PACKED: bool = false;
    fn to_underlying(s: MyStruct5) -> i128 {
        i128::from(s.x)
    }
    fn from_underlying(x: i128) -> MyStruct5 {
        MyStruct5 {
            x: i32::try_from(x).unwrap_or(0),
        }
    }
}

type IntDenseSet<T, const MIN: i128, const MAX: i128> = DenseSet<T, IntegralBounds<T, MIN, MAX>>;

#[test]
fn example_usage_1() {
    // Bounds: [MyEnum::Foo, MyEnum::Qux].
    let mut set = DenseSet::<MyEnum>::default();
    set.insert(MyEnum::Foo);
    set.insert(MyEnum::Bar);
    assert_eq!(set.iter().collect::<Vec<_>>(), [MyEnum::Foo, MyEnum::Bar]);
    set.insert(MyEnum::Qux);
    assert_eq!(
        set.iter().collect::<Vec<_>>(),
        [MyEnum::Foo, MyEnum::Bar, MyEnum::Qux]
    );
}

#[test]
fn example_usage_2() {
    // If `MIN` is not defined, the fallback is 0.
    let set = DenseSet::<NoMin>::all();
    assert!(!set.empty());
    assert_eq!(set.iter().next(), Some(NoMin::Foo));
    assert_eq!(set.rev_iter().next(), Some(NoMin::Qux));
}

#[test]
fn example_usage_3() {
    // Custom bounds can be specified in the traits.
    type MyEnumSet = DenseSet<Plain, EnumBounds<Plain, 0, 2>>;
    let mut set = MyEnumSet::all();
    assert_eq!(
        set.iter().collect::<Vec<_>>(),
        [Plain::Foo, Plain::Bar, Plain::Qux]
    );
    set.erase(Plain::Bar);
    assert_eq!(set.iter().collect::<Vec<_>>(), [Plain::Foo, Plain::Qux]);
}

#[test]
fn example_usage_4() {
    // Invalid values can be excluded by the bounds.
    let set = DenseSet::<MyEnum4, MyEnum4Bounds>::all();
    assert_eq!(set.iter().collect::<Vec<_>>(), [MyEnum4::Foo, MyEnum4::Qux]);
}

#[test]
fn example_usage_5() {
    // The value type does not need to be an enum.
    let mut set = DenseSet::<MyStruct5, MyStruct5Bounds>::default();
    set.insert(MyStruct5 { x: 5 });
    assert_eq!(set.iter().collect::<Vec<_>>(), [MyStruct5 { x: 5 }]);
}

#[test]
fn size_of() {
    assert_eq!(
        storage_size_in_bytes::<usize, IntegralBounds<usize, 0, 1>>(),
        1
    );
    assert_eq!(
        storage_size_in_bytes::<usize, IntegralBounds<usize, 0, 7>>(),
        1
    );
    assert_eq!(
        storage_size_in_bytes::<usize, IntegralBounds<usize, 0, 8>>(),
        2
    );
    assert_eq!(
        storage_size_in_bytes::<usize, IntegralBounds<usize, 0, 15>>(),
        2
    );
    assert_eq!(
        storage_size_in_bytes::<usize, IntegralBounds<usize, 0, 16>>(),
        4
    );
    assert_eq!(
        storage_size_in_bytes::<usize, IntegralBounds<usize, 0, 31>>(),
        4
    );
    assert_eq!(
        storage_size_in_bytes::<usize, IntegralBounds<usize, 0, 32>>(),
        8
    );
    assert_eq!(
        storage_size_in_bytes::<usize, IntegralBounds<usize, 0, 63>>(),
        8
    );
    assert_eq!(
        storage_size_in_bytes::<usize, IntegralBounds<usize, 0, 64>>(),
        16
    );
    assert_eq!(
        storage_size_in_bytes::<usize, IntegralBounds<usize, 0, 127>>(),
        16
    );
    assert_eq!(
        storage_size_in_bytes::<usize, IntegralBounds<usize, 0, 255>>(),
        32
    );
}

#[test]
fn initialization() {
    let mut s = DenseSet::<Plain>::default();
    assert!(s.empty());
    assert_eq!(s.size(), 0);
    assert_eq!(DenseSet::<Plain>::from_values(s.iter()), s);
    s.insert(Plain::Bar);
    s.insert(Plain::Qux);
    s.insert(Plain::Foo);
    assert_eq!(s.size(), 3);
    assert_eq!(DenseSet::<Plain>::from_values(s.iter()), s);
    assert_eq!(
        DenseSet::<Plain>::from_values(s.rev_iter().collect::<Vec<_>>()),
        s
    );
    assert_eq!(
        DenseSet::<Plain>::from_values([Plain::Qux, Plain::Bar, Plain::Foo]),
        s
    );
}

#[test]
fn from_range() {
    #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
    struct S {
        e: Plain,
    }
    {
        let container = vec![S { e: Plain::Bar }, S { e: Plain::Qux }];
        let s = DenseSet::<Plain>::from_projected(container, |s| s.e);
        assert_eq!(s, DenseSet::from_values([Plain::Bar, Plain::Qux]));
    }
    {
        let container = BTreeSet::from([S { e: Plain::Foo }, S { e: Plain::Qux }]);
        let s = DenseSet::<Plain>::from_projected(container, |s| s.e);
        assert_eq!(s, DenseSet::from_values([Plain::Qux, Plain::Foo]));
    }
}

#[test]
fn initializer_list() {
    // The largest value is kept below the 64 bit limit of the words.
    const K_MAX_VALUE_FOR_CONSTEXPR: u64 = 63;
    {
        const K_MAX: u64 = 10;
        let set = IntDenseSet::<u64, 0, { K_MAX as i128 }>::from_values([
            0,
            1,
            K_MAX - 2,
            K_MAX - 1,
            K_MAX,
        ]);
        assert_eq!(
            set.iter().collect::<Vec<_>>(),
            [0, 1, K_MAX - 2, K_MAX - 1, K_MAX]
        );
    }
    {
        const K_MAX: u64 = K_MAX_VALUE_FOR_CONSTEXPR;
        let set = IntDenseSet::<u64, 0, { K_MAX as i128 }>::from_values([
            0,
            1,
            K_MAX - 2,
            K_MAX - 1,
            K_MAX,
        ]);
        assert_eq!(
            set.iter().collect::<Vec<_>>(),
            [0, 1, K_MAX - 2, K_MAX - 1, K_MAX]
        );
    }
    {
        const K_MAX: u64 = K_MAX_VALUE_FOR_CONSTEXPR + 1;
        let set = IntDenseSet::<u64, 0, { K_MAX as i128 }>::from_values([
            0,
            1,
            K_MAX - 2,
            K_MAX - 1,
            K_MAX,
        ]);
        assert_eq!(
            set.iter().collect::<Vec<_>>(),
            [0, 1, K_MAX - 2, K_MAX - 1, K_MAX]
        );
    }
    {
        const K_MAX: u64 = K_MAX_VALUE_FOR_CONSTEXPR + 2;
        let set = IntDenseSet::<u64, 0, { K_MAX as i128 }>::from_values([
            0,
            1,
            K_MAX - 2,
            K_MAX - 1,
            K_MAX,
        ]);
        assert_eq!(
            set.iter().collect::<Vec<_>>(),
            [0, 1, K_MAX - 2, K_MAX - 1, K_MAX]
        );
    }
    {
        const K_MAX: u64 = K_MAX_VALUE_FOR_CONSTEXPR + 100;
        let set = IntDenseSet::<u64, 0, { K_MAX as i128 }>::from_values([
            0,
            1,
            K_MAX - 2,
            K_MAX - 1,
            K_MAX,
        ]);
        assert_eq!(
            set.iter().collect::<Vec<_>>(),
            [0, 1, K_MAX - 2, K_MAX - 1, K_MAX]
        );
    }
}

#[test]
fn all_non_enum() {
    let set = IntDenseSet::<i32, 0, 10>::all();
    assert_eq!(set.size(), 11);
    assert_eq!(set.iter().collect::<Vec<_>>(), (0..=10).collect::<Vec<_>>());
}

#[test]
fn all_enum() {
    // `set` contains all values from -1 to 2, including 0 even if 0 does not
    // correspond to any value of `T`.
    type T = Te;
    let set = DenseSet::<T, EnumBounds<T, -1, 2>>::all();
    assert_eq!(set.size(), 4);
    assert_eq!(
        set.iter().map(|x| x.to_i128()).collect::<Vec<_>>(),
        [-1, 0, 1, 2]
    );
}

#[test]
fn data() {
    {
        let mut set = IntDenseSet::<u64, 0, 23>::default();
        for x in [0u64, 1, 2, 3, 4, 20, 23] {
            set.insert(x);
        }
        assert_eq!(
            set.data(),
            &[(1u64 << 0) | (1 << 1) | (1 << 2) | (1 << 3) | (1 << 4) | (1 << 20) | (1 << 23)]
        );
    }
    {
        let mut set = IntDenseSet::<u64, 0, 31>::default();
        for x in [0u64, 1, 2, 3, 4, 20, 31] {
            set.insert(x);
        }
        assert_eq!(
            set.data(),
            &[(1u64 << 0) | (1 << 1) | (1 << 2) | (1 << 3) | (1 << 4) | (1 << 20) | (1 << 31)]
        );
    }
    {
        let mut set = IntDenseSet::<u64, 0, 63>::default();
        for x in [0u64, 1, 63] {
            set.insert(x);
        }
        assert_eq!(set.data(), &[(1u64 << 0) | (1 << 1) | (1 << 63)]);
    }
}

#[test]
fn iterators_begin_end() {
    type T = Te;
    let mut s = DenseSet::<T>::default();
    s.insert(T::Two);
    s.insert(T::Four);
    s.insert(T::One);
    assert_eq!(s.size(), 3);
    assert_eq!(s.distance(s.begin(), s.end()), 3);
    {
        let mut it = s.begin();
        let x1 = it.value(&s);
        it.advance(&s);
        let x2 = it.value(&s);
        it.advance(&s);
        let x3 = it.value(&s);
        it.advance(&s);
        assert_eq!(it, s.end());
        assert_eq!(x1, Some(T::One));
        assert_eq!(x2, Some(T::Two));
        assert_eq!(x3, Some(T::Four));
    }
    {
        let it = s.begin();
        let x1 = it.value(&s);
        let mut jt = it;
        jt.advance(&s);
        let x2 = jt.value(&s);
        jt.advance(&s);
        let x3 = jt.value(&s);
        assert_ne!(it, s.end());
        assert_eq!(x1, Some(T::One));
        assert_eq!(x2, Some(T::Two));
        assert_eq!(x3, Some(T::Four));
    }
    assert_eq!(s.iter().collect::<Vec<_>>(), [T::One, T::Two, T::Four]);
}

#[test]
fn iterators_begin_end_reverse() {
    type T = Te;
    let mut s = DenseSet::<T>::default();
    s.insert(T::Two);
    s.insert(T::Four);
    s.insert(T::One);
    assert_eq!(s.size(), 3);
    {
        let mut it = s.end();
        it.retreat(&s);
        let x3 = it.value(&s);
        it.retreat(&s);
        let x2 = it.value(&s);
        it.retreat(&s);
        let x1 = it.value(&s);
        assert_eq!(it, s.begin());
        assert_eq!(x1, Some(T::One));
        assert_eq!(x2, Some(T::Two));
        assert_eq!(x3, Some(T::Four));
    }
}

#[test]
fn iterators_rbegin_rend() {
    type T = Te;
    let mut s = DenseSet::<T>::default();
    s.insert(T::Two);
    s.insert(T::Four);
    s.insert(T::One);
    assert_eq!(s.size(), 3);
    let mut it = s.rbegin();
    let x3 = it.value(&s);
    it.advance(&s);
    let x2 = it.value(&s);
    it.advance(&s);
    let x1 = it.value(&s);
    it.advance(&s);
    assert_eq!(it, s.rend());
    assert_eq!((x1, x2, x3), (Some(T::One), Some(T::Two), Some(T::Four)));
    assert_eq!(s.rev_iter().collect::<Vec<_>>(), [T::Four, T::Two, T::One]);
}

#[test]
fn lookup() {
    type T = Te;
    // The value 0 is not an enumerator, but it is in the range.
    let zero = T::Zero;
    let mut s = DenseSet::<T>::default();
    s.insert(T::Two);
    s.insert(T::Four);
    s.insert(T::One);
    assert!(!s.contains(zero));
    assert!(s.contains(T::One));
    assert!(s.contains(T::Two));
    assert!(!s.contains(T::Three));
    assert!(s.contains(T::Four));
    assert!(!s.contains(T::Five));
    assert_eq!(s.count(zero), 0);
    assert_eq!(s.count(T::One), 1);
    assert_eq!(s.count(T::Two), 1);
    assert_eq!(s.count(T::Three), 0);
    assert_eq!(s.count(T::Four), 1);
    assert_eq!(s.count(T::Five), 0);
    assert_eq!(s.find(zero), s.end());
    assert_ne!(s.find(T::One), s.end());
    assert_ne!(s.find(T::Two), s.end());
    assert_eq!(s.find(T::Three), s.end());
    assert_ne!(s.find(T::Four), s.end());
    assert_eq!(s.find(T::Five), s.end());
    assert_eq!(s.find(T::One).value(&s), Some(T::One));
    assert_eq!(s.find(T::Two).value(&s), Some(T::Two));
    assert_eq!(s.find(T::Four).value(&s), Some(T::Four));
    assert_ne!(s.find(zero), s.lower_bound(zero));
    assert_eq!(s.find(T::One), s.lower_bound(T::One));
    assert_eq!(s.find(T::Two), s.lower_bound(T::Two));
    assert_ne!(s.find(T::Three), s.lower_bound(T::Three));
    assert_eq!(s.find(T::Four), s.lower_bound(T::Four));
    assert_eq!(s.find(T::Five), s.lower_bound(T::Five));

    let mut t = DenseSet::<T>::default();
    assert!(t.empty());
    assert!(t.contains_none(&DenseSet::default()));
    assert!(!t.contains_any(&DenseSet::default()));
    assert!(t.contains_all(&DenseSet::default()));
    t.insert_all(&s);
    assert_eq!(s, t);
    assert!(!s.contains_none(&t));
    assert!(s.contains_any(&t));
    assert!(s.contains_all(&t));
    assert!(s.contains_none(&DenseSet::default()));
    assert!(!s.contains_any(&DenseSet::default()));
    assert!(s.contains_all(&DenseSet::default()));
    let first = t.begin();
    t.erase_at(first);
    assert!(!s.contains_none(&t));
    assert!(s.contains_any(&t));
    assert!(s.contains_all(&t));
    assert!(!t.contains_none(&s));
    assert!(!t.contains_all(&s));
    assert!(t.contains_any(&s));
    assert!(s.contains_none(&DenseSet::default()));
    assert!(!s.contains_any(&DenseSet::default()));
    assert!(s.contains_all(&DenseSet::default()));
}

#[test]
fn iterators_lower_upper_bound() {
    type T = Te;
    let zero = T::Zero;
    let mut s = DenseSet::<T>::default();
    s.insert(T::Two);
    s.insert(T::Four);
    s.insert(T::One);
    assert_eq!(s.size(), 3);
    assert_eq!(s.lower_bound(zero), s.begin());
    assert_eq!(s.lower_bound(T::One), s.begin());
    assert_eq!(s.upper_bound(T::Four), s.end());
    assert_eq!(s.upper_bound(T::Five), s.end());
    assert_eq!(s.lower_bound(zero), s.upper_bound(zero));
    {
        let it = s.lower_bound(T::One);
        let jt = s.upper_bound(T::One);
        let mut it2 = it;
        let x1 = it2.value(&s);
        it2.advance(&s);
        assert_eq!(it2, jt);
        assert_eq!(x1, Some(T::One));
    }
    {
        let it = s.lower_bound(T::Four);
        let jt = s.upper_bound(T::Four);
        let mut it2 = it;
        let x3 = it2.value(&s);
        it2.advance(&s);
        assert_eq!(it2, jt);
        assert_eq!(x3, Some(T::Four));
    }
    assert_eq!(s.lower_bound(T::Five), s.upper_bound(T::Five));
    {
        let mut it = s.lower_bound(T::One);
        let jt = s.upper_bound(T::Five);
        let x1 = it.value(&s);
        it.advance(&s);
        let x2 = it.value(&s);
        it.advance(&s);
        let x3 = it.value(&s);
        it.advance(&s);
        assert_eq!(it, jt);
        assert_eq!((x1, x2, x3), (Some(T::One), Some(T::Two), Some(T::Four)));
    }
    {
        let it = s.lower_bound(T::Three);
        let jt = s.upper_bound(T::Four);
        let mut it2 = it;
        let x3 = it2.value(&s);
        it2.advance(&s);
        assert_eq!(jt, s.end());
        assert_eq!(it2, jt);
        assert_eq!(x3, Some(T::Four));
    }
    assert_eq!(s.distance(s.begin(), s.end()), s.size());
    let mut it = s.begin();
    for _ in 0..3 {
        it.advance(&s);
    }
    assert_eq!(it, s.end());
}

#[test]
fn max_size() {
    let mut s = IntDenseSet::<i32, 0, 5>::default();
    assert!(s.empty());
    assert_eq!(s.size(), 0);
    assert_eq!(IntDenseSet::<i32, 0, 5>::max_size(), 6);
    s.insert(2);
    assert!(!s.empty());
    assert_eq!(s.size(), 1);
    s.insert(4);
    assert!(!s.empty());
    assert_eq!(s.size(), 2);
    s.insert(1);
    assert!(!s.empty());
    assert_eq!(s.size(), 3);
    assert_eq!(IntDenseSet::<i32, 0, 5>::max_size(), 6);
}

#[test]
fn modifiers() {
    type S = IntDenseSet<u64, 0, 5>;
    let mut s = S::default();
    s.insert(2);
    s.insert(4);
    s.insert(1);
    assert_eq!(s.size(), 3);
    let expect_insertion = |set: &mut S, value: u64, took_place: bool| {
        let (it, inserted) = set.insert(value);
        assert_eq!((it, inserted), (set.find(value), took_place));
    };
    let mut t = S::default();
    assert_ne!(s, t);
    expect_insertion(&mut t, 2, true);
    expect_insertion(&mut t, 2, false);
    expect_insertion(&mut t, 4, true);
    expect_insertion(&mut t, 4, false);
    expect_insertion(&mut t, 1, true);
    expect_insertion(&mut t, 1, false);
    assert_eq!(s, t);
    assert_eq!(t.size(), 3);
    expect_insertion(&mut t, 3, true);
    expect_insertion(&mut t, 3, false);
    assert_eq!(t.erase(3), 1);
    assert_eq!(t.erase(3), 0);
    assert_eq!(s, t);
    assert_eq!(t.size(), 3);
    assert_eq!(s.erase(1), 1);
    assert_eq!(t.erase(4), 1);
    assert_ne!(s, t);
    assert_eq!(s.size(), 2);
    assert_eq!(t.size(), 2);
    expect_insertion(&mut s, 1, true);
    expect_insertion(&mut t, 4, true);
    assert_eq!(s, t);
    assert_eq!(s.size(), 3);
    assert_eq!(t.size(), 3);
    let first = s.find(1);
    assert_eq!(s.erase_at(first), s.find(2));
    let (lo, hi) = (t.lower_bound(1), t.upper_bound(1));
    assert_eq!(t.erase_range(lo, hi), t.find(2));
    assert!(!s.contains(1));
    assert_eq!(s, t);
    assert_eq!(s.size(), 2);
    assert_eq!(t.size(), 2);
    expect_insertion(&mut s, 1, true);
    expect_insertion(&mut t, 1, true);
    assert_eq!(s, t);
    assert_eq!(s.size(), 3);
    assert_eq!(t.size(), 3);
    let (from, to) = (s.find(2), s.end());
    assert_eq!(s.erase_range(from, to), s.end());
    let (lo, hi) = (t.lower_bound(2), t.upper_bound(4));
    assert_eq!(t.erase_range(lo, hi), t.end());
    assert!(s.contains(1));
    assert_eq!(s, t);
    assert_eq!(s.size(), 1);
    assert_eq!(t.size(), 1);
    expect_insertion(&mut s, 2, true);
    expect_insertion(&mut t, 2, true);
    expect_insertion(&mut s, 4, true);
    expect_insertion(&mut t, 4, true);
    assert_eq!(s, t);
    assert_eq!(s.size(), 3);
    assert_eq!(t.size(), 3);
    s.clear();
    assert_eq!(s, S::default());
    assert!(s.empty());
    s.insert(3);
    s.insert_all(&t);
    assert_eq!(s.size(), 4);
    assert_eq!(t.size(), 3);
    assert_ne!(s, t);
    assert!(!s.contains_none(&t));
    assert!(s.contains_any(&t));
    assert!(s.contains_all(&t));
    assert!(s.contains(3));
    assert!(!t.contains_none(&s));
    assert!(t.contains_any(&s));
    assert!(!t.contains_all(&s));
    s.erase_all(&t);
    assert_eq!(s.size(), 1);
    assert!(s.contains(3));
    assert!(s.contains_none(&t));
    assert!(!s.contains_any(&t));
    assert!(!s.contains_all(&t));
    s.insert_all(&t);
    s.erase(3);
    assert_eq!(s.size(), 3);
    assert_eq!(s, t);
    s.erase_all(&t);
    assert!(s.empty());
    let first_of_t = t.begin().value(&t).unwrap_or(0);
    expect_insertion(&mut s, first_of_t, true);
    assert!(s.contains(1));
    let second_of_t = {
        let mut it = t.begin();
        it.advance(&t);
        it.value(&t).unwrap_or(0)
    };
    expect_insertion(&mut s, second_of_t, true);
    assert!(s.contains(2));
    let last_of_t = {
        let mut it = t.end();
        it.retreat(&t);
        it.value(&t).unwrap_or(0)
    };
    expect_insertion(&mut s, last_of_t, true);
    assert!(s.contains(4));
    assert_eq!(s, t);
    assert_eq!(s.size(), 3);
    assert_eq!(t.size(), 3);
}

#[test]
fn intersect() {
    type S = IntDenseSet<u64, 0, 5>;
    let mut s = S::from_values([1, 3, 4]);
    let t = S::from_values([1, 2, 4]);
    s.intersect(&t);
    // Only 1 and 4 remain.
    let mut expected = t.clone();
    expected.erase(2);
    assert_eq!(s, expected);
}

#[test]
fn std_set() {
    // A pseudo random sequence, in place of `base::RandUint64()`.
    let mut seed: u64 = 0x2545_f491_4f6c_dd1d;
    let mut rand = move || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed
    };
    const K_MAX_VALUE: u64 = 50;
    type S = IntDenseSet<u64, 0, { K_MAX_VALUE as i128 }>;
    let mut dense_set = S::default();
    let mut std_set = BTreeSet::<u64>::new();

    let expect_equivalence = |dense_set: &S, std_set: &BTreeSet<u64>| {
        assert_eq!(dense_set.empty(), std_set.is_empty());
        assert_eq!(dense_set.size(), std_set.len());
        assert!(dense_set.iter().eq(std_set.iter().copied()));
    };

    for _ in 0..K_MAX_VALUE {
        expect_equivalence(&dense_set, &std_set);
        let value = rand() % K_MAX_VALUE;
        let (_, p) = dense_set.insert(value);
        let q = std_set.insert(value);
        assert_eq!(p, q);
    }
    for _ in 0..K_MAX_VALUE / 2 {
        expect_equivalence(&dense_set, &std_set);
        let value = rand() % K_MAX_VALUE;
        assert_eq!(dense_set.erase(value), usize::from(std_set.remove(&value)));
    }
    expect_equivalence(&dense_set, &std_set);
    dense_set.clear();
    std_set.clear();
    expect_equivalence(&dense_set, &std_set);

    for _ in 0..K_MAX_VALUE {
        expect_equivalence(&dense_set, &std_set);
        let value = rand() % K_MAX_VALUE;
        dense_set.insert(value);
        std_set.insert(value);
    }
    for _ in 0..K_MAX_VALUE {
        expect_equivalence(&dense_set, &std_set);
        let value = rand() % K_MAX_VALUE;
        let it = dense_set.find(value);
        let found = std_set.contains(&value);
        assert_eq!(it == dense_set.end(), !found);
        if !found {
            continue;
        }
        let succ_it = dense_set.erase_at(it);
        std_set.remove(&value);
        assert_eq!(succ_it, dense_set.upper_bound(value));
        assert_eq!(
            succ_it.value(&dense_set),
            std_set.range(value + 1..).next().copied()
        );
    }
    expect_equivalence(&dense_set, &std_set);
    dense_set.clear();
    std_set.clear();
    expect_equivalence(&dense_set, &std_set);

    for _ in 0..K_MAX_VALUE {
        expect_equivalence(&dense_set, &std_set);
        let value = rand() % K_MAX_VALUE;
        dense_set.insert(value);
        std_set.insert(value);
    }
    for _ in 0..K_MAX_VALUE {
        expect_equivalence(&dense_set, &std_set);
        let mut min_value = rand() % K_MAX_VALUE;
        let mut max_value = rand() % K_MAX_VALUE;
        min_value = min_value.min(max_value);
        max_value = max_value.max(min_value);
        let (lo, hi) = (
            dense_set.lower_bound(min_value),
            dense_set.upper_bound(max_value),
        );
        dense_set.erase_range(lo, hi);
        let doomed: Vec<u64> = std_set.range(min_value..=max_value).copied().collect();
        for v in doomed {
            std_set.remove(&v);
        }
    }
    expect_equivalence(&dense_set, &std_set);
}

#[test]
fn intersection_and_union() {
    type S = IntDenseSet<u64, 0, 5>;
    let s = S::from_values([1, 3, 4]);
    let t = S::from_values([1, 2, 4]);
    let u = S::from_values([1, 4, 5]);
    let set_intersection = intersection(s.clone(), &[&t, &u]);
    assert_eq!(set_intersection, S::from_values([1, 4]));

    let s = S::from_values([1, 3, 4]);
    let u = S::from_values([1, 5]);
    let set_union = union(s, &[&t, &u]);
    assert_eq!(set_union, S::from_values([1, 2, 3, 4, 5]));
}

// The bounds of a value outside the range of the set: below the range the
// bounds are `begin()`, above it they are `end()`.
#[test]
fn lower_upper_bound_outside_the_range() {
    type S = DenseSet<i32, IntegralBounds<i32, 1, 4>>;
    let mut s = S::default();
    s.insert(2);
    s.insert(4);
    assert_eq!(s.lower_bound(-7), s.begin());
    assert_eq!(s.upper_bound(-7), s.begin());
    assert_eq!(s.lower_bound(9), s.end());
    assert_eq!(s.upper_bound(9), s.end());
    assert_eq!(s.upper_bound(4), s.end());
}
