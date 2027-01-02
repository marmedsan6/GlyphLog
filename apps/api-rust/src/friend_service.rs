use crate::{
    account_data_repository::SNAPSHOT,
    community::{
        ActivityVisibility, BlockerReason, Friend, FriendActivity, FriendRequestResult,
        FriendsOverview, IncomingRequest, Person, ProfileRelation, PublicProfile, PublicWork,
        RequestStatus,
    },
    error::ApiError,
    friend_repository::{self as repo, Contact},
    list_repository::{self, List},
    profile_repository,
};
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

const MISSING: ApiError = ApiError::Missing("Usuario no encontrado");

pub(crate) async fn overview(pool: &PgPool, user: Uuid) -> Result<FriendsOverview, ApiError> {
    let mut db = pool.acquire().await?;
    let mut result = FriendsOverview::default();
    for row in repo::overview(&mut db, user).await? {
        let person = Person::new(row.id, row.username, row.avatar_filename.as_deref());
        if row.blocked {
            result.blocked.push(person);
        } else if row.friends {
            let activity = row.title.zip(row.kind).map(|(title, kind)| FriendActivity {
                r#type: kind,
                title,
            });
            result.friends.push(Friend { person, activity });
        } else if row.incoming {
            result.incoming.push(IncomingRequest {
                person,
                common_works: row.common_works,
            });
        } else {
            result.outgoing.push(person);
        }
    }
    Ok(result)
}

pub(crate) async fn profile(
    pool: &PgPool,
    user: Uuid,
    name: &str,
) -> Result<PublicProfile, ApiError> {
    if name.contains('\0') {
        return Err(MISSING);
    }
    let mut tx = pool.begin_with(SNAPSHOT).await?;
    let other = repo::contact(&mut tx, user, name)
        .await?
        .filter(|c| !c.blocked)
        .ok_or(MISSING)?;
    let relation = if other.id == user {
        ProfileRelation::Myself
    } else if other.friends {
        ProfileRelation::Friends
    } else if other.incoming {
        ProfileRelation::Incoming
    } else if other.outgoing {
        ProfileRelation::Requested
    } else {
        ProfileRelation::None
    };
    let activity_visible = other.id == user
        || match other.activity_visibility {
            ActivityVisibility::Members => true,
            ActivityVisibility::Friends => other.friends,
            ActivityVisibility::Nobody => false,
        };
    let mut favorites = Vec::new();
    let mut watching = Vec::new();
    if activity_visible {
        favorites = list_repository::entries(&mut tx, &List::favorites(other.id), 10, 0)
            .await?
            .into_iter()
            .map(|entry| PublicWork {
                title: entry.title,
                r#type: entry.r#type,
                cover_image: entry.cover_image,
            })
            .collect();
        watching = repo::watching(&mut tx, other.id).await?;
    }
    tx.commit().await?;
    Ok(PublicProfile {
        person: Person::new(other.id, other.username, other.avatar_filename.as_deref()),
        relation,
        activity_visibility: other.activity_visibility,
        activity_visible,
        favorites,
        watching,
    })
}

async fn locked(
    db: &mut PgConnection,
    user: Uuid,
    name: &str,
    change: Option<Change>,
) -> Result<Contact, ApiError> {
    if name.contains('\0') {
        return Err(MISSING);
    }
    let id = repo::lookup(db, name).await?.ok_or(MISSING)?;
    if user == id {
        if !matches!(change, None | Some(Change::Block)) {
            return Err(MISSING);
        }
        return Err(ApiError::Invalid("Elige a otra persona.".into()));
    }
    if !repo::lock_pair(db, user, id).await? {
        return Err(MISSING);
    }
    // El nombre pudo cambiar de dueño mientras se esperaban las filas.
    repo::contact(db, user, name)
        .await?
        .filter(|c| {
            c.id == id && (!c.blocked || matches!(change, Some(Change::Block | Change::Unblock)))
        })
        .ok_or(MISSING)
}

async fn can_participate(db: &mut PgConnection, user: Uuid) -> Result<(), ApiError> {
    let profile = profile_repository::find(db, user, false)
        .await?
        .ok_or(MISSING)?;
    if profile.suspended {
        return Err(BlockerReason::Suspended.forbidden());
    }
    if !profile.email_verified {
        return Err(BlockerReason::Email.forbidden());
    }
    if profile.username.is_none() {
        return Err(BlockerReason::Username.forbidden());
    }
    Ok(())
}

pub(crate) async fn request(
    pool: &PgPool,
    user: Uuid,
    name: &str,
) -> Result<FriendRequestResult, ApiError> {
    let mut tx = pool.begin().await?;
    let other = locked(&mut tx, user, name.trim(), None).await?;
    can_participate(&mut tx, user).await?;
    if other.friends || other.outgoing {
        return Err(ApiError::Conflict(
            "Ya sois amigos o ya has enviado una solicitud.",
        ));
    }
    let status = if other.incoming {
        repo::accept(&mut tx, user, other.id).await?;
        RequestStatus::Friends
    } else {
        repo::request(&mut tx, user, other.id).await?;
        RequestStatus::Requested
    };
    tx.commit().await?;
    Ok(FriendRequestResult { status })
}

#[derive(Clone, Copy)]
pub(crate) enum Change {
    Accept,
    Remove,
    Block,
    Unblock,
}
pub(crate) async fn change(
    pool: &PgPool,
    user: Uuid,
    name: &str,
    change: Change,
) -> Result<(), ApiError> {
    let mut tx = pool.begin().await?;
    let other = locked(&mut tx, user, name, Some(change)).await?;
    match change {
        Change::Accept => {
            if !other.incoming || other.friends {
                return Err(MISSING);
            }
            can_participate(&mut tx, user).await?;
            repo::accept(&mut tx, user, other.id).await?;
        }
        Change::Remove => {
            if !repo::remove(&mut tx, user, other.id).await? {
                return Err(MISSING);
            }
        }
        Change::Block => {
            repo::remove(&mut tx, user, other.id).await?;
            repo::block(&mut tx, user, other.id).await?;
        }
        Change::Unblock => repo::unblock(&mut tx, user, other.id).await?,
    }
    tx.commit().await?;
    Ok(())
}
