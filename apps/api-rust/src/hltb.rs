//! Flujo web de búsqueda de howlongtobeatpy 1.0.22, sin búsqueda por ID.

use std::{collections::HashMap, sync::LazyLock, time::Duration};

use chrono::Utc;
use regex::Regex;
use reqwest::{Client, Response, StatusCode};
use scraper::{Html, Selector};
use serde_json::{Value, json};
use tokio::sync::Mutex;

const USER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";
const TOTAL_TIMEOUT: Duration = Duration::from_secs(30);

pub(crate) struct HltbClient {
    base: String,
    search_path: Mutex<String>,
}

impl HltbClient {
    pub(crate) fn new(base: String) -> Self {
        Self {
            base: format!("{}/", base.trim_end_matches('/')),
            search_path: Mutex::new("api/s/".into()),
        }
    }

    pub(crate) async fn search(&self, http: &Client, title: &str) -> Option<String> {
        // El límite cubre la portada, los scripts, la inicialización y la búsqueda.
        tokio::time::timeout(TOTAL_TIMEOUT, self.search_flow(http, title))
            .await
            .ok()
            .flatten()
    }

    async fn search_flow(&self, http: &Client, title: &str) -> Option<String> {
        let discovered = match self.discover(http, false).await.ok()? {
            Some(path) => Some(path),
            None => self.discover(http, true).await.ok()?,
        };
        let init_path = discovered.as_deref().unwrap_or("api/s");
        let init = self
            .get(http, &format!("{init_path}/init"))
            .query(&[("t", Utc::now().timestamp_millis())])
            .send()
            .await
            .ok()?;
        let mut payload = search_payload(title);

        let path = {
            let mut last_path = self.search_path.lock().await;
            if let Some(path) = discovered {
                *last_path = path;
            }
            // La librería conserva el último endpoint descubierto para el POST,
            // incluso si la inicialización volvió a /api/s/init.
            last_path.clone()
        };

        let mut post = http
            .post(format!("{}{path}", self.base))
            .header("User-Agent", USER_AGENT)
            .header("Referer", &self.base)
            .header("Origin", &self.base)
            .header("Accept", "*/*");

        if init.status() == StatusCode::OK {
            let auth = init.json::<Value>().await.ok()?;
            let fields = auth.as_object()?;
            let mut key = &Value::Null;
            let mut value = &Value::Null;
            for (name, field) in fields {
                let name = name.to_lowercase();
                if name.contains("key") {
                    key = field;
                } else if name.contains("val") {
                    value = field;
                }
            }
            post = post
                .header("x-auth-token", header_value(&auth["token"]))
                .header("x-hp-key", header_value(key))
                .header("x-hp-val", header_value(value));
            let payload_key = match key {
                Value::Null => "null".into(),
                Value::Bool(value) => value.to_string(),
                Value::Number(value) => value.to_string(),
                Value::String(value) => value.clone(),
                _ => return None,
            };
            payload[payload_key] = value.clone();
        }
        let response = post.json(&payload).send().await.ok()?;
        if response.status() != StatusCode::OK {
            return None;
        }
        main_story(title, &response.json().await.ok()?)
    }

    fn get(&self, http: &Client, path: &str) -> reqwest::RequestBuilder {
        http.get(format!("{}{path}", self.base))
            .header("User-Agent", USER_AGENT)
            .header("Referer", &self.base)
    }

    async fn discover(
        &self,
        http: &Client,
        all_scripts: bool,
    ) -> Result<Option<String>, reqwest::Error> {
        let Some(html) = ok_text(self.get(http, "").send().await?).await? else {
            return Ok(None);
        };
        for script in scripts(&html, all_scripts) {
            if let Some(js) = ok_text(self.get(http, &script).send().await?).await?
                && let Some(path) = search_path(&js)
            {
                return Ok(Some(path));
            }
        }
        Ok(None)
    }
}

async fn ok_text(response: Response) -> Result<Option<String>, reqwest::Error> {
    if response.status() == StatusCode::OK {
        response.text().await.map(Some)
    } else {
        Ok(None)
    }
}

fn header_value(value: &Value) -> String {
    match value {
        Value::Null => "None".into(),
        Value::Bool(true) => "True".into(),
        Value::Bool(false) => "False".into(),
        Value::String(text) => text.clone(),
        other => other.to_string(),
    }
}

fn scripts(html: &str, all_scripts: bool) -> Vec<String> {
    static SCRIPT: LazyLock<Selector> =
        LazyLock::new(|| Selector::parse("script[src]").expect("selector de scripts"));
    Html::parse_document(html)
        .select(&SCRIPT)
        .filter_map(|script| script.value().attr("src"))
        .filter(|src| all_scripts || src.contains("_app-"))
        .map(str::to_owned)
        .collect()
}

fn search_path(js: &str) -> Option<String> {
    static FETCH: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r#"(?is)fetch\s*\(\s*["']/api/([a-z0-9_/]+)[^"']*["']\s*,\s*\{[^}]*method:\s*["']POST["'][^}]*\}"#)
            .expect("regex de endpoint POST")
    });
    let suffix = FETCH.captures(js)?.get(1)?.as_str();
    Some(format!("api/{}", suffix.split('/').next()?))
}

