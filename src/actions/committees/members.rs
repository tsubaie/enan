use laravel::db;
use laravel::model::create;
use laravel::str::Uuid;
use laravel::validation::Sometimes;
use schemars::JsonSchema;
use serde::Serialize;

use crate::actions::audit;
use crate::models::{Committee, CommitteeMember, CommitteeMemberRole, CommitteePolicy, User};

/// What became of a roster write on a committee.
#[derive(Debug, PartialEq, Eq)]
pub enum MemberWrite {
    Done,
    Duplicate,
    Stale,
    CommitteeDeleted,
}

#[laravel::input]
#[validate(authorize(CommitteePolicy::view, route))]
pub struct NewCommitteeMember {
    #[validate(required, max_length(500))]
    pub name: String,
    #[serde(default)]
    pub role: CommitteeMemberRole,
}

#[laravel::input]
#[validate(authorize(CommitteePolicy::view, route))]
pub struct EditCommitteeMember {
    #[validate(required)]
    pub revision: i64,
    #[validate(required, max_length(500))]
    pub name: Sometimes<String>,
    pub role: Sometimes<CommitteeMemberRole>,
}

/// One member seat on a committee's roster.
#[derive(Debug, Serialize, JsonSchema)]
pub struct CommitteeMemberSummary {
    pub id: Uuid,
    pub revision: i64,
    pub name: String,
    pub role: CommitteeMemberRole,
    pub sort_order: i64,
}

pub async fn add_member(user: &User, committee: &Committee, input: NewCommitteeMember) -> laravel::Result<MemberWrite> {
    if committee.deleted_at.is_some() {
        return Ok(MemberWrite::CommitteeDeleted);
    }

    let name = input.name.trim().to_owned();

    let added = db::transaction(async |_| {
        if is_member_taken(committee.id, &name, None).await? {
            return Ok(MemberWrite::Duplicate);
        }

        let last: Option<i64> = CommitteeMember::query()
            .filter(CommitteeMember::committee_id.eq(committee.id) & CommitteeMember::live())
            .max(CommitteeMember::sort_order)
            .await?;
        let sort_order = last.map_or(0, |last| last + 1);

        let member = create!(CommitteeMember {
            committee_id: committee.id,
            name: name.clone(),
            role: input.role,
            sort_order,
            created_by: user.id,
            updated_by: user.id,
        })
        .await?;

        audit::record_diff(
            user,
            "committee.member_added",
            committee.id,
            audit::Changes::new()
                .named(&committee.name)
                .about("member", [audit::Reference::new(member.id, &name)])
                .added("member", Some(name.clone()))
                .added("role", audit::label(&input.role)),
        )
        .await?;

        Ok(MemberWrite::Done)
    })
    .await;

    match added {
        Err(error) if db::is_unique_violation(&error) => Ok(MemberWrite::Duplicate),
        added => added,
    }
}

pub async fn update_member(
    user: &User,
    committee: &Committee,
    member: &CommitteeMember,
    input: EditCommitteeMember,
) -> laravel::Result<MemberWrite> {
    if committee.deleted_at.is_some() {
        return Ok(MemberWrite::CommitteeDeleted);
    }

    let name = input
        .name
        .present()
        .map(|value| value.trim().to_owned())
        .unwrap_or_else(|| member.name.clone());
    let role = input.role.present().copied().unwrap_or(member.role);

    let mut diff = audit::Changes::new()
        .named(&committee.name)
        .about("member", [audit::Reference::new(member.id, &name)]);
    let mut changed = false;

    if name != member.name {
        diff = diff.diff("member", Some(member.name.clone()), Some(name.clone()));
        changed = true;
    }
    if role != member.role {
        diff = diff.diff("role", audit::label(&member.role), audit::label(&role));
        changed = true;
    }

    if !changed {
        return Ok(MemberWrite::Done);
    }

    let save = CommitteeMember::query()
        .filter(
            CommitteeMember::id.eq(member.id) & CommitteeMember::revision.eq(input.revision) & CommitteeMember::live(),
        )
        .update()
        .name(name.clone())
        .role(role)
        .increment(CommitteeMember::revision, 1)
        .updated_by(user.id);

    let saved = db::transaction(async |_| {
        if is_member_taken(committee.id, &name, Some(member.id)).await? {
            return Ok(MemberWrite::Duplicate);
        }
        if save.await? == 0 {
            return Ok(MemberWrite::Stale);
        }

        audit::record_diff(user, "committee.member_updated", committee.id, diff).await?;

        Ok(MemberWrite::Done)
    })
    .await;

    match saved {
        Err(error) if db::is_unique_violation(&error) => Ok(MemberWrite::Duplicate),
        saved => saved,
    }
}

pub async fn remove_member(user: &User, committee: &Committee, member: &CommitteeMember) -> laravel::Result<bool> {
    let delete = CommitteeMember::query()
        .filter(CommitteeMember::id.eq(member.id) & CommitteeMember::live())
        .update()
        .increment(CommitteeMember::revision, 1)
        .deleted_at(laravel::now())
        .updated_by(user.id);

    db::transaction(async |_| {
        if delete.await? == 0 {
            return Ok(false);
        }

        audit::record_diff(
            user,
            "committee.member_removed",
            committee.id,
            audit::Changes::new()
                .named(&committee.name)
                .about("member", [audit::Reference::new(member.id, &member.name)])
                .removed("member", Some(member.name.clone())),
        )
        .await?;

        Ok(true)
    })
    .await
}

pub(super) async fn roster_of(committee: &Committee) -> laravel::Result<Vec<CommitteeMemberSummary>> {
    let filter = match (committee.deleted_at, committee.deleted_op_id) {
        (Some(_), Some(op)) => CommitteeMember::committee_id.eq(committee.id) & CommitteeMember::deleted_op_id.eq(op),
        _ => CommitteeMember::committee_id.eq(committee.id) & CommitteeMember::live(),
    };

    let rows = CommitteeMember::query().filter(filter).get().await?;

    let mut members: Vec<CommitteeMemberSummary> = rows
        .into_iter()
        .map(|member| CommitteeMemberSummary {
            id: member.id,
            revision: member.revision,
            name: member.name,
            role: member.role,
            sort_order: member.sort_order,
        })
        .collect();

    members.sort_by(|left, right| {
        left.role
            .rank()
            .cmp(&right.role.rank())
            .then_with(|| left.sort_order.cmp(&right.sort_order))
            .then_with(|| left.name.to_lowercase().cmp(&right.name.to_lowercase()))
            .then_with(|| left.id.cmp(&right.id))
    });

    Ok(members)
}

async fn is_member_taken(committee_id: Uuid, name: &str, except: Option<Uuid>) -> laravel::Result<bool> {
    CommitteeMember::query()
        .filter(
            CommitteeMember::committee_id.eq(committee_id)
                & CommitteeMember::live()
                & db::raw!("lower(name) = lower({name})"),
        )
        .filter(except.map(|id| CommitteeMember::id.ne(id)))
        .exists()
        .await
}
