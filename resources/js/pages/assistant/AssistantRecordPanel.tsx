import { router } from '@inertiajs/react';
import { ExternalLink } from 'lucide-react';
import { useEffect, useRef } from 'react';
import { useTranslations } from 'use-intl';

import { MenuItem } from '@/components/Menu';
import type { Mentionable } from '@/components/markdown/mentions';
import { RecordPanel } from '@/entity/adapter/EntityPage';
import type { Leave } from '@/entity/adapter/useRecord';
import { EntityDetailSkeleton, EntityNotFound } from '@/entity/core/EntityStates';
import { useSheetDismiss } from '@/entity/core/use-sheet-dismiss';
import { CommitteeDetail } from '@/pages/committees/CommitteeDetail';
import type { CommitteeChoice, CommitteePatch, CommitteeRecord } from '@/pages/committees/types';
import { KpiDetail } from '@/pages/kpis/KpiDetail';
import type { KpiPatch, KpiRecord, ObjectiveOption } from '@/pages/kpis/types';
import { NoteArchiveItem, NoteDetail } from '@/pages/notes/NoteDetail';
import type { NotePatch, NotePerson, NoteRecord } from '@/pages/notes/types';
import { PersonDetail } from '@/pages/people/PersonDetail';
import type { PersonPatch, PersonRecord } from '@/pages/people/types';
import { TaskCloseItem, TaskDetail } from '@/pages/tasks/TaskDetail';
import { TaskSnoozeButton } from '@/pages/tasks/TaskSnooze';
import { isReadOnly as isTaskReadOnly, type Assignee, type TaskPatch, type TaskRecord } from '@/pages/tasks/types';

export type AssistantPanelKind = 'kpi' | 'task' | 'note' | 'committee' | 'person';

export type AssistantPanelContext = {
    assignees: Assignee[];
    objectives: ObjectiveOption[];
    committees: CommitteeChoice[];
    note_people: NotePerson[];
    tags: string[];
    mentionable: Mentionable[];
};

type Props = {
    open: boolean;
    panelKey: string | null;
    loading: boolean;
    desktop: boolean;
    detailType: AssistantPanelKind | null;
    detail: Record<string, unknown> | null;
    context: AssistantPanelContext | null;
    attachableTasks?: { id: string; title: string }[] | undefined;
    today: string;
    me?: string | undefined;
    close: () => void;
};

const MODULE_BY_TYPE: Record<AssistantPanelKind, string> = {
    kpi: 'kpis',
    task: 'tasks',
    note: 'notes',
    committee: 'committees',
    person: 'people',
};

const passthrough: Leave = (action) => action();

/**
 * ASST-B07: Reuses each module's native slide-over detail page (`KpiDetail`, `TaskDetail`,
 * `NoteDetail`, `CommitteeDetail`, `PersonDetail`) directly over the assistant chat without
 * navigating away or duplicating any entity UI.
 */
