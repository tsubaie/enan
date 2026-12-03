import { router } from '@inertiajs/react';
import { useState } from 'react';

import type { Language } from '@/components/LanguageToggle';

/** Saves the reader's language and reloads the page in it. */
export function useLanguageChoice() {
    const [pending, setPending] = useState(false);

    const choose = (language: Language) => {
        router.put(
            '/locale',
            { locale: language },
            { preserveScroll: true, onStart: () => setPending(true), onFinish: () => setPending(false) },
        );
    };

    return { pending, choose };
}
