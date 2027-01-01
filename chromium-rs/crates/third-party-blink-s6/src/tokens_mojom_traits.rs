// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `third_party/blink/common/tokens/tokens_mojom_traits.cc`.
//!
//! The union `Read` functions, and the `ContinuationToken` struct traits. Each
//! union `Read` reads the token of its member. The Mojo traits of
//! `UnguessableToken` reject an empty token, as `base::UnguessableToken::Deserialize`
//! gives nothing for zero, so each union `Read` here gives `None` for an empty
//! token. A union value that arrives is always one of its variants, so there is
//! no tag to reject. The Mojo wire encoding is not part of this port, so the
//! serialization round trips of the C++ tests are the readers here.

use chromium_base::token::UnguessableToken as BaseUnguessableToken;
use chromium_mojom::mojo::public::mojom::base::unguessable_token::UnguessableToken;
use chromium_mojom::mojo::public::mojom::base::uuid::Uuid;
use chromium_mojom::third_party::blink::public::mojom::tokens::tokens::{
    ContinuationToken, ExecutionContextToken, FrameToken, WebGPUExecutionContextToken, WorkerToken,
    WorkletToken,
};

/// `blink::IsValidContinuationToken`: the token is a valid RFC 4122 version 4
/// UUID, in the lowercase form `xxxxxxxx-xxxx-4xxx-yxxx-xxxxxxxxxxxx`, where `y`
/// is one of `8`, `9`, `a` or `b`.
pub fn is_valid_continuation_token(token: &ContinuationToken) -> bool {
    let lowercase = token.value.value.as_bytes();
    uuid_is_valid_lowercase(lowercase)
        && lowercase.get(14) == Some(&b'4')
        && matches!(lowercase.get(19), Some(b'8' | b'9' | b'a' | b'b'))
}

/// `base::Uuid::ParseLowercase(...).is_valid()` for the canonical lowercase
/// form: 36 characters, hyphens at positions 8, 13, 18 and 23, and lowercase hex
/// digits elsewhere.
fn uuid_is_valid_lowercase(text: &[u8]) -> bool {
    text.len() == 36
        && text.iter().enumerate().all(|(index, &byte)| match index {
            8 | 13 | 18 | 23 => byte == b'-',
            _ => byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte),
        })
}

/// `StructTraits<ContinuationTokenDataView, ContinuationToken>::Read`. The
/// value must be a valid UUID, and a valid continuation token, or the read fails.
pub fn continuation_token_read(data: &Uuid) -> Option<ContinuationToken> {
    if !uuid_is_valid_lowercase(data.value.as_bytes()) {
        return None;
    }
    let token = ContinuationToken {
        value: Uuid {
            value: data.value.clone(),
        },
    };
    is_valid_continuation_token(&token).then_some(token)
}

/// The token of a member of a union is read by the traits of
/// `UnguessableToken`, which give nothing for an empty token, so the read fails.
/// `base::UnguessableToken::Deserialize` is the same check.
fn is_valid_token(token: &UnguessableToken) -> bool {
    BaseUnguessableToken::deserialize(token.high, token.low).is_some()
}

/// `UnionTraits<FrameTokenDataView, FrameToken>::Read`. `None` when the token is
/// empty.
pub fn frame_token_read(input: FrameToken) -> Option<FrameToken> {
    let valid = match &input {
        FrameToken::LocalFrameToken(token) => is_valid_token(&token.value),
        FrameToken::RemoteFrameToken(token) => is_valid_token(&token.value),
    };
    valid.then_some(input)
}

/// `UnionTraits<WorkerTokenDataView, WorkerToken>::Read`. `None` when the token is
/// empty.
pub fn worker_token_read(input: WorkerToken) -> Option<WorkerToken> {
    let valid = match &input {
        WorkerToken::DedicatedWorkerToken(token) => is_valid_token(&token.value),
        WorkerToken::ServiceWorkerToken(token) => is_valid_token(&token.value),
        WorkerToken::SharedWorkerToken(token) => is_valid_token(&token.value),
    };
    valid.then_some(input)
}

/// `UnionTraits<WorkletTokenDataView, WorkletToken>::Read`. `None` when the token
/// is empty.
pub fn worklet_token_read(input: WorkletToken) -> Option<WorkletToken> {
    let valid = match &input {
        WorkletToken::AnimationWorkletToken(token) => is_valid_token(&token.value),
        WorkletToken::AudioWorkletToken(token) => is_valid_token(&token.value),
        WorkletToken::LayoutWorkletToken(token) => is_valid_token(&token.value),
        WorkletToken::PaintWorkletToken(token) => is_valid_token(&token.value),
    };
    valid.then_some(input)
}

