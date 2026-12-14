use laravel::mail::{Mailable, Message};
use laravel::view::{data, view};

use crate::support::locale::Locale;

pub struct LoginCode {
    pub code: String,
    pub minutes: i64,
    pub locale: Locale,
    /// The workspace's saved name, which Administration may have changed from `APP_NAME`.
    pub workspace: String,
}

impl Mailable for LoginCode {
    fn build(&self) -> laravel::Result<Message> {
        let subject = self
            .locale
            .message("mail", "codeSubject")
            .replace("{workspace}", &self.workspace);
        let expiry = self
            .locale
            .message("mail", "codeExpiry")
            .replace("{minutes}", &self.minutes.to_string());

        Ok(Message::new().subject(subject.clone()).view(view(
            "mail.login-code",
            data! {
                lang => self.locale.code(),
                dir => self.locale.dir(),
                workspace => self.workspace,
                heading => subject,
                code => self.code,
                expiry,
            },
        )))
    }
}
