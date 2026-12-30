import { Form, Head } from '@inertiajs/react';
import type { ReactNode } from 'react';
import { useTranslations } from 'use-intl';

import { Button } from '@/components/Button';
import { AuthFrame } from '@/layouts/AuthFrame';

type Asked = { member: string; name: string; email: string; code_challenge: string; state: string };

/** MOBILE-B07: the member decides whether the app on this phone continues as them. Null: there is nothing to answer. */
export default function Authorize({ asked }: { asked: Asked | null }) {
    const t = useTranslations('auth');
    const c = useTranslations('common');

    if (!asked) {
        return (
            <>
                <Head title={t('appGone')} />
                <h1 className="text-2xl leading-relaxed font-semibold ltr:tracking-tight">{t('appGone')}</h1>
                <p className="mt-2 text-sm text-text-muted">{t('appGoneHint')}</p>
            </>
        );
    }

    return (
        <>
            <Head title={t('appTitle')} />
            <h1 className="text-2xl leading-relaxed font-semibold ltr:tracking-tight">{t('appTitle')}</h1>
            <p className="mt-2 text-sm text-text-muted">{t('appHint')}</p>
            <div className="my-6 rounded-xl bg-text/[0.05] p-3.5 text-sm">
                <p className="text-xs text-text-muted">{t('appSignedInAs')}</p>
                <p className="mt-1 font-medium break-words text-text">
                    <bdi>{asked.name}</bdi>
                </p>
                <p className="text-start text-xs break-all text-text-muted">
                    <bdi dir="ltr">{asked.email}</bdi>
                </p>
            </div>
            <Form action="/app/authorize" method="post" className="grid gap-2.5">
                {({ processing }) => (
                    <>
                        <input type="hidden" name="member" value={asked.member} />
                        <input type="hidden" name="code_challenge" value={asked.code_challenge} />
                        <input type="hidden" name="state" value={asked.state} />
                        <Button type="submit" name="decision" value="continue" disabled={processing}>
                            {t('appContinue')}
                        </Button>
                        <Button type="submit" name="decision" value="switch" variant="outline" disabled={processing}>
                            {t('appSwitch')}
                        </Button>
                        <Button type="submit" name="decision" value="cancel" variant="ghost" disabled={processing}>
                            {c('cancel')}
                        </Button>
                    </>
                )}
            </Form>
        </>
    );
}

Authorize.layout = (page: ReactNode) => <AuthFrame>{page}</AuthFrame>;
