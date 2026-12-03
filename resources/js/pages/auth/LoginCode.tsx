import { Head, Link, useForm } from '@inertiajs/react';
import { ArrowRight } from 'lucide-react';
import { useState, type FormEvent, type ReactNode } from 'react';
import { useTranslations } from 'use-intl';

import { Button } from '@/components/Button';
import { Field } from '@/components/Field';
import { Input } from '@/components/Input';
import { AuthFrame } from '@/layouts/AuthFrame';

// Ported from Enan's CodeSignIn. The first step always says the same thing, because the server
// answers the same whether or not the address has an account.
export default function LoginCode() {
    const t = useTranslations('auth');
    const [sentTo, setSentTo] = useState<string | null>(null);

    return (
        <>
            <Head title={t('codeTitle')} />
            <div className="mb-6">
                <h1 className="text-2xl font-semibold tracking-tight">{t('codeTitle')}</h1>
                <p className="mt-2 text-sm text-text-muted">{t('codeDescription')}</p>
            </div>
            {sentTo === null ? (
                <EmailStep onSent={setSentTo} />
            ) : (
                <CodeStep email={sentTo} onRestart={() => setSentTo(null)} />
            )}
            <p className="mt-5 text-center">
                <Link
                    href="/login"
                    className="rounded-sm text-sm text-text-muted underline outline-none focus-visible:ring-3 focus-visible:ring-ring/50"
                >
                    {t('passwordLink')}
                </Link>
            </p>
        </>
    );
}

LoginCode.layout = (page: ReactNode) => <AuthFrame>{page}</AuthFrame>;

function EmailStep({ onSent }: { onSent: (email: string) => void }) {
    const t = useTranslations('auth');
    const errors = useTranslations('errors');
    const form = useForm({ email: '' });

    const submit = (event: FormEvent) => {
        event.preventDefault();
        form.transform((data) => ({ email: data.email.trim().toLowerCase() }));
        form.post('/login/code', {
            preserveState: true,
            preserveScroll: true,
            onSuccess: () => onSent(form.data.email.trim().toLowerCase()),
        });
    };

    const error = form.errors.email;
    const message = error === 'rate_limited' ? errors('rate_limited') : error ? t('emailInvalid') : undefined;

    return (
        <form className="grid gap-5" onSubmit={submit} noValidate>
            <Field label={t('email')} error={message}>
                {(control) => (
                    <Input
                        type="email"
                        autoComplete="username"
                        autoCapitalize="none"
                        autoCorrect="off"
                        required
                        value={form.data.email}
                        onChange={(event) => form.setData('email', event.target.value)}
                        {...control}
                    />
                )}
            </Field>
            <Button type="submit" disabled={form.processing || form.data.email.trim() === ''}>
                {t('codeSend')}
                <ArrowRight className="rtl:rotate-180" aria-hidden={true} />
            </Button>
        </form>
    );
}

function CodeStep({ email, onRestart }: { email: string; onRestart: () => void }) {
    const t = useTranslations('auth');
    const form = useForm({ email, code: '' });

    const submit = (event: FormEvent) => {
        event.preventDefault();
        form.post('/login/code/sign-in', {
            preserveState: true,
            preserveScroll: true,
            onError: () => form.setData('code', ''),
        });
    };

    return (
        <form className="grid gap-5" onSubmit={submit}>
            <p role="status" className="text-sm text-text-muted">
                {t('codeSent', { email })}
            </p>
            <Field label={t('code')} error={form.errors.code ? t('codeWrong') : undefined}>
                {(control) => (
                    <Input
                        dir="ltr"
                        inputMode="numeric"
                        autoComplete="one-time-code"
                        pattern="[0-9]{6}"
                        maxLength={6}
                        required
                        autoFocus={true}
                        value={form.data.code}
                        onChange={(event) => form.setData('code', event.target.value.replace(/\D/gu, ''))}
                        className="text-center font-mono tracking-[0.4em]"
                        {...control}
                    />
                )}
            </Field>
            <Button type="submit" disabled={form.processing || form.data.code.length !== 6}>
                {t('login')}
                <ArrowRight className="rtl:rotate-180" aria-hidden={true} />
            </Button>
            <Button variant="ghost" onClick={onRestart}>
                {t('useAnotherEmail')}
            </Button>
        </form>
    );
}
