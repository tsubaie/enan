export type CitationRef = {
    entity_type: string;
    id: string;
    committee_id?: string | null;
    title: string;
};

export type ToolActivityStep = {
    area: string;
    source_count: number;
    records: CitationRef[];
};

export type ContextPillView = {
    entity_type: string;
    id: string;
    title: string;
};

export type ThreadSummary = {
    id: string;
    title: string;
    context: ContextPillView | null;
    archived_at: string | null;
    deleted_at: string | null;
    last_activity_at: string;
    created_at: string;
    snippet?: string | null;
};

export type TurnRole = 'user' | 'assistant' | 'call_summary';
export type TurnStatus = 'completed' | 'stopped' | 'failed';

export type KpiVisualStatus = 'on_target' | 'near_target' | 'off_target' | 'no_data' | 'stale' | 'no_target';

export type VisualCard =
    | {
          kind: 'kpi';
          id: string;
          title: string;
          category: string | null;
          unit: 'count' | 'percent' | 'sar' | 'usd' | 'points';
          direction: 'higher' | 'lower';
          status: KpiVisualStatus;
          value: number | null;
          current: number | null;
          current_date: string | null;
          target: number | null;
          achievement: number | null;
          percent_change: number | null;
          owner: string | null;
          trend: number[];
      }
    | {
          kind: 'task';
          id: string;
          title: string;
          status: string;
          priority: string | null;
          due_date: string | null;
          overdue: boolean;
          owner: string | null;
          committee: string | null;
      }
    | {
          kind: 'committee';
          id: string;
          title: string;
          status: string;
          open_tasks: number;
          overdue_tasks: number;
          completed_tasks: number;
          pending_decisions: number;
      }
    | {
          kind: 'person';
          id: string;
          title: string;
          role_title: string | null;
          organization: string | null;
          email: string | null;
          color_hue: number | null;
          initials: string | null;
          open_tasks: number;
      };

export type TurnView = {
    id: string;
    role: TurnRole;
    content: string;
    status: TurnStatus;
    tool_activity: ToolActivityStep[];
    citations: CitationRef[];
    visuals?: VisualCard[];
    created_at: string;
};

export type ThreadDetail = ThreadSummary & {
    turns: TurnView[];
};
