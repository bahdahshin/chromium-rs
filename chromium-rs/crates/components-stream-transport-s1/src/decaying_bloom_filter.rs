// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/gwp_asan/client/decaying_bloom_filter.h`.
//!
//! A counting Bloom filter that evicts keys after `DECAY_STEPS` calls to
//! [`DecayingBloomFilter::add`], using a ring buffer. All state is atomic, with
//! relaxed ordering, as in the C++ class, so one filter can be shared by
//! threads, and every method takes `&self`.
//!
//! The C++ `base::FastHash` is CityHash64 in a release build, where the
//! per-process seed of debug builds is not mixed in. It is ported here for the
//! 64-bit builds that this port targets ([`fast_hash`]).

use std::sync::atomic::{AtomicU16, AtomicU32, AtomicUsize, Ordering::Relaxed};

/// `DecayingBloomFilter<kNumCounters, kNumHashes, kDecaySteps,
/// UseFakeHashFunctionsForTesting>`.
///
/// With `USE_FAKE_HASH_FUNCTIONS_FOR_TESTING`, the hash of a key is the key
/// itself, so that tests can choose the counters of a key.
///
/// # Panics
///
/// When the filter is made by [`DecayingBloomFilter::new`], if `NUM_COUNTERS`
/// is not a power of two above one, if `DECAY_STEPS` is not a power of two,
/// if `NUM_HASHES` is zero, if the hash slices do not fit in 32 bits, or if a
/// counter can overflow.
pub struct DecayingBloomFilter<
    const NUM_COUNTERS: usize,
    const NUM_HASHES: usize,
    const DECAY_STEPS: usize,
    const USE_FAKE_HASH_FUNCTIONS_FOR_TESTING: bool = false,
> {
    counters: [AtomicU16; NUM_COUNTERS],
    ring: [AtomicU32; DECAY_STEPS],
    ring_pos: AtomicUsize,
}

/// `kHashBits`.
const HASH_BITS: usize = u32::BITS as usize;

/// `kEmptyRingSlot`. Zero marks an unused ring slot, so that all valid hashes
/// have [`VALID_HASH_BIT`] set, and are never zero.
const EMPTY_RING_SLOT: u32 = 0;

/// `kValidHashBit`.
const VALID_HASH_BIT: u32 = 1 << (HASH_BITS - 1);

