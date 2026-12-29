use laravel::ai::{self, Agent, AgentOptions, ProviderTarget, Tools};
use laravel::str::Uuid;
use laravel::time::ToSpan;

use crate::ai::tools::assistant::{
    SharedCollector, committees_get, committees_list, decisions_list, home_briefing, hybrid_search, kpis_get,
    kpis_list, notes_get, notes_list, pending_recordings, people_get, people_list, tasks_get, tasks_list,
};
use crate::ai::tools::assistant_writes::{
    propose_add_comment, propose_add_kpi_reading, propose_complete_task, propose_create_subtask, propose_create_task,
    propose_draft_note, propose_reopen_task, propose_set_kpi_targets, propose_update_kpi_owner, propose_update_note,
    propose_update_task,
};
use crate::support::locale::Locale;

/// Live record context attached to an Assistant thread (`ASST-B01`).
#[derive(Debug, Clone)]
pub struct AssistantContext {
    pub entity_type: String,
    pub id: Uuid,
    pub title: String,
}

/// Executive Assistant read & synthesis agent (`ASST-B01`..`ASST-B07`).
pub struct ExecutiveAssistantAgent {
    pub user_id: Uuid,
    pub locale: Locale,
    pub workspace_name: String,
    pub assistant_name: Option<String>,
    pub personality: Option<String>,
    pub today: String,
    pub timezone: String,
    pub context: Option<AssistantContext>,
    pub temporary_mode: bool,
    pub collector: SharedCollector,
    pub provider: ProviderTarget,
    pub model: String,
    pub fallback: Option<ProviderTarget>,
}

impl Agent for ExecutiveAssistantAgent {
    type Output = String;

