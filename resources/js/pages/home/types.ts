import type { Kpi } from '@/pages/kpis/types';
import type { Task } from '@/pages/tasks/types';

/** `Home` in src/actions/home.rs: each section's count and its first rows. */
export type HomeSummary = {
    overdue: TaskBand;
    today: TaskBand;
    /** HOME-B19: tasks due today that are already completed. */
    done_today: number;
    /** HOME-B14: today and the six days after it. */
    week: { date: string; count: number }[];
    waiting: Section<Task>;
    kpis: Section<Kpi>;
    decisions: Section<PendingDecision>;
    /** HOME-B20: each counter over two weeks, oldest first, ending with now. */
    trends: Record<'today' | 'overdue' | 'waiting' | 'kpis', number[]>;
};

export type PendingDecision = {
    id: string;
    title: string;
    committee_id: string;
    committee_name: string;
    decision_date: string;
};

export type Section<T> = { count: number; items: T[] };

/** HOME-B09: `stale` is how much of the band is a month or more late. */
export type TaskBand = Section<Task> & { stale: number };

export const links = {
    overdue: '/tasks?view=overdue',
    today: '/tasks?view=today',
    addTask: '/tasks?new=1',
    day: (date: string) => `/tasks?view=all&due=${date}`,
    task: (id: string) => `/tasks?view=all&panel=${id}`,
    waiting: '/tasks?view=waiting',
    kpis: '/kpis?view=attention&sort=status',
    kpi: (id: string) => `/kpis?view=all&panel=${id}`,
    decision: (decision: PendingDecision) =>
        `/committees?view=all&panel=${decision.committee_id}#decision-${decision.id}`,
};
