use std::time::{Duration, Instant};

use percent_encoding::{NON_ALPHANUMERIC, utf8_percent_encode};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use ureq::http::StatusCode;

use super::{
    Cancellation, Service, SuggestError, absolute_env_path, generate_json, registered_service,
};

const CATALOG_BUDGET: Duration = Duration::from_secs(8);
const CATALOG_LIMIT: u64 = 2 * 1024 * 1024;

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub(crate) struct ModelRef {
    #[serde(rename = "providerID")]
    pub provider: String,
    pub id: String,
}

impl ModelRef {
    pub fn key(&self) -> String {
        format!("{}/{}", self.provider, self.id)
    }
}

#[derive(Deserialize)]
pub(crate) struct Model {
    #[serde(flatten)]
    pub reference: ModelRef,
    pub name: String,
    enabled: bool,
    capabilities: Capabilities,
}

#[derive(Deserialize)]
struct Capabilities {
    output: Vec<String>,
}

impl Model {
    fn supports_text(&self) -> bool {
        self.enabled
            && self
                .capabilities
                .output
                .iter()
                .any(|output| output == "text")
    }

    pub fn label(&self) -> String {
        format!("{} · {}", self.name, self.reference.provider)
    }
}

pub(crate) struct ModelCatalog {
    pub default: Option<Model>,
    pub models: Vec<Model>,
}

pub(crate) fn test_model(
    model: Option<&ModelRef>,
    cancel: &Cancellation,
) -> Result<(), SuggestError> {
    let [reply]: [String; 1] = generate_json(
        "Return a JSON array containing one string, \"ready\". Return only the JSON.",
        model,
        cancel,
    )?;
    if reply.eq_ignore_ascii_case("ready") {
        Ok(())
    } else {
        Err(SuggestError::InvalidResponse)
    }
}

pub(crate) fn load_models(cancel: &Cancellation) -> Result<ModelCatalog, SuggestError> {
    let deadline = Instant::now() + CATALOG_BUDGET;
    let service = registered_service(deadline, cancel)?;
    let query = location_query();
    let models = service.read_catalog(&format!("/api/model{query}"), deadline, cancel)?;
    let default = service.read_catalog(&format!("/api/model/default{query}"), deadline, cancel)?;
    Ok(catalog(models, default))
}

/// Have OpenCode load the providers for the config location generation uses, without asking
/// a model anything. It loads them on first use and drops them when idle, and a request that
/// lands while they load finds no model.
pub(crate) fn warm_up() {
    let cancel = Cancellation::default();
    let deadline = Instant::now() + CATALOG_BUDGET;
    if let Ok(service) = registered_service(deadline, &cancel) {
        let route = format!("/api/model/default{}", location_query());
        let _ = service.read_catalog::<Option<Model>>(&route, deadline, &cancel);
    }
}

/// One-shot generation uses OpenCode's base config directory, independent of the draft.
fn location_query() -> String {
    let location = absolute_env_path("OPENCODE_CONFIG_DIR")
        .or_else(|| absolute_env_path("XDG_CONFIG_HOME").map(|root| root.join("opencode")))
        .or_else(|| absolute_env_path("HOME").map(|home| home.join(".config/opencode")));
    location
        .as_deref()
        .filter(|path| path.is_dir())
        .and_then(|path| path.to_str())
        .map(|path| {
            format!(
                "?location%5Bdirectory%5D={}",
                utf8_percent_encode(path, NON_ALPHANUMERIC)
            )
        })
        .unwrap_or_default()
}

fn catalog(mut models: Vec<Model>, default: Option<Model>) -> ModelCatalog {
    let default = default.filter(Model::supports_text);
    models.retain(Model::supports_text);
    models.sort_by(|a, b| {
        a.reference
            .provider
            .cmp(&b.reference.provider)
            .then_with(|| a.reference.id.cmp(&b.reference.id))
    });
    models.dedup_by(|a, b| a.reference == b.reference);
    ModelCatalog { default, models }
}

impl Service {
    fn read_catalog<T: DeserializeOwned>(
        &self,
        route: &str,
        deadline: Instant,
        cancel: &Cancellation,
    ) -> Result<T, SuggestError> {
        #[derive(Deserialize)]
        struct Response<T> {
            data: T,
        }

        let (status, contents) = self.request(route, None, CATALOG_LIMIT, deadline, cancel)?;
        match status {
            StatusCode::OK => serde_json::from_slice::<Response<T>>(&contents)
                .map(|response| response.data)
                .map_err(|_| SuggestError::InvalidResponse),
            StatusCode::NOT_FOUND => Err(SuggestError::Unsupported),
            _ => Err(SuggestError::RequestFailed),
        }
    }
}

#[cfg(test)]
mod tests;
