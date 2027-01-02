use gloo_net::http::{Request, Response};
use serde::{Deserialize, Serialize, de::DeserializeOwned};

pub const TOKEN_KEY: &str = "glyphlog_access_token";

#[derive(Clone, Deserialize)]
pub struct Entry {
    pub id: String,
    pub title: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub status: String,
    pub cover_image: Option<String>,
    pub rating: Option<f64>,
    pub current_progress: Option<f64>,
    pub progress_total: Option<f64>,
    pub progress_unit: Option<String>,
}

#[derive(Clone, Deserialize)]
pub struct Page {
    pub entries: Vec<Entry>,
    pub total: i64,
    pub page: i64,
    pub total_pages: i64,
}

#[derive(Serialize)]
struct Credentials {
    email: String,
    password: String,
}

#[derive(Deserialize)]
struct LoginResponse {
    access_token: String,
}

#[derive(Debug, Clone)]
pub enum ApiError {
    Unauthorized,
    Request(String),
}

async fn decode<T: DeserializeOwned>(response: Response) -> Result<T, ApiError> {
    if response.status() == 401 {
        return Err(ApiError::Unauthorized);
    }
    if !response.ok() {
        return Err(ApiError::Request(format!("HTTP {}", response.status())));
    }
    response.json().await.map_err(request_error)
}

fn request_error(error: gloo_net::Error) -> ApiError {
    ApiError::Request(error.to_string())
}

pub async fn login(email: String, password: String) -> Result<String, ApiError> {
    let response = Request::post("/api/v1/auth/login")
        .json(&Credentials { email, password })
        .map_err(request_error)?
        .send()
        .await
        .map_err(request_error)?;
    #[derive(Deserialize)]
    struct LoginError {
        code: String,
    }
    if response.status() == 400
        && response
            .json::<LoginError>()
            .await
            .is_ok_and(|e| e.code == "captcha_required")
    {
        return Err(ApiError::Request(
            "Espera 15 minutos o inicia sesión antes desde la web de GlyphLog.".into(),
        ));
    }
    let login: LoginResponse = decode(response).await?;
    Ok(login.access_token)
}

pub async fn entries(query: String, token: &str) -> Result<Page, ApiError> {
    let response = Request::get(&format!("/api/v1/entries?{query}"))
        .header("Authorization", &format!("Bearer {token}"))
        .send()
        .await
        .map_err(request_error)?;
    decode(response).await
}
