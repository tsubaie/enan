import { router } from '@inertiajs/react';

import { SaveError } from '../core/save-queue';
import { markListStale, reloadList } from './stale-list';
import { write } from './write';

export { SaveError };

// A module's own action on a record, such as completing a task: one write, after which the open
// record, the counts and the rows are asked for again. It rejects with a `SaveError` carrying the
// server's field errors, so the module can word a refusal.
export function useAction(listProp: string) {
    return async (method: 'post' | 'delete' | 'patch' | 'put', url: string, data: Record<string, unknown> = {}) => {
        await write(method, url, data, ['detail', 'counts']);
        reloadList(listProp);

        // Closing a record goes back to a page remembered from before this write, so its rows are
        // asked for once more when that happens.
        if (new URLSearchParams(window.location.search).has('panel')) {
            markListStale();
        }
    };
}

// A module's own action that makes a record and goes to it, such as grouping tasks under a new
// parent: an ordinary visit that follows the server's redirect. It rejects as `useAction` does.
export function submit(url: string, data: Record<string, unknown>): Promise<void> {
    return new Promise((resolve, reject) => {
        let detail: Record<string, unknown> = {};
        const fail = () => {
            reject(new SaveError('failed'));

            return false;
        };

        router.post(url, data as Record<string, never>, {
            onSuccess: () => resolve(),
            onFlash: (flash) => {
                detail = flash;
            },
            onError: (errors) => reject(new SaveError('invalid', errors, detail)),
            onCancel: fail,
            onHttpException: fail,
            onNetworkError: fail,
        });
    });
}
