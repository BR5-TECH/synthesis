//! The Hetzner Cloud adapter of the compute provider port (CPV-FR-HETZ).

use std::collections::BTreeMap;
use std::time::Duration;

use serde_json::{json, Value};

use super::provider::{ComputeProvider, MachineRequest, PriceQuote, VendorMachine, LABEL_MANAGED};
use super::{
    ComputeError, ERR_CAPACITY, ERR_IMAGE_MISSING, ERR_PROVIDER_INVALID, ERR_PROVISIONING_FAILED,
    ERR_TOKEN_REJECTED,
};
use crate::agentic::SecretString;
use crate::http::{Request, Response};

pub const API: &str = "https://api.hetzner.cloud/v1";
pub const DEFAULT_SERVER_TYPE: &str = "cx33";
pub const DEFAULT_LOCATION: &str = "fsn1";
/// CPV-FR-DIMG.
pub const DEFAULT_IMAGE: &str = "docker-ce";

const TIMEOUT: Duration = Duration::from_secs(30);
const PAGE: usize = 50;

pub struct Hetzner {
    pub base: String,
    pub token: SecretString,
    pub server_type: String,
    pub location: String,
    pub image: String,
}

enum Call {
    Get,
    Post(Value),
    Delete,
}

impl Hetzner {
    fn send(&self, call: Call, path: &str) -> Result<Response, ComputeError> {
        let url = format!("{}{path}", self.base);
        let request = match call {
            Call::Get => Request::get(&url, TIMEOUT),
            Call::Post(body) => Request::post(&url, TIMEOUT).json(&body),
            Call::Delete => Request::delete(&url, TIMEOUT),
        };
        request.bearer(self.token.expose()).statuses_as_responses().send().map_err(|error| {
            ComputeError::new(
                ERR_PROVISIONING_FAILED,
                format!("The Hetzner API did not answer: {error}."),
            )
        })
    }

    /// The JSON body of a 2xx answer, or the typed error of the refusal.
    fn json(&self, call: Call, path: &str) -> Result<Value, ComputeError> {
        let response = self.send(call, path)?;
        let body: Value = serde_json::from_slice(&response.body).unwrap_or(Value::Null);
        if (200..300).contains(&response.status) {
            return Ok(body);
        }
        Err(refusal(response.status, &body))
    }

    fn servers(&self, query: &str) -> Result<Vec<VendorMachine>, ComputeError> {
        let mut machines = Vec::new();
        for page in 1.. {
            let body =
                self.json(Call::Get, &format!("/servers?{query}&per_page={PAGE}&page={page}"))?;
            let batch = body["servers"].as_array().cloned().unwrap_or_default();
            machines.extend(batch.iter().filter_map(machine_of));
            if batch.len() < PAGE {
                break;
            }
        }
        Ok(machines)
    }
}

/// CPV-FR-ERRS: the typed code of one refusal. The vendor's message goes to no
/// surface, because it can echo the request.
fn refusal(status: u16, body: &Value) -> ComputeError {
    let code = body["error"]["code"].as_str().unwrap_or_default();
    match (status, code) {
        (401, _) | (403, _) => ComputeError::new(
            ERR_TOKEN_REJECTED,
            "Hetzner rejected the API token. Enter a token with read and write access.",
        ),
        (_, "resource_limit_exceeded") => ComputeError::new(
            ERR_CAPACITY,
            "The Hetzner project reached its resource limit. Destroy a server or ask for a higher limit.",
        ),
        (_, "resource_unavailable" | "placement_error") => ComputeError::new(
            ERR_CAPACITY,
            "Hetzner has no capacity for this server type in this location. Choose another one, or try again later.",
        ),
        (_, "invalid_input") => ComputeError::new(
            ERR_PROVIDER_INVALID,
            "Hetzner refused the server settings. Check the server type, the location, and the image.",
        ),
        (_, "not_found") => ComputeError::new(
            ERR_IMAGE_MISSING,
            "Hetzner does not have the server type, location, or image. Check the provider settings.",
        ),
        _ => ComputeError::new(
            ERR_PROVISIONING_FAILED,
            format!("The Hetzner API refused the request ({status} {code})."),
        ),
    }
}

