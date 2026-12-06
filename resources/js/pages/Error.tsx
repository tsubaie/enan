import { Head, Link, usePage } from '@inertiajs/react';
import { Clock, FileSearch, Hourglass, Lock, ServerCrash, type LucideIcon } from 'lucide-react';
import type { AbstractIntlMessages } from 'use-intl';

import { Button, buttonClass } from '@/components/Button';
import { EmptyState } from '@/components/EmptyState';
import { useDocumentLanguage } from '@/lib/useDocumentLanguage';
import type { SharedProps } from '@/types/shared';

type Props = {
    error: {
        status: number;
        message: string;
    };
};

/** What each status says and offers. `again` is true where asking again can succeed. */
const kinds: Record<number, { key: string; icon: LucideIcon; again?: boolean }> = {
    403: { key: 'forbidden', icon: Lock },
    404: { key: 'not_found', icon: FileSearch },
    419: { key: 'expired', icon: Clock, again: true },
    429: { key: 'rate_limited', icon: Hourglass, again: true },
    500: { key: 'internal', icon: ServerCrash, again: true },
    503: { key: 'internal', icon: ServerCrash, again: true },
};

// The framework's one error page: it is given the status and the server's reason phrase. Shared
// props can be missing here, because any that fail to resolve are left off the error page, so the
// page stands outside the shell and each text falls back to English and the server's own message.
export default function Error({ error }: Props) {
    const { locale = 'en', dir = 'ltr', messages = {} } = usePage<Partial<SharedProps>>().props;
    useDocumentLanguage(locale, dir);

    const kind = kinds[error.status] ?? (error.status >= 500 ? kinds[500] : undefined);
    const title = (kind && text(messages, 'errors', `${kind.key}_title`)) || error.message;
    const description = (kind && text(messages, 'errors', kind.key)) ?? '';
    const home = text(messages, 'common', 'home') ?? 'Home';

    return (
        <>
            <Head title={`${error.status} · ${title}`} />
            <main className="grid min-h-dvh place-items-center px-4 py-10 text-text">
                {/* The sign-in pages' pane of frosted glass, so the wallpaper stays behind the words. */}
                <div className="auth-glass w-full max-w-[480px] overflow-hidden rounded-[20px] border">
                    <EmptyState
                        className="min-h-0 px-6 pt-4 pb-10"
                        icon={kind?.icon ?? FileSearch}
                        tone="quiet"
                        eyebrow={`${error.status}`}
                        title={title}
                        description={description}
                    >
                        {kind?.again && (
                            <Button onClick={() => window.location.reload()}>
                                {text(messages, 'errors', 'reload') ?? 'Reload'}
                            </Button>
                        )}
                        <Link href="/" className={buttonClass(kind?.again ? 'outline' : 'primary')}>
                            {home}
                        </Link>
                    </EmptyState>
                </div>
            </main>
        </>
    );
}

function text(messages: AbstractIntlMessages, section: string, key: string): string | undefined {
    const value = messages[section];
    if (typeof value !== 'object') return undefined;
    const message = value[key];
    return typeof message === 'string' ? message : undefined;
}
