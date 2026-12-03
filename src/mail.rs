use laravel::mail::Mailable;

#[derive(Mailable)]
#[mail(subject = "Your Enan sign-in code")]
pub struct LoginCode {
    pub code: String,
    pub minutes: i64,
}
