use laravel::queue::{Queueable, job};

use crate::actions::login_codes;
use crate::support::locale::Locale;

#[derive(Queueable)]
pub struct SendLoginCode {
    pub email: String,
    pub locale: Locale,
}

#[job]
impl SendLoginCode {
    pub async fn handle(self) -> laravel::Result<()> {
        login_codes::send(&self.email, self.locale).await
    }
}
