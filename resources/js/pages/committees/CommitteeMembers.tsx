import { Form } from '@inertiajs/react';
import { Plus, Trash2 } from 'lucide-react';
import { useMemo, useState } from 'react';
import { useTranslations } from 'use-intl';

import { Avatar } from '@/components/Avatar';
import { Button } from '@/components/Button';
import { ChoiceSelect } from '@/components/ChoiceSelect';
import { Input } from '@/components/Input';
import { Popover, PopoverContent, PopoverTrigger } from '@/components/Popover';
import { RecordSection } from '@/components/RecordSection';
import { useNotice } from '@/components/Toast';
import { markListStale, recordFormOptions } from '@/entity/adapter/stale-list';
import { SaveError, useAction } from '@/entity/adapter/useAction';
import { useCount } from '@/lib/format';

import { memberRoles, type CommitteeMember, type CommitteeMemberRole, type CommitteeRecord } from './types';

type Props = {
    committee: CommitteeRecord;
    readOnly: boolean;
};

const roleKey: Record<CommitteeMemberRole, string> = {
    chair: 'roleChair',
    vice_chair: 'roleViceChair',
    secretary: 'roleSecretary',
    member: 'roleMember',
    observer: 'roleObserver',
};

export function CommitteeMembers({ committee, readOnly }: Props) {
    const t = useTranslations('committees');
    const common = useTranslations('common');
    const act = useAction('committees');
    const notice = useNotice();
    const count = useCount();
    const members = committee.members ?? [];

    const updateMember = async (member: CommitteeMember, patch: Record<string, unknown>) => {
        try {
            await act('patch', `/committees/${committee.id}/members/${member.id}`, {
                revision: member.revision,
                ...patch,
            });
            return true;
        } catch (error) {
            if (error instanceof SaveError && error.fields.name === 'duplicate') {
                notice(t('duplicateMember'));
            } else {
                notice(common('error'));
            }
            return false;
        }
    };

    const removeMember = async (member: CommitteeMember) => {
        try {
            await act('delete', `/committees/${committee.id}/members/${member.id}`);
        } catch {
            notice(common('error'));
        }
    };

    return (
        <RecordSection
            ruled={true}
            title={t('members')}
            aside={
                <>
                    {members.length > 0 && (
                        <span className="rounded-md bg-text/8 px-1.5 py-px text-[0.6875rem] font-medium tabular-nums">
                            {count(members.length)}
                        </span>
                    )}
                    {!readOnly && (
                        <span className="ms-auto">
                            <AddMemberPopover committeeId={committee.id} />
                        </span>
                    )}
                </>
            }
        >
            {members.length === 0 ? (
                <p className="px-2 text-sm text-text-muted">{t('noMembers')}</p>
            ) : (
                <ul className="grid min-w-0 divide-y divide-text/[0.06] overflow-hidden rounded-2xl bg-text/[0.03] ring-1 ring-text/[0.08]">
                    {members.map((member) => (
                        <MemberRow
                            key={member.id}
                            member={member}
                            readOnly={readOnly}
                            onUpdate={(patch) => updateMember(member, patch)}
                            onRemove={() => removeMember(member)}
                        />
                    ))}
                </ul>
            )}
        </RecordSection>
    );
}

