import { Form, Head, usePage } from '@inertiajs/react';
import { ShieldAlert } from 'lucide-react';
import { useState, type ReactNode } from 'react';
import { useTranslations } from 'use-intl';

import { Button } from '@/components/Button';
import { AppShell } from '@/layouts/AppShell';
import type { SharedProps } from '@/types/shared';

type ClientInfo = {
    name: string;
    type: 'hosted' | 'native';
    redirect_uri: string;
    unverified: boolean;
};

type Props = {
    handle: string;
    client: ClientInfo;
    resource: string;
    requested_scopes: string[];
    eligible_scopes: string[];
    default_selected_scopes: string[];
    available_domains: string[];
    expires_at: string;
};

const SCOPE_KEY: Record<string, string> = {
    'enan.read': 'scopeRead',
    'enan.write': 'scopeWrite',
    'enan.delete': 'scopeDelete',
    'enan.account': 'scopeAccount',
    'enan.admin.read': 'scopeAdminRead',
    'enan.admin.write': 'scopeAdminWrite',
    offline_access: 'scopeOffline',
};

export default function Authorize({
    handle,
    client,
    resource,
    eligible_scopes,
    default_selected_scopes,
    available_domains,
}: Props) {
    const t = useTranslations('mcp');
    const { user, name: workspaceName } = usePage<SharedProps>().props;
    const [selectedScopes, setSelectedScopes] = useState<string[]>(default_selected_scopes);
    const [selectedDomains, setSelectedDomains] = useState<string[]>(available_domains);

    const toggleScope = (scope: string) => {
        setSelectedScopes((prev) => (prev.includes(scope) ? prev.filter((item) => item !== scope) : [...prev, scope]));
    };

    const toggleDomain = (domain: string) => {
        setSelectedDomains((prev) =>
            prev.includes(domain) ? prev.filter((item) => item !== domain) : [...prev, domain],
        );
    };

    return (
        <>
            <Head title={t('authorizeTitle')} />
            <div className="mx-auto max-w-2xl px-5 py-10 lg:px-8">
                <div className="entity-surface rounded-2xl border border-border/60 bg-bg/50 p-6">
                    <div className="mb-5 flex items-start gap-3">
                        <ShieldAlert className="mt-0.5 size-5 shrink-0 text-accent" aria-hidden={true} />
                        <div className="min-w-0">
                            <h1 className="text-xl font-semibold text-text">{t('authorizeTitle')}</h1>
                            <p className="mt-1 text-sm text-text-muted">{t('authorizeSubtitle')}</p>
                        </div>
                    </div>

                    <dl className="mb-6 grid gap-3 rounded-xl border border-border/50 bg-bg/40 p-4 text-sm">
                        <div className="flex flex-wrap justify-between gap-2">
                            <dt className="text-text-muted">{t('signedInAs')}</dt>
                            <dd className="font-medium text-text">
                                <bdi>{user?.name}</bdi> ({workspaceName})
                            </dd>
                        </div>
                        <div className="flex flex-wrap justify-between gap-2">
                            <dt className="text-text-muted">Client</dt>
                            <dd className="font-medium text-text">
                                <bdi>{client.name}</bdi>
                            </dd>
                        </div>
                        <div className="flex flex-wrap justify-between gap-2">
                            <dt className="text-text-muted">{t('destination')}</dt>
                            <dd className="truncate font-mono text-xs text-text-muted" dir="ltr">
                                {client.redirect_uri}
                            </dd>
                        </div>
                        <div className="flex flex-wrap justify-between gap-2">
                            <dt className="text-text-muted">MCP</dt>
                            <dd className="truncate font-mono text-xs text-text-muted" dir="ltr">
                                {resource}
                            </dd>
                        </div>
                    </dl>

                    <div className="mb-6 grid gap-2 rounded-xl border border-amber-500/30 bg-amber-500/10 p-4 text-xs leading-relaxed text-text">
                        <p>{t('unverifiedClientWarning')}</p>
                        <p>{t('dataLeavesNotice')}</p>
                        {eligible_scopes.includes('offline_access') && <p>{t('offlineNotice')}</p>}
                    </div>

                    <Form action={`/oauth/consent/${handle}`} method="post" className="grid gap-6">
                        {({ processing }) => (
                            <>
                                <fieldset className="grid gap-2.5">
                                    <legend className="mb-1 text-sm font-semibold text-text">
                                        {t('scopesHeading')}
                                    </legend>
                                    {eligible_scopes.map((scope) => (
                                        <label
                                            key={scope}
                                            className="flex cursor-pointer items-start gap-2.5 rounded-lg border border-border/50 px-3 py-2.5 text-sm"
                                        >
                                            <input
                                                type="checkbox"
                                                name="scopes[]"
                                                value={scope}
                                                checked={selectedScopes.includes(scope)}
                                                onChange={() => toggleScope(scope)}
                                                className="mt-1"
                                            />
                                            <span className="min-w-0">
                                                <span className="block font-mono text-xs text-accent" dir="ltr">
                                                    {scope}
                                                </span>
                                                <span className="text-text-muted">
                                                    {SCOPE_KEY[scope] ? t(SCOPE_KEY[scope]) : scope}
                                                </span>
                                            </span>
                                        </label>
                                    ))}
                                </fieldset>

                                <fieldset className="grid gap-2">
                                    <legend className="mb-1 text-sm font-semibold text-text">
                                        {t('domainsHeading')}
                                    </legend>
                                    <div className="flex flex-wrap gap-2">
                                        {available_domains.map((domain) => (
                                            <label
                                                key={domain}
                                                className="inline-flex cursor-pointer items-center gap-2 rounded-full border border-border/60 px-3 py-1.5 text-xs text-text"
                                            >
                                                <input
                                                    type="checkbox"
                                                    name="domains[]"
                                                    value={domain}
                                                    checked={selectedDomains.includes(domain)}
                                                    onChange={() => toggleDomain(domain)}
                                                />
                                                <span>{domain}</span>
                                            </label>
                                        ))}
                                    </div>
                                </fieldset>

                                <div className="flex flex-wrap justify-end gap-3 pt-2">
                                    <Button
                                        type="submit"
                                        name="decision"
                                        value="deny"
                                        variant="secondary"
                                        disabled={processing}
                                    >
                                        {t('deny')}
                                    </Button>
                                    <Button
                                        type="submit"
                                        name="decision"
                                        value="approve"
                                        disabled={
                                            processing ||
                                            selectedDomains.length === 0 ||
                                            !selectedScopes.some(
                                                (scope) => scope === 'enan.read' || scope === 'enan.account',
                                            )
                                        }
                                    >
                                        {t('allow')}
                                    </Button>
                                </div>
                            </>
                        )}
                    </Form>
                </div>
            </div>
        </>
    );
}

Authorize.layout = (page: ReactNode) => <AppShell>{page}</AppShell>;
