//! Subconjunto de youtube-transcript-api 0.6.3 que usa el descubrimiento.

use std::{sync::LazyLock, time::Duration};

use regex::Regex;
use reqwest::{Client, Url, header};
use serde::Deserialize;

const CONSENT_FORM: &str = "action=\"https://consent.youtube.com/s\"";

pub(crate) async fn fetch(
    http: &Client,
    base: &Url,
    video_id: &str,
    timeout: Duration,
) -> Option<String> {
    // Un único presupuesto cubre la página, el consentimiento y los subtítulos.
    tokio::time::timeout(timeout, fetch_transcript(http, base, video_id))
        .await
        .ok()
        .flatten()
}

async fn fetch_transcript(http: &Client, base: &Url, video_id: &str) -> Option<String> {
    let mut watch = base.join("watch").ok()?;
    watch.query_pairs_mut().append_pair("v", video_id);
    let mut page = get(http, watch.clone(), None).await?;
    page = html_escape::decode_html_entities(&page).into_owned();
    let consent = if page.contains(CONSENT_FORM) {
        static CONSENT: LazyLock<Regex> = LazyLock::new(|| {
            Regex::new(r#"name="v" value="(.*?)""#).expect("regex de consentimiento")
        });
        let cookie = format!("CONSENT=YES+{}", CONSENT.captures(&page)?.get(1)?.as_str());
        page = get(http, watch, Some(&cookie)).await?;
        page = html_escape::decode_html_entities(&page).into_owned();
        if page.contains(CONSENT_FORM) {
            return None;
        }
        Some(cookie)
    } else {
        None
    };
    let caption = Url::parse(&select_caption(&page)?).ok()?;
    let same_site = caption.origin() == base.origin()
        || caption
            .domain()
            .is_some_and(|host| host == "youtube.com" || host.ends_with(".youtube.com"));
    let cookie = if same_site { consent.as_deref() } else { None };
    let xml = get(http, caption, cookie).await?;
    parse_xml(&xml)
}

async fn get(http: &Client, url: Url, cookie: Option<&str>) -> Option<String> {
    let mut request = http.get(url).header(header::ACCEPT_LANGUAGE, "en-US");
    if let Some(cookie) = cookie {
        request = request.header(header::COOKIE, cookie);
    }
    request
        .send()
        .await
        .ok()?
        .error_for_status()
        .ok()?
        .text()
        .await
        .ok()
}

#[derive(Deserialize)]
struct Captions {
    #[serde(rename = "playerCaptionsTracklistRenderer")]
    renderer: CaptionList,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct CaptionList {
    caption_tracks: Vec<Track>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Track {
    base_url: String,
    language_code: String,
    kind: Option<String>,
}

fn select_caption(html: &str) -> Option<String> {
    // La versión 0.6.3 localiza el JSON mediante estos dos delimitadores.
    let json = html
        .split("\"captions\":")
        .nth(1)?
        .split(",\"videoDetails")
        .next()?;
    let tracks = serde_json::from_str::<Captions>(&json.replace('\n', ""))
        .ok()?
        .renderer
        .caption_tracks;
    for generated in [false, true] {
        for language in ["en", "es"] {
            // Python guarda la última pista de cada idioma dentro de cada categoría.
            if let Some(track) = tracks.iter().rev().find(|track| {
                track.language_code == language
                    && (track.kind.as_deref() == Some("asr")) == generated
            }) {
                return Some(track.base_url.clone());
            }
        }
    }
    None
}

fn parse_xml(xml: &str) -> Option<String> {
    static TAGS: LazyLock<Regex> =
        LazyLock::new(|| Regex::new("<[^>]*>").expect("regex de etiquetas"));
    let doc = roxmltree::Document::parse(xml).ok()?;
    let mut segments = Vec::new();
    for node in doc
        .root_element()
        .children()
        .filter(roxmltree::Node::is_element)
    {
        let Some(text) = node
            .first_child()
            .filter(roxmltree::Node::is_text)
            .and_then(|child| child.text())
        else {
            continue;
        };
        // El parser Python también valida los tiempos, aunque el servicio solo usa el texto.
        node.attribute("start")?.trim().parse::<f64>().ok()?;
        node.attribute("dur")
            .unwrap_or("0.0")
            .trim()
            .parse::<f64>()
            .ok()?;
        let text = html_escape::decode_html_entities(text);
        segments.push(TAGS.replace_all(&text, "").into_owned());
    }
    Some(segments.join(" ").chars().take(10_000).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prefers_manual_es_over_generated_en_and_keeps_last_matching_track() {
        let page = r#"<script>p={"captions":{"playerCaptionsTracklistRenderer":
          {"captionTracks":[
            {"baseUrl":"generated","languageCode":"en","kind":"asr"},
            {"baseUrl":"first","languageCode":"es"},
            {"baseUrl":"last","languageCode":"es"},
            {"baseUrl":"fr","languageCode":"fr"}
          ]}},"videoDetails":{}}</script>"#;
        assert_eq!(select_caption(page).as_deref(), Some("last"));
        assert_eq!(
            select_caption(&page.replace("\"es\"", "\"fr\"")).as_deref(),
            Some("generated")
        );
        assert_eq!(
            select_caption(&page.replace("\"en\"", "\"fr\"").replace("\"es\"", "\"fr\"")),
            None
        );
        assert_eq!(select_caption(r#"{"playabilityStatus":{}}"#), None);
        assert_eq!(
            select_caption(r#"{"captions":bad,"videoDetails":{}}"#),
            None
        );
    }

    #[test]
    fn parses_direct_xml_children_unescapes_and_removes_formatting() {
        let xml = r#"<transcript>
            <text start="0" dur="1.25"> &amp;lt;i&amp;gt;Uno&amp;lt;/i&amp;gt; &amp;amp; dos</text>
            <text/><text start="1">tres &amp;copy;<b>omitido</b>omitido</text>
            </transcript>"#;
        assert_eq!(parse_xml(xml).as_deref(), Some(" Uno & dos tres ©"));
        assert_eq!(parse_xml("<x><text start='bad'>no</text></x>"), None);
        assert_eq!(parse_xml("<x>"), None);
        let text = "😀".repeat(10_001);
        assert_eq!(
            parse_xml(&format!("<x><text start='0'>{text}</text></x>"))
                .unwrap()
                .chars()
                .count(),
            10_000
        );
    }
}
