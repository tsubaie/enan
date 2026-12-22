import { Form, Head, Link } from '@inertiajs/react';
import { ArrowLeft, Copy } from 'lucide-react';
import { useState, type ReactNode } from 'react';
import { useTranslations } from 'use-intl';

import { Button } from '@/components/Button';
import { AppShell } from '@/layouts/AppShell';
import { useDateTime } from '@/lib/format';

type Connection = {
    id: string;
    name: string;
    writes: boolean;
    connected_at: string;
    last_used_at: string | null;
};

type Props = {
    address: string;
    connections: Connection[];
};

const card = 'entity-surface rounded-2xl border border-border/60 bg-bg/50 p-5';

// MCP-B12: what is connected to the member's account, and how to connect Claude to it.
export default function Connections({ address, connections }: Props) {
    const t = useTranslations('mcp');
    const c = useTranslations('common');

    return (
        <>
            <Head title={t('connectionsTitle')} />
            <div className="grid max-w-3xl gap-8 px-5 py-8 lg:px-8">
                <header>
                    <Link
                        href="/account"
                        className="inline-flex items-center gap-1.5 text-xs font-medium text-text-muted hover:text-text"
                    >
                        <ArrowLeft className="size-3.5 rtl:rotate-180" aria-hidden={true} />
                        {c('account')}
                    </Link>
                    <h1 className="mt-3 text-xl font-semibold text-text">{t('connectionsTitle')}</h1>
                    <p className="mt-1 text-sm text-text-muted">{t('connectionsDescription')}</p>
                </header>

                {connections.length === 0 ? (
                    <p className={`${card} text-sm text-text-muted`}>{t('connectionsEmpty')}</p>
                ) : (
                    <ul className="grid gap-3">
                        {connections.map((connection) => (
                            <Connected key={connection.id} connection={connection} />
                        ))}
                    </ul>
                )}

                <section className={`${card} grid gap-5`}>
                    <h2 className="text-base font-semibold text-text">{t('setupTitle')}</h2>
                    <Copyable label={t('address')} value={address} />
                    <div className="grid gap-1 text-sm">
                        <h3 className="font-medium text-text">{t('setupHosted')}</h3>
                        <p className="text-text-muted">{t('setupHostedSteps')}</p>
                    </div>
                    <div className="grid gap-2 text-sm">
                        <h3 className="font-medium text-text">{t('setupCode')}</h3>
                        <p className="text-text-muted">{t('setupCodeSteps')}</p>
                        <Copyable value={`claude mcp add --transport http enan ${address}`} />
                    </div>
                </section>
            </div>
        </>
    );
}

Connections.layout = (page: ReactNode) => <AppShell>{page}</AppShell>;

function Connected({ connection }: { connection: Connection }) {
    const t = useTranslations('mcp');
    const dateTime = useDateTime();

    return (
        <li className={`${card} flex flex-wrap items-center justify-between gap-4`}>
            <div className="min-w-0">
                <h2 className="truncate text-sm font-semibold text-text">
                    <bdi>{connection.name}</bdi>
                </h2>
                <p className="mt-1 flex flex-wrap gap-x-4 text-xs text-text-muted">
                    <span>{t(connection.writes ? 'mayWrite' : 'mayRead')}</span>
                    <span>
                        {t('connectedAt')}: {dateTime(connection.connected_at)}
                    </span>
                    <span>
                        {t('lastUsedAt')}:{' '}
                        {connection.last_used_at ? dateTime(connection.last_used_at) : t('neverUsed')}
                    </span>
                </p>
            </div>
            <Form action={`/account/connections/${connection.id}`} method="delete" options={{ preserveScroll: true }}>
                {({ processing }) => (
                    <Button type="submit" variant="outline" disabled={processing}>
                        {t('disconnect')}
                    </Button>
                )}
            </Form>
        </li>
    );
}

function Copyable({ label, value }: { label?: string; value: string }) {
    const t = useTranslations('mcp');
    const [outcome, setOutcome] = useState<'copied' | 'copyFailed' | null>(null);

    // Over plain HTTP a browser has no clipboard, which rejects here as a refusal does.
    const copy = () =>
        void Promise.resolve()
            .then(() => navigator.clipboard.writeText(value))
            .then(
                () => setOutcome('copied'),
                () => setOutcome('copyFailed'),
            );

    return (
        <div className="grid gap-1.5">
            {label && <span className="text-xs font-medium text-text-muted">{label}</span>}
            <div className="flex items-center gap-2 rounded-xl bg-text/[0.05] py-1.5 ps-3.5 pe-1.5">
                <code dir="ltr" className="min-w-0 flex-1 text-start text-xs break-all text-text">
                    {value}
                </code>
                <Button size="sm" variant="ghost" onClick={copy}>
                    <Copy aria-hidden={true} />
                    {t('copy')}
                </Button>
            </div>
            <span role="status" className="text-xs text-text-muted">
                {outcome && t(outcome)}
            </span>
        </div>
    );
}
