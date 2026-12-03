import { Head, Link, usePage } from '@inertiajs/react';
import type { AbstractIntlMessages } from 'use-intl';

import { useDocumentLanguage } from '@/lib/useDocumentLanguage';
import type { SharedProps } from '@/types/shared';

type Props = {
    error: {
        status: number;
        message: string;
    };
};

const keys: Record<number, string> = {
    403: 'forbidden',
    404: 'not_found',
    419: 'expired',
    429: 'rate_limited',
    500: 'internal',
    503: 'internal',
};

// Shared props can be missing here, because any that fail to resolve are left off the error page,
// so each falls back to English and the server's own message.
export default function Error({ error }: Props) {
    const { locale = 'en', dir = 'ltr', messages = {} } = usePage<Partial<SharedProps>>().props;
    useDocumentLanguage(locale, dir);

    const key = keys[error.status];
    const description = (key && text(messages, 'errors', key)) || error.message;
    const home = text(messages, 'common', 'home') ?? 'Home';

    return (
        <>
            <Head title={`${error.status}`} />
            <div className="flex min-h-dvh items-center justify-center bg-bg px-6 text-text">
                <main className="grid justify-items-center gap-5 text-center">
                    <div className="flex items-center gap-4 text-text-muted">
                        <span className="border-e border-border pe-4 text-lg font-medium text-text">
                            {error.status}
                        </span>
                        <p className="text-sm">{description}</p>
                    </div>
                    <Link
                        href="/"
                        className="rounded-sm text-sm text-text-muted underline outline-none focus-visible:ring-3 focus-visible:ring-ring/50"
                    >
                        {home}
                    </Link>
                </main>
            </div>
        </>
    );
}

function text(messages: AbstractIntlMessages, section: string, key: string): string | undefined {
    const value = messages[section];
    if (typeof value !== 'object') return undefined;
    const message = value[key];
    return typeof message === 'string' ? message : undefined;
}
