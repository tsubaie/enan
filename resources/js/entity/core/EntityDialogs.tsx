import { useState } from 'react';
import { useTranslations } from 'use-intl';

import { Button } from '@/components/Button';
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogTitle } from '@/components/Dialog';
import { Input } from '@/components/Input';

type DeleteProps = {
    open: boolean;
    pending: boolean;
    /** The question and what follows it, when they are not about one record. */
    title?: string;
    description?: string;
    cancel: () => void;
    /** Called with the reason the reader gave, or null. */
    confirm: (reason: string | null) => void;
};

// EP-B36a, ADR 0085: the one confirm-and-reason dialog every delete goes through. It collects a
// reason and calls back; it knows nothing about the record.
export function EntityDeleteDialog({ open, pending, title, description, cancel, confirm }: DeleteProps) {
    const t = useTranslations('common');
    const [reason, setReason] = useState('');

    return (
        <Dialog open={open} onOpenChange={(next) => !next && cancel()}>
            <DialogContent closeLabel={t('close')}>
                <DialogTitle>{title ?? t('deleteTitle')}</DialogTitle>
                <DialogDescription>{description ?? t('deleteDescription')}</DialogDescription>
                <form
                    className="grid gap-4"
                    onSubmit={(event) => {
                        event.preventDefault();
                        confirm(reason.trim() || null);
                    }}
                >
                    <Input
                        maxLength={1000}
                        aria-label={t('deleteReason')}
                        placeholder={t('deleteReason')}
                        value={reason}
                        onChange={(event) => setReason(event.target.value)}
                    />
                    <DialogFooter>
                        <Button variant="outline" onClick={cancel}>
                            {t('cancel')}
                        </Button>
                        <Button type="submit" disabled={pending}>
                            {t('delete')}
                        </Button>
                    </DialogFooter>
                </form>
            </DialogContent>
        </Dialog>
    );
}

type UnsavedProps = { open: boolean; cancel: () => void; retry: () => void; discard: () => void };

/** EP-B11: leaving with a save that failed asks whether to try it again or let it go. */
export function EntityUnsavedDialog({ open, cancel, retry, discard }: UnsavedProps) {
    const t = useTranslations('common');

    return (
        <Dialog open={open} onOpenChange={(next) => !next && cancel()}>
            <DialogContent closeLabel={t('close')}>
                <DialogTitle>{t('saveFailed')}</DialogTitle>
                <DialogDescription>{t('unsaved')}</DialogDescription>
                <DialogFooter>
                    <Button variant="outline" onClick={discard}>
                        {t('discard')}
                    </Button>
                    <Button onClick={retry}>{t('retry')}</Button>
                </DialogFooter>
            </DialogContent>
        </Dialog>
    );
}