impl<
        const NUM_COUNTERS: usize,
        const NUM_HASHES: usize,
        const DECAY_STEPS: usize,
        const USE_FAKE_HASH_FUNCTIONS_FOR_TESTING: bool,
    >
    DecayingBloomFilter<NUM_COUNTERS, NUM_HASHES, DECAY_STEPS, USE_FAKE_HASH_FUNCTIONS_FOR_TESTING>
{
    /// `kCounterIndexMask`.
    pub const COUNTER_INDEX_MASK: usize = NUM_COUNTERS.wrapping_sub(1);

    /// `kShiftWidth`: the number of bits of one hash slice.
    pub const SHIFT_WIDTH: usize =
        (usize::BITS - Self::COUNTER_INDEX_MASK.leading_zeros()) as usize;

    /// `kRingIndexMask`.
    const RING_INDEX_MASK: usize = DECAY_STEPS.wrapping_sub(1);

    /// The conditions of the C++ `static_assert`s.
    const CONDITIONS_HOLD: () = {
        assert!(
            NUM_COUNTERS > 1 && NUM_COUNTERS.is_power_of_two(),
            "NUM_COUNTERS must be a power of two greater than 1"
        );
        assert!(
            DECAY_STEPS.is_power_of_two(),
            "DECAY_STEPS must be a power of two"
        );
        assert!(NUM_HASHES != 0, "NUM_HASHES must be non-zero");
        assert!(
            NUM_HASHES * Self::SHIFT_WIDTH < HASH_BITS,
            "the hash slices must fit in a uint32_t with room for kValidHashBit"
        );
        assert!(
            u16::MAX as usize >= NUM_HASHES * (DECAY_STEPS + 1),
            "a counter must not overflow"
        );
    };

    /// `constexpr DecayingBloomFilter()`: an empty filter.
    ///
    /// # Panics
    ///
    /// If the type parameters break one of the conditions of the C++
    /// `static_assert`s. See the type.
    pub const fn new() -> Self {
        let () = Self::CONDITIONS_HOLD;
        Self {
            counters: [const { AtomicU16::new(0) }; NUM_COUNTERS],
            ring: [const { AtomicU32::new(EMPTY_RING_SLOT) }; DECAY_STEPS],
            ring_pos: AtomicUsize::new(0),
        }
    }

    /// `Contains`: true if `key` may have been added within the last
    /// `DECAY_STEPS` calls to [`Self::add`].
    pub fn contains(&self, key: u64) -> bool {
        self.contains_hash(Self::compute_hash(key))
    }

    /// `Add`: adds `key`, and evicts the entry that was added `DECAY_STEPS`
    /// steps ago.
    pub fn add(&self, key: u64) {
        self.add_hash(Self::compute_hash(key));
    }

    /// `AddIfNotContained`: adds `key` only if it is not contained. Returns
    /// whether it was added.
    pub fn add_if_not_contained(&self, key: u64) -> bool {
        let hash = Self::compute_hash(key);
        if self.contains_hash(hash) {
            return false;
        }
        self.add_hash(hash);
        true
    }

    /// `CountNonZeroCountersForTesting`.
    pub fn count_non_zero_counters_for_testing(&self) -> usize {
        self.counters
            .iter()
            .filter(|counter| counter.load(Relaxed) > 0)
            .count()
    }

    /// `GetCounterForTesting`.
    ///
    /// # Panics
    ///
    /// If `index` is not less than `NUM_COUNTERS`.
    pub fn get_counter_for_testing(&self, index: usize) -> u16 {
        assert!(index < NUM_COUNTERS, "counter index out of range");
        self.counters[index].load(Relaxed)
    }

    /// `ResetForTesting`.
    pub fn reset_for_testing(&self) {
        for counter in &self.counters {
            counter.store(0, Relaxed);
        }
        for slot in &self.ring {
            slot.store(EMPTY_RING_SLOT, Relaxed);
        }
        self.ring_pos.store(0, Relaxed);
    }

    /// `ComputeHash`: the hash of `key`, with [`VALID_HASH_BIT`] set.
    fn compute_hash(key: u64) -> u32 {
        let hash = if USE_FAKE_HASH_FUNCTIONS_FOR_TESTING {
            key as u32
        } else {
            fast_hash(&key.to_ne_bytes()) as u32
        };
        hash | VALID_HASH_BIT
    }

    /// `GetSlotIndex`: the counter of the `hash_index`-th slice of `hash`.
    fn get_slot_index(hash: u32, hash_index: usize) -> usize {
        ((hash >> (hash_index * Self::SHIFT_WIDTH)) as usize) & Self::COUNTER_INDEX_MASK
    }

    /// `ContainsHash`.
    fn contains_hash(&self, hash: u32) -> bool {
        (0..NUM_HASHES).all(|i| {
            let index = Self::get_slot_index(hash, i);
            self.counters[index].load(Relaxed) != 0
        })
    }

    /// `AddHash`.
    fn add_hash(&self, hash: u32) {
        self.increment_counters(hash);
        // The position wraps around, and the ring index is taken with a mask,
        // as the C++ does.
        let pos = self.ring_pos.fetch_add(1, Relaxed);
        let evicted_hash = self.ring[pos & Self::RING_INDEX_MASK].swap(hash, Relaxed);
        if evicted_hash != EMPTY_RING_SLOT {
            self.decrement_counters(evicted_hash);
        }
    }

    /// `IncrementCounters`.
    fn increment_counters(&self, hash: u32) {
        for i in 0..NUM_HASHES {
            let index = Self::get_slot_index(hash, i);
            self.counters[index].fetch_add(1, Relaxed);
        }
    }

    /// `DecrementCounters`.
    fn decrement_counters(&self, hash: u32) {
        for i in 0..NUM_HASHES {
            let index = Self::get_slot_index(hash, i);
            self.counters[index].fetch_sub(1, Relaxed);
        }
    }
}

impl<
        const NUM_COUNTERS: usize,
        const NUM_HASHES: usize,
        const DECAY_STEPS: usize,
        const USE_FAKE_HASH_FUNCTIONS_FOR_TESTING: bool,
    > Default
    for DecayingBloomFilter<
        NUM_COUNTERS,
        NUM_HASHES,
        DECAY_STEPS,
        USE_FAKE_HASH_FUNCTIONS_FOR_TESTING,
    >
{
    fn default() -> Self {
        Self::new()
    }
}

/// `base::FastHash` of a 64-bit build: CityHash64 of the bytes.
pub fn fast_hash(data: &[u8]) -> usize {
    city_hash64(data) as usize
}

// The CityHash64 of `base/third_party/cityhash/city.cc`, in the version that
// `base::FastHash` uses. Reads are little-endian, as on the targets of the C++
// code.

