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

export type Attention = 'failedJobs' | 'noBackup' | 'aiFailed';

/**
 * ADMIN-B39: what needs the administrator: jobs that failed in the last seven days, no backup ever
 * taken, and a failed AI connection test. A workspace that never set AI up is not raised.
 */
export function attentionOf(summary: Summary): Attention[] {
    return [
        summary.failed_jobs > 0 && ('failedJobs' as const),
        summary.last_backup === null && ('noBackup' as const),
        summary.ai.source !== 'none' && summary.ai.connection.state === 'failed' && ('aiFailed' as const),
    ].filter((item) => item !== false);
}
