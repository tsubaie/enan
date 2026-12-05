use std::collections::HashMap;

use laravel::db;
use laravel::model::{create, update};
use laravel::str::{self, Uuid};
use serde::Serialize;
use serde_json::json;

use crate::actions::audit;
use crate::models::{LoginSession, Person, Role, User, UserPolicy};

const TEMPORARY_PASSWORD_LENGTH: usize = 24;

/// ADMIN-B03: a member as the Members page lists them.
#[derive(Debug, Serialize)]
pub struct Member {
    pub id: Uuid,
    pub revision: i64,
    pub name: String,
    pub email: String,
    pub role: Role,
    pub is_active: bool,
    /// ADMIN-B06: the person this member is in the directory.
    pub person: Option<LinkedPerson>,
}

#[derive(Debug, Serialize)]
pub struct LinkedPerson {
    pub id: Uuid,
    pub name: String,
}

#[laravel::input]
#[validate(authorize(UserPolicy::create))]
pub struct NewUser {
    #[validate(required, max_length(200))]
    pub name: String,
    // An address another account holds, in any case, is refused on its field.
    #[transform(lowercase)]
    #[validate(required, email, max_length(320), unique(User::email))]
    pub email: String,
    #[serde(default)]
    pub role: Role,
}

#[laravel::input]
#[validate(authenticated)]
pub struct EditUser {
    #[validate(required)]
    pub revision: i64,
    #[validate(required, max_length(200))]
    pub name: String,
    pub role: Role,
    pub is_active: bool,
}

#[laravel::input]
#[validate(authenticated)]
pub struct LinkPerson {
    /// Empty to unlink.
    pub person_id: Option<Uuid>,
}

/// Why a change to a member was refused.
#[derive(Debug, PartialEq, Eq)]
pub enum Refused {
    /// The member changed since the page loaded it.
    Conflict,
    /// ADMIN-B04: the last active administrator cannot be demoted or deactivated.
    LastAdmin,
    /// ADMIN-B06: no such person, or they are already another member.
    PersonTaken,
    /// ACCT-B07: nobody deactivates their own account.
    OwnAccount,
}

pub async fn list() -> laravel::Result<Vec<Member>> {
    let users = User::query().order_by(User::name.asc()).get().await?;
    let mut people: HashMap<Uuid, LinkedPerson> = Person::query()
        .filter(Person::live() & Person::user_id.is_not_null())
        .get()
        .await?
        .into_iter()
        .filter_map(|person| {
            Some((
                person.user_id?,
                LinkedPerson {
                    id: person.id,
                    name: person.name().to_owned(),
                },
            ))
        })
        .collect();

    Ok(users
        .into_iter()
        .map(|user| Member {
            person: people.remove(&user.id),
            id: user.id,
            revision: user.revision,
            name: user.name,
            email: user.email,
            role: user.role,
            is_active: user.is_active,
        })
        .collect())
}

/// ADMIN-B03: the new member and the temporary password, which is shown once and stored only hashed.
pub async fn create(actor: &User, input: NewUser) -> laravel::Result<(User, String)> {
    let password = str::random(TEMPORARY_PASSWORD_LENGTH);

    let user = db::transaction(async |_| {
        let user = create!(User {
            name: &input.name,
            email: &input.email,
            role: input.role,
            password: password.as_str(),
            email_verified_at: laravel::now(),
        })
        .await?;

        audit::record_change(
            Some(actor),
            "user.created",
            user.id,
            json!({ "name": user.name, "email": user.email, "role": user.role }),
        )
        .await?;

        // A person in the directory with the same address is this member.
        Person::query()
            .filter(Person::live() & Person::email.eq(&user.email) & Person::user_id.is_null())
            .limit(1)
            .update()
            .user_id(user.id)
            .await?;

        Ok(user)
    })
    .await?;

    Ok((user, password))
}

pub async fn update(actor: &User, member: &User, input: EditUser) -> laravel::Result<Result<(), Refused>> {
    db::transaction(async |_| {
        let leaving = member.is_admin() && (input.role != Role::Admin || !input.is_active);

        if leaving && User::query().filter(User::active_admins()).count().await? <= 1 {
            return Ok(Err(Refused::LastAdmin));
        }
        if !input.is_active && member.id == actor.id {
            return Ok(Err(Refused::OwnAccount));
        }

        let saved = User::query()
            .filter(User::id.eq(member.id) & User::revision.eq(input.revision))
            .update()
            .name(&input.name)
            .role(input.role)
            .is_active(input.is_active)
            .increment(User::revision, 1)
            .await?;

        if saved == 0 {
            return Ok(Err(Refused::Conflict));
        }
        // ADMIN-B03: deactivating ends every session of that member.
        if !input.is_active {
            end_sessions(member.id).await?;
        }

        audit::record_change(
            Some(actor),
            "user.updated",
            member.id,
            json!({ "name": input.name, "role": input.role, "is_active": input.is_active, "_name": member.name }),
        )
        .await?;

        Ok(Ok(()))
    })
    .await
}

/// ADMIN-B03: a new temporary password, shown once. The changed hash signs the member out everywhere.
pub async fn reset_password(actor: &User, member: &User) -> laravel::Result<String> {
    let password = str::random(TEMPORARY_PASSWORD_LENGTH);
    let mut member = member.clone();

    db::transaction(async |_| {
        update!(member {
            password: password.as_str(),
            password_changed_at: laravel::now(),
        })
        .await?;
        end_sessions(member.id).await?;

        audit::record_change(
            Some(actor),
            "user.password_reset",
            member.id,
            json!({ "_name": member.name }),
        )
        .await
    })
    .await?;

    Ok(password)
}

/// ADMIN-B06: one person a member, and one member a person.
pub async fn link_person(actor: &User, member: &User, input: LinkPerson) -> laravel::Result<Result<(), Refused>> {
    db::transaction(async |_| {
        if let Some(id) = input.person_id {
            let free = Person::query()
                .filter(Person::live() & Person::id.eq(id))
                .filter(Person::user_id.is_null() | Person::user_id.eq(member.id))
                .exists()
                .await?;

            if !free {
                return Ok(Err(Refused::PersonTaken));
            }
        }

        Person::query()
            .filter(Person::user_id.eq(member.id))
            .update()
            .user_id(None::<Uuid>)
            .await?;

        if let Some(id) = input.person_id {
            Person::query()
                .filter(Person::id.eq(id))
                .update()
                .user_id(member.id)
                .await?;
        }

        audit::record_change(
            Some(actor),
            "user.person_linked",
            member.id,
            json!({ "person_id": input.person_id, "_name": member.name }),
        )
        .await?;

        Ok(Ok(()))
    })
    .await
}

/// Removes the member's stored sessions. A session kept elsewhere ends at its next request, when
/// the member is found inactive or the password fingerprint no longer matches.
pub async fn end_sessions(user: Uuid) -> laravel::Result<u64> {
    LoginSession::query()
        .filter(LoginSession::user_id.eq(user))
        .delete()
        .await
}
