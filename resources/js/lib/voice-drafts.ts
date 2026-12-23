export type VoiceCaptureMode = 'auto' | 'task' | 'note' | 'meeting' | 'transcript';

export type VoiceCaptureTarget = {
    type: 'note' | 'committee';
    id: string;
    label: string;
};

export type VoiceDraft = {
    id: string;
    userKey: string;
    blob: Blob;
    mimeType: string;
    filename: string;
    durationSeconds: number;
    capturedAt: string;
    capturedAtUncertain: boolean;
    mode: VoiceCaptureMode;
    diarize: boolean;
    target?: VoiceCaptureTarget;
    uploadId?: string;
    createdAt: number;
    updatedAt: number;
};

const DB_NAME = 'enan-voice-drafts';
const STORE_NAME = 'drafts';
const DB_VERSION = 1;

/** VOICE-B01: unuploaded local drafts expire after 24 hours of inactivity. */
export const VOICE_DRAFT_TTL_MS = 24 * 60 * 60 * 1000;

/** Chunk size for resumable upload: 512 KiB keeps mobile retries quick and well under body caps. */
export const VOICE_UPLOAD_CHUNK_BYTES = 512 * 1024;

// In-memory fallback when IndexedDB is unavailable (e.g., restricted private browsing or test env).
const memoryStore = new Map<string, VoiceDraft>();

function hasIndexedDb(): boolean {
    return typeof indexedDB !== 'undefined';
}

function openDraftDb(): Promise<IDBDatabase> {
    return new Promise((resolve, reject) => {
        const request = indexedDB.open(DB_NAME, DB_VERSION);
        request.onupgradeneeded = () => {
            const db = request.result;
            if (!db.objectStoreNames.contains(STORE_NAME)) {
                const store = db.createObjectStore(STORE_NAME, { keyPath: 'id' });
                store.createIndex('userKey', 'userKey', { unique: false });
            }
        };
        request.onsuccess = () => resolve(request.result);
        request.onerror = () => reject(request.error ?? new Error('Could not open voice drafts database.'));
    });
}

async function withStore<T>(mode: IDBTransactionMode, run: (store: IDBObjectStore) => IDBRequest<T>): Promise<T> {
    const db = await openDraftDb();
    try {
        return await new Promise<T>((resolve, reject) => {
            const tx = db.transaction(STORE_NAME, mode);
            const store = tx.objectStore(STORE_NAME);
            const req = run(store);
            req.onsuccess = () => resolve(req.result);
            req.onerror = () => reject(req.error ?? new Error('Voice draft storage error.'));
        });
    } finally {
        db.close();
    }
}

function isExpired(draft: VoiceDraft, now: number): boolean {
    return now - draft.updatedAt >= VOICE_DRAFT_TTL_MS;
}

/** VOICE-B01: clean up any local drafts older than 24 hours across accounts. */
export async function pruneExpiredVoiceDrafts(now = Date.now()): Promise<number> {
    let removed = 0;

    for (const [id, draft] of memoryStore.entries()) {
        if (isExpired(draft, now)) {
            memoryStore.delete(id);
            removed += 1;
        }
    }

    if (!hasIndexedDb()) {
        return removed;
    }

    try {
        const all = await withStore<VoiceDraft[]>('readonly', (store) => store.getAll());
        const expiredIds = all.filter((draft) => isExpired(draft, now)).map((draft) => draft.id);
        for (const id of expiredIds) {
            await withStore('readwrite', (store) => store.delete(id));
            removed += 1;
        }
    } catch {
        // Fallback already cleaned memoryStore.
    }

    return removed;
}

/** VOICE-B01: return only non-expired drafts belonging to `userKey` (strict account isolation). */
export async function listVoiceDrafts(userKey: string, now = Date.now()): Promise<VoiceDraft[]> {
    await pruneExpiredVoiceDrafts(now);

    const byId = new Map<string, VoiceDraft>();
    for (const draft of memoryStore.values()) {
        if (draft.userKey === userKey && !isExpired(draft, now)) {
            byId.set(draft.id, draft);
        }
    }

    if (hasIndexedDb()) {
        try {
            const all = await withStore<VoiceDraft[]>('readonly', (store) => store.getAll());
            for (const draft of all) {
                if (draft.userKey === userKey && !isExpired(draft, now)) {
                    byId.set(draft.id, draft);
                }
            }
        } catch {
            // Fall back to in-memory drafts.
        }
    }

    return Array.from(byId.values()).sort((a, b) => b.updatedAt - a.updatedAt);
}

export async function saveVoiceDraft(draft: VoiceDraft): Promise<void> {
    const next: VoiceDraft = { ...draft, updatedAt: draft.updatedAt || Date.now() };
    memoryStore.set(next.id, next);

    if (!hasIndexedDb()) {
        return;
    }

    try {
        await withStore('readwrite', (store) => store.put(next));
    } catch {
        // Keep in-memory copy if IndexedDB rejects (e.g. quota or private browsing).
    }
}

export async function deleteVoiceDraft(id: string): Promise<void> {
    memoryStore.delete(id);

    if (!hasIndexedDb()) {
        return;
    }

    try {
        await withStore('readwrite', (store) => store.delete(id));
    } catch {
        // Ignore deletion errors when IndexedDB is unavailable.
    }
}

/** Clears only in-memory fallback drafts (intended for isolated unit tests). */
export function resetVoiceDraftMemoryStore(): void {
    memoryStore.clear();
}

export function downloadVoiceDraft(draft: VoiceDraft): void {
    const url = URL.createObjectURL(draft.blob);
    const link = document.createElement('a');
    link.href = url;
    link.download = draft.filename || 'voice-capture.webm';
    document.body.appendChild(link);
    link.click();
    link.remove();
    window.setTimeout(() => URL.revokeObjectURL(url), 1000);
}

export function sliceBlobIntoChunks(blob: Blob, chunkSize = VOICE_UPLOAD_CHUNK_BYTES): Blob[] {
    if (blob.size === 0) {
        return [];
    }
    const chunks: Blob[] = [];
    for (let offset = 0; offset < blob.size; offset += chunkSize) {
        chunks.push(blob.slice(offset, Math.min(offset + chunkSize, blob.size)));
    }
    return chunks;
}

export async function sha256Hex(blob: Blob): Promise<string> {
    const buffer = await blob.arrayBuffer();
    const digest = await crypto.subtle.digest('SHA-256', buffer);
    return Array.from(new Uint8Array(digest))
        .map((byte) => byte.toString(16).padStart(2, '0'))
        .join('');
}

export function createDraftId(): string {
    if (typeof crypto !== 'undefined' && typeof crypto.randomUUID === 'function') {
        return crypto.randomUUID();
    }
    return `voice-${Date.now()}-${Math.random().toString(16).slice(2, 10)}`;
}
