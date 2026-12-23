use laravel::prelude::*;
use serde::Deserialize;

use crate::actions::voice_uploads::{self, VoiceUploadState};
use crate::models::{User, VoiceUpload};

#[derive(Deserialize)]
pub struct ChunkParams {
    seq: u32,
}

/// VOICE-B02: authenticate, verify `X-Chunk-Sha256`, reject conflicting retries (409), and stage chunk bytes.
pub async fn update(
    user: Authenticated<User>,
    voice_upload: VoiceUpload,
    Params(params): Params<ChunkParams>,
    request: Request,
) -> laravel::Result<Json<VoiceUploadState>> {
    let expected_sha = request.header("x-chunk-sha256").unwrap_or_default().to_owned();
    let payload = request.content().or_abort(400)?;

    let state = voice_uploads::put_chunk(&user, &voice_upload, params.seq, &expected_sha, payload.as_ref()).await?;

    Ok(Json(state))
}
