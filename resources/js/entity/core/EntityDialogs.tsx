import { useTranslations } from 'use-intl';

import { Button } from '@/components/Button';
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogTitle } from '@/components/Dialog';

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