/// `UnionTraits<ExecutionContextTokenDataView, ExecutionContextToken>::Read`.
/// `None` when the token is empty.
pub fn execution_context_token_read(input: ExecutionContextToken) -> Option<ExecutionContextToken> {
    let valid = match &input {
        ExecutionContextToken::LocalFrameToken(token) => is_valid_token(&token.value),
        ExecutionContextToken::DedicatedWorkerToken(token) => is_valid_token(&token.value),
        ExecutionContextToken::ServiceWorkerToken(token) => is_valid_token(&token.value),
        ExecutionContextToken::SharedWorkerToken(token) => is_valid_token(&token.value),
        ExecutionContextToken::AnimationWorkletToken(token) => is_valid_token(&token.value),
        ExecutionContextToken::AudioWorkletToken(token) => is_valid_token(&token.value),
        ExecutionContextToken::LayoutWorkletToken(token) => is_valid_token(&token.value),
        ExecutionContextToken::PaintWorkletToken(token) => is_valid_token(&token.value),
        ExecutionContextToken::ShadowRealmToken(token) => is_valid_token(&token.value),
    };
    valid.then_some(input)
}

/// `UnionTraits<WebGPUExecutionContextTokenDataView, WebGPUExecutionContextToken>::Read`.
/// `None` when the token is empty.
pub fn web_gpu_execution_context_token_read(
    input: WebGPUExecutionContextToken,
) -> Option<WebGPUExecutionContextToken> {
    let valid = match &input {
        WebGPUExecutionContextToken::DocumentToken(token) => is_valid_token(&token.value),
        WebGPUExecutionContextToken::DedicatedWorkerToken(token) => is_valid_token(&token.value),
        WebGPUExecutionContextToken::SharedWorkerToken(token) => is_valid_token(&token.value),
        WebGPUExecutionContextToken::ServiceWorkerToken(token) => is_valid_token(&token.value),
    };
    valid.then_some(input)
}

#[cfg(test)]
mod continuation_token_tests {
    use super::*;

    /// `ContinuationTokenTest.MojomTraits`. The C++ test makes a random version 4
    /// UUID. This test uses a fixed one of the same form.
    #[test]
    fn mojom_traits() {
        let token = ContinuationToken {
            value: Uuid {
                value: "01234567-89ab-4def-8123-456789abcdef".to_owned(),
            },
        };
        assert!(is_valid_continuation_token(&token));
        assert!(!is_valid_continuation_token(&ContinuationToken::default()));
        assert_eq!(continuation_token_read(&token.value), Some(token));
    }

    /// `ContinuationTokenTest.MojomTraitsRejectNonV4Uuids`: a valid UUID that is
    /// not version 4, and one with the wrong variant, are rejected.
    #[test]
    fn mojom_traits_reject_non_v4_uuids() {
        for text in [
            "01234567-89ab-1def-8123-456789abcdef",
            "01234567-89ab-4def-c123-456789abcdef",
        ] {
            let token = ContinuationToken {
                value: Uuid {
                    value: text.to_owned(),
                },
            };
            assert!(!is_valid_continuation_token(&token), "{text}");
            assert_eq!(continuation_token_read(&token.value), None, "{text}");
        }
    }

