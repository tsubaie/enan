import { useUndoToast } from '@/components/Toast';

import { reloadList } from './stale-list';
import { write } from './write';

type Options = {
    /** Where a delete operation is posted; one is undone at its id under it. */
    url: string;
    listProp: string;
    toast: { message: string; undo: string; failed: string };
};

// EP-B21, EP-B36a: the bulk bar's "Move to trash". One operation removes every selected record, so
// one Undo brings exactly those back.
export function useBulkRemove({ url, listProp, toast }: Options) {
    const offerUndo = useUndoToast();

    return async (ids: string[], reason: string | null) => {
        const op = crypto.randomUUID();

        await write('post', url, { op, reason, ids }, ['counts']);
        reloadList(listProp);

        offerUndo({
            message: toast.message,
            labels: { undo: toast.undo, failed: toast.failed },
            undo: async () => {
                await write('delete', `${url}/${op}`, {}, ['counts']);
                reloadList(listProp);
            },
        });
    };
}
