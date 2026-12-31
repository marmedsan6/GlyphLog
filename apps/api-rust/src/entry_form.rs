//! Lectura de formularios enviados por la web y la extensión.

use std::collections::HashMap;

use axum::{
    body::{Bytes, to_bytes},
    extract::{FromRequest, Multipart, Request},
    http::header,
};

use crate::{cover, error::ApiError};

pub(crate) const MAX_BODY_SIZE: usize = 12 * 1024 * 1024;
const MAX_FORM_PARTS: usize = 1000;
const MAX_TEXT_PART_BYTES: usize = 1024 * 1024;
/// Sin archivo, un alta no pasa de unos 60 KB ni con las notas al máximo y escapadas. El
/// diccionario de un formulario de claves diminutas ocupa muchas veces lo que pesa.
const MAX_URLENCODED_BYTES: usize = 256 * 1024;
const BAD_FORM: ApiError = ApiError::BadRequest("There was an error parsing the body");

#[derive(Default)]
pub(crate) struct EntryForm {
    pub(crate) fields: HashMap<String, String>,
    file: Option<FileField>,
}

enum FileField {
    File(Bytes),
    Text,
}

impl EntryForm {
    pub(crate) async fn read(request: Request) -> Result<Self, ApiError> {
        Self::read_with_file(request, "cover_image", None).await
    }

    pub(crate) async fn read_with_file(
        request: Request,
        file_field: &str,
        retain_bytes: Option<usize>,
    ) -> Result<Self, ApiError> {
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
            let bytes = to_bytes(request.into_body(), MAX_URLENCODED_BYTES)
                .await
                .map_err(|_| BAD_FORM)?;
            let mut fields: HashMap<String, String> =
                serde_urlencoded::from_bytes(&bytes).map_err(|_| BAD_FORM)?;
            let file = fields
                .remove(file_field)
                .filter(|text| !text.is_empty())
                .map(|_| FileField::Text);
            return Ok(Self { fields, file });
        }

        if !content_type.eq_ignore_ascii_case("multipart/form-data") {
            return Ok(Self::default());
        }

        let mut multipart = Multipart::from_request(request, &())
            .await
            .map_err(|_| ApiError::BadRequest("Missing boundary in multipart."))?;
        let mut form = Self::default();
        let mut files = 0;
        let mut fields = 0;
        while let Some(mut field) = multipart.next_field().await.map_err(|_| BAD_FORM)? {
            let name = field.name().ok_or(BAD_FORM)?.to_owned();
            let file = field.file_name().is_some();
            if file {
                files += 1;
                if files > MAX_FORM_PARTS {
                    return Err(ApiError::BadRequest(
                        "Too many files. Maximum number of files is 1000.",
                    ));
                }
            } else {
                fields += 1;
                if fields > MAX_FORM_PARTS {
                    return Err(ApiError::BadRequest(
                        "Too many fields. Maximum number of fields is 1000.",
                    ));
                }
                if retain_bytes.is_some() {
                    // FastAPI descarta los campos extra tras aplicar los límites del parser.
                    let mut size = 0;
                    while let Some(chunk) = field.chunk().await.map_err(|_| BAD_FORM)? {
                        size += chunk.len();
                        if size > MAX_TEXT_PART_BYTES {
                            return Err(ApiError::BadRequest(
                                "Part exceeded maximum size of 1024KB.",
                            ));
                        }
                    }
                    if name == file_field {
                        form.file = (size > 0).then_some(FileField::Text);
                    }
                    continue;
                }
            }
            if name == file_field && file {
                // Basta conservar la firma y un byte más que el máximo. Se consume el
                // multipart completo para detectar fallos de sintaxis antes del JWT.
                let limit = retain_bytes.unwrap_or(cover::MAX_FILE_SIZE + 1);
                let mut retained = Vec::new();
                while let Some(chunk) = field.chunk().await.map_err(|_| BAD_FORM)? {
                    let keep = (limit - retained.len()).min(chunk.len());
                    retained.extend_from_slice(&chunk[..keep]);
                }
                form.file = Some(FileField::File(Bytes::from(retained)));
            } else if name == file_field {
                form.file = (!field.text().await.map_err(|_| BAD_FORM)?.is_empty())
                    .then_some(FileField::Text);
            } else if !file {
                form.fields
                    .insert(name, field.text().await.map_err(|_| BAD_FORM)?);
            }
        }
        Ok(form)
    }

    pub(crate) fn take_file(&mut self) -> Result<Option<Bytes>, ApiError> {
        match self.file.take() {
            Some(FileField::File(content)) => Ok(Some(content)),
            None => Ok(None),
            Some(FileField::Text) => Err(ApiError::Invalid(
                "Value error, Expected UploadFile, received: <class 'str'>".into(),
            )),
        }
    }
}
