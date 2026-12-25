//! The Hetzner Cloud adapter of the compute provider port (CPV-FR-HETZ).

use std::collections::BTreeMap;
use std::time::Duration;

use serde_json::{json, Value};

use super::provider::{
    ComputeProvider, CpuKind, MachineRequest, Power, PriceQuote, Purpose, Quote, Resize,
    ServerType, ServerTypeLocation, VendorMachine, LABEL_HOST, LABEL_MANAGED,
};
use super::size::AreaFacts;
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
/// MSZ-FR-ZDER: the locations of each area, in the order of use.
pub const AREAS: &[AreaFacts] = &[
    AreaFacts { area: "europe", locations: &["fsn1", "nbg1", "hel1"] },
    AreaFacts { area: "north_america", locations: &["ash", "hil"] },
    AreaFacts { area: "asia", locations: &["sin"] },
];

const TIMEOUT: Duration = Duration::from_secs(30);
const PAGE: usize = 50;
/// The reads of an action that is in progress. A copy of a disk takes minutes.
const ACTION_READS: u32 = 450;
const ACTION_PAUSE: Duration = Duration::from_secs(2);

pub struct Hetzner {
    pub base: String,
    pub token: SecretString,
    pub server_type: String,
    pub location: String,
    pub image: String,
    /// The pause between two reads of an action, which a test makes short.
    pub pause: Duration,
}

/// The adapter of a provider record.
pub fn adapter(token: SecretString, server_type: &str, location: &str, image: &str) -> Hetzner {
    Hetzner {
        base: API.to_string(),
        token,
        server_type: server_type.to_string(),
        location: location.to_string(),
        image: image.to_string(),
        pause: ACTION_PAUSE,
    }
}

enum Call {
    Get,
    Post(Value),
    Put(Value),
    Delete,
}

