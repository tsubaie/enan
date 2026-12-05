import type { Ai } from './types';

/** ADMIN-B39: what the overview reads. */
export type Summary = {
    members: { active: number; admins: number };
    ai: Ai;
    last_backup: string | null;
    failed_jobs: number;
    active_jobs: number;
    last_change: string | null;
};

export type Attention = 'failedJobs' | 'noBackup' | 'staleBackup' | 'aiFailed';

const TWO_DAYS = 2 * 24 * 60 * 60 * 1000;

/**
 * ADMIN-B39: what needs the administrator: jobs that failed in the last seven days, no backup ever
 * taken or none for two days (the nightly one stopped), and a failed AI connection test. A
 * workspace that never set AI up is not raised.
 */
export function attentionOf(summary: Summary, now: number = Date.now()): Attention[] {
    const stale = summary.last_backup !== null && now - Date.parse(summary.last_backup) > TWO_DAYS;

    return [
        summary.failed_jobs > 0 && ('failedJobs' as const),
        summary.last_backup === null && ('noBackup' as const),
        stale && ('staleBackup' as const),
        summary.ai.source !== 'none' && summary.ai.connection.state === 'failed' && ('aiFailed' as const),
    ].filter((item) => item !== false);
}
