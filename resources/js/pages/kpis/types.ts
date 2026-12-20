import type { Activity, Comment } from '@/entity/core/types';
import type { Task } from '@/pages/tasks/types';

import type { Frequency, Period } from './periods';

export type Direction = 'higher' | 'lower';
export type Unit = 'count' | 'percent' | 'sar' | 'usd' | 'points';
/** KPIS-B01: worked out by the server on every read, never stored. */
export type KpiStatus = 'on_target' | 'near_target' | 'off_target' | 'no_data' | 'stale' | 'no_target';

export const units: Unit[] = ['count', 'percent', 'sar', 'usd', 'points'];
export const frequencies: Frequency[] = ['monthly', 'quarterly', 'annual'];

/** `Meta` in src/support/kpis.rs. */
export type KpiMeta = {
    /** The last reading taken, whichever period it falls in. */
    current: number | null;
    current_date: string | null;
    /** KPIS-B31: the period's figure, falling back to the last reading taken on or before it. */
    value: number | null;
    percent_change: number | null;
    effective_target: number | null;
    effective_target_period: Period | null;
    status: KpiStatus;
    achievement: number | null;
};

/** A KPI as a tile and a table row show it (`KpiRow` in src/actions/kpis.rs). */
export type Kpi = {
    id: string;
    revision: number;
    name: string;
    unit: Unit;
    direction: Direction;
    frequency: Frequency;
    category: string | null;
    objective_id: string | null;
    objective_name: string | null;
    /** KPIS-B06: the objective is in the trash; the KPI still names it, as archived. */
    objective_deleted: boolean;
    owner: Task['owner'];
    sort_order: number;
    reminders_enabled: boolean;
    updated_at: string;
    deleted_at: string | null;
    deleted_op_id: string | null;
    meta: KpiMeta;
};

export type Reading = {
    id: string;
    revision: number;
    reading_date: string;
    value: number;
    note: string | null;
    /** KPIS-B09: dated after today. */
    future: boolean;
};

export type Target = { id: string; year: number; period: number; target_value: number };

/** KPIS-B03: one period as the record's toggle reads it. */
export type PeriodView = Period & {
    value: number | null;
    target: number | null;
    achievement: number | null;
    status: KpiStatus;
};

/** A KPI as its record shows it (`KpiDetail` in src/actions/kpis.rs). */
export type KpiRecord = Kpi & {
    notes: string | null;
    created_at: string;
    readings: Reading[];
    targets: Target[];
    periods: PeriodView[];
    /** KPIS-B05: the periods the shown readings fall in, each with its own status. */
    history: PeriodView[];
    activity: Activity[];
    comments: Comment[];
    can_comment: boolean;
    can_edit?: boolean;
    can_delete?: boolean;
    can_set_targets?: boolean;
    max_pinned_comments: number;
};

/** What a save may carry (`EditKpi` in src/actions/kpis.rs), without the revision. */
export type KpiPatch = Partial<
    Pick<KpiRecord, 'name' | 'unit' | 'direction' | 'frequency' | 'category' | 'notes' | 'reminders_enabled'> & {
        objective_id: string | null;
        owner_id: string | null;
    }
>;

export type ObjectiveOption = { id: string; name: string };
