//! Lectura de formularios enviados por la web y la extensión.

use std::collections::HashMap;

use axum::{
    body::Bytes,
    extract::{FromRequest, Multipart, Request},
    http::header,
};

use crate::error::ApiError;

pub(crate) const MAX_BODY_SIZE: usize = 12 * 1024 * 1024;
const BAD_FORM: ApiError = ApiError::BadRequest("There was an error parsing the body");

#[derive(Default)]
pub(crate) struct EntryForm {
    pub(crate) fields: HashMap<String, String>,
    cover: Option<CoverField>,
}

enum CoverField {
    File(Bytes),
    Text,
}

impl EntryForm {
    pub(crate) async fn read(request: Request) -> Result<Self, ApiError> {
        let content_type = request
            .headers()
            .get(header::CONTENT_TYPE)
            .and_then(|value| value.to_str().ok())
            .unwrap_or_default()
            .split(';')
            .next()
            .unwrap_or_default()
            .trim();

        if content_type.eq_ignore_ascii_case("application/x-www-form-urlencoded") {
            let bytes = Bytes::from_request(request, &())
                .await
                .map_err(|_| BAD_FORM)?;
            let mut fields: HashMap<String, String> =
                serde_urlencoded::from_bytes(&bytes).map_err(|_| BAD_FORM)?;
            let cover = fields
                .remove("cover_image")
                .filter(|text| !text.is_empty())
                .map(|_| CoverField::Text);
            return Ok(Self { fields, cover });
        }

        if !content_type.eq_ignore_ascii_case("multipart/form-data") {
            return Ok(Self::default());
        }

        let mut multipart = Multipart::from_request(request, &())
            .await
            .map_err(|_| ApiError::BadRequest("Missing boundary in multipart."))?;
        let mut form = Self::default();
        while let Some(field) = multipart.next_field().await.map_err(|_| BAD_FORM)? {
            let name = field.name().ok_or(BAD_FORM)?.to_owned();
            let file = field.file_name().is_some();
            if name == "cover_image" && file {
                form.cover = Some(CoverField::File(field.bytes().await.map_err(|_| BAD_FORM)?));
            } else if name == "cover_image" {
                form.cover = (!field.text().await.map_err(|_| BAD_FORM)?.is_empty())
                    .then_some(CoverField::Text);
            } else if !file {
                form.fields
                    .insert(name, field.text().await.map_err(|_| BAD_FORM)?);
            }
        }
        Ok(form)
    }

    pub(crate) fn take_cover(&mut self) -> Result<Option<Bytes>, ApiError> {
        match self.cover.take() {
            Some(CoverField::File(content)) => Ok(Some(content)),
            None => Ok(None),
            Some(CoverField::Text) => Err(ApiError::Invalid(
                "Value error, Expected UploadFile, received: <class 'str'>".into(),
            )),
        }
    }
}
