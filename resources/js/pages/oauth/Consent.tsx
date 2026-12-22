import { Form, Head, usePage } from '@inertiajs/react';
import { PlugZap, Unplug } from 'lucide-react';
import { useState, type ReactNode } from 'react';
import { useTranslations } from 'use-intl';

import { Button } from '@/components/Button';
import { EmptyState } from '@/components/EmptyState';
import { AppShell } from '@/layouts/AppShell';
import type { SharedProps } from '@/types/shared';

type Consent = {
    handle: string;
    client: string;
    destination: string;
    /** Whether the app asked to change records too, which the member may leave out. */
    can_write: boolean;
    stays_connected: boolean;
};

/** MCP-B05: the member decides whether an app may read Enan as them. Null: there is nothing to decide. */
export default function Consent({ consent }: { consent: Consent | null }) {
    const t = useTranslations('mcp');
    const { user } = usePage<SharedProps>().props;
    const [submitting, setSubmitting] = useState(false);

    if (!consent) {
        return (
            <>
                <Head title={t('consentGone')} />
                <EmptyState icon={Unplug} title={t('consentGone')} description={t('consentGoneHint')} />
            </>
        );
    }

    return (
        <>
            <Head title={t('consentTitle', { client: consent.client })} />
            <div className="mx-auto max-w-xl px-5 py-10 lg:px-8">
                <div className="entity-surface grid gap-5 rounded-2xl border border-border/60 bg-bg/50 p-6">
                    <h1 className="flex items-start gap-3 text-xl font-semibold text-text">
                        <PlugZap className="mt-1 size-5 shrink-0 text-accent" aria-hidden={true} />
                        <span className="min-w-0 break-words">{t('consentTitle', { client: consent.client })}</span>
                    </h1>
                    <p className="rounded-xl bg-text/[0.05] p-3.5 text-sm text-text">{t('consentWarning')}</p>

                    <dl className="grid gap-2 text-sm">
                        <Fact label={t('signedInAs')}>
                            <bdi>{user?.name}</bdi>
                        </Fact>
                        <Fact label={t('sentTo')}>
                            <bdi dir="ltr" className="text-xs break-all">
                                {consent.destination}
                            </bdi>
                        </Fact>
                    </dl>

                    <div className="grid gap-2 text-sm text-text-muted">
                        <h2 className="font-medium text-text">{t('allows')}</h2>
                        <ul className="list-disc ps-5 text-text">
                            <li>{t('allowsRead')}</li>
                            {consent.can_write && <li>{t('allowsWrite')}</li>}
                        </ul>
                        <p>{t(consent.can_write ? 'allowsNoDeletes' : 'allowsNoChanges')}</p>
                        <p>{t('dataLeaves')}</p>
                        {consent.stays_connected && <p>{t('staysConnected')}</p>}
                    </div>

                    <div className="flex flex-wrap justify-end gap-2">
                        <Decision
                            handle={consent.handle}
                            decision="deny"
                            disabled={submitting}
                            onStart={() => setSubmitting(true)}
                            onFinish={() => setSubmitting(false)}
                        />
                        {consent.can_write && (
                            <Decision
                                handle={consent.handle}
                                decision="read"
                                disabled={submitting}
                                onStart={() => setSubmitting(true)}
                                onFinish={() => setSubmitting(false)}
                            />
                        )}
                        <Decision
                            handle={consent.handle}
                            decision="allow"
                            disabled={submitting}
                            onStart={() => setSubmitting(true)}
                            onFinish={() => setSubmitting(false)}
                        />
                    </div>
                </div>
            </div>
        </>
    );
}

Consent.layout = (page: ReactNode) => <AppShell>{page}</AppShell>;

function Fact({ label, children }: { label: string; children: ReactNode }) {
    return (
        <div className="grid gap-1 sm:grid-cols-[11rem_minmax(0,1fr)]">
            <dt className="text-text-muted">{label}</dt>
            <dd className="text-text">{children}</dd>
        </div>
    );
}

function Decision({
    handle,
    decision,
    disabled,
    onStart,
    onFinish,
}: {
    handle: string;
    decision: 'allow' | 'read' | 'deny';
    disabled: boolean;
    onStart: () => void;
    onFinish: () => void;
}) {
    const t = useTranslations('mcp');

    return (
        <Form action="/oauth/authorize" method="post" onStart={onStart} onFinish={onFinish}>
            {({ processing }) => (
                <>
                    <input type="hidden" name="handle" value={handle} />
                    <input type="hidden" name="decision" value={decision} />
                    <Button
                        type="submit"
                        variant={decision === 'allow' ? 'primary' : 'outline'}
                        disabled={disabled || processing}
                    >
                        {t(decision)}
                    </Button>
                </>
            )}
        </Form>
    );
}
