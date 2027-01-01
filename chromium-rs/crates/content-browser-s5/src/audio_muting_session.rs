// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `content/browser/media/audio_muting_session`: a session that mutes the audio
//! streams of one group, through a `LocalMuter` that the audio service gives.

use chromium_base::task::TaskQueue;
use chromium_base::token::UnguessableToken;
use chromium_mojom::bindings::{self, Remote};
use chromium_mojom::media::mojo::mojom::audio_stream_factory::{AudioStreamFactory, LocalMuter};

/// `content::AudioMutingSession`. The muter is a pipe of its own: the C++
/// associated endpoint of the factory's pipe is not modelled. The pipe is served
/// on `queue`, which the caller gives, since there is no global task runner.
pub struct AudioMutingSession {
    queue: TaskQueue,
    group_id: UnguessableToken,
    muter: Option<Remote<dyn LocalMuter>>,
}

impl AudioMutingSession {
    /// `AudioMutingSession(const base::UnguessableToken& group_id)`.
    pub fn new(group_id: UnguessableToken, queue: &TaskQueue) -> Self {
        Self {
            queue: queue.clone(),
            group_id,
            muter: None,
        }
    }

    /// `AudioMutingSession::Connect(media::mojom::AudioStreamFactory* factory)`:
    /// replaces the muter with one from `factory`, for this group.
    ///
    /// # Panics
    ///
    /// Panics when `factory` is `None`, as the C++ `CHECK` does.
    pub fn connect(&mut self, factory: Option<&dyn AudioStreamFactory>) {
        if self.muter.is_some() {
            // Dropping the remote closes the old pipe.
            self.muter = None;
        }
        let Some(factory) = factory else {
            panic!("AudioMutingSession::connect needs an AudioStreamFactory");
        };
        let (pending_remote, pending_receiver) = bindings::pipe::<dyn LocalMuter>(&self.queue);
        factory.bind_muter(pending_receiver, to_mojom_token(self.group_id));
        self.muter = Some(pending_remote.bind());
    }

    /// Whether the session has a muter that is connected.
    pub fn is_connected(&self) -> bool {
        self.muter
            .as_ref()
            .is_some_and(|muter| muter.is_connected())
    }
}

/// The mojom form of a `base::UnguessableToken`, which is the form on the wire.
fn to_mojom_token(
    token: UnguessableToken,
) -> chromium_mojom::mojo::public::mojom::base::unguessable_token::UnguessableToken {
    let token = token.token();
    chromium_mojom::mojo::public::mojom::base::unguessable_token::UnguessableToken {
        high: token.high,
        low: token.low,
    }
}