function AddMemberPopover({ committeeId }: { committeeId: string }) {
    const t = useTranslations('committees');
    const common = useTranslations('common');
    const [open, setOpen] = useState(false);
    const [name, setName] = useState('');
    const [role, setRole] = useState<CommitteeMemberRole>('member');

    const reset = () => {
        setName('');
        setRole('member');
    };

    const roleItems = useMemo(
        () => memberRoles.map((value) => ({ value, text: t(roleKey[value]), label: t(roleKey[value]) })),
        [t],
    );

    return (
        <Popover
            open={open}
            onOpenChange={(next) => {
                setOpen(next);
                if (!next) {
                    reset();
                }
            }}
        >
            <PopoverTrigger
                render={
                    <button
                        type="button"
                        className="press inline-flex items-center gap-1 rounded-full px-2 py-0.5 text-xs font-normal text-text-muted outline-none transition-colors hover:bg-text/8 hover:text-text focus-visible:ring-3 focus-visible:ring-ring/50"
                    />
                }
            >
                <Plus aria-hidden={true} className="size-3.5" />
                {t('addMember')}
            </PopoverTrigger>
            <PopoverContent className="w-72">
                <Form
                    action={`/committees/${committeeId}/members`}
                    method="post"
                    className="grid gap-3"
                    options={recordFormOptions('committees')}
                    onBefore={() => Boolean(name.trim())}
                    onSuccess={() => {
                        markListStale();
                        reset();
                        setOpen(false);
                    }}
                >
                    {({ errors, processing }) => (
                        <>
                            <p className="text-xs font-semibold text-text-muted">{t('addMember')}</p>
                            <div className="grid gap-1.5">
                                <span className="text-xs text-text-muted">{t('memberName')}</span>
                                <Input
                                    name="name"
                                    maxLength={500}
                                    aria-label={t('memberName')}
                                    dir="auto"
                                    value={name}
                                    onChange={(event) => setName(event.target.value)}
                                    placeholder={t('memberNamePlaceholder')}
                                    required
                                />
                            </div>
                            <div className="grid gap-1.5">
                                <span className="text-xs text-text-muted">{t('memberRole')}</span>
                                <ChoiceSelect
                                    name="role"
                                    label={t('memberRole')}
                                    value={role}
                                    items={roleItems}
                                    onChange={setRole}
                                    size="sm"
                                />
                            </div>
                            {Object.keys(errors).length > 0 && (
                                <p role="alert" className="text-xs text-danger">
                                    {errors.name === 'duplicate' ? t('duplicateMember') : common('error')}
                                </p>
                            )}
                            <div className="flex justify-end gap-2">
                                <Button
                                    type="button"
                                    size="sm"
                                    variant="ghost"
                                    onClick={() => {
                                        reset();
                                        setOpen(false);
                                    }}
                                >
                                    {common('cancel')}
                                </Button>
                                <Button type="submit" size="sm" disabled={!name.trim() || processing}>
                                    {processing ? common('saving') : t('addMember')}
                                </Button>
                            </div>
                        </>
                    )}
                </Form>
            </PopoverContent>
        </Popover>
    );
}

function MemberRow({
    member,
    readOnly,
    onUpdate,
    onRemove,
}: {
    member: CommitteeMember;
    readOnly: boolean;
    onUpdate: (patch: Record<string, unknown>) => Promise<boolean>;
    onRemove: () => Promise<void>;
}) {
    const t = useTranslations('committees');

    const roleItems = useMemo(
        () => memberRoles.map((value) => ({ value, text: t(roleKey[value]), label: t(roleKey[value]) })),
        [t],
    );

    return (
        <li className="flex min-w-0 flex-wrap items-center gap-2.5 px-3 py-2 text-sm">
            <div className="flex min-w-0 flex-1 items-center gap-2.5">
                <Avatar name={member.name} size="sm" />
                <bdi className="min-w-0 flex-1 truncate text-[0.8125rem] font-medium">{member.name}</bdi>
            </div>
            <div className="flex shrink-0 items-center gap-1.5">
                {readOnly ? (
                    <span className="rounded-full bg-text/[0.06] px-2 py-0.5 text-[0.6875rem] font-medium text-text-muted">
                        {t(roleKey[member.role])}
                    </span>
                ) : (
                    <ChoiceSelect
                        label={t('memberRole')}
                        value={member.role}
                        items={roleItems}
                        onChange={(role) => onUpdate({ role })}
                        size="sm"
                    />
                )}
                {!readOnly && (
                    <button
                        type="button"
                        aria-label={t('removeMember', { name: member.name })}
                        title={t('removeMember', { name: member.name })}
                        onClick={onRemove}
                        className="press inline-flex size-7 items-center justify-center rounded-full text-text-muted outline-none transition-colors hover:bg-danger/10 hover:text-danger focus-visible:ring-3 focus-visible:ring-ring/50"
                    >
                        <Trash2 className="size-3.5" aria-hidden={true} />
                    </button>
                )}
            </div>
        </li>
    );
}