const K0: u64 = 0xc3a5_c85c_97cb_3127;
const K1: u64 = 0xb492_b66f_be98_f273;
const K2: u64 = 0x9ae1_6a3b_2f90_404f;
/// `kMul` of `Hash128to64`.
const K_MUL: u64 = 0x9ddf_ea08_eb38_2d69;

/// `Fetch64`: eight bytes at `s`, which must have room for them.
fn fetch64(s: &[u8]) -> u64 {
    u64::from_le_bytes(s[..8].try_into().unwrap_or([0; 8]))
}

/// `Fetch32`: four bytes at `s`, which must have room for them.
fn fetch32(s: &[u8]) -> u32 {
    u32::from_le_bytes(s[..4].try_into().unwrap_or([0; 4]))
}

fn rotate(val: u64, shift: u32) -> u64 {
    if shift == 0 {
        val
    } else {
        val.rotate_right(shift)
    }
}

fn shift_mix(val: u64) -> u64 {
    val ^ (val >> 47)
}

/// `Hash128to64`.
fn hash128_to_64(u: u64, v: u64) -> u64 {
    let mut a = (u ^ v).wrapping_mul(K_MUL);
    a ^= a >> 47;
    let mut b = (v ^ a).wrapping_mul(K_MUL);
    b ^= b >> 47;
    b.wrapping_mul(K_MUL)
}

/// `HashLen16(u, v, mul)`.
fn hash_len16_mul(u: u64, v: u64, mul: u64) -> u64 {
    let mut a = (u ^ v).wrapping_mul(mul);
    a ^= a >> 47;
    let mut b = (v ^ a).wrapping_mul(mul);
    b ^= b >> 47;
    b.wrapping_mul(mul)
}

/// `HashLen0to16`.
fn hash_len0_to_16(s: &[u8]) -> u64 {
    let len = s.len();
    if len >= 8 {
        let mul = K2.wrapping_add((len as u64).wrapping_mul(2));
        let a = fetch64(s).wrapping_add(K2);
        let b = fetch64(&s[len - 8..]);
        let c = rotate(b, 37).wrapping_mul(mul).wrapping_add(a);
        let d = rotate(a, 25).wrapping_add(b).wrapping_mul(mul);
        return hash_len16_mul(c, d, mul);
    }
    if len >= 4 {
        let mul = K2.wrapping_add((len as u64).wrapping_mul(2));
        let a = u64::from(fetch32(s));
        return hash_len16_mul(
            (len as u64).wrapping_add(a << 3),
            u64::from(fetch32(&s[len - 4..])),
            mul,
        );
    }
    if len > 0 {
        let a = u32::from(s[0]);
        let b = u32::from(s[len >> 1]);
        let c = u32::from(s[len - 1]);
        let y = a.wrapping_add(b << 8);
        let z = (len as u32).wrapping_add(c << 2);
        return shift_mix(u64::from(y).wrapping_mul(K2) ^ u64::from(z).wrapping_mul(K0))
            .wrapping_mul(K2);
    }
    K2
}

/// `HashLen17to32`.
fn hash_len17_to_32(s: &[u8]) -> u64 {
    let len = s.len() as u64;
    let mul = K2.wrapping_add(len.wrapping_mul(2));
    let a = fetch64(s).wrapping_mul(K1);
    let b = fetch64(&s[8..]);
    let c = fetch64(&s[s.len() - 8..]).wrapping_mul(mul);
    let d = fetch64(&s[s.len() - 16..]).wrapping_mul(K2);
    hash_len16_mul(
        rotate(a.wrapping_add(b), 43)
            .wrapping_add(rotate(c, 30))
            .wrapping_add(d),
        a.wrapping_add(rotate(b.wrapping_add(K2), 18))
            .wrapping_add(c),
        mul,
    )
}

/// `WeakHashLen32WithSeeds(w, x, y, z, a, b)`.
fn weak_hash_len32_with_seeds_words(w: u64, x: u64, y: u64, z: u64, a: u64, b: u64) -> (u64, u64) {
    let mut a = a.wrapping_add(w);
    let mut b = rotate(b.wrapping_add(a).wrapping_add(z), 21);
    let c = a;
    a = a.wrapping_add(x);
    a = a.wrapping_add(y);
    b = b.wrapping_add(rotate(a, 44));
    (a.wrapping_add(z), b.wrapping_add(c))
}

