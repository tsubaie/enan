use laravel::mail::{Mailable, Message};
use laravel::view::{data, view};

use crate::support::locale::Locale;

/// The sign-in code email, written in the language the reader asked for it in.
pub struct LoginCode {
    pub code: String,
    pub minutes: i64,
    pub locale: Locale,
}

impl Mailable for LoginCode {
    fn build(&self) -> laravel::Result<Message> {
        let subject = self
            .locale
            .message("mail", "codeSubject")
            .replace("{workspace}", &laravel::config().app.name);
        let expiry = self
            .locale
            .message("mail", "codeExpiry")
            .replace("{minutes}", &self.minutes.to_string());

        Ok(Message::new().subject(subject.clone()).view(view(
            "mail.login-code",
            data! {
                lang => self.locale.code(),
                dir => self.locale.dir(),
                heading => subject,
                code => self.code,
                expiry,
            },
        )))
    }
}
