import { router } from '@inertiajs/react';
import { useState } from 'react';

type Method = 'post' | 'put' | 'patch' | 'delete';
type Write = { url: string; method: Method; data?: Record<string, unknown>; done?: () => void; fail?: () => void };

/**
 * One write from an Administration page that is not a form: a switch, a choice, a button. It keeps
 * the page where it is, and says while it is in flight and why the server refused.
 */
export function useWrite() {
    const [pending, setPending] = useState(false);
    const [errors, setErrors] = useState<Record<string, string>>({});

    function send({ url, method, data, done, fail }: Write) {
        router.visit(url, {
            method,
            data: (data ?? {}) as Record<string, never>,
            preserveScroll: true,
            preserveState: true,
            onStart: () => {
                setPending(true);
                setErrors({});
            },
            onFinish: () => setPending(false),
            onError: (next) => {
                setErrors(next);
                fail?.();
            },
            onHttpException: () => fail?.(),
            onNetworkError: () => fail?.(),
            onSuccess: () => done?.(),
        });
    }

    return { send, pending, errors };
}
