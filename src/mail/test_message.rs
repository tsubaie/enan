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

        Ok(Message::new().subject(filled("testSubject")).view(view(
            "mail.test-message",
            data! {
                lang => self.locale.code(),
                dir => self.locale.dir(),
                body => filled("testBody"),
            },
        )))
    }
}