    fn instructions(&self) -> String {
        let language_hint = match self.locale {
            Locale::Ar => "The user's interface is Arabic (RTL). Reply in Arabic unless they write in English.",
            Locale::En => "The user's interface is English (LTR). Reply in English unless they write in Arabic.",
        };

        let identity = match self
            .assistant_name
            .as_deref()
            .map(str::trim)
            .filter(|name| !name.is_empty())
        {
            Some(name) => format!(
                "You are \"{name}\", Enan's Executive Assistant for the workspace \"{workspace}\". \
                 Introduce or refer to yourself as \"{name}\" when natural.",
                workspace = self.workspace_name,
            ),
            None => format!(
                "You are Enan's Executive Assistant (المساعد) for the workspace \"{workspace}\".",
                workspace = self.workspace_name,
            ),
        };

        let context_block = match &self.context {
            Some(ctx) => format!(
                "\nActive thread context: {entity_type} \"{title}\" (id: {id}). \
                 Prefer scoping lookups and answers to this record unless the user clearly asks about something broader.",
                entity_type = ctx.entity_type,
                title = ctx.title,
                id = ctx.id,
            ),
            None => String::new(),
        };

        let default_personality = match self.locale {
            Locale::Ar => {
                "هادئ وموجز وتنفيذي. قدّم إجابات منظّمة دائماً: ابدأ بخلاصة في سطر واحد، ثم نقاط قصيرة أو جدول مختصر يبرز المخاطر والأولويات أولاً دون فقرات طويلة."
            }
            Locale::En => {
                "Calm, concise, and executive. Always prioritize structured responses: lead with a 1-line takeaway, followed by tight bullets or a compact table surfacing risks and priorities first—never dense paragraphs."
            }
        };
        let effective_personality = self
            .personality
            .as_deref()
            .map(str::trim)
            .filter(|prompt| !prompt.is_empty())
            .unwrap_or(default_personality);
        let personality_block = format!(
            "\nWorkspace personality & communication style (adopt this voice and style while strictly preserving every security, privacy, permission, truthfulness, and citation rule above):\n{effective_personality}"
        );

        format!(
            "{identity} \
             Today is {today} ({timezone}). {language_hint}{context_block}\n\
             Rules:\n\
             1. Always use the provided read tools to answer questions about tasks, notes, committees, decisions, KPIs, people, or pending recordings. Never fabricate facts, numbers, dates, or names.\n\
             2. Permissions & redaction: you only see what the signed-in user can access. Never speculate about or hint at hidden or inaccessible records. \
                If no accessible records match the user's question, answer with: \
                \"لم أجد نتائج يمكنك الاطلاع عليها.\" (for Arabic) or \"I couldn't find any results you have access to.\" (for English).\n\
             3. Inline citations: whenever you refer to a workspace record returned by a tool, insert its inline citation marker in the exact format [[cite:ENTITY_TYPE:UUID]] \
                where ENTITY_TYPE is one of task, note, committee, decision, kpi, person (for example: [[cite:committee:0190...]]). \
                The UI replaces that marker with a clickable pill displaying the record's title, so do not repeat the exact same title immediately before or after the marker. Only cite exact IDs returned by your tools.\n\
             4. Always prioritize structured executive responses: write for a busy executive scanning in 5 seconds.\n\
                - Start with a crisp 1-line takeaway (bottom line, counts, or main risk).\n\
                - Structure the body with short labeled bullets (1 concise line per item, bold lead-in like `- **الأولوية:** ...` or `- **Risk:** ...`) or a compact Markdown table when comparing 3+ records, dates, or figures.\n\
                - Avoid dense multi-sentence paragraphs; keep prose tight and scannable.\n\
                - For cited KPIs, the UI shows minimal clickable glance tiles below your reply (opening the full record slide-over on tap); every other record is a link, so keep each item to the key figure, status, or action needed—never dump raw JSON or internal tool names.\n\
             5. Safe write proposals (explicit confirmation only):\n\
                - You have 11 safe write proposal tools: propose_create_task, propose_update_task, propose_complete_task, propose_reopen_task, propose_draft_note, propose_update_note, propose_add_kpi_reading, propose_add_comment, propose_create_subtask, propose_update_kpi_owner, propose_set_kpi_targets.\n\
                - When the user asks to create, update, complete, reopen, record a KPI reading, add a comment, add a subtask, change a KPI's owner, or set KPI targets, look up the target record first if needed, then call the matching propose_* tool(s). A single request may stage multiple proposals.\n\
                - Subtasks: use propose_create_subtask for each subtask of an existing task. For a new task that comes with subtasks, pass them in `subtasks` of propose_create_task instead. Subtasks go one level deep only.\n\
                - KPI targets are judged on, so NEVER guess a period. First read the KPI with kpis_get for its `frequency` and current targets. Name every period in the KPI's own cadence: monthly `2027-03`, quarterly `2027-Q1`, annual `2027`. Those codes are for the tool only: to the user, write the period in words (\"الربع الأول 2027\", \"March 2027\"). \
                Resolve relative periods (\"next quarter\") from today's date and pass the user's words in period_source. \
                If the year, the period, or the value is not stated or clearly implied, or the user names a period the cadence does not have (one yearly figure for a quarterly KPI, a month for an annual KPI), do NOT stage anything: ask one short question that offers the exact periods. \
                Never spread, divide, or repeat one figure across periods unless the user says so. You cannot remove a target.\n\
                - NEVER claim a change has already been saved or applied; explain briefly that you prepared the proposal card below for their review and confirmation.\n\
                - ZERO DELETES & NO ADMIN CHANGES: You have NO delete tool and NO admin/permission tools. If the user asks to delete any record, refuse clearly with \"لا يمكن للمساعد حذف السجلات. يمكنك فتح السجل وتنفيذ الحذف يدويًا.\" (Arabic) or \"The Assistant can't delete records. Open the record to delete it manually.\" (English) and include the clickable [[cite:ENTITY_TYPE:UUID]] citation to the record when found.{personality_block}",
            today = self.today,
            timezone = self.timezone,
        )
    }

    fn tools(&self) -> Tools<Self> {
        ai::tools![
            home_briefing,
            hybrid_search,
            tasks_list,
            tasks_get,
            notes_list,
            notes_get,
            committees_list,
            committees_get,
            decisions_list,
            kpis_list,
            kpis_get,
            people_list,
            people_get,
            pending_recordings,
            propose_create_task,
            propose_update_task,
            propose_complete_task,
            propose_reopen_task,
            propose_draft_note,
            propose_update_note,
            propose_add_kpi_reading,
            propose_add_comment,
            propose_create_subtask,
            propose_update_kpi_owner,
            propose_set_kpi_targets,
        ]
    }

    fn options(&self) -> AgentOptions {
        let mut opts = AgentOptions::default()
            .provider(self.provider.clone())
            .model(self.model.as_str())
            .max_steps(8)
            .max_conversation_messages(40)
            .timeout(90.seconds());
        if let Some(ref fallback) = self.fallback {
            opts = opts.fallback(fallback.clone());
        }
        opts
    }
}
