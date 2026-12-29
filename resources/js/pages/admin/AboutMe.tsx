import { Form } from '@inertiajs/react';
import { useState } from 'react';
import { useTranslations } from 'use-intl';

import { Button } from '@/components/Button';
import { Textarea } from '@/components/Textarea';

const MAX_ABOUT_ME = 300;

/** ASST-B13: sent to the AI with every message, so it is kept short and says so. */
export function AboutMe({ saved, name }: { saved: string; name: string }) {
    const t = useTranslations('assistant');
    const c = useTranslations('common');
    const errors = useTranslations('errors');
    const [text, setText] = useState(() => saved || t('aboutMeStart', { name }).slice(0, MAX_ABOUT_ME));

    return (
        <Form
            action="/account/preferences"
            method="put"
            // Unsaved words in the page's other boxes stay as they are.
            options={{ only: ['about_me'], preserveState: true, preserveScroll: true }}
        >
            {({ errors: failed, processing }) => (
                <div className="grid gap-2">
                    <input type="hidden" name="key" value="user.about_me" />
                    <Textarea
                        name="value"
                        dir="auto"
                        rows={4}
                        maxLength={MAX_ABOUT_ME}
                        aria-label={t('aboutMe')}
                        aria-describedby="about-me-hint"
                        value={text}
                        onChange={(event) => setText(event.target.value)}
                    />
                    <p id="about-me-hint" className="text-xs leading-relaxed text-text-muted">
                        {t('aboutMeHint')}
                    </p>
                    {failed.value && (
                        <p role="alert" className="text-xs text-danger">
                            {errors('validation_failed')}
                        </p>
                    )}
                    <div className="flex items-center justify-between gap-2">
                        <span dir="ltr" className="text-xs text-text-muted tabular-nums">
                            {text.length} / {MAX_ABOUT_ME}
                        </span>
                        <Button type="submit" size="sm" disabled={processing || text.trim() === saved}>
                            {processing ? c('saving') : c('save')}
                        </Button>
                    </div>
                </div>
            )}
        </Form>
    );
}
