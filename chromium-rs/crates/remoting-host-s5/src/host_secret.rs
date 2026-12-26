// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/host/host_secret.{h,cc}`.

use chromium_base::token::Random;

/// The number of digits of a host secret. Five digits give 100K secrets, which
/// is enough for short-term passwords, since guesses are rate limited and
/// access codes expire after a few attempts.
const HOST_SECRET_LENGTH: usize = 5;

/// The characters of a host secret.
const HOST_SECRET_ALPHABET: &[u8] = b"0123456789";

/// `CryptoRandomInt`: a random number in `[0, max)`. The random source is the
/// one that the caller passes in; `max` must be positive.
fn crypto_random_int(random: &dyn Random, max: u32) -> u32 {
    // The C++ takes a random 32-bit value modulo `max`.
    let random_int32 = random.next_u64() as u32;
    random_int32 % max
}

/// `GenerateSupportHostSecret()`: a random secret of digits. `random` is the
/// source of random numbers.
pub fn generate_support_host_secret(random: &dyn Random) -> String {
    let alphabet_size = HOST_SECRET_ALPHABET.len() as u32;
    (0..HOST_SECRET_LENGTH)
        .map(|_| {
            let index = crypto_random_int(random, alphabet_size) as usize;
            // The index is always in range, since it is below the size.
            HOST_SECRET_ALPHABET.get(index).copied().unwrap_or(b'0') as char
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Returns the values in turn, and then repeats the last one.
    struct FixedRandom(std::cell::Cell<usize>, Vec<u64>);

    impl Random for FixedRandom {
        fn next_u64(&self) -> u64 {
            let index = self.0.get();
            self.0.set(index + 1);
            self.1.get(index).or(self.1.last()).copied().unwrap_or(0)
        }
    }

    #[test]
    fn secret_has_five_digits() {
        let secret = generate_support_host_secret(&FixedRandom(0.into(), vec![7]));
        assert_eq!(secret.len(), HOST_SECRET_LENGTH);
        assert!(secret.chars().all(|c| c.is_ascii_digit()));
        assert_eq!(secret, "77777");
    }

    #[test]
    fn digits_are_taken_modulo_ten() {
        let secret = generate_support_host_secret(&FixedRandom(0.into(), vec![0, 13, 25, 9, 10]));
        assert_eq!(secret, "03590");
    }
}
