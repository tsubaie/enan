import { router } from '@inertiajs/react';
import { useEffect, useRef } from 'react';

/** Intercepts Inertia CSRF token mismatches (`X-CSRF-Error: token-mismatch`) without discarding form state. */
export function useTokenExpired(onExpired: () => void) {
    const callback = useRef(onExpired);

    useEffect(() => {
        callback.current = onExpired;
    }, [onExpired]);

    useEffect(
        () =>
            router.on('httpException', (event) => {
                if (event.detail.response.headers['x-csrf-error'] === 'token-mismatch') {
                    event.preventDefault();
                    callback.current();
                }
            }),
        [],
    );
}
