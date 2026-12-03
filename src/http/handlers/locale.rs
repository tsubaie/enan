use laravel::cookie::Cookie;
use laravel::prelude::*;

use crate::support::locale::Locale;

#[laravel::input]
#[validate(anyone)]
pub struct UpdateLocale {
    locale: Locale,
}

pub async fn update(Valid(input): Valid<UpdateLocale>) -> Redirect {
    Redirect::back().with_cookie(Cookie::new(Locale::COOKIE, input.locale.code()).forever())
}
