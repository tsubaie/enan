import { Form, Head, Link } from '@inertiajs/react';
import { ArrowRight, Mail } from 'lucide-react';
import { useState, type ReactNode } from 'react';
import { useTranslations } from 'use-intl';

import { Button } from '@/components/Button';
import { Field } from '@/components/Field';
import { Input } from '@/components/Input';
import { AuthFrame } from '@/layouts/AuthFrame';

// Ported from Enan's password sign-in with its other ways in below it (OtherMethods). The server
// answers a wrong email and a wrong password the same way.
export default function Login() {
    const t = useTranslations('auth');
    const errors = useTranslations('errors');
    // The button waits for a well-formed email and a password; the form itself knows when it has them...
    const [ready, setReady] = useState(false);

    const message = (error: string | undefined) =>
        error === 'rate_limited'
            ? errors('rate_limited')
            : error === 'credentials_wrong'
              ? t('credentialsWrong')
              : error
                ? t('emailInvalid')
                : undefined;

    return (
        <>
            <Head title={t('loginTitle')} />
            <div className="mb-6">
                <h1 className="text-2xl font-semibold tracking-tight">{t('loginTitle')}</h1>
                <p className="mt-2 text-sm text-text-muted">{t('loginDescription')}</p>
            </div>
            <Form
                action="/login"
                method="post"
                className="grid gap-5"
                noValidate
                options={{ preserveScroll: true }}
                transform={(data) => ({
                    ...data,
                    email: String(data.email ?? '')
                        .trim()
                        .toLowerCase(),
                })}
                resetOnError={['password']}
                onError={() => setReady(false)}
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
                        <Field label={t('password')}>
                            {(control) => (
                                <Input
                                    name="password"
                                    type="password"
                                    autoComplete="current-password"
                                    required
                                    {...control}
                                />
                            )}
                        </Field>
                        <Button type="submit" disabled={processing || !ready}>
                            {t('login')}
                            <ArrowRight className="rtl:rotate-180" aria-hidden={true} />
                        </Button>
                    </>
                )}
            </Form>
            <div className="mt-5 grid gap-3">
                <p className="flex items-center gap-3 text-xs text-text-muted before:h-px before:flex-1 before:bg-border after:h-px after:flex-1 after:bg-border">
                    {t('or')}
                </p>
                <Link
                    href="/login/code"
                    className="inline-flex h-9 items-center justify-center gap-1.5 rounded-full bg-muted px-3 text-sm transition-colors outline-none hover:bg-[var(--nav-hover)] focus-visible:ring-3 focus-visible:ring-ring/50"
                >
                    <Mail className="size-4" aria-hidden={true} />
                    {t('codeLink')}
                </Link>
            </div>
        </>
    );
}

Login.layout = (page: ReactNode) => <AuthFrame>{page}</AuthFrame>;
