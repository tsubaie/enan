use laravel::mail::{Mailable, Message};
use laravel::view::{data, view};

use crate::support::locale::Locale;

/// ADMIN-B61: the message "Send test email" sends to the administrator who asked, in their language.
pub struct TestMessage {
    pub workspace: String,
    pub locale: Locale,
}

impl Mailable for TestMessage {
    fn build(&self) -> laravel::Result<Message> {
        let filled = |key: &str| self.locale.message("mail", key).replace("{workspace}", &self.workspace);

        let subject = filled("testSubject");

        Ok(Message::new().subject(subject.clone()).view(view(
            "mail.test-message",
            data! {
                lang => self.locale.code(),
                dir => self.locale.dir(),
                workspace => self.workspace,
                heading => subject,
                body => filled("testBody"),
            },
        )))
    }
}
