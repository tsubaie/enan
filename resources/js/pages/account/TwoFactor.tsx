import { Form, Head, Link } from '@inertiajs/react';
import { ArrowLeft, Check, Copy, KeyRound, RefreshCw, ShieldCheck } from 'lucide-react';
import { useState, type ReactNode } from 'react';
import { useTranslations } from 'use-intl';

import { Button } from '@/components/Button';
import { Field } from '@/components/Field';
import { Input } from '@/components/Input';
import { AppShell } from '@/layouts/AppShell';

type PendingSetup = {
    qr_code_svg: string;
    secret: string;
};

type Props = {
    enabled: boolean;
    can_enroll: boolean;
    connector?: boolean;
    setup: PendingSetup | null;
    recovery_codes: string[] | null;
    recovery_codes_remaining: number | null;
};

const sheet = 'entity-surface overflow-hidden rounded-2xl border border-border/60 bg-bg/50 p-5';

export default function TwoFactor({
    enabled,
    can_enroll,
    connector = false,
    setup,
    recovery_codes,
    recovery_codes_remaining,
}: Props) {
    const t = useTranslations('account');
    const a = useTranslations('auth');
    const c = useTranslations('common');
    const m = useTranslations('mcp');
    const errors = useTranslations('errors');
    const [copiedKey, setCopiedKey] = useState(false);
    const [copiedCodes, setCopiedCodes] = useState(false);

    const codeError = (error: string | undefined) =>
        error === 'rate_limited' ? errors('rate_limited') : error ? a('twoFactorWrong') : undefined;

    async function copyText(text: string, onCopied: (value: boolean) => void) {
        if (navigator.clipboard?.writeText) {
            await navigator.clipboard.writeText(text);
            onCopied(true);
            setTimeout(() => onCopied(false), 2000);
        }
    }

    return (
        <>
            <Head title={t('twoFactor')} />
            <div className="account-page max-w-2xl px-5 py-8 lg:px-8">
                <div className="mb-6 flex items-center gap-2 text-xs text-text-muted">
                    <Link href="/account" className="inline-flex items-center gap-1 hover:text-text">
                        <ArrowLeft className="size-3.5 rtl:rotate-180" aria-hidden={true} />
                        {c('backTo', { name: c('account') })}
                    </Link>
                </div>

                <div className="mb-6 flex items-start gap-3">
                    <ShieldCheck className="mt-1 size-5 shrink-0 text-accent" aria-hidden={true} />
                    <div>
                        <h1 className="text-xl font-semibold text-text">{t('twoFactor')}</h1>
                        <p className="mt-1 text-sm text-text-muted">{t('twoFactorDescription')}</p>
                    </div>
                </div>

                <div className="grid gap-6">
                    {!enabled && !setup && can_enroll && (
                        <div className={sheet}>
                            <Form action="/account/two-factor" method="post" options={{ preserveScroll: true }}>
                                {({ processing }) => (
                                    <Button type="submit" disabled={processing}>
                                        {t('twoFactorSetupStart')}
                                    </Button>
                                )}
                            </Form>
                        </div>
                    )}

                    {!enabled && setup && (
                        <div className={`${sheet} grid gap-5`}>
                            <p className="text-sm text-text-muted">{t('twoFactorScanHint')}</p>
                            <div
                                className="inline-flex w-fit rounded-xl bg-white p-3"
                                // QR SVG is generated server-side by the framework's `qrcode` crate.
                                dangerouslySetInnerHTML={{ __html: setup.qr_code_svg }}
                            />
                            <div className="grid gap-1.5">
                                <span className="text-xs font-medium text-text-muted">{t('twoFactorSetupKey')}</span>
                                <div className="flex flex-wrap items-center gap-2">
                                    <code
                                        dir="ltr"
                                        className="rounded-lg bg-text/[0.06] px-3 py-1.5 font-mono text-xs text-text select-all"
                                    >
                                        {setup.secret}
                                    </code>
                                    <Button
                                        type="button"
                                        size="sm"
                                        variant="outline"
                                        onClick={() => void copyText(setup.secret, setCopiedKey)}
                                    >
                                        {copiedKey ? (
                                            <Check className="size-3.5" aria-hidden={true} />
                                        ) : (
                                            <Copy className="size-3.5" aria-hidden={true} />
                                        )}
                                        {copiedKey ? t('twoFactorCopied') : t('twoFactorCopyKey')}
                                    </Button>
                                </div>
                            </div>
                            <Form
                                action="/account/two-factor/confirm"
                                method="post"
                                className="grid gap-4 border-t border-text/[0.06] pt-4"
                                options={{ preserveScroll: true }}
                                resetOnError={['code']}
                            >
                                {({ errors: failed, processing }) => (
                                    <>
                                        <Field label={t('twoFactorConfirmLabel')} error={codeError(failed.code)}>
                                            {(control) => (
                                                <Input
                                                    name="code"
                                                    type="text"
                                                    inputMode="numeric"
                                                    dir="ltr"
                                                    autoComplete="one-time-code"
                                                    required
                                                    className="max-w-xs font-mono tracking-wider"
                                                    {...control}
                                                />
                                            )}
                                        </Field>
                                        <div className="flex flex-wrap items-center gap-2">
                                            <Button type="submit" disabled={processing}>
                                                {t('twoFactorConfirmAction')}
                                            </Button>
                                        </div>
                                    </>
                                )}
                            </Form>
                            <Form action="/account/two-factor" method="delete" options={{ preserveScroll: true }}>
                                {({ processing }) => (
                                    <Button type="submit" variant="ghost" size="sm" disabled={processing}>
                                        {t('twoFactorCancelSetup')}
                                    </Button>
                                )}
                            </Form>
                        </div>
                    )}

                    {enabled && (
                        <>
                            {connector && (
                                <p className="px-1 text-xs text-text-muted">
                                    {t('twoFactorConnectionsHint')}{' '}
                                    <Link
                                        href="/account/connections"
                                        className="font-medium text-accent underline-offset-4 hover:underline"
                                    >
                                        {m('connectionsLink')}
                                    </Link>
                                </p>
                            )}

                            <div className={`${sheet} grid gap-4`}>
                                <div className="flex items-start gap-2.5">
                                    <KeyRound className="mt-0.5 size-4 shrink-0 text-text-muted" aria-hidden={true} />
                                    <div>
                                        <h2 className="text-sm font-semibold text-text">
                                            {t('twoFactorRecoveryTitle')}
                                        </h2>
                                        <p className="mt-1 text-xs text-text-muted">
                                            {t('twoFactorRecoveryDescription')}
                                        </p>
                                        {recovery_codes_remaining !== null && (
                                            <p className="mt-1 text-xs font-medium text-text">
                                                {t('twoFactorRecoveryRemaining', { count: recovery_codes_remaining })}
                                            </p>
                                        )}
                                    </div>
                                </div>

                                {recovery_codes ? (
                                    <div className="grid gap-3">
                                        <ul
                                            dir="ltr"
                                            className="grid grid-cols-2 gap-2 rounded-xl bg-text/[0.04] p-3 font-mono text-xs text-text"
                                        >
                                            {recovery_codes.map((code) => (
                                                <li key={code} className="select-all">
                                                    {code}
                                                </li>
                                            ))}
                                        </ul>
                                        <div>
                                            <Button
                                                type="button"
                                                size="sm"
                                                variant="outline"
                                                onClick={() => void copyText(recovery_codes.join('\n'), setCopiedCodes)}
                                            >
                                                {copiedCodes ? (
                                                    <Check className="size-3.5" aria-hidden={true} />
                                                ) : (
                                                    <Copy className="size-3.5" aria-hidden={true} />
                                                )}
                                                {copiedCodes ? t('twoFactorCopied') : t('twoFactorCopyCodes')}
                                            </Button>
                                        </div>
                                    </div>
                                ) : (
                                    <Form
                                        action="/account/two-factor/recovery-codes/reveal"
                                        method="post"
                                        options={{ preserveScroll: true }}
                                    >
                                        {({ processing }) => (
                                            <Button type="submit" size="sm" variant="outline" disabled={processing}>
                                                {t('twoFactorRevealCodes')}
                                            </Button>
                                        )}
                                    </Form>
                                )}

                                <div className="border-t border-text/[0.06] pt-4">
                                    <p className="mb-3 text-xs text-text-muted">{t('twoFactorRegenerateWarning')}</p>
                                    <Form
                                        action="/account/two-factor/recovery-codes"
                                        method="post"
                                        options={{ preserveScroll: true }}
                                    >
                                        {({ processing }) => (
                                            <Button type="submit" size="sm" variant="outline" disabled={processing}>
                                                <RefreshCw className="size-3.5" aria-hidden={true} />
                                                {t('twoFactorRegenerate')}
                                            </Button>
                                        )}
                                    </Form>
                                </div>
                            </div>

                            <div className={`${sheet} grid gap-3`}>
                                <p className="text-xs text-text-muted">{t('twoFactorDisableHint')}</p>
                                <Form
                                    action="/account/two-factor"
                                    method="delete"
                                    className="grid gap-3"
                                    options={{ preserveScroll: true }}
                                    transform={(data) => ({
                                        ...data,
                                        code: String(data.code ?? '').trim(),
                                    })}
                                    resetOnError={['code']}
                                >
                                    {({ errors: failed, processing }) => (
                                        <>
                                            <Field
                                                label={t('twoFactorDisableCodeLabel')}
                                                error={codeError(failed.code)}
                                            >
                                                {(control) => (
                                                    <Input
                                                        name="code"
                                                        type="text"
                                                        inputMode="text"
                                                        dir="ltr"
                                                        autoComplete="one-time-code"
                                                        autoCapitalize="none"
                                                        autoCorrect="off"
                                                        spellCheck={false}
                                                        required
                                                        className="max-w-xs font-mono tracking-wider"
                                                        {...control}
                                                    />
                                                )}
                                            </Field>
                                            <div>
                                                <Button type="submit" size="sm" variant="outline" disabled={processing}>
                                                    {t('twoFactorDisable')}
                                                </Button>
                                            </div>
                                        </>
                                    )}
                                </Form>
                            </div>
                        </>
                    )}
                </div>
            </div>
        </>
    );
}

TwoFactor.layout = (page: ReactNode) => <AppShell>{page}</AppShell>;