fn search_payload(title: &str) -> Value {
    let terms: Vec<_> = title
        .split(|c: char| c.is_whitespace() || matches!(c, '\x1c'..='\x1f'))
        .filter(|term| !term.is_empty())
        .collect();
    json!({
        "searchType": "games", "searchTerms": terms, "searchPage": 1, "size": 20,
        "searchOptions": {
            "games": {
                "userId": 0, "platform": "", "sortCategory": "popular", "rangeCategory": "main",
                "rangeTime": {"min": 0, "max": 0},
                "gameplay": {"perspective": "", "flow": "", "genre": "", "difficulty": ""},
                "rangeYear": {"max": "", "min": ""}, "modifier": ""
            },
            "users": {"sortCategory": "postcount"}, "lists": {"sortCategory": "follows"},
            "filter": "", "sort": 0, "randomizer": 0
        },
        "useCache": true
    })
}

fn main_story(title: &str, body: &Value) -> Option<String> {
    let numbers: Vec<_> = title
        .split(' ')
        .filter(|word| is_digit_word(word))
        .collect();
    let mut best = None;
    for game in body["data"].as_array()? {
        let fields = game.as_object()?;
        // El parser de Python evalúa estos campos incluso para resultados descartados.
        for key in ["game_image", "profile_platform"] {
            if let Some(value) = fields.get(key) {
                value.as_str()?;
            }
        }
        let mut seconds = None;
        for key in [
            "comp_main",
            "comp_plus",
            "comp_100",
            "comp_all",
            "invested_co",
            "invested_mp",
        ] {
            if let Some(value) = fields.get(key) {
                let time = value
                    .as_f64()
                    .or_else(|| value.as_bool().map(|b| f64::from(u8::from(b))))?;
                if key == "comp_main" {
                    seconds = Some(time);
                }
            }
        }
        let mut score: f64 = 0.0;
        for key in ["game_name", "game_alias"] {
            if !game[key].is_null() {
                score = score.max(similarity(title, game[key].as_str()?, &numbers));
            }
        }
        if score >= 0.4 && best.is_none_or(|(previous, _)| score > previous) {
            best = Some((score, seconds));
        }
    }
    let hours = best?.1? / 3600.0;
    let rounded = format!("{hours:.2}");
    (hours > 0.0 && rounded != "0.00").then_some(rounded)
}

fn is_digit_word(word: &str) -> bool {
    static DIGITS: LazyLock<Regex> = LazyLock::new(|| {
        // isdigit() incluye dígitos decimales y algunos caracteres de compatibilidad.
        Regex::new(r"^[\p{Nd}²³¹፩-፱᧚⁰⁴-⁹₀-₉①-⑨⑴-⑼⒈-⒐⓪⓵-⓽⓿❶-❾➀-➈➊-➒𐩀-𐩃\u{10e60}-\u{10e68}𑁒-𑁚🄀-🄊]+$")
            .expect("regex de dígitos de Python")
    });
    DIGITS.is_match(word)
}

fn similarity(a: &str, b: &str, numbers: &[&str]) -> f64 {
    let first: Vec<_> = a.chars().collect();
    let second: Vec<_> = b.chars().collect();
    let length = first.len() + second.len();
    let mut score = if length == 0 {
        1.0
    } else {
        2.0 * matching_chars(&first, &second) as f64 / length as f64
    };
    if !numbers.is_empty() {
        let cleaned: String = b
            .chars()
            .filter(|c| c.is_alphanumeric() || c.is_whitespace() || matches!(c, '\x1c'..='\x1f'))
            .collect();
        if !cleaned.split(' ').any(|word| numbers.contains(&word)) {
            score -= 0.1;
        }
    }
    score
}

fn matching_chars(first: &[char], second: &[char]) -> usize {
    let mut positions = HashMap::<char, Vec<usize>>::new();
    for (index, &character) in second.iter().enumerate() {
        positions.entry(character).or_default().push(index);
    }
    // SequenceMatcher omite caracteres frecuentes como ancla para secuencias largas.
    if second.len() >= 200 {
        positions.retain(|_, indices| indices.len() <= second.len() / 100 + 1);
    }
    let mut total = 0;
    let mut pending = vec![(0, first.len(), 0, second.len())];
    while let Some((a_start, a_end, b_start, b_end)) = pending.pop() {
        let (mut a, mut b, mut length) = (a_start, b_start, 0);
        let mut previous = HashMap::<usize, usize>::new();
        for (i, character) in first.iter().enumerate().take(a_end).skip(a_start) {
            let mut current = HashMap::new();
            if let Some(indices) = positions.get(character) {
                for &j in indices
                    .iter()
                    .skip_while(|&&j| j < b_start)
                    .take_while(|&&j| j < b_end)
                {
                    let matched = 1 + j
                        .checked_sub(1)
                        .and_then(|j| previous.get(&j))
                        .unwrap_or(&0);
                    current.insert(j, matched);
                    if matched > length {
                        (a, b, length) = (i + 1 - matched, j + 1 - matched, matched);
                    }
                }
            }
            previous = current;
        }
        while a > a_start && b > b_start && first[a - 1] == second[b - 1] {
            a -= 1;
            b -= 1;
            length += 1;
        }
        while a + length < a_end && b + length < b_end && first[a + length] == second[b + length] {
            length += 1;
        }
        if length == 0 {
            continue;
        }
        total += length;
        if a_start < a && b_start < b {
            pending.push((a_start, a, b_start, b));
        }
        if a + length < a_end && b + length < b_end {
            pending.push((a + length, a_end, b + length, b_end));
        }
    }
    total
}

#[cfg(test)]
#[path = "hltb_tests.rs"]
mod tests;

// Licencia del flujo adaptado de howlongtobeatpy 1.0.22.
/*
MIT License

Copyright (c) 2018 Michele

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
*/
