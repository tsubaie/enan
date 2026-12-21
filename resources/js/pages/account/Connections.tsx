import { Form, Head, Link } from '@inertiajs/react';
import { ArrowLeft, PlugZap } from 'lucide-react';
import type { ReactNode } from 'react';
import { useTranslations } from 'use-intl';

import { Button } from '@/components/Button';
import { AppShell } from '@/layouts/AppShell';
import { useDateTime } from '@/lib/format';

type ConnectedApp = {
    id: string;
    client_name: string;
    client_type: 'hosted' | 'native';
    scopes: string[];
    selected_domains: string[];
    consented_at: string;
    expires_at: string;
    last_used_at: string | null;
    offline_access: boolean;
};

type Props = {
    mcp_enabled: boolean;
    connections: ConnectedApp[];
};

export default function Connections({ connections }: Props) {
    const t = useTranslations('mcp');
    const c = useTranslations('common');
    const formatDateTime = useDateTime();

    return (
        <>
            <Head title={t('connectionsTitle')} />
            <div className="max-w-3xl px-5 py-8 lg:px-8">
                <div className="mb-6">
                    <Link
                        href="/account"
                        className="inline-flex items-center gap-1.5 text-xs font-medium text-text-muted hover:text-text"
                    >
                        <ArrowLeft className="size-3.5 rtl:rotate-180" aria-hidden={true} />
                        {c('account')}
                    </Link>
                    <div className="mt-3 flex items-center gap-2">
                        <PlugZap className="size-5 text-accent" aria-hidden={true} />
                        <h1 className="text-xl font-semibold text-text">{t('connectionsTitle')}</h1>
                    </div>
                    <p className="mt-1 text-sm text-text-muted">{t('connectionsDescription')}</p>
                    <p className="mt-2 text-xs text-text-muted">{t('connectionsReconnectHint')}</p>
                </div>

                {connections.length === 0 ? (
                    <div className="entity-surface rounded-2xl border border-border/60 bg-bg/50 p-6 text-sm text-text-muted">
                        {t('connectionsEmpty')}
                    </div>
                ) : (
                    <div className="grid gap-4">
                        {connections.map((app) => (
                            <div
                                key={app.id}
                                className="entity-surface flex flex-wrap items-start justify-between gap-4 rounded-2xl border border-border/60 bg-bg/50 p-5"
                            >
                                <div className="min-w-0 flex-1 space-y-2">
                                    <div className="flex flex-wrap items-center gap-2">
                                        <h2 className="text-base font-semibold text-text">
                                            <bdi>{app.client_name}</bdi>
                                        </h2>
                                        <span className="rounded-full bg-text/[0.06] px-2.5 py-0.5 text-xs text-text-muted">
                                            {app.client_type}
                                        </span>
                                    </div>
                                    <div className="flex flex-wrap gap-1.5">
                                        {app.scopes.map((scope) => (
                                            <span
                                                key={scope}
                                                className="rounded-md border border-border/60 px-2 py-0.5 font-mono text-xs text-accent"
                                                dir="ltr"
                                            >
                                                {scope}
                                            </span>
                                        ))}
                                    </div>
                                    <dl className="flex flex-wrap gap-x-5 gap-y-1 text-xs text-text-muted">
                                        <div>
                                            <dt className="inline">{t('consentedAt')}: </dt>
                                            <dd className="inline">{formatDateTime(app.consented_at)}</dd>
                                        </div>
                                        <div>
                                            <dt className="inline">{t('expiresAt')}: </dt>
                                            <dd className="inline">{formatDateTime(app.expires_at)}</dd>
                                        </div>
                                        <div>
                                            <dt className="inline">{t('lastUsedAt')}: </dt>
                                            <dd className="inline">
                                                {app.last_used_at ? formatDateTime(app.last_used_at) : t('neverUsed')}
                                            </dd>
                                        </div>
                                    </dl>
                                </div>

                                <Form action={`/account/connections/${app.id}`} method="delete">
                                    {({ processing }) => (
                                        <Button type="submit" variant="secondary" disabled={processing}>
                                            {t('disconnect')}
                                        </Button>
                                    )}
                                </Form>
                            </div>
                        ))}
                    </div>
                )}
            </div>
        </>
    );
}

Connections.layout = (page: ReactNode) => <AppShell>{page}</AppShell>;
