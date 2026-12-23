import { afterEach, describe, expect, it } from 'vite-plus/test';

import {
    VOICE_DRAFT_TTL_MS,
    deleteVoiceDraft,
    listVoiceDrafts,
    pruneExpiredVoiceDrafts,
    resetVoiceDraftMemoryStore,
    saveVoiceDraft,
    sha256Hex,
    sliceBlobIntoChunks,
    type VoiceDraft,
} from './voice-drafts';

function makeDraft(overrides: Partial<VoiceDraft> = {}): VoiceDraft {
    const now = overrides.updatedAt ?? Date.now();
    return {
        id: overrides.id ?? 'draft-1',
        userKey: overrides.userKey ?? 'user-a',
        blob: overrides.blob ?? new Blob(['RIFFdataWAVE'], { type: 'audio/wav' }),
        mimeType: overrides.mimeType ?? 'audio/wav',
        filename: overrides.filename ?? 'note.wav',
        durationSeconds: overrides.durationSeconds ?? 15,
        capturedAt: overrides.capturedAt ?? new Date(now).toISOString(),
        capturedAtUncertain: overrides.capturedAtUncertain ?? false,
        mode: overrides.mode ?? 'auto',
        diarize: overrides.diarize ?? false,
        createdAt: overrides.createdAt ?? now,
        updatedAt: now,
    };
}

afterEach(() => {
    resetVoiceDraftMemoryStore();
});

describe('voice-drafts (VOICE-B01)', () => {
    it('isolates drafts strictly per account across account switches', async () => {
        const now = 1_700_000_000_000;
        await saveVoiceDraft(makeDraft({ id: 'a-1', userKey: 'user-a', updatedAt: now }));
        await saveVoiceDraft(makeDraft({ id: 'b-1', userKey: 'user-b', updatedAt: now + 1000 }));

        const aDrafts = await listVoiceDrafts('user-a', now + 2000);
        const bDrafts = await listVoiceDrafts('user-b', now + 2000);

        expect(aDrafts.map((d) => d.id)).toEqual(['a-1']);
        expect(bDrafts.map((d) => d.id)).toEqual(['b-1']);
    });

    it('prunes unuploaded drafts older than 24 hours on next browser use', async () => {
        const start = 1_700_000_000_000;
        await saveVoiceDraft(makeDraft({ id: 'stale', userKey: 'user-a', updatedAt: start }));
        await saveVoiceDraft(
            makeDraft({ id: 'fresh', userKey: 'user-a', updatedAt: start + VOICE_DRAFT_TTL_MS - 60_000 }),
        );

        const removed = await pruneExpiredVoiceDrafts(start + VOICE_DRAFT_TTL_MS + 1000);
        expect(removed).toBe(1);

        const remaining = await listVoiceDrafts('user-a', start + VOICE_DRAFT_TTL_MS + 1000);
        expect(remaining.map((d) => d.id)).toEqual(['fresh']);
    });

    it('clears a draft after verified deletion and slices blobs into ordered chunks with SHA-256', async () => {
        const now = 1_700_000_000_000;
        const payload = new Uint8Array([1, 2, 3, 4, 5, 6, 7]);
        const blob = new Blob([payload], { type: 'audio/wav' });
        await saveVoiceDraft(makeDraft({ id: 'done', userKey: 'user-a', blob, updatedAt: now }));
        await deleteVoiceDraft('done');

        expect(await listVoiceDrafts('user-a', now + 100)).toEqual([]);

        const chunks = sliceBlobIntoChunks(blob, 3);
        expect(chunks.map((c) => c.size)).toEqual([3, 3, 1]);

        const digest = await sha256Hex(blob);
        expect(digest).toMatch(/^[0-9a-f]{64}$/u);
    });
});
