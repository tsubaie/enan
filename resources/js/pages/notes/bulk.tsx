import { Form } from '@inertiajs/react';
import { useState } from 'react';
import { useTranslations } from 'use-intl';

import { Button } from '@/components/Button';
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogTitle } from '@/components/Dialog';
import { ErrorPanel } from '@/components/ErrorPanel';
import { Field } from '@/components/Field';
import { Input } from '@/components/Input';
import { useAction } from '@/entity/adapter/useAction';
import type { BulkAction } from '@/entity/core/types';

import type { Note } from './types';

// NOTES-B12: the bulk bar archives the chosen notes after a confirmation, or adds one tag to them.
export function useNoteBulkActions(): BulkAction<Note>[] {
    const t = useTranslations('notes');
    const act = useAction('notes');

    return [
        {
            id: 'archive',
            label: t('archive'),
            enabled: (notes) => notes.some((note) => !note.archived_at),
            confirm: { title: t('archiveSelected'), description: t('archiveSelectedDescription') },
            run: (notes) => act('post', '/notes/archives', { ids: notes.map((note) => note.id) }),
        },
        {
            id: 'tag',
            label: t('addTag'),
            render: (notes, finish) => <TagDialog notes={notes} finish={finish} />,
        },
    ];
}

function TagDialog({ notes, finish }: { notes: Note[]; finish: (clear: boolean) => void }) {
    const t = useTranslations('notes');
    const common = useTranslations('common');
    const errors = useTranslations('errors');
    // The server's refusal: the titles of the notes that have no room for another tag.
    const [refused, setRefused] = useState<string[]>([]);

    return (
        <Dialog open={true} onOpenChange={(next) => !next && finish(false)}>
            <DialogContent closeLabel={common('close')}>
                <DialogTitle>{t('addTag')}</DialogTitle>
                <DialogDescription>{t('addTagDescription', { count: notes.length })}</DialogDescription>
                <Form
                    action="/notes/tags"
                    method="post"
                    className="grid gap-4"
                    noValidate
                    options={{ preserveScroll: true }}
                    transform={(data) => ({ tag: String(data.tag ?? '').trim(), ids: notes.map((note) => note.id) })}
                    onStart={() => setRefused([])}
                    // Flashed data arrives before the errors it explains.
                    onFlash={(flash) => setRefused(Array.isArray(flash.refused) ? flash.refused.map(String) : [])}
                    onSuccess={() => finish(true)}
                >
                    {({ errors: failed, processing }) => (
                        <>
                            <Field
                                label={t('tagName')}
                                error={failed.tag && refused.length === 0 ? errors('validation_failed') : undefined}
                            >
                                {(control) => <Input {...control} name="tag" maxLength={50} autoFocus={true} />}
                            </Field>
                            {(refused.length > 0 || failed.ids) && (
                                <ErrorPanel>
                                    {refused.length > 0 ? t('tagRefused') : errors('validation_failed')}
                                    <span className="mt-1 block whitespace-pre-line">{refused.join('\n')}</span>
                                </ErrorPanel>
                            )}
                            <DialogFooter>
                                <Button variant="ghost" onClick={() => finish(false)}>
                                    {common('cancel')}
                                </Button>
                                <Button type="submit" disabled={processing}>
                                    {t('addTag')}
                                </Button>
                            </DialogFooter>
                        </>
                    )}
                </Form>
            </DialogContent>
        </Dialog>
    );
}
