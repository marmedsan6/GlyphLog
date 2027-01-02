//! Lectura y edición del perfil con el contrato de FastAPI.

use axum::body::Bytes;
use serde::Serialize;
use serde_json::Value;
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use crate::{
    account_input::{body_object, trim_python},
    auth::{self, JwtVerifier},
    avatar,
    entry_repository::EntryType,
    error::ApiError,
    feedback_service::Admin,
    image_upload::{self, Purpose},
    profile_repository::{self, Profile},
    rate_limit::{RateLimiter, Route},
};

const USER_MISSING: ApiError = ApiError::Missing("Usuario no encontrado");
const USERNAME_CONFLICT: ApiError = ApiError::Conflict("Este nombre de usuario ya está en uso");

#[derive(utoipa::ToSchema, Serialize)]
#[schema(as = UserProfileResponse)]
pub(crate) struct ProfileResponse {
    id: Uuid,
    email: String,
    #[schema(required)]
    username: Option<String>,
    avatar_url: String,
    #[schema(required)]
    bio: Option<String>,
    /// Las cuentas creadas con Google no tienen contraseña.
    has_password: bool,
    google_linked: bool,
    email_verified: bool,
    /// Tipos apagados en «¿Qué te interesa?»: no salen en Inicio ni en las sugerencias.
    hidden_types: Vec<EntryType>,
    /// Puede abrir el buzón. Solo sirve para enseñar el enlace: el permiso se comprueba allí.
    is_admin: bool,
    activity_visibility: crate::community::ActivityVisibility,
    suspended: bool,
}

impl ProfileResponse {
    pub(crate) fn seen_by(mut self, admin: Admin) -> Self {
        self.is_admin = admin.is(self.id);
        self
    }
}

#[derive(utoipa::ToSchema, Serialize)]
#[schema(as = AvatarUploadResponse)]
pub(crate) struct AvatarResponse {
    avatar_url: String,
}

#[derive(utoipa::ToSchema)]
#[schema(as = UserProfileUpdate)]
pub(crate) struct Changes {
    #[schema(min_length = 3, max_length = 20, pattern = "^[a-zA-Z0-9_]+$")]
    username: Option<String>,
    #[schema(max_length = 500)]
    bio: Option<Option<String>>,
    /// La lista entera de tipos apagados. Tiene que quedar al menos uno encendido.
    #[schema(max_items = 4)]
    hidden_types: Option<Vec<EntryType>>,
    activity_visibility: Option<crate::community::ActivityVisibility>,
}

impl Changes {
    pub(crate) fn parse(body: &Value) -> Result<Self, ApiError> {
        let fields = body_object(body)?;
        let username = optional_string(fields.get("username")).and_then(|value| {
            value
                .map(|name| {
                    let length = name.chars().count();
                    if length < 3 {
                        Err("String should have at least 3 characters")
                    } else if length > 20 {
                        Err("String should have at most 20 characters")
                    } else if !name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_') {
                        Err("String should match pattern '^[a-zA-Z0-9_]+$'")
                    } else {
                        Ok(name.to_ascii_lowercase())
                    }
                })
                .transpose()
        });
        let bio = optional_string(fields.get("bio")).and_then(|value| {
            if value.is_some_and(|text| text.chars().count() > 500) {
                return Err("String should have at most 500 characters");
            }
            Ok(fields.contains_key("bio").then(|| {
                value
                    .map(trim_python)
                    .filter(|text| !text.is_empty())
                    .map(str::to_owned)
            }))
        });
        let hidden_types = hidden_types(fields.get("hidden_types"));
        match (username, bio, hidden_types) {
            (Ok(username), Ok(bio), Ok(hidden_types)) => Ok(Self {
                username,
                bio,
                hidden_types,
                activity_visibility: fields
                    .get("activity_visibility")
                    .map(|value| serde_json::from_value(value.clone()))
                    .transpose()
                    .map_err(|_| {
                        ApiError::Invalid(
                            "La visibilidad debe ser friends, members o nobody.".into(),
                        )
                    })?
                    .flatten(),
            }),
            (username, bio, hidden_types) => Err(ApiError::Invalid(
                [username.err(), bio.err(), hidden_types.err()]
                    .into_iter()
                    .flatten()
                    .collect::<Vec<_>>()
                    .join("; "),
            )),
        }
    }
}

fn hidden_types(value: Option<&Value>) -> Result<Option<Vec<EntryType>>, &'static str> {
    let items = match value {
        None | Some(Value::Null) => return Ok(None),
        Some(Value::Array(items)) => items,
        _ => return Err("hidden_types debe ser una lista de tipos"),
    };
    let mut hidden = Vec::new();
    for item in items {
        let kind = item.as_str().and_then(EntryType::parse).ok_or(
            "Cada tipo de hidden_types debe ser 'anime', 'manga', 'game', 'series' o 'movie'",
        )?;
        if !hidden.contains(&kind) {
            hidden.push(kind);
        }
    }
    if hidden.len() == EntryType::ALL.len() {
        return Err("Deja al menos un tipo encendido");
    }
    Ok(Some(hidden))
}

fn optional_string(value: Option<&Value>) -> Result<Option<&str>, &'static str> {
    match value {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(value)) => Ok(Some(value.as_str())),
        _ => Err("Input should be a valid string"),
    }
}

