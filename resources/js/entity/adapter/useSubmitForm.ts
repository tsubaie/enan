import { useForm } from '@inertiajs/react';
import { useState } from 'react';

import type { FormApi } from '../core/types';

type Fields = Record<string, unknown>;

type Options = {
    /** Replaces the current history entry, for a form that is itself an entry (EP-B02). */
    replace?: boolean;
    onSuccess?: () => void;
};

// Every form that is filled in and then sent, such as a create form or an action's dialog, posts
// through here: Inertia's form helper keeps the pending state and the server's field errors, and
// the visit follows the server's redirect. A record edited in place saves through the save queue
// instead (EP-B10), because it sends one field at a time against a revision.
export function useSubmitForm<F extends Fields>(url: string, options: Options = {}): FormApi<F> {
    const form = useForm<Record<string, never>>({});
    const [detail, setDetail] = useState<Fields>({});

    return {
        pending: form.processing,
        errors: form.errors,
        detail,
        submit: (fields) => {
            // The module collects the fields, so they are handed over whole at the moment of sending.
            form.transform(() => fields as Record<string, never>);
            form.post(url, {
                replace: options.replace,
                preserveScroll: true,
                onStart: () => setDetail({}),
                // Flashed data arrives before the errors it explains.
                onFlash: setDetail,
                onSuccess: options.onSuccess,
            });
        },
    };
}
