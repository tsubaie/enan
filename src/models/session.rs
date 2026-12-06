use laravel::model::{Faker, IntoCreate, create, factory, model};
use laravel::str::Uuid;
use laravel::time::Timestamp;

use crate::models::User;

/// ACCT-B03: a browser a member is signed in from, as the database session store keeps it.
#[model(table = "sessions")]
pub struct LoginSession {
    pub id: String,
    pub user_id: Option<Uuid>,
    pub ip_address: Option<String>,
    pub user_agent: Option<String>,
    #[serde(skip)]
    pub payload: String,
    pub last_activity: Timestamp,
}

#[factory(LoginSession)]
pub struct LoginSessionFactory;

impl LoginSessionFactory {
    fn definition(_fake: &mut Faker) -> impl IntoCreate<LoginSession> {
        create!(LoginSession {
            id: laravel::str::uuid7().to_string(),
            ip_address: "10.0.0.1",
            user_agent: "Firefox",
            payload: "",
            last_activity: laravel::now(),
        })
    }

    pub fn named(self, id: impl Into<String>) -> Self {
        let id = id.into();

        self.state(move |session, _| session.id(id.clone()))
    }

    pub fn of(self, user: &User) -> Self {
        let user_id = user.id;

        self.state(move |session, _| session.user_id(user_id))
    }
}
