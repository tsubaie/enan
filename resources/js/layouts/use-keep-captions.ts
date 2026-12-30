import { useWrite } from '@/pages/admin/write';

/** ASST-C03: whether a voice call shows what is said is each member's own choice, kept for their next call. */
export function useKeepCaptions() {
    const { send } = useWrite();

    return (shown: boolean) =>
        send({
            url: '/account/preferences',
            method: 'put',
            data: { key: 'user.assistant_captions', value: shown ? 'shown' : 'hidden' },
        });
}
