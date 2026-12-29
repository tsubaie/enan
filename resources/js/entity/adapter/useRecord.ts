import { router } from '@inertiajs/react';
import { useEffect, useRef, useState } from 'react';

import { useNotice, useUndoToast } from '@/components/Toast';

import { SaveError, createSaveQueue } from '../core/save-queue';
import type { Revised, SaveState } from '../core/types';
import { markListStale, reloadList } from './stale-list';
import { write } from './write';

type Options<D> = {
    /** The page prop that holds the list, whose row is kept in step with the record. */
    listProp: string;
    /** Where the record is saved and deleted; its restore is at `/restoration` under it. */
    url: string;
    close: () => void;
    /** A record the module shows as read, not edited, such as a completed task. */
    readOnly?: ((record: D) => boolean) | undefined;
    toast: { message: string; undo: string; failed: string; dropped: string };
};

/** A step away from the record: it runs once nothing is left unsaved (EP-B11). */
export type Leave = (action: () => void) => void;

// Everything the open record does to the server: queued saves, delete with Undo, and restore.
// Each write carries the newest revision the queue knows (ADR 0095).
export function useRecord<D extends Revised, P extends object>(record: D, options: Options<D>) {
    const { listProp, url, close } = options;
    const undoToast = useUndoToast();
    const notice = useNotice();
    const [state, setState] = useState<SaveState>('idle');
    const [error, setError] = useState<SaveError | null>(null);
    const [acting, setActing] = useState(false);
    const [failed, setFailed] = useState(false);
    const [blocked, setBlocked] = useState<(() => void) | null>(null);
    const discarding = useRef(false);

    const [queue] = useState(() =>
        createSaveQueue<D, P>(
            async (id, revision, input) => {
                const props = await write('patch', url, { revision, ...input }, ['detail', 'counts']);
                const next = props.detail as D | null;

                if (!next || next.id !== id) {
                    throw new SaveError('failed');
                }

                // The row behind the panel shows the same record, so it takes the same values.
                router.replaceProp(`${listProp}.data`, (rows: unknown) =>
                    Array.isArray(rows)
                        ? (rows as D[]).map((row) => (row.id === id ? { ...row, ...next } : row))
                        : rows,
                );
                markListStale();

                return next;
            },
            (next, failure) => {
                setState(next);
                setError(failure);
            },
        ),
    );

    // EP-B10: "Saved" is said for two seconds.
    useEffect(() => {
        if (state !== 'saved') {
            return;
        }

        const timer = setTimeout(() => setState('idle'), 2000);

        return () => clearTimeout(timer);
    }, [state]);

    const revision = () => Math.max(queue.latest()?.revision ?? 0, record.revision);

    const leave: Leave = (action) => {
        // EP-B11: a field that cannot be saved as it stands holds the reader on it.
        const invalid = document.querySelector<HTMLElement>('aside.entity-detail [aria-invalid="true"]');

        if (invalid) {
            invalid.focus();

            return;
        }

        void queue.settle().then((clean) => (clean ? action() : setBlocked(() => action)));
    };

    // EP-B11: a link to anywhere else waits for the save in the same way.
    useEffect(() => {
        let passing = false;

        return router.on('before', (event) => {
            const { visit } = event.detail;

            if (passing || visit.async || visit.method !== 'get' || !queue.busy()) {
                return;
            }

            event.preventDefault();
            leave(() => {
                passing = true;
                router.visit(visit.url, {
                    onFinish: () => {
                        passing = false;
                    },
                });
            });
        });
        // The guard reads the queue, which lives as long as the record does.
        // oxlint-disable-next-line react-hooks/exhaustive-deps
    }, [queue]);

    useEffect(() => {
        const beforeUnload = (event: BeforeUnloadEvent) => {
            if (!queue.busy()) {
                return;
            }

            event.preventDefault();
        };

        window.addEventListener('beforeunload', beforeUnload);

        return () => window.removeEventListener('beforeunload', beforeUnload);
    }, [queue]);

    async function act(run: () => Promise<void>) {
        setActing(true);
        setFailed(false);

        try {
            await run();
        } catch {
            // EP-B36c: the panel stays open, with the error above the record.
            setFailed(true);
        } finally {
            setActing(false);
        }
    }

    const restoreWith = (op: string, from: number) =>
        write('post', `${url}/restoration`, { revision: from, op }, ['detail', 'counts']).then(() =>
            reloadList(listProp),
        );

    const retryQueue = () =>
        queue.retry(
            () =>
                new Promise<D | undefined>((resolve, reject) =>
                    router.reload({
                        only: ['detail'],
                        onSuccess: (page) => resolve((page.props.detail as D | null) ?? undefined),
                        onError: () => reject(new SaveError('failed')),
                        onCancel: () => reject(new SaveError('failed')),
                        onHttpException: () => reject(new SaveError('failed')),
                        onNetworkError: () => reject(new SaveError('failed')),
                    }),
                ),
            // The conflict said the draft was kept, so dropping it is said too.
            (latest) => {
                const locked = options.readOnly?.(latest) ?? false;

                if (locked) {
                    notice(options.toast.dropped);
                }

                return locked;
            },
        );

    return {
        state,
        error,
        acting,
        /** A delete or restore did not go through. */
        failed,
        blocked,
        leave,
        save: (patch: P) => {
            if (!discarding.current) {
                queue.save(record, patch);
            }
        },
        /** After a conflict this takes the record as it now stands and sends the edits again. */
        retry: () => void retryQueue(),
        resolveBlocked: (how: 'retry' | 'discard' | 'cancel') => {
            const action = blocked;

            setBlocked(null);

            if (how === 'discard') {
                discarding.current = true;
                queue.discard();
                action?.();
                window.setTimeout(() => {
                    discarding.current = false;
                }, 0);
            } else if (how === 'retry') {
                void retryQueue()
                    .then(() => queue.settle())
                    .then((clean) => clean && action?.());
            }
        },
        remove: () =>
            act(async () => {
                if (!(await queue.settle())) {
                    throw new SaveError('failed');
                }

                const from = revision();
                const op = crypto.randomUUID();

                await write('delete', url, { revision: from, op }, ['detail', 'counts']);
                markListStale();
                close();
                undoToast({
                    message: options.toast.message,
                    labels: { undo: options.toast.undo, failed: options.toast.failed },
                    // EP-B36b: the delete moved the revision on by one, and Undo names that one.
                    undo: () => restoreWith(op, from + 1),
                });
            }),
        restore: () =>
            act(async () => {
                if (!record.deleted_op_id) {
                    throw new SaveError('failed');
                }

                await restoreWith(record.deleted_op_id, record.revision);
            }),
        revision,
    };
}
