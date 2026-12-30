use std::collections::HashMap;

use laravel::db;
use laravel::model::{create, update};
use laravel::str::{self, Uuid};
use serde::Serialize;
use serde_json::json;

use crate::actions::{audit, embeddings, mobile, oauth};
use crate::models::{AccessScope, LoginSession, Person, PersonKind, Role, User};
use crate::support::embeddings::EmbeddingEntity;
use crate::support::people::search_text as person_search_text;

const TEMPORARY_PASSWORD_LENGTH: usize = 24;

/// ADMIN-B03: a member as the Members page lists them.
#[derive(Debug, Serialize)]
pub struct Member {
    pub id: Uuid,
    pub revision: i64,
    pub name: String,
    pub email: String,
    pub role: Role,
    pub access_scope: AccessScope,
    pub is_active: bool,
    /// ADMIN-B06: the person this member is in the directory.
    pub person: Option<LinkedPerson>,
}

#[derive(Debug, Serialize)]
pub struct LinkedPerson {
    pub id: Uuid,
    pub name: String,
}

#[derive(Debug, Serialize)]
pub struct LinkablePerson {
    pub id: Uuid,
    pub full_name: String,
    pub email: Option<String>,
    pub user_id: Option<Uuid>,
}

/// How creating a member connects to the People directory.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DirectoryLink {
    /// Link an existing unlinked live person with the same email, or create a new internal assignable person.
    #[default]
    Create,
    /// Atomically link this specific live, unlinked person.
    Link(Uuid),
    /// Account only: create no directory profile and do not auto-link.
    None,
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
            access_scope: user.access_scope,
            is_active: user.is_active,
        })
        .collect())
}

pub async fn linkable_people() -> laravel::Result<Vec<LinkablePerson>> {
    let people = Person::query()
        .filter(Person::live())
        .order_by(db::raw!("lower(full_name)"))
        .order_by(Person::id)
        .get()
        .await?;

    Ok(people
        .into_iter()
        .map(|person| LinkablePerson {
            id: person.id,
            full_name: person.full_name,
            email: person.email,
            user_id: person.user_id,
        })
        .collect())
}