    #[test]
    fn a_malformed_uuid_is_rejected() {
        for text in [
            "",
            "01234567-89AB-4def-8123-456789abcdef",
            "01234567-89ab-4def-8123-456789abcdeg",
            "01234567089ab-4def-8123-456789abcdef",
        ] {
            let data = Uuid {
                value: text.to_owned(),
            };
            assert_eq!(continuation_token_read(&data), None, "{text}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_mojom::third_party::blink::public::mojom::tokens::tokens::{
        AnimationWorkletToken, AudioWorkletToken, DedicatedWorkerToken, DocumentToken,
        LayoutWorkletToken, LocalFrameToken, PaintWorkletToken, RemoteFrameToken,
        ServiceWorkerToken, ShadowRealmToken, SharedWorkerToken,
    };

    fn token(high: u64, low: u64) -> UnguessableToken {
        UnguessableToken { high, low }
    }

    #[test]
    fn frame_token_keeps_its_variant() {
        let local = FrameToken::LocalFrameToken(LocalFrameToken { value: token(1, 2) });
        assert_eq!(frame_token_read(local.clone()), Some(local));
        let remote = FrameToken::RemoteFrameToken(RemoteFrameToken { value: token(3, 4) });
        assert_eq!(frame_token_read(remote.clone()), Some(remote));
    }

    #[test]
    fn execution_context_and_gpu_tokens_keep_their_variant() {
        let shadow =
            ExecutionContextToken::ShadowRealmToken(ShadowRealmToken { value: token(5, 6) });
        assert_eq!(execution_context_token_read(shadow.clone()), Some(shadow));
        let document =
            WebGPUExecutionContextToken::DocumentToken(DocumentToken { value: token(7, 8) });
        assert_eq!(
            web_gpu_execution_context_token_read(document.clone()),
            Some(document)
        );
        let worker = WorkerToken::DedicatedWorkerToken(DedicatedWorkerToken {
            value: token(9, 10),
        });
        assert_eq!(worker_token_read(worker.clone()), Some(worker));
    }

    /// `FrameTokenTest.MojomTraits`: each variant comes back unchanged, with the
    /// same token.
    #[test]
    fn frame_token_round_trips_each_variant() {
        let raw = token(11, 12);
        for input in [
            FrameToken::LocalFrameToken(LocalFrameToken { value: raw.clone() }),
            FrameToken::RemoteFrameToken(RemoteFrameToken { value: raw.clone() }),
        ] {
            let output = frame_token_read(input.clone());
            assert_eq!(output.as_ref(), Some(&input));
            let Some(output) = output else {
                panic!("a valid token must be read");
            };
            assert_eq!(frame_token_value(&output), raw);
        }
    }

    /// `WorkerTokenTest.MojomTraits`.
    #[test]
    fn worker_token_round_trips_each_variant() {
        let raw = token(13, 14);
        for input in [
            WorkerToken::DedicatedWorkerToken(DedicatedWorkerToken { value: raw.clone() }),
            WorkerToken::ServiceWorkerToken(ServiceWorkerToken { value: raw.clone() }),
            WorkerToken::SharedWorkerToken(SharedWorkerToken { value: raw.clone() }),
        ] {
            let output = worker_token_read(input.clone());
            assert_eq!(output, Some(input));
        }
    }

    /// `WorkletTokenTest.MojomTraits`.
    #[test]
    fn worklet_token_round_trips_each_variant() {
        let raw = token(15, 16);
        for input in [
            WorkletToken::AnimationWorkletToken(AnimationWorkletToken { value: raw.clone() }),
            WorkletToken::AudioWorkletToken(AudioWorkletToken { value: raw.clone() }),
            WorkletToken::LayoutWorkletToken(LayoutWorkletToken { value: raw.clone() }),
            WorkletToken::PaintWorkletToken(PaintWorkletToken { value: raw.clone() }),
        ] {
            let output = worklet_token_read(input.clone());
            assert_eq!(output, Some(input));
        }
    }

    /// `ExecutionContextTokenTest.MojomTraits`: each alternative of the union,
    /// with the frame token, the workers, the worklets and the shadow realm.
    #[test]
    fn execution_context_token_round_trips_each_variant() {
        let raw = token(17, 18);
        for input in [
            ExecutionContextToken::LocalFrameToken(LocalFrameToken { value: raw.clone() }),
            ExecutionContextToken::DedicatedWorkerToken(DedicatedWorkerToken {
                value: raw.clone(),
            }),
            ExecutionContextToken::ServiceWorkerToken(ServiceWorkerToken { value: raw.clone() }),
            ExecutionContextToken::SharedWorkerToken(SharedWorkerToken { value: raw.clone() }),
            ExecutionContextToken::AnimationWorkletToken(AnimationWorkletToken {
                value: raw.clone(),
            }),
            ExecutionContextToken::AudioWorkletToken(AudioWorkletToken { value: raw.clone() }),
            ExecutionContextToken::LayoutWorkletToken(LayoutWorkletToken { value: raw.clone() }),
            ExecutionContextToken::PaintWorkletToken(PaintWorkletToken { value: raw.clone() }),
            ExecutionContextToken::ShadowRealmToken(ShadowRealmToken { value: raw.clone() }),
        ] {
            let output = execution_context_token_read(input.clone());
            assert_eq!(output, Some(input));
        }
    }

    /// An empty token is rejected by every union, whichever member it is in, as
    /// the traits of `UnguessableToken` reject zero.
    #[test]
    fn empty_tokens_are_rejected() {
        let empty = token(0, 0);
        assert_eq!(
            frame_token_read(FrameToken::LocalFrameToken(LocalFrameToken {
                value: empty.clone()
            })),
            None
        );
        assert_eq!(
            frame_token_read(FrameToken::RemoteFrameToken(RemoteFrameToken {
                value: empty.clone()
            })),
            None
        );
        assert_eq!(
            worker_token_read(WorkerToken::SharedWorkerToken(SharedWorkerToken {
                value: empty.clone()
            })),
            None
        );
        assert_eq!(
            worklet_token_read(WorkletToken::PaintWorkletToken(PaintWorkletToken {
                value: empty.clone()
            })),
            None
        );
        assert_eq!(
            execution_context_token_read(ExecutionContextToken::ShadowRealmToken(
                ShadowRealmToken {
                    value: empty.clone()
                }
            )),
            None
        );
        assert_eq!(
            web_gpu_execution_context_token_read(WebGPUExecutionContextToken::DocumentToken(
                DocumentToken {
                    value: empty.clone()
                }
            )),
            None
        );
        // A token with only one half set is not empty.
        assert!(
            frame_token_read(FrameToken::LocalFrameToken(LocalFrameToken {
                value: token(0, 1)
            }))
            .is_some()
        );
    }

    fn frame_token_value(token: &FrameToken) -> UnguessableToken {
        match token {
            FrameToken::LocalFrameToken(local) => local.value.clone(),
            FrameToken::RemoteFrameToken(remote) => remote.value.clone(),
        }
    }
}
