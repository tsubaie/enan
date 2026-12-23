use laravel::mail::Message;
use laravel::notification;
use laravel::view::{data, view};

use crate::models::{NotificationKind, NotificationSubject, User};
use crate::support::locale::Locale;

/// NOTIF-B33: a line of the bell, by email. It carries what the email says, read when it was written.
#[derive(Clone, Debug)]
pub struct Notified {
    pub kind: NotificationKind,
    pub subject: NotificationSubject,
    /// The record's name.
    pub title: String,
    /// Who caused it; nobody for a reminder.
    pub actor: Option<String>,
    /// Where the record opens.
    pub url: String,
    pub workspace: String,
    pub locale: Locale,
}

#[notification]
impl Notified {
    fn mail(&self, _user: &User) -> Message {
        let key = self.key();
        let say = |message: &str| {
            self.locale
                .message("mail", message)
                .replace("{workspace}", &self.workspace)
                .replace("{title}", &self.title)
                .replace(
                    "{actor}",
                    self.actor
                        .as_deref()
                        .unwrap_or_else(|| self.locale.message("mail", "someone")),
                )
        };
        let subject = say(&format!("{key}Subject"));
        let intro = say(&format!("{key}Intro"));

        Message::new().subject(subject).view(view(
            "mail.notice",
            data! {
                lang => self.locale.code(),
                dir => self.locale.dir(),
                workspace => self.workspace,
                preheader => intro,
                badge => say(&format!("{key}Badge")),
                tone => self.tone(),
                heading => say(&format!("{key}Heading")),
                title => self.title,
                intro,
                action => say(self.action()),
                url => self.url,
                fallback => say("noticeFallback"),
                reason => say("noticeReason"),
                open_app => say("openApp"),
            },
        ))
    }
}

impl Notified {
    /// The kind as the `mail` messages name it.
    fn key(&self) -> &'static str {
        match self.kind {
            NotificationKind::TaskAssigned => "taskAssigned",
            NotificationKind::TaskDueToday => "taskDueToday",
            NotificationKind::TaskOverdue => "taskOverdue",
            NotificationKind::TaskSnoozeEnded => "taskSnoozeEnded",
            NotificationKind::NoteMentioned => "noteMentioned",
            NotificationKind::CommentMentioned => "commentMentioned",
            NotificationKind::KpiOffTarget => "kpiOffTarget",
            NotificationKind::KpiReadingDue => "kpiReadingDue",
            NotificationKind::AiModelRetiring => "aiModelRetiring",
            NotificationKind::AiBudgetWarning => "aiBudgetWarning",
            NotificationKind::AiBudgetReached => "aiBudgetReached",
            NotificationKind::VoiceReady => "voiceReady",
        }
    }

    /// The badge's colour, as the bell colours the same kind.
    fn tone(&self) -> &'static str {
        match self.kind {
            NotificationKind::TaskOverdue | NotificationKind::AiBudgetReached => "danger",
            NotificationKind::TaskDueToday
            | NotificationKind::KpiOffTarget
            | NotificationKind::AiModelRetiring
            | NotificationKind::AiBudgetWarning => "warning",
            _ => "info",
        }
    }

    fn action(&self) -> &'static str {
        match self.subject {
            NotificationSubject::Task => "openTask",
            NotificationSubject::Note => "openNote",
            NotificationSubject::Kpi => "openKpi",
            NotificationSubject::Person => "openRecord",
            NotificationSubject::AiSlot | NotificationSubject::AiBudget => "openAiSettings",
            NotificationSubject::VoiceCapture => "openVoiceInbox",
        }
    }
}