impl Profile {
    fn avatar_url(&self) -> String {
        if let Some(filename) = self
            .avatar_filename
            .as_deref()
            .filter(|name| !name.is_empty())
        {
            format!("/{}/{filename}", avatar::DIRECTORY)
        } else {
            format!(
                "https://api.dicebear.com/9.x/pixel-art/svg?seed={}",
                self.id
            )
        }
    }

    fn response(self) -> ProfileResponse {
        ProfileResponse {
            avatar_url: self.avatar_url(),
            id: self.id,
            email: self.email,
            username: self.username,
            bio: self.bio,
            has_password: self.has_password,
            google_linked: self.google_linked,
            email_verified: self.email_verified,
            hidden_types: self.hidden_types,
            is_admin: false,
            activity_visibility: self.activity_visibility,
            suspended: self.suspended,
        }
    }
}

pub(crate) async fn get(
    pool: &PgPool,
    jwt: &JwtVerifier,
    token: &str,
) -> Result<ProfileResponse, ApiError> {
    let mut db = pool.acquire().await?;
    let id = auth::authenticate_assistant(&mut db, jwt, token).await?.id;
    let profile = profile_repository::find(&mut db, id, false)
        .await?
        .ok_or(USER_MISSING)?;
    Ok(profile.response())
}

pub(crate) async fn update(
    pool: &PgPool,
    jwt: &JwtVerifier,
    token: &str,
    changes: Result<Changes, ApiError>,
) -> Result<ProfileResponse, ApiError> {
    let mut tx = pool.begin().await?;
    let id = auth::authenticate_jwt(&mut tx, jwt, token).await?;
    let changes = changes?;
    let current = profile_repository::find(&mut tx, id, true)
        .await?
        .ok_or(USER_MISSING)?;
    let username = changes
        .username
        .as_deref()
        .filter(|name| Some(*name) != current.username.as_deref());
    let bio = changes
        .bio
        .as_ref()
        .map_or(current.bio.as_deref(), Option::as_deref);
    if let Some(name) = username
        && profile_repository::username_taken(&mut tx, name).await?
    {
        return Err(USERNAME_CONFLICT);
    }
    let hidden = changes
        .hidden_types
        .as_ref()
        .unwrap_or(&current.hidden_types);
    let visibility = changes
        .activity_visibility
        .unwrap_or(current.activity_visibility);
    let result = if username.is_some()
        || bio != current.bio.as_deref()
        || *hidden != current.hidden_types
        || visibility != current.activity_visibility
    {
        profile_repository::update(&mut tx, id, username, bio, hidden, visibility).await?
    } else {
        current
    };
    tx.commit().await?;
    Ok(result.response())
}

pub(crate) async fn upload_avatar(
    pool: &PgPool,
    jwt: &JwtVerifier,
    uploads: &RateLimiter,
    token: &str,
    file: Result<Option<Bytes>, ApiError>,
) -> Result<AvatarResponse, ApiError> {
    // La conexión vuelve al pool antes de procesar la imagen: codificar tarda segundos.
    let id = {
        let mut db = pool.acquire().await?;
        auth::authenticate_jwt(&mut db, jwt, token).await?
    };
    uploads.check_user(Route::AvatarUpload, id)?;
    let content = file?.ok_or_else(|| ApiError::Invalid("Field required".into()))?;
    let image = image_upload::encode(content, avatar::MAX_SIZE, Purpose::Avatar).await?;
    let mut tx = pool.begin().await?;
    // La sesión o la cuenta pueden haberse cerrado mientras se codificaba.
    auth::authenticate_jwt(&mut tx, jwt, token).await?;
    let profile = avatar_profile(&mut tx, id).await?;
    let filename = avatar::store(id, image).await?;
    let result = if profile.avatar_filename.as_deref() == Some(filename.as_str()) {
        profile
    } else {
        profile_repository::update_avatar(&mut tx, id, Some(&filename)).await?
    };
    tx.commit().await?;
    Ok(AvatarResponse {
        avatar_url: result.avatar_url(),
    })
}

pub(crate) async fn delete_avatar(
    pool: &PgPool,
    jwt: &JwtVerifier,
    token: &str,
) -> Result<ProfileResponse, ApiError> {
    let mut tx = pool.begin().await?;
    let id = auth::authenticate_jwt(&mut tx, jwt, token).await?;
    let profile = avatar_profile(&mut tx, id).await?;
    let result = if profile
        .avatar_filename
        .as_deref()
        .is_some_and(|name| !name.is_empty())
    {
        profile_repository::update_avatar(&mut tx, id, None).await?
    } else {
        profile
    };
    tx.commit().await?;
    Ok(result.response())
}

async fn avatar_profile(db: &mut PgConnection, id: Uuid) -> Result<Profile, ApiError> {
    // El archivo tiene un nombre fijo por usuario. El bloqueo serializa las mutaciones
    // de Rust sobre ese archivo mientras cambia la referencia en la BD.
    let profile = profile_repository::find(db, id, true)
        .await?
        .ok_or(USER_MISSING)?;
    if let Some(filename) = profile
        .avatar_filename
        .as_deref()
        .filter(|name| !name.is_empty())
    {
        avatar::remove(filename).await?;
    }
    Ok(profile)
}
