import { router } from '@inertiajs/react';
import { Plus } from 'lucide-react';
import { useState } from 'react';
import { useTranslations } from 'use-intl';

import { Button } from '@/components/Button';
import { useWrite } from './write';

type Props = { running?: boolean; onQueued?: () => void };

export function CreateBackup({ running, onQueued }: Props) {
    const t = useTranslations('admin');
    const { send, pending } = useWrite();
    const [failed, setFailed] = useState(false);

    function queue() {
        setFailed(false);
        send({
            url: '/admin/backups',
            method: 'post',
            done: onQueued ?? (() => router.visit('/admin/backups')),
            fail: () => setFailed(true),
        });
    }

    return (
        <div className="grid max-w-full gap-2">
            <Button className="create-action h-10" disabled={pending || running} aria-busy={pending} onClick={queue}>
                <Plus aria-hidden />
                <span>{t('createBackup')}</span>
            </Button>
            {failed && (
                <p role="alert" className="text-sm text-danger">
                    {t('backupRequestFailed')}
                </p>
            )}
        </div>
    );
}