/// `WeakHashLen32WithSeeds(s, a, b)`: the 32 bytes at `s`.
fn weak_hash_len32_with_seeds(s: &[u8], a: u64, b: u64) -> (u64, u64) {
    weak_hash_len32_with_seeds_words(
        fetch64(s),
        fetch64(&s[8..]),
        fetch64(&s[16..]),
        fetch64(&s[24..]),
        a,
        b,
    )
}

/// `HashLen33to64`.
fn hash_len33_to_64(s: &[u8]) -> u64 {
    let len = s.len();
    let mul = K2.wrapping_add((len as u64).wrapping_mul(2));
    let a = fetch64(s).wrapping_mul(K2);
    let b = fetch64(&s[8..]);
    let c = fetch64(&s[len - 24..]);
    let d = fetch64(&s[len - 32..]);
    let e = fetch64(&s[16..]).wrapping_mul(K2);
    let f = fetch64(&s[24..]).wrapping_mul(9);
    let g = fetch64(&s[len - 8..]);
    let h = fetch64(&s[len - 16..]).wrapping_mul(mul);
    let u =
        rotate(a.wrapping_add(g), 43).wrapping_add(rotate(b, 30).wrapping_add(c).wrapping_mul(9));
    let v = ((a.wrapping_add(g)) ^ d).wrapping_add(f).wrapping_add(1);
    let w = (u.wrapping_add(v).wrapping_mul(mul))
        .swap_bytes()
        .wrapping_add(h);
    let x = rotate(e.wrapping_add(f), 42).wrapping_add(c);
    let y = (v
        .wrapping_add(w)
        .wrapping_mul(mul)
        .swap_bytes()
        .wrapping_add(g))
    .wrapping_mul(mul);
    let z = e.wrapping_add(f).wrapping_add(c);
    let a = (x.wrapping_add(z).wrapping_mul(mul).wrapping_add(y))
        .swap_bytes()
        .wrapping_add(b);
    let b = shift_mix(
        z.wrapping_add(a)
            .wrapping_mul(mul)
            .wrapping_add(d)
            .wrapping_add(h),
    )
    .wrapping_mul(mul);
    b.wrapping_add(x)
}

/// `CityHash64`.
pub fn city_hash64(s: &[u8]) -> u64 {
    let mut len = s.len();
    if len <= 32 {
        if len <= 16 {
            return hash_len0_to_16(s);
        }
        return hash_len17_to_32(s);
    }
    if len <= 64 {
        return hash_len33_to_64(s);
    }

    // For strings over 64 bytes, the last 64 bytes are hashed first.
    let mut x = fetch64(&s[len - 40..]);
    let mut y = fetch64(&s[len - 16..]).wrapping_add(fetch64(&s[len - 56..]));
    let mut z = hash128_to_64(
        fetch64(&s[len - 48..]).wrapping_add(len as u64),
        fetch64(&s[len - 24..]),
    );
    let mut v = weak_hash_len32_with_seeds(&s[len - 64..], len as u64, z);
    let mut w = weak_hash_len32_with_seeds(&s[len - 32..], y.wrapping_add(K1), x);
    x = x.wrapping_mul(K1).wrapping_add(fetch64(s));

    // Decrease len to the nearest multiple of 64, and operate on 64-byte chunks.
    len = (len - 1) & !63usize;
    let mut offset = 0usize;
    loop {
        x = rotate(
            x.wrapping_add(y)
                .wrapping_add(v.0)
                .wrapping_add(fetch64(&s[offset + 8..])),
            37,
        )
        .wrapping_mul(K1);
        y = rotate(
            y.wrapping_add(v.1).wrapping_add(fetch64(&s[offset + 48..])),
            42,
        )
        .wrapping_mul(K1);
        x ^= w.1;
        y = y.wrapping_add(v.0).wrapping_add(fetch64(&s[offset + 40..]));
        z = rotate(z.wrapping_add(w.0), 33).wrapping_mul(K1);
        v = weak_hash_len32_with_seeds(&s[offset..], v.1.wrapping_mul(K1), x.wrapping_add(w.0));
        w = weak_hash_len32_with_seeds(
            &s[offset + 32..],
            z.wrapping_add(w.1),
            y.wrapping_add(fetch64(&s[offset + 16..])),
        );
        std::mem::swap(&mut z, &mut x);
        offset += 64;
        len -= 64;
        if len == 0 {
            break;
        }
    }
    hash128_to_64(
        hash128_to_64(v.0, w.0)
            .wrapping_add(shift_mix(y).wrapping_mul(K1))
            .wrapping_add(z),
        hash128_to_64(v.1, w.1).wrapping_add(x),
    )
}
