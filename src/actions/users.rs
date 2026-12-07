use std::collections::HashMap;

use laravel::db;
use laravel::model::{create, update};
use laravel::str::{self, Uuid};
use serde::Serialize;
use serde_json::json;

use crate::actions::audit;
use crate::models::{LoginSession, Person, Role, User};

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
pub async fn create(actor: &User, name: &str, email: &str, role: Role) -> laravel::Result<(User, String)> {
    let password = str::random(TEMPORARY_PASSWORD_LENGTH);

    let user = db::transaction(async |_| {
        let user = create!(User {
            name: name,
            email: email,
            role: role,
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
        let user_id = user.id;
        let user_email = &user.email;
        db::query!(
            "UPDATE people SET user_id = {user_id} WHERE id = (
                SELECT id FROM people
                WHERE deleted_at IS NULL AND user_id IS NULL AND LOWER(email) = LOWER({user_email})
                LIMIT 1
            )"
        )
        .statement()
        .await?;

        Ok(user)
    })
    .await?;

    Ok((user, password))
}

pub async fn update(
    actor: &User,
    member: &User,
    revision: i64,
    name: &str,
    role: Role,
    is_active: bool,
) -> laravel::Result<Result<(), Refused>> {
    db::transaction(async |_| {
        let leaving = member.is_admin() && (role != Role::Admin || !is_active);

        if leaving {
            // Lock active admins in deterministic order so concurrent demotions cannot leave zero.
            let admins = User::query()
                .filter(User::active_admins())
                .order_by(User::id.asc())
                .lock_for_update()
                .get()
                .await?;

            if admins.len() <= 1 {
                return Ok(Err(Refused::LastAdmin));
            }
        }
        if !is_active && member.id == actor.id {
            return Ok(Err(Refused::OwnAccount));
        }

        let saved = User::query()
            .filter(User::id.eq(member.id) & User::revision.eq(revision))
            .update()
            .name(name)
            .role(role)
            .is_active(is_active)
            .increment(User::revision, 1)
            .await?;

        if saved == 0 {
            return Ok(Err(Refused::Conflict));
        }
        // ADMIN-B03: deactivating ends every session of that member.
        if !is_active {
            end_sessions(member.id).await?;
        }

        audit::record_change(
            Some(actor),
            "user.updated",
            member.id,
            json!({ "name": name, "role": role, "is_active": is_active, "_name": member.name }),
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
pub async fn link_person(actor: &User, member: &User, person_id: Option<Uuid>) -> laravel::Result<Result<(), Refused>> {
    db::transaction(async |_| {
        if let Some(id) = person_id {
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

        if let Some(id) = person_id {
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
            json!({ "person_id": person_id, "_name": member.name }),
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
