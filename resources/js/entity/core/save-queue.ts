import type { SaveState } from './types';

/** Why a save did not land: someone else changed the record, a field was refused, or it failed. */
export class SaveError extends Error {
    constructor(
        readonly kind: 'conflict' | 'invalid' | 'failed',
        /** The server's error code per field, for `invalid`. */
        readonly fields: Partial<Record<string, string>> = {},
        /** What the server sent beside a refusal, such as the records that stopped it. */
        readonly detail: Record<string, unknown> = {},
    ) {
        super(kind);
    }
}

type Revised = { id: string; revision: number };
type Writer<T, P> = (id: string, revision: number, input: P) => Promise<T>;
type Notify = (state: SaveState, error: SaveError | null) => void;

// Ported from Enan's save queue (EP-B10): one request in flight per record, newer edits merge into
// the next one, and each request carries the latest revision the queue knows. The original sent an
// idempotency key as well; the revision check makes a replayed save miss, so it is not needed.
class SaveQueue<T extends Revised, P extends object> {
    private pending: P | null = null;
    private failed: P | null = null;
    private current: T | undefined;
    private running: Promise<void> | null = null;
    private conflict = false;
    private invalid = false;

    constructor(
        private write: Writer<T, P>,
        private notify: Notify,
    ) {}

    private drain = async (): Promise<void> => {
        if (this.running) {
            return this.running;
        }

        if (!this.current || !this.pending) {
            return;
        }

        const { current, pending: payload } = this;

        this.pending = null;
        this.notify('saving', null);
        this.running = this.write(current.id, current.revision, payload)
            .then(
                (next) => {
                    this.current = next;
                    this.failed = null;
                    this.conflict = false;
                    this.invalid = false;
                    this.notify('saved', null);
                },
                (error: unknown) => {
                    const failure = error instanceof SaveError ? error : new SaveError('failed');

                    this.failed = payload;
                    this.conflict = failure.kind === 'conflict';
                    this.invalid = failure.kind === 'invalid';
                    this.notify(this.conflict ? 'conflict' : 'error', failure);
                },
            )
            .finally(() => {
                this.running = null;
            });

        await this.running;

        if (!this.failed && this.pending) {
            await this.drain();
        }
    };

    save = (entity: T | undefined, input: P) => {
        const idle = !this.running && !this.failed;

        if (idle && (!this.current || (entity && entity.revision > this.current.revision))) {
            this.current = entity;
        }

        // After a 422 validation error, a new edit may fix the refused field, so merge and re-send.
        if (this.failed && this.invalid) {
            this.pending = { ...this.failed, ...this.pending, ...input } as P;
            this.failed = null;
            this.invalid = false;
            void this.drain();

            return;
        }

        this.pending = { ...this.pending, ...input } as P;

        if (!this.failed) {
            void this.drain();
        }
    };

    /**
     * Sends what failed again. After a conflict it first takes the record as it now stands; edits
     * to a record that has become read-only are dropped, since no retry could save them.
     */
    retry = async (reload?: () => Promise<T | undefined>, readOnly?: (latest: T) => boolean) => {
        if (this.conflict && reload) {
            try {
                const latest = await reload();

                if (!latest) {
                    return;
                }

                if (readOnly?.(latest)) {
                    this.discard();

                    return;
                }

                this.current = latest;
            } catch {
                this.notify('conflict', new SaveError('conflict'));

                return;
            }
        }

        this.pending = this.failed ? ({ ...this.failed, ...this.pending } as P) : this.pending;
        this.failed = null;
        this.invalid = false;

        await this.drain();
    };

    discard = () => {
        this.failed = null;
        this.pending = null;
        this.conflict = false;
        this.invalid = false;
        this.notify('idle', null);
    };

    latest = () => this.current;

    /** Something is in flight, waiting or failed. */
    busy = () => Boolean(this.running || this.pending || this.failed);

    /** Waits for the request in flight. True when nothing is left unsaved. */
    settle = async () => {
        while (this.running) {
            await this.running;
        }

        return !this.failed && !this.pending;
    };
}

export type { SaveQueue };

export function createSaveQueue<T extends Revised, P extends object>(write: Writer<T, P>, notify: Notify) {
    return new SaveQueue(write, notify);
}
