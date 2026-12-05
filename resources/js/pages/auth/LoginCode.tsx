import { Form, Head, Link } from '@inertiajs/react';
import { ArrowRight } from 'lucide-react';
import { useRef, useState, type ReactNode } from 'react';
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
    const [ready, setReady] = useState(false);
    const sentTo = useRef('');

    const message = (error: string | undefined) =>
        error === 'rate_limited' ? errors('rate_limited') : error ? t('emailInvalid') : undefined;

    return (
        <Form
            action="/login/code"
            method="post"
            className="grid gap-5"
            noValidate
            options={{ preserveState: true, preserveScroll: true }}
            transform={(data) => {
                sentTo.current = String(data.email ?? '')
                    .trim()
                    .toLowerCase();
                return { email: sentTo.current };
            }}
            onSuccess={() => onSent(sentTo.current)}
            onInput={(event) => setReady(event.currentTarget.checkValidity())}
        >
            {({ errors: failed, processing }) => (
                <>
                    <Field label={t('email')} error={message(failed.email)}>
                        {(control) => (
                            <Input
                                name="email"
                                type="email"
                                autoComplete="username"
                                autoCapitalize="none"
                                autoCorrect="off"
                                required
                                {...control}
                            />
                        )}
                    </Field>
                    <Button type="submit" disabled={processing || !ready}>
                        {t('codeSend')}
                        <ArrowRight className="rtl:rotate-180" aria-hidden={true} />
                    </Button>
                </>
            )}
        </Form>
    );
}

function CodeStep({ email, onRestart }: { email: string; onRestart: () => void }) {
    const t = useTranslations('auth');
    const [ready, setReady] = useState(false);

    return (
        <Form
            action="/login/code/sign-in"
            method="post"
            className="grid gap-5"
            noValidate
            options={{ preserveState: true, preserveScroll: true }}
            resetOnError={['code']}
            onError={() => setReady(false)}
            onInput={(event) => setReady(event.currentTarget.checkValidity())}
        >
            {({ errors: failed, processing }) => (
                <>
                    <input type="hidden" name="email" value={email} />
                    <p role="status" className="text-sm text-text-muted">
                        {t('codeSent', { email })}
                    </p>
                    <Field label={t('code')} error={failed.code ? t('codeWrong') : undefined}>
                        {(control) => (
                            <Input
                                name="code"
                                dir="ltr"
                                inputMode="numeric"
                                autoComplete="one-time-code"
                                pattern="[0-9]{6}"
                                maxLength={6}
                                required
                                autoFocus={true}
                                // Only digits are kept, so a pasted "123 456" still fits.
                                onInput={(event) => {
                                    event.currentTarget.value = event.currentTarget.value.replace(/\D/gu, '');
                                }}
                                className="text-center font-mono tracking-[0.4em]"
                                {...control}
                            />
                        )}
                    </Field>
                    <Button type="submit" disabled={processing || !ready}>
                        {t('login')}
                        <ArrowRight className="rtl:rotate-180" aria-hidden={true} />
                    </Button>
                    <Button variant="ghost" onClick={onRestart}>
                        {t('useAnotherEmail')}
                    </Button>
                </>
            )}
        </Form>
    );
}
