import { Form, Head, Link } from '@inertiajs/react';
import { ArrowRight } from 'lucide-react';
import type { ReactNode } from 'react';
import { useTranslations } from 'use-intl';

import { Button } from '@/components/Button';
import { Field } from '@/components/Field';
import { Input } from '@/components/Input';
import { AuthFrame } from '@/layouts/AuthFrame';

export default function TwoFactorChallenge() {
    const t = useTranslations('auth');
    const errors = useTranslations('errors');

    const message = (error: string | undefined) =>
        error === 'rate_limited' ? errors('rate_limited') : error ? t('twoFactorWrong') : undefined;

    return (
        <>
            <Head title={t('twoFactorTitle')} />
            <div className="mb-6">
                <h1 className="text-2xl leading-relaxed font-semibold ltr:tracking-tight">{t('twoFactorTitle')}</h1>
                <p className="mt-2 text-sm text-text-muted">{t('twoFactorDescription')}</p>
            </div>
            <Form
                action="/two-factor-challenge"
                method="post"
                className="grid gap-5"
                options={{ preserveScroll: true }}
                transform={(data) => ({
                    ...data,
                    code: String(data.code ?? '').trim(),
                })}
                resetOnError={['code']}
            >
                {({ errors: failed, processing }) => (
                    <>
                        <Field label={t('twoFactorCode')} error={message(failed.code)}>
                            {(control) => (
                                <>
                                    <Input
                                        name="code"
                                        type="text"
                                        inputMode="text"
                                        dir="ltr"
                                        autoComplete="one-time-code"
                                        autoCapitalize="none"
                                        autoCorrect="off"
                                        spellCheck={false}
                                        autoFocus
                                        required
                                        className="font-mono tracking-wider"
                                        {...control}
                                    />
                                    <span className="text-xs text-text-muted">{t('twoFactorCodeHint')}</span>
                                </>
                            )}
                        </Field>
                        <Button type="submit" disabled={processing}>
                            {t('twoFactorSubmit')}
                            <ArrowRight className="rtl:rotate-180" aria-hidden={true} />
                        </Button>
                    </>
                )}
            </Form>
            <p className="mt-5 text-center text-xs">
                <Link href="/login" className="text-text-muted underline-offset-4 hover:text-text hover:underline">
                    {t('twoFactorBackToLogin')}
                </Link>
            </p>
        </>
    );
}

TwoFactorChallenge.layout = (page: ReactNode) => <AuthFrame>{page}</AuthFrame>;
