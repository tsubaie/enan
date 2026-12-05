import { router } from '@inertiajs/react';

import { SaveError } from '../core/save-queue';

// A write that leaves the reader where they are. The server answers with a redirect back, so the
// page's props are asked for again and the fresh ones are what this resolves to. It runs beside
// other visits (`async`) and never adds a history entry.
export function write(
    method: 'patch' | 'put' | 'delete' | 'post',
    url: string,
    data: Record<string, unknown>,
    only: string[],
): Promise<Record<string, unknown>> {
    return new Promise((resolve, reject) => {
        let detail: Record<string, unknown> = {};
        const fail = () => {
            reject(new SaveError('failed'));

            // Handled here, so Inertia does not put its own error dialog over the record.
            return false;
        };

        // The write landed, but the page it came back to is a newer version of the app, which a visit
        // beside others is not allowed to load. No callback below is told, so without this the save
        // would wait for ever: the page is loaded again, with what was just saved.
        const stopListening = router.on('location', (event) => {
            if (event.detail.versionChange) {
                window.location.reload();
            }
        });

        router.visit(url, {
            method,
            data: data as Record<string, never>,
            // The shell's counts ride along, since any write may move them (TASKS-B17).
            only: [...only, 'nav'],
            async: true,
            replace: true,
            preserveState: true,
            preserveScroll: true,
            showProgress: false,
            // The answer names the address the write was sent from. The reader may have changed it
            // since without a request (EP-B44), and theirs is the one that stands.
            onBeforeUpdate: (page) => {
                if (new URL(page.url, window.location.origin).pathname === window.location.pathname) {
                    page.url = `${window.location.pathname}${window.location.search}`;
                }
            },
            onSuccess: (page) => resolve(page.props),
            // TASKS-B12: a stale revision comes back as an error on `revision`.
            // Flashed data arrives before the errors it explains.
            onFlash: (flash) => {
                detail = flash;
            },
            onError: (errors) => reject(new SaveError(errors.revision ? 'conflict' : 'invalid', errors, detail)),
            onCancel: fail,
            onHttpException: fail,
            onNetworkError: fail,
            onFinish: stopListening,
        });
    });
}