export function AssistantRecordPanel({
    open,
    panelKey,
    loading,
    desktop,
    detailType,
    detail,
    context,
    attachableTasks,
    today,
    me,
    close,
}: Props) {
    const t = useTranslations();
    const sheet = useRef<HTMLElement>(null);
    const guard = useRef<Leave>(passthrough);

    const guardedClose = () => guard.current(close);
    const activeKey = open ? (panelKey ?? 'record') : null;

    useSheetDismiss(sheet, { key: activeKey, phone: !desktop, close: guardedClose });

    // Close the slide-over on Escape when focus isn't inside an open popover/dialog.
    useEffect(() => {
        if (!open) return;
        const onKeyDown = (event: KeyboardEvent) => {
            if (event.key !== 'Escape' || event.defaultPrevented) return;
            if (document.querySelector('[role="dialog"], [role="alertdialog"], [role="menu"], [role="listbox"]')) {
                return;
            }
            event.preventDefault();
            guardedClose();
        };
        window.addEventListener('keydown', onKeyDown);
        return () => window.removeEventListener('keydown', onKeyDown);
    });

    if (!open) return null;

    const module = detailType ? MODULE_BY_TYPE[detailType] : 'assistant';
    const ctx: AssistantPanelContext = context ?? {
        assignees: [],
        objectives: [],
        committees: [],
        note_people: [],
        tags: [],
        mentionable: [],
    };

    const fullPageMenuItem = (href: string) => (
        <MenuItem onClick={() => guard.current(() => router.visit(href))}>
            <ExternalLink aria-hidden={true} />
            {t('assistant.peekOpenFull')}
        </MenuItem>
    );

    const renderBody = () => {
        if (loading && !detail) {
            return <EntityDetailSkeleton />;
        }
        if (!detail || !detailType) {
            return <EntityNotFound close={close} />;
        }

        switch (detailType) {
            case 'kpi': {
                const kpi = detail as unknown as KpiRecord;
                return (
                    <RecordPanel<KpiRecord, KpiPatch>
                        key={`kpi:${kpi.id}`}
                        record={kpi}
                        name={kpi.name}
                        listProp="kpis"
                        url={`/kpis/${kpi.id}`}
                        deletedMessage={t('kpis.deletedToast')}
                        close={close}
                        back={null}
                        guard={guard}
                        readOnly={(item) => item.deleted_at !== null}
                        menu={() => fullPageMenuItem(`/kpis?panel=${kpi.id}`)}
                        render={(item, api) => (
                            <KpiDetail
                                kpi={item}
                                today={today}
                                people={ctx.assignees}
                                objectives={ctx.objectives}
                                api={api}
                                me={me}
                                mentionable={ctx.mentionable}
                            />
                        )}
                    />
                );
            }
            case 'task': {
                const task = detail as unknown as TaskRecord;
                return (
                    <RecordPanel<TaskRecord, TaskPatch>
                        key={`task:${task.id}`}
                        record={task}
                        name={task.title}
                        listProp="tasks"
                        url={`/tasks/${task.id}`}
                        deletedMessage={t('tasks.deletedToast')}
                        close={close}
                        back={null}
                        guard={guard}
                        readOnly={isTaskReadOnly}
                        actions={(item, api) => <TaskSnoozeButton task={item} today={today} api={api} />}
                        menu={(item, api) => (
                            <>
                                {fullPageMenuItem(`/tasks?panel=${item.id}`)}
                                <TaskCloseItem task={item} api={api} />
                            </>
                        )}
                        render={(item, api) => (
                            <TaskDetail
                                task={item}
                                today={today}
                                people={ctx.assignees}
                                committees={ctx.committees}
                                api={api}
                                me={me}
                                mentionable={ctx.mentionable}
                            />
                        )}
                    />
                );
            }
            case 'note': {
                const note = detail as unknown as NoteRecord;
                return (
                    <RecordPanel<NoteRecord, NotePatch>
                        key={`note:${note.id}`}
                        record={note}
                        name={note.title}
                        listProp="notes"
                        url={`/notes/${note.id}`}
                        deletedMessage={t('notes.deletedToast')}
                        close={close}
                        back={null}
                        guard={guard}
                        readOnly={(item) => item.deleted_at !== null}
                        menu={(item, api) => (
                            <>
                                {fullPageMenuItem(`/notes?panel=${item.id}`)}
                                <NoteArchiveItem note={item} api={api} />
                            </>
                        )}
                        render={(item, api) => (
                            <NoteDetail
                                note={item}
                                today={today}
                                tags={ctx.tags}
                                people={ctx.note_people}
                                committees={ctx.committees}
                                attachable={attachableTasks}
                                api={api}
                            />
                        )}
                    />
                );
            }
            case 'committee': {
                const committee = detail as unknown as CommitteeRecord;
                return (
                    <RecordPanel<CommitteeRecord, CommitteePatch>
                        key={`committee:${committee.id}`}
                        record={committee}
                        name={committee.name}
                        listProp="committees"
                        url={`/committees/${committee.id}`}
                        deletedMessage={t('committees.deletedToast')}
                        close={close}
                        back={null}
                        guard={guard}
                        readOnly={(item) => item.deleted_at !== null}
                        menu={(item) => fullPageMenuItem(`/committees?panel=${item.id}`)}
                        render={(item, api) => <CommitteeDetail committee={item} today={today} api={api} />}
                    />
                );
            }
            case 'person': {
                const person = detail as unknown as PersonRecord;
                return (
                    <RecordPanel<PersonRecord, PersonPatch>
                        key={`person:${person.id}`}
                        record={person}
                        name={person.full_name}
                        listProp="people"
                        url={`/people/${person.id}`}
                        deletedMessage={t('people.deletedToast')}
                        close={close}
                        back={null}
                        guard={guard}
                        readOnly={(item) => item.deleted_at !== null}
                        menu={(item) => fullPageMenuItem(`/people?panel=${item.id}`)}
                        render={(item, api) => (
                            <PersonDetail
                                person={item}
                                today={today}
                                tags={ctx.tags}
                                api={api}
                                me={me}
                                mentionable={ctx.mentionable}
                            />
                        )}
                    />
                );
            }
        }
    };

    return (
        <div data-module={module} className="entity-page-open contents">
            <button
                type="button"
                tabIndex={-1}
                aria-hidden={true}
                className="entity-backdrop fixed inset-0 z-[39] cursor-default lg:z-[29]"
                onClick={guardedClose}
            />
            <aside
                ref={sheet}
                key={activeKey}
                className="entity-detail flex min-w-0 flex-1 flex-col overflow-x-hidden overflow-y-auto *:shrink-0 overscroll-contain bg-surface lg:fixed lg:inset-y-3 lg:end-3 lg:z-30 lg:w-[clamp(480px,46%,880px)] lg:rounded-[22px] lg:border lg:[box-shadow:var(--shadow-slideover)]"
            >
                {renderBody()}
            </aside>
        </div>
    );
}
