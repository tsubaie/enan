import { useTranslations } from 'use-intl';

import { useNotice } from '@/components/Toast';

import type { Comment } from '../core/types';
import { useAction } from './useAction';

// EP-B53: what a record hands to EntityComments. `kind` is the record's name in the comments
// table (`task`, `person`). A write that fails is said once, here; the part that asked keeps its state.
export function useComments(kind: string, id: string, listProp: string) {
    const common = useTranslations('common');
    const act = useAction(listProp);
    const notice = useNotice();
    const told = (write: Promise<void>) =>
        write.catch((error: unknown) => {
            notice(common('error'));

            throw error;
        });

    return {
        submit: (body: string) => told(act('post', '/comments', { entity_type: kind, entity_id: id, body })),
        like: (comment: Comment, on: boolean) => told(act(on ? 'post' : 'delete', `/comments/${comment.id}/like`)),
        pin: (comment: Comment, on: boolean) => told(act(on ? 'post' : 'delete', `/comments/${comment.id}/pin`)),
        remove: (comment: Comment) => told(act('delete', `/comments/${comment.id}`)),
    };
}
