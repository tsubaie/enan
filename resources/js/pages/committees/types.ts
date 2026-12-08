import type { Activity } from '@/entity/core/types';
import type { Note } from '@/pages/notes/types';
import type { Task } from '@/pages/tasks/types';

export type CommitteeScope = 'internal' | 'external';
export type CommitteeStatus = 'active' | 'archived';
export type CommitteeMemberRole = 'chair' | 'vice_chair' | 'secretary' | 'member' | 'observer';
export type DecisionStatus = 'pending_implementation' | 'implemented' | 'deferred' | 'superseded';

/** COMM-B02: the four task figures a card carries, over the committee's live top-level tasks. */
export type CommitteeStats = { open: number; completed: number; overdue: number; today: number };

/** One member seat on a committee's roster (`CommitteeMemberSummary` in src/actions/committees.rs). */
export type CommitteeMember = {
    id: string;
    revision: number;
    name: string;
    role: CommitteeMemberRole;
    sort_order: number;
};

/** One formal decision on a committee (`CommitteeDecisionSummary` in src/actions/committees.rs). */
export type CommitteeDecision = {
    id: string;
    revision: number;
    reference_code: string;
    title: string;
    rationale: string | null;
    decision_date: string;
    status: DecisionStatus;
    source_note: { id: string; title: string } | null;
    tasks_total: number;
    tasks_completed: number;
};

/** A committee as a list row shows it (`CommitteeRow` in src/actions/committees.rs). */
export type Committee = {
    id: string;
    revision: number;
    name: string;
    ownership: string | null;
    scope: CommitteeScope;
    status: CommitteeStatus;
    stats: CommitteeStats;
    /** `YYYY-MM-DD`, or null while the committee has no live note. */
    last_note_date: string | null;
    chair?: string | null | undefined;
    member_count?: number | undefined;
    deleted_at: string | null;
};

/** A committee as its record shows it (`CommitteeDetail` in src/actions/committees.rs). */
export type CommitteeRecord = Committee & {
    description: string | null;
    members?: CommitteeMember[] | undefined;
    decisions?: CommitteeDecision[] | undefined;
    next_decision_code?: string | undefined;
    /** COMM-B03: its first open tasks and latest notes, as their own lists show them. */
    tasks: Task[];
    notes: Note[];
    note_count: number;
    created_at: string;
    updated_at: string;
    deleted_op_id: string | null;
    activity: Activity[];
    can_edit?: boolean;
    can_delete?: boolean;
};

/** What a save may carry (`EditCommittee` in src/actions/committees.rs), without the revision. */
export type CommitteePatch = Partial<Pick<CommitteeRecord, 'name' | 'description' | 'ownership' | 'scope' | 'status'>>;

/** A committee as a task or a note names it, and as their pickers offer it (`CommitteeChoice`). */
export type CommitteeChoice = { id: string; name: string; status: CommitteeStatus; deleted: boolean };

export const scopes: CommitteeScope[] = ['internal', 'external'];
export const statuses: CommitteeStatus[] = ['active', 'archived'];
export const memberRoles: CommitteeMemberRole[] = ['chair', 'vice_chair', 'secretary', 'member', 'observer'];
export const decisionStatuses: DecisionStatus[] = ['pending_implementation', 'implemented', 'deferred', 'superseded'];
