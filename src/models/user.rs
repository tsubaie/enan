use laravel::auth::{Access, Authenticatable, RememberToken, TwoFactorCredentials, policy};
use laravel::crypt::Encrypted;
use laravel::db::Condition;
use laravel::hash::PasswordHash;
use laravel::mail::Address;
use laravel::model::{Faker, IntoCreate, create, factory, model};
use laravel::notification::ReceivesMail;
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::time::Timestamp;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::models::Person;

const LINKED_PERSON_KEY: &str = "user.linked_person_id";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, Enum, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    Admin,
    #[default]
    Member,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum AccessScope {
    #[default]
    Own,
    All,
}

/// Resolved identity for ownership-scoped queries (`None` means full workspace visibility).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ViewerScope {
    pub user_id: Uuid,
    pub person_id: Option<Uuid>,
}

#[model]
#[derive(Authenticatable)]
pub struct User {
    pub id: Uuid,
    #[default]
    pub revision: i64,
    pub name: String,
    pub email: String,
    pub email_verified_at: Option<Timestamp>,
    #[serde(skip)]
    pub password: PasswordHash,
    #[serde(skip)]
    pub remember_token: Option<RememberToken>,
    #[serde(skip)]
    pub two_factor: Option<Encrypted<TwoFactorCredentials>>,
    #[default]
    pub role: Role,
    #[default]
    pub access_scope: AccessScope,
    #[default]
    pub is_active: bool,
    /// ADMIN-B65: the Google account this member signs in with, once they have used it.
    #[serde(skip)]
    pub google_id: Option<String>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

impl User {
    pub fn is_admin(&self) -> bool {
        self.is_active && self.role == Role::Admin
    }

    pub fn sees_all(&self) -> bool {
        self.is_admin() || self.access_scope == AccessScope::All
    }

    /// Resolves the live person linked to this user, cached per HTTP request in `laravel::context`.
    pub async fn linked_person_id(&self) -> laravel::Result<Option<Uuid>> {
        if let Some((cached_user, person_id)) = laravel::context::get_hidden::<(Uuid, Option<Uuid>)>(LINKED_PERSON_KEY)
            && cached_user == self.id
        {
            return Ok(person_id);
        }

        let person_id = Person::query()
            .filter(Person::live() & Person::user_id.eq(self.id))
            .first()
            .await?
            .map(|person| person.id);

        laravel::context::add_hidden(LINKED_PERSON_KEY, (self.id, person_id));

        Ok(person_id)
    }

    /// Returns `None` when the user sees the whole workspace, or their resolved `(user_id, person_id)`.
    pub async fn viewer_scope(&self) -> laravel::Result<Option<ViewerScope>> {
        if self.sees_all() {
            return Ok(None);
        }

        Ok(Some(ViewerScope {
            user_id: self.id,
            person_id: self.linked_person_id().await?,
        }))
    }

    pub async fn live_viewer_scope(&self) -> laravel::Result<Option<ViewerScope>> {
        if self.sees_all() {
            return Ok(None);
        }
        let person_id = Person::query()
            .filter(Person::live() & Person::user_id.eq(self.id))
            .first()
            .await?
            .map(|person| person.id);
        Ok(Some(ViewerScope {
            user_id: self.id,
            person_id,
        }))
    }

    /// ADMIN-B04: the administrators who can still sign in.
    pub fn active_admins() -> Condition {
        User::role.eq(Role::Admin) & User::is_active.eq(true)
    }
}

/// ADMIN-B03: only an administrator sees or changes who is in the workspace.
/// NOTIF-B33: a member is emailed at their sign-in address.
impl ReceivesMail for User {
    fn mail_address(&self) -> Option<Address> {
        Some(Address::new(&self.email).with_name(&self.name))
    }
}

pub struct UserPolicy;

#[policy]
impl UserPolicy {
    pub fn view_any(user: &User) -> bool {
        user.is_admin()
    }

    pub fn create(user: &User) -> bool {
        user.is_admin()
    }

    pub fn update(user: &User, _member: &User) -> bool {
        user.is_admin()
    }

    /// ADMIN-B03: the changed hash signs its owner out before the page could show it, so one's own
    /// password changes on the account page.
    pub fn reset_password(user: &User, member: &User) -> Access {
        if !user.is_admin() {
            Access::deny("This action is unauthorized.")
        } else if member.id == user.id {
            Access::deny("Change your own password on the account page.")
        } else {
            Access::allow()
        }
    }
}

#[factory(User)]
pub struct UserFactory;

impl UserFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<User> {
        create!(User {
            name: fake.name(),
            email: fake.unique().email(),
            email_verified_at: laravel::now(),
            password: "password",
            access_scope: AccessScope::All,
        })
    }

    pub fn admin(self) -> Self {
        self.state(|user, _| user.role(Role::Admin).access_scope(AccessScope::All))
    }

    pub fn scoped(self) -> Self {
        self.state(|user, _| user.access_scope(AccessScope::Own))
    }

    pub fn inactive(self) -> Self {
        self.state(|user, _| user.is_active(false))
    }
}
