import type { Committee } from '@/pages/committees/types';
import type { Kpi } from '@/pages/kpis/types';
import type { Note } from '@/pages/notes/types';
import type { Assignee, Task } from '@/pages/tasks/types';

/** `Home` in src/actions/home.rs: each section's count and its first rows. */
export type HomeSummary = {
    overdue: TaskBand;
    today: TaskBand;
    /** HOME-B14: today and the six days after it. */
    week: { date: string; count: number }[];
    waiting: { count: number; holders: Holder[] };
    kpis: Section<Kpi>;
    committees: Section<Committee>;
    notes: Section<Note>;
};

export type Section<T> = { count: number; items: T[] };

/** HOME-B09: `stale` is how much of the band is a month or more late. */
export type TaskBand = Section<Task> & { stale: number };

/** HOME-B10: a person holding waiting work; `person` is null for the work nobody holds. */
export type Holder = { person: Assignee | null; count: number; earliest: string | null; late: number };

export const links = {
    overdue: '/tasks?view=overdue',
    today: '/tasks?view=today',
    addTask: '/tasks?new=1',
    day: (date: string) => `/tasks?view=all&due=${date}`,
    task: (id: string) => `/tasks?view=all&panel=${id}`,
    waiting: (owner?: string) => (owner ? `/tasks?view=waiting&owner=${owner}` : '/tasks?view=waiting'),
    kpis: '/kpis?view=attention',
    kpi: (id: string) => `/kpis?view=all&panel=${id}`,
    committees: '/committees?view=open',
    committee: (id: string) => `/committees?view=all&panel=${id}`,
    notes: '/notes?view=this_week',
    note: (id: string) => `/notes?view=all&panel=${id}`,
};
