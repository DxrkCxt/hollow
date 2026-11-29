// SPDX-License-Identifier: GPL-3.0-only

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use hollow_data::ProfileProperty;
use serde_json::Value;
use tokio::sync::Semaphore;
use uuid::Uuid;

const MAX_ENTRIES: usize = 512;
const MAX_LOOKUPS: usize = 8;
const POSITIVE_TTL: Duration = Duration::from_secs(30 * 60);
const NEGATIVE_TTL: Duration = Duration::from_secs(30);
const LOOKUP_TIMEOUT: Duration = Duration::from_secs(2);
const MAX_RESPONSE: u64 = 16 * 1024;

struct CachedSkin {
    expires: Instant,
    property: Option<ProfileProperty>,
}

pub(crate) struct SkinLookup {
    http: ureq::Agent,
    permits: Arc<Semaphore>,
    cache: Mutex<HashMap<String, CachedSkin>>,
}

impl SkinLookup {
    pub(crate) fn new() -> Self {
        let http = ureq::Agent::config_builder()
            .https_only(true)
            .max_redirects(0)
            .timeout_global(Some(Duration::from_millis(950)))
            .build()
            .new_agent();
        Self {
            http,
            permits: Arc::new(Semaphore::new(MAX_LOOKUPS)),
            cache: Mutex::new(HashMap::new()),
        }
    }

    pub(crate) async fn lookup(&self, name: &str) -> Option<ProfileProperty> {
        if !valid_name(name) {
            return None;
        }
        let key = name.to_ascii_lowercase();
        let now = Instant::now();
        if let Some(entry) = self.cache.lock().unwrap().get(&key)
            && entry.expires > now
        {
            return entry.property.clone();
        }

        // Optional lookups never queue behind a saturated upstream.
        let permit = self.permits.clone().try_acquire_owned().ok()?;
        let agent = self.http.clone();
        let name = key.clone();
        let task = tokio::task::spawn_blocking(move || {
            let _permit = permit;
            fetch_skin(&agent, &name)
        });
        let skin = tokio::time::timeout(LOOKUP_TIMEOUT, task)
            .await
            .ok()
            .and_then(Result::ok)
            .flatten();
        let finished_at = Instant::now();
        let expires = finished_at
            + if skin.is_some() {
                POSITIVE_TTL
            } else {
                NEGATIVE_TTL
            };
        let mut cache = self.cache.lock().unwrap();
        if cache.len() >= MAX_ENTRIES {
            cache.retain(|_, entry| entry.expires > finished_at);
        }
        if cache.len() >= MAX_ENTRIES
            && let Some(oldest_key) = cache
                .iter()
                .min_by_key(|(_, entry)| entry.expires)
                .map(|(k, _)| k.clone())
        {
            cache.remove(&oldest_key);
        }
        cache.insert(
            key,
            CachedSkin {
                expires,
                property: skin.clone(),
            },
        );
        skin
    }
}

fn valid_name(name: &str) -> bool {
    (1..=16).contains(&name.len()) && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

fn fetch_skin(agent: &ureq::Agent, name: &str) -> Option<ProfileProperty> {
    let account = fetch_json(
        agent,
        &format!("https://api.minecraftservices.com/minecraft/profile/lookup/name/{name}"),
    )?;
    // Format a parsed UUID so the response cannot add URL delimiters.
    let id = Uuid::parse_str(account.get("id")?.as_str()?).ok()?;
    let response = fetch_json(
        agent,
        &format!(
            "https://sessionserver.mojang.com/session/minecraft/profile/{}?unsigned=false",
            id.simple()
        ),
    )?;
    texture_property(&response, id)
}

fn fetch_json(agent: &ureq::Agent, url: &str) -> Option<Value> {
    let mut response = agent.get(url).call().ok()?;
    if response.status().as_u16() != 200 {
        return None;
    }
    response
        .body_mut()
        .with_config()
        .limit(MAX_RESPONSE)
        .read_json()
        .ok()
}

fn texture_property(response: &Value, expected: Uuid) -> Option<ProfileProperty> {
    if Uuid::parse_str(response.get("id")?.as_str()?).ok()? != expected {
        return None;
    }
    let texture = response
        .get("properties")?
        .as_array()?
        .iter()
        .find(|value| value.get("name").and_then(Value::as_str) == Some("textures"))?;
    let value = texture.get("value")?.as_str()?;
    let signature = texture.get("signature")?.as_str()?;
    if value.is_empty() || value.len() > 8192 || signature.is_empty() || signature.len() > 2048 {
        return None;
    }
    Some(ProfileProperty::new(
        "textures",
        value,
        Some(signature.to_owned()),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lookup_accepts_only_game_names() {
        assert!(valid_name("Java_Player1"));
        assert!(!valid_name("invalid/name"));
        assert!(!valid_name("a".repeat(17).as_str()));
        assert!(!valid_name("Ж"));
    }

    #[test]
    fn texture_must_be_signed_and_match_the_account() {
        let id = Uuid::nil();
        let mut body = serde_json::json!({
            "id": id.simple().to_string(),
            "properties": [{"name": "textures", "value": "encoded", "signature": "signed"}]
        });
        assert!(texture_property(&body, id).is_some());
        assert!(texture_property(&body, Uuid::from_u128(1)).is_none());
        body["properties"][0]["signature"] = Value::Null;
        assert!(texture_property(&body, id).is_none());
    }
}