fn machine_of(server: &Value) -> Option<VendorMachine> {
    Some(VendorMachine {
        vendor_id: server["id"].as_u64()?.to_string(),
        name: server["name"].as_str()?.to_string(),
        address: server["public_net"]["ipv4"]["ip"].as_str().map(str::to_string),
        running: server["status"].as_str() == Some("running"),
        labels: server["labels"]
            .as_object()
            .map(|labels| {
                labels
                    .iter()
                    .filter_map(|(k, v)| Some((k.clone(), v.as_str()?.to_string())))
                    .collect::<BTreeMap<_, _>>()
            })
            .unwrap_or_default(),
        created_at: server["created"].as_str().map(str::to_string),
    })
}

impl ComputeProvider for Hetzner {
    fn quote(&self) -> Result<PriceQuote, ComputeError> {
        let types = self.json(Call::Get, &format!("/server_types?name={}", self.server_type))?;
        let kind =
            types["server_types"].as_array().and_then(|list| list.first()).ok_or_else(|| {
                ComputeError::new(ERR_PROVIDER_INVALID, "Hetzner has no server type of this name.")
            })?;
        let hourly = kind["prices"]
            .as_array()
            .and_then(|prices| {
                prices.iter().find(|p| p["location"].as_str() == Some(self.location.as_str()))
            })
            .and_then(|price| price["price_hourly"]["gross"].as_str())
            .and_then(|text| text.parse::<f64>().ok())
            .ok_or_else(|| {
                ComputeError::new(
                    ERR_PROVIDER_INVALID,
                    "Hetzner does not offer this server type in this location.",
                )
            })?;
        let pricing = self.json(Call::Get, "/pricing")?;
        let currency = pricing["pricing"]["currency"].as_str().unwrap_or("EUR").to_string();
        Ok(PriceQuote { hourly, currency })
    }

    fn provision(&self, request: &MachineRequest) -> Result<VendorMachine, ComputeError> {
        // CPV-FR-IDEM: a name the project already holds is that machine.
        if let Some(existing) = self.find(&request.name)? {
            return Ok(existing);
        }
        // The client key goes in as a key resource, so Hetzner sets no root
        // password. The resource is removed after the create call.
        let key = self.json(
            Call::Post(json!({
                "name": request.name,
                "public_key": request.public_key,
                "labels": request.labels,
            })),
            "/ssh_keys",
        )?;
        let key_id = key["ssh_key"]["id"].as_u64();
        let created = self.json(
            Call::Post(json!({
                "name": request.name,
                "server_type": self.server_type,
                "location": self.location,
                "image": self.image,
                "labels": request.labels,
                "user_data": request.user_data,
                "ssh_keys": [request.name],
                "start_after_create": true,
            })),
            "/servers",
        );
        if let Some(key_id) = key_id {
            let _ = self.send(Call::Delete, &format!("/ssh_keys/{key_id}"));
        }
        match created {
            Ok(body) => machine_of(&body["server"]).ok_or_else(|| {
                ComputeError::new(ERR_PROVISIONING_FAILED, "Hetzner answered with no server.")
            }),
            // A create whose answer was lost, or a name that exists by now.
            Err(error) => self.find(&request.name).ok().flatten().ok_or(error),
        }
    }

    fn status(&self, vendor_id: &str) -> Result<Option<VendorMachine>, ComputeError> {
        let response = self.send(Call::Get, &format!("/servers/{vendor_id}"))?;
        let body: Value = serde_json::from_slice(&response.body).unwrap_or(Value::Null);
        match response.status {
            404 => Ok(None),
            200..=299 => Ok(machine_of(&body["server"])),
            status => Err(refusal(status, &body)),
        }
    }

    fn find(&self, name: &str) -> Result<Option<VendorMachine>, ComputeError> {
        Ok(self.servers(&format!("name={name}"))?.into_iter().find(|m| m.name == name))
    }

    fn start(&self, vendor_id: &str) -> Result<(), ComputeError> {
        let path = format!("/servers/{vendor_id}/actions/poweron");
        self.json(Call::Post(json!({})), &path).map(|_| ())
    }

    fn destroy(&self, vendor_id: &str) -> Result<(), ComputeError> {
        let response = self.send(Call::Delete, &format!("/servers/{vendor_id}"))?;
        match response.status {
            404 | 200..=299 => Ok(()),
            status => {
                let body = serde_json::from_slice(&response.body).unwrap_or(Value::Null);
                Err(refusal(status, &body))
            }
        }
    }

    fn list(&self) -> Result<Vec<VendorMachine>, ComputeError> {
        self.servers(&format!("label_selector={LABEL_MANAGED}%3Dtrue"))
    }
}