/// ADMIN-B03: the new member and the temporary password, which is shown once and stored only hashed.
pub async fn create(
    actor: &User,
    name: &str,
    email: &str,
    role: Role,
    access_scope: AccessScope,
    directory: DirectoryLink,
) -> laravel::Result<Result<(User, String), Refused>> {
    let access_scope = if role == Role::Admin {
        AccessScope::All
    } else {
        access_scope
    };
    let password = str::random(TEMPORARY_PASSWORD_LENGTH);
    let mut tx = db::begin().await?;
    let mut created_person_id = None;

    let outcome = tx
        .scope(async |_| {
            let user = create!(User {
                name: name,
                email: email,
                role: role,
                access_scope: access_scope,
                password: password.as_str(),
                email_verified_at: laravel::now(),
            })
            .await?;

            audit::record_change(
                Some(actor),
                "user.created",
                user.id,
                json!({
                    "name": user.name,
                    "email": user.email,
                    "role": user.role,
                    "access_scope": user.access_scope,
                }),
            )
            .await?;

            match directory {
                DirectoryLink::Create => {
                    // ADMIN-B06: reuse an existing unlinked live person with the same email, else create one.
                    #[derive(db::FromRow)]
                    struct Matched {
                        id: Uuid,
                    }
                    let user_id = user.id;
                    let user_email = &user.email;
                    let matched = db::query!(
                        "UPDATE people SET user_id = {user_id} WHERE id = (
                            SELECT id FROM people
                            WHERE deleted_at IS NULL AND user_id IS NULL AND LOWER(email) = LOWER({user_email})
                            LIMIT 1
                        ) RETURNING id"
                    )
                    .select_as::<Matched>()
                    .await?
                    .into_iter()
                    .next();

                    let linked_id = match matched {
                        Some(row) => row.id,
                        None => {
                            let search_text = person_search_text(&user.name, [None, None, None, Some(&user.email)]);
                            let person = create!(Person {
                                full_name: user.name.as_str(),
                                email: user.email.as_str(),
                                kind: PersonKind::Internal,
                                is_assignable: true,
                                user_id: user.id,
                                search_text,
                                created_by: actor.id,
                                updated_by: actor.id,
                            })
                            .await?;

                            audit::record(actor, "person.created", person.id, None).await?;
                            created_person_id = Some(person.id);
                            person.id
                        }
                    };

                    audit::record_change(
                        Some(actor),
                        "user.person_linked",
                        user.id,
                        json!({ "person_id": linked_id, "_name": user.name }),
                    )
                    .await?;
                }
                DirectoryLink::Link(person_id) => {
                    let linked = Person::query()
                        .filter(Person::id.eq(person_id) & Person::live() & Person::user_id.is_null())
                        .update()
                        .user_id(user.id)
                        .updated_by(actor.id)
                        .await?;

                    if linked == 0 {
                        return Ok(Err(Refused::PersonTaken));
                    }

                    audit::record_change(
                        Some(actor),
                        "user.person_linked",
                        user.id,
                        json!({ "person_id": person_id, "_name": user.name }),
                    )
                    .await?;
                }
                DirectoryLink::None => {}
            }

            Ok(Ok(user))
        })
        .await?;

    match outcome {
        Ok(user) => {
            tx.commit().await?;
            if let Some(person_id) = created_person_id {
                embeddings::mark_dirty(EmbeddingEntity::Person, person_id).await?;
            }
            Ok(Ok((user, password)))
        }
        Err(refused) => {
            tx.rollback().await?;
            Ok(Err(refused))
        }
    }
}

pub async fn update(
    actor: &User,
    member: &User,
    revision: i64,
    name: &str,
    role: Role,
    access_scope: AccessScope,
    is_active: bool,
) -> laravel::Result<Result<(), Refused>> {
    let access_scope = if role == Role::Admin {
        AccessScope::All
    } else {
        access_scope
    };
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
            .access_scope(access_scope)
            .is_active(is_active)
            .increment(User::revision, 1)
            .await?;

        if saved == 0 {
            return Ok(Err(Refused::Conflict));
        }
        // ADMIN-B03, MCP-B11: deactivating ends every session and connection of that member.
        if !is_active {
            end_sessions(member.id).await?;
            oauth::disconnect_user(member.id).await?;
            mobile::end_all(member).await?;
        }

        audit::record_change(
            Some(actor),
            "user.updated",
            member.id,
            json!({
                "name": name,
                "role": role,
                "access_scope": access_scope,
                "is_active": is_active,
                "_name": member.name,
            }),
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
        oauth::disconnect_user(member.id).await?;
        mobile::end_all(&member).await?;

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

        let before = Person::query().filter(Person::user_id.eq(member.id)).first().await?;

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
            json!({
                "person_id": person_id,
                "from_person_id": before.map(|person| person.id),
                "_name": member.name,
            }),
        )
        .await?;

        Ok(Ok(()))
    })
    .await
}

/// Holds the member's row until the transaction ends. `false` when their password changed since this request came in,
/// so that a reset at the same moment is neither undone nor missed.
pub async fn lock_unchanged(user: &User) -> laravel::Result<bool> {
    let now = User::query()
        .filter(User::id.eq(user.id))
        .lock_for_update()
        .first()
        .await?;

    Ok(now.is_some_and(|now| now.password == user.password))
}

/// Removes the member's stored sessions. A session kept elsewhere ends at its next request, when
/// the member is found inactive or the password fingerprint no longer matches.
pub async fn end_sessions(user: Uuid) -> laravel::Result<u64> {
    LoginSession::query()
        .filter(LoginSession::user_id.eq(user))
        .delete()
        .await
}
