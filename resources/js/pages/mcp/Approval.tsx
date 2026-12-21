import { Form, Head, usePage } from '@inertiajs/react';
import { ShieldCheck } from 'lucide-react';
import type { ReactNode } from 'react';
import { useTranslations } from 'use-intl';

import { Button } from '@/components/Button';
import { AppShell } from '@/layouts/AppShell';
import type { SharedProps } from '@/types/shared';

type ReviewPayload = {
    tool: string;
    title: string;
    summary: string;
    effects: string[];
    browser_executes: boolean;
};

type ApprovalView = {
    token: string;
    tool: string;
    client_name: string;
    state: 'pending' | 'approved' | 'denied' | 'consumed';
    expires_at: string;
    expired: boolean;
    review: ReviewPayload | null;
};

type CreatedUserFlash = {
    id: string;
    name: string;
    email: string;
    temporary_password: string;
};

type Props = {
    approval: ApprovalView;
};

export default function Approval({ approval }: Props) {
    const t = useTranslations('mcp');
    const page = usePage<SharedProps>();
    const flash = (page.flash ?? {}) as Record<string, unknown>;
    const createdUser = flash.created_user as CreatedUserFlash | undefined;

    return (
        <>
            <Head title={t('approvalTitle')} />
            <div className="mx-auto max-w-2xl px-5 py-10 lg:px-8">
                <div className="entity-surface rounded-2xl border border-border/60 bg-bg/50 p-6">
                    <div className="mb-5 flex items-start gap-3">
                        <ShieldCheck className="mt-0.5 size-5 shrink-0 text-accent" aria-hidden={true} />
                        <div className="min-w-0">
                            <h1 className="text-xl font-semibold text-text">{t('approvalTitle')}</h1>
                            <p className="mt-1 text-sm text-text-muted">{t('approvalSubtitle')}</p>
                        </div>
                    </div>

                    {createdUser && (
                        <div className="mb-5 rounded-xl border border-emerald-500/40 bg-emerald-500/10 p-4 text-sm text-text">
                            <p className="font-medium">{t('approvalUserCreatedBanner')}</p>
                            <p className="mt-2 text-xs text-text-muted">
                                <bdi>{createdUser.name}</bdi> · <span dir="ltr">{createdUser.email}</span>
                            </p>
                            <p className="mt-2 font-mono text-sm font-semibold" dir="ltr">
                                {t('temporaryPassword')}: {createdUser.temporary_password}
                            </p>
                        </div>
                    )}

                    {approval.state === 'approved' && (
                        <div className="mb-5 rounded-xl border border-emerald-500/40 bg-emerald-500/10 p-4 text-sm text-text">
                            {t('approvalApprovedBanner')}
                        </div>
                    )}

                    {approval.state === 'denied' && (
                        <div className="mb-5 rounded-xl border border-border/60 bg-bg/40 p-4 text-sm text-text-muted">
                            {t('approvalDeniedBanner')}
                        </div>
                    )}

                    {approval.expired && approval.state === 'pending' && (
                        <div className="mb-5 rounded-xl border border-amber-500/40 bg-amber-500/10 p-4 text-sm text-text">
                            {t('approvalExpiredBanner')}
                        </div>
                    )}

                    <dl className="mb-6 grid gap-3 rounded-xl border border-border/50 bg-bg/40 p-4 text-sm">
                        <div className="flex flex-wrap justify-between gap-2">
                            <dt className="text-text-muted">{t('approvalClient')}</dt>
                            <dd className="font-medium text-text">
                                <bdi>{approval.client_name}</bdi>
                            </dd>
                        </div>
                        <div className="flex flex-wrap justify-between gap-2">
                            <dt className="text-text-muted">{t('approvalTool')}</dt>
                            <dd className="font-mono text-xs text-accent" dir="ltr">
                                {approval.tool}
                            </dd>
                        </div>
                    </dl>

                    {approval.state === 'pending' && !approval.expired && approval.review && (
                        <>
                            <div className="mb-6 space-y-2 rounded-xl border border-border/50 p-4 text-sm">
                                <h2 className="font-semibold text-text">
                                    <bdi>{approval.review.title}</bdi>
                                </h2>
                                <p className="text-text-muted">
                                    <bdi>{approval.review.summary}</bdi>
                                </p>
                                {approval.review.effects.length > 0 && (
                                    <ul className="list-disc space-y-1 ps-5 text-xs text-text-muted">
                                        {approval.review.effects.map((effect, idx) => (
                                            <li key={idx}>
                                                <bdi>{effect}</bdi>
                                            </li>
                                        ))}
                                    </ul>
                                )}
                            </div>

                            <Form
                                action={`/mcp/approvals/${approval.token}`}
                                method="post"
                                className="flex justify-end gap-3"
                            >
                                {({ processing }) => (
                                    <>
                                        <Button
                                            type="submit"
                                            name="decision"
                                            value="deny"
                                            variant="secondary"
                                            disabled={processing}
                                        >
                                            {t('approvalDeny')}
                                        </Button>
                                        <Button type="submit" name="decision" value="approve" disabled={processing}>
                                            {t('approvalApprove')}
                                        </Button>
                                    </>
                                )}
                            </Form>
                        </>
                    )}
                </div>
            </div>
        </>
    );
}

Approval.layout = (page: ReactNode) => <AppShell>{page}</AppShell>;