impl Hetzner {
    fn send(&self, call: Call, path: &str) -> Result<Response, ComputeError> {
        let url = format!("{}{path}", self.base);
        let request = match call {
            Call::Get => Request::get(&url, TIMEOUT),
            Call::Post(body) => Request::post(&url, TIMEOUT).json(&body),
            Call::Put(body) => Request::put(&url, TIMEOUT).json(&body),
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

    /// Every entry of one list of the API, over its pages. A `query` that is not
    /// empty ends with `&`.
    fn all(&self, list: &str, query: &str) -> Result<Vec<Value>, ComputeError> {
        let mut entries = Vec::new();
        for page in 1.. {
            let page = format!("/{list}?{query}per_page={PAGE}&page={page}");
            let body = self.json(Call::Get, &page)?;
            let batch = body[list].as_array().cloned().unwrap_or_default();
            let last = batch.len() < PAGE;
            entries.extend(batch);
            if last {
                break;
            }
        }
        Ok(entries)
    }

    fn servers(&self, query: &str) -> Result<Vec<VendorMachine>, ComputeError> {
        Ok(self.all("servers", &format!("{query}&"))?.iter().filter_map(machine_of).collect())
    }

    /// Start an action of a server and wait for its end.
    fn act(&self, vendor_id: &str, action: &str, body: Value) -> Result<(), ComputeError> {
        let path = format!("/servers/{vendor_id}/actions");
        let mut answer = self.json(Call::Post(body), &format!("{path}/{action}"))?;
        for _ in 0..ACTION_READS {
            let state = &answer["action"];
            match (state["status"].as_str(), state["id"].as_u64()) {
                (Some("error"), _) => {
                    return Err(refusal(200, &json!({ "error": state["error"] })))
                }
                (Some("running"), Some(id)) => {
                    std::thread::sleep(self.pause);
                    answer = self.json(Call::Get, &format!("{path}/{id}"))?;
                }
                _ => return Ok(()),
            }
        }
        Err(ComputeError::new(ERR_PROVISIONING_FAILED, "Hetzner did not end the change in time."))
    }

    /// CPV-FR-HETZ: the IPv4 address that Hetzner makes with a server is a
    /// resource with a price of its own, so it must go with the server. The API
    /// does not say that it does, so this asks for it.
    fn end_address_with_server(&self, server: &Value) {
        let Some(id) = server["public_net"]["ipv4"]["id"].as_u64() else { return };
        let body = json!({ "auto_delete": true });
        if let Err(error) = self.json(Call::Put(body), &format!("/primary_ips/{id}")) {
            crate::logging::log_warn(
                &crate::logging::Unpublished,
                &crate::logging::BUFFER,
                &[crate::logging::Domain::Backend, crate::logging::Domain::Remote],
                "compute address is not set to end with its machine",
                crate::log_fields! { "outcome" => error.code },
            );
        }
    }

    /// CPV-FR-THTZ: the setup of a VM needs `apt`.
    fn check_image(&self, architecture: &str) -> Result<(), ComputeError> {
        let query = format!("name={}&architecture={architecture}&", self.image);
        let images = self.all("images", &query)?;
        let Some(image) = images.first() else {
            return Err(ComputeError::new(
                ERR_IMAGE_MISSING,
                "Hetzner has no image of this name for this server type. Check the provider settings.",
            ));
        };
        match image["os_flavor"].as_str() {
            Some("ubuntu" | "debian") => Ok(()),
            _ => Err(ComputeError::new(
                ERR_PROVIDER_INVALID,
                "The image must be Ubuntu or Debian. Choose another image, for example docker-ce.",
            )),
        }
    }

    /// The hourly price of the IPv4 address in each location, and the currency.
    fn address_prices(&self) -> Result<(Vec<Value>, String), ComputeError> {
        let body = self.json(Call::Get, "/pricing")?;
        let pricing = &body["pricing"];
        let ipv4 = pricing["primary_ips"]
            .as_array()
            .and_then(|kinds| kinds.iter().find(|kind| kind["type"].as_str() == Some("ipv4")))
            .and_then(|kind| kind["prices"].as_array().cloned())
            .unwrap_or_default();
        Ok((ipv4, pricing["currency"].as_str().unwrap_or("EUR").to_string()))
    }
}

/// The gross price of one location in a price list.
fn gross_in(prices: &[Value], location: &str, period: &str) -> Option<f64> {
    prices
        .iter()
        .find(|price| price["location"].as_str() == Some(location))
        .and_then(|price| price[period]["gross"].as_str())
        .and_then(|text| text.parse().ok())
}

fn hourly_in(prices: &[Value], location: &str) -> Option<f64> {
    gross_in(prices, location, "price_hourly")
}

/// The most that Hetzner bills in one month.
fn monthly_in(prices: &[Value], location: &str) -> Option<f64> {
    gross_in(prices, location, "price_monthly")
}

/// The architecture as Docker names it.
fn architecture_of(kind: &Value) -> Option<String> {
    match kind["architecture"].as_str()? {
        "x86" => Some("amd64".to_string()),
        "arm" => Some("arm64".to_string()),
        other => Some(other.to_string()),
    }
}

/// Whether a new server can have this type in this location.
fn offered_in(kind: &Value, location: &str) -> bool {
    let listed = kind["locations"].as_array().cloned().unwrap_or_default();
    match listed.iter().find(|entry| entry["name"].as_str() == Some(location)) {
        Some(entry) => entry["deprecation"].is_null() && entry["available"] != json!(false),
        None => listed.is_empty(),
    }
}

/// CPV-FR-ERRS: the typed code of one refusal. The vendor's message goes to no
/// surface, because it can echo the request.
fn refusal(status: u16, body: &Value) -> ComputeError {
    let code = body["error"]["code"].as_str().unwrap_or_default();
    match (status, code) {
        // Hetzner answers a resource limit and a maintenance with 403 too.
        (_, "resource_limit_exceeded") => ComputeError::new(
            ERR_CAPACITY,
            "The Hetzner project reached its resource limit. Destroy a server or ask for a higher limit.",
        ),
        (_, "maintenance") => ComputeError::new(
            ERR_PROVISIONING_FAILED,
            "The Hetzner API is in maintenance. Try again later.",
        ),
        (401, _) | (403, _) => ComputeError::new(
            ERR_TOKEN_REJECTED,
            "Hetzner rejected the API token. Enter a token with read and write access.",
        ),
        (_, "resource_unavailable" | "placement_error") => ComputeError::new(
            ERR_CAPACITY,
            "Hetzner has no capacity for this server type in this location. Choose another one, or try again later.",
        ),
        (_, "invalid_server_type") => ComputeError::new(
            ERR_PROVIDER_INVALID,
            "This server cannot change to this server type. Choose another one.",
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
        power: match server["status"].as_str() {
            Some("running") => Power::Running,
            Some("initializing" | "starting" | "migrating" | "rebuilding") => Power::Starting,
            Some("stopping") => Power::Stopping,
            _ => Power::Stopped,
        },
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
        server_type: server["server_type"]["name"].as_str().map(str::to_string),
        // An earlier form of the answer has the location in the data center.
        location: server["location"]["name"]
            .as_str()
            .or(server["datacenter"]["location"]["name"].as_str())
            .map(str::to_string),
    })
}

impl ComputeProvider for Hetzner {
    fn quote(&self) -> Result<Quote, ComputeError> {
        let types = self.json(Call::Get, &format!("/server_types?name={}", self.server_type))?;
        let kind =
            types["server_types"].as_array().and_then(|list| list.first()).ok_or_else(|| {
                ComputeError::new(ERR_PROVIDER_INVALID, "Hetzner has no server type of this name.")
            })?;
        let prices = kind["prices"].as_array().cloned().unwrap_or_default();
        let hourly = hourly_in(&prices, &self.location).ok_or_else(|| {
            ComputeError::new(
                ERR_PROVIDER_INVALID,
                "Hetzner does not offer this server type in this location.",
            )
        })?;
        self.check_image(kind["architecture"].as_str().unwrap_or("x86"))?;
        let (ipv4, currency) = self.address_prices()?;
        let hourly = hourly + hourly_in(&ipv4, &self.location).unwrap_or_default();
        Ok(Quote {
            price: PriceQuote { hourly, currency },
            architecture: architecture_of(kind),
            extra_cost: false,
        })
    }

    fn server_types(&self) -> Result<Vec<ServerType>, ComputeError> {
        let kinds = self.all("server_types", "")?;
        let (ipv4, currency) = self.address_prices()?;
        let type_of = |kind: &Value| {
            let prices = kind["prices"].as_array().cloned().unwrap_or_default();
            let locations = prices.iter().filter_map(|price| {
                let name = price["location"].as_str()?;
                Some(ServerTypeLocation {
                    name: name.to_string(),
                    hourly: hourly_in(&prices, name)? + hourly_in(&ipv4, name).unwrap_or_default(),
                    monthly: monthly_in(&prices, name)
                        .map(|monthly| monthly + monthly_in(&ipv4, name).unwrap_or_default()),
                    offered: offered_in(kind, name),
                })
            });
            Some(ServerType {
                name: kind["name"].as_str()?.to_string(),
                architecture: architecture_of(kind)?,
                cores: kind["cores"].as_u64().unwrap_or_default(),
                memory_gb: kind["memory"].as_f64().unwrap_or_default(),
                disk_gb: kind["disk"].as_u64(),
                cpu: match kind["cpu_type"].as_str() {
                    Some("shared") => Some(CpuKind::Shared),
                    Some("dedicated") => Some(CpuKind::Dedicated),
                    _ => None,
                },
                extra_cost: false,
                currency: currency.clone(),
                locations: locations.collect(),
            })
        };
        Ok(kinds.iter().filter_map(type_of).collect())
    }

    fn remove_left_keys(
        &self,
        purpose: Purpose,
        owner: &str,
        in_use: &dyn Fn(&str) -> bool,
    ) -> Result<(), ComputeError> {
        let selector = format!("label_selector={}%3D{owner}&", purpose.owner_label());
        for key in self.all("ssh_keys", &selector)? {
            let used = key["name"].as_str().is_some_and(in_use);
            if let (false, Some(id)) = (used, key["id"].as_u64()) {
                let response = self.send(Call::Delete, &format!("/ssh_keys/{id}"))?;
                // A key that went meanwhile is removed too.
                if response.status != 404 && !(200..300).contains(&response.status) {
                    let body = serde_json::from_slice(&response.body).unwrap_or(Value::Null);
                    return Err(refusal(response.status, &body));
                }
            }
        }
        Ok(())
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
            Ok(body) => {
                self.end_address_with_server(&body["server"]);
                machine_of(&body["server"]).ok_or_else(|| {
                    ComputeError::new(ERR_PROVISIONING_FAILED, "Hetzner answered with no server.")
                })
            }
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

    /// The end of a graceful stop shows in the status and not in the action.
    fn stop(&self, vendor_id: &str, force: bool) -> Result<(), ComputeError> {
        let action = if force { "poweroff" } else { "shutdown" };
        self.act(vendor_id, action, json!({}))
    }

    /// CLH-FR-ZLJS. With `upgrade_disk` off, the server can go back to a type
    /// with a smaller disk.
    fn resize(&self, vendor_id: &str, size: &Resize) -> Result<(), ComputeError> {
        let body =
            json!({ "server_type": size.server_type, "upgrade_disk": size.disk_gb.is_some() });
        self.act(vendor_id, "change_type", body)
    }

    fn destroy(&self, vendor_id: &str) -> Result<(), ComputeError> {
        // Again, because a new server can hold its address locked. A server
        // that does not answer here is still deleted.
        if let Ok(body) = self.json(Call::Get, &format!("/servers/{vendor_id}")) {
            self.end_address_with_server(&body["server"]);
        }
        let response = self.send(Call::Delete, &format!("/servers/{vendor_id}"))?;
        match response.status {
            404 | 200..=299 => Ok(()),
            status => {
                let body = serde_json::from_slice(&response.body).unwrap_or(Value::Null);
                Err(refusal(status, &body))
            }
        }
    }

    fn list(&self, purpose: Purpose) -> Result<Vec<VendorMachine>, ComputeError> {
        self.servers(&match purpose {
            Purpose::Run => format!("label_selector={LABEL_MANAGED}%3Dtrue"),
            Purpose::Host => format!("label_selector={LABEL_HOST}"),
        })
    }
}
