import { Form, Head } from '@inertiajs/react';
import { ArrowRight } from 'lucide-react';
import { useState, type ReactNode } from 'react';
import { useTranslations } from 'use-intl';

import { Button } from '@/components/Button';
import { ChoiceSelect } from '@/components/ChoiceSelect';
import { ErrorPanel } from '@/components/ErrorPanel';
import { Field } from '@/components/Field';
import { Input } from '@/components/Input';
import { AuthFrame } from '@/layouts/AuthFrame';

// ADMIN-B01, ported from Enan's setup form: the token from the server's log, then the first
// administrator and the workspace they are setting up.
export default function Setup() {
    const t = useTranslations('auth');
    const admin = useTranslations('admin');
    const errors = useTranslations('errors');
    const [locale, setLocale] = useState<'en' | 'ar'>('en');
    const refusal = (failed: Record<string, string>) =>
        failed.setup_token === 'setup_token_wrong'
            ? errors('setup_token_wrong')
            : failed.setup_token === 'already_set_up'
              ? errors('forbidden')
              : Object.keys(failed).length > 0
                ? errors('validation_failed')
                : null;

    return (
        <>
            <Head title={t('setupTitle')} />
            <div className="mb-6">
                <h1 className="text-2xl leading-relaxed font-semibold ltr:tracking-tight">{t('setupTitle')}</h1>
                <p className="mt-2 text-sm text-text-muted">{t('setupDescription')}</p>
            </div>
            <Form action="/setup" method="post" className="grid gap-5" options={{ preserveScroll: true }}>
                {({ errors: failed, processing }) => (
                    <>
                        <Field label={t('token')}>
                            {(control) => (
                                <>
                                    <Input name="setup_token" dir="ltr" autoComplete="off" required {...control} />
                                    <span className="text-xs text-text-muted">{t('tokenHelp')}</span>
                                </>
                            )}
                        </Field>
                        <Field label={t('name')}>
                            {(control) => <Input name="name" autoComplete="name" required {...control} />}
                        </Field>
                        <Field label={t('workspaceName')}>
                            {(control) => <Input name="workspace_name" required {...control} />}
                        </Field>
                        <Field label={t('timezone')}>
                            {(control) => (
                                <Input
                                    name="timezone"
                                    dir="ltr"
                                    required
                                    defaultValue={Intl.DateTimeFormat().resolvedOptions().timeZone}
                                    {...control}
                                />
                            )}
                        </Field>
                        <Field label={t('principalName')}>
                            {(control) => <Input name="principal_name" {...control} />}
                        </Field>
                        <Field label={t('language')}>
                            {(control) => (
                                <ChoiceSelect
                                    id={control.id}
                                    name="locale"
                                    label={t('language')}
                                    value={locale}
                                    items={[
                                        { value: 'en', text: 'English', label: admin('languageEnglish') },
                                        { value: 'ar', text: 'العربية', label: admin('languageArabic') },
                                    ]}
                                    onChange={setLocale}
                                />
                            )}
                        </Field>
                        <Field label={t('email')}>
                            {(control) => (
                                <Input name="email" type="email" autoComplete="username" required {...control} />
                            )}
                        </Field>
                        <Field label={t('password')}>
                            {(control) => (
                                <>
                                    <Input
                                        name="password"
                                        type="password"
                                        autoComplete="new-password"
                                        required
                                        minLength={12}
                                        {...control}
                                    />
                                    <span className="text-xs text-text-muted">{t('passwordHelp')}</span>
                                </>
                            )}
                        </Field>
                        {refusal(failed) && <ErrorPanel>{refusal(failed)}</ErrorPanel>}
                        <Button type="submit" disabled={processing}>
                            {t('setup')}
                            <ArrowRight className="rtl:rotate-180" aria-hidden={true} />
                        </Button>
                    </>
                )}
            </Form>
        </>
    );
}

Setup.layout = (page: ReactNode) => <AuthFrame>{page}</AuthFrame>;
