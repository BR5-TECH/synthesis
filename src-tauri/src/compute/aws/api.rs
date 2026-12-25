//! The signed calls to AWS and what AWS answers: XML from EC2, and JSON from
//! the parameter store and the price list (AWP-FR-RKQY, AWP-FR-BVFF).

use std::sync::Arc;
use std::time::Duration;

use serde_json::Value;

use super::login::Login;
use super::sign::{signed_headers, timestamp, Call};
use crate::compute::manager::system_now_ms;
use crate::compute::{
    ComputeError, ERR_CAPACITY, ERR_IMAGE_MISSING, ERR_PERMISSION, ERR_PROVIDER_INVALID,
    ERR_PROVISIONING_FAILED, ERR_TOKEN_REJECTED,
};
use crate::http::{Request, Response};

const TIMEOUT: Duration = Duration::from_secs(30);
/// The one region whose price list service the application asks.
const PRICE_REGION: &str = "us-east-1";
/// AWP-FR-OKJR.
const PRICE_RETRIES: u32 = 4;
const EC2_VERSION: &str = "2016-11-15";

/// Where the services of one region are.
#[derive(Clone, Debug, PartialEq)]
pub struct Services {
    pub ec2: String,
    pub ssm: String,
    pub pricing: String,
    /// The service that answers the public address of the caller.
    pub address: String,
}

impl Services {
    pub fn of(region: &str) -> Self {
        Self {
            ec2: format!("https://ec2.{region}.amazonaws.com"),
            ssm: format!("https://ssm.{region}.amazonaws.com"),
            pricing: format!("https://api.pricing.{PRICE_REGION}.amazonaws.com"),
            address: "https://checkip.amazonaws.com".to_string(),
        }
    }
}

/// One element of an EC2 answer.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Element {
    name: String,
    text: String,
    children: Vec<Element>,
}

impl Element {
    fn of(node: roxmltree::Node<'_, '_>) -> Self {
        Self {
            name: node.tag_name().name().to_string(),
            text: node.text().unwrap_or_default().trim().to_string(),
            children: node.children().filter(|n| n.is_element()).map(Element::of).collect(),
        }
    }

    fn parse(bytes: &[u8]) -> Option<Self> {
        let text = std::str::from_utf8(bytes).ok()?;
        Some(Self::of(roxmltree::Document::parse(text).ok()?.root_element()))
    }

    /// The element at `path`, where each part is a child of the one before.
    pub fn at(&self, path: &str) -> Option<&Element> {
        path.split('/').try_fold(self, |held, name| held.children.iter().find(|c| c.name == name))
    }

    /// The text at `path`, empty where there is none.
    pub fn text(&self, path: &str) -> &str {
        self.at(path).map_or("", |found| found.text.as_str())
    }

    /// The entries of the list at `path`.
    pub fn items(&self, path: &str) -> impl Iterator<Item = &Element> {
        let list = self.at(path).map_or(&[][..], |found| &found.children);
        list.iter().filter(|child| child.name == "item")
    }

    pub fn value(&self) -> &str {
        &self.text
    }
}

/// Why a call gave no result.
#[derive(Debug)]
pub enum Failure {
    /// AWS refused it with this code.
    Refused(String),
    /// No answer came. The call can have worked.
    Silent(ComputeError),
    Other(ComputeError),
}

impl Failure {
    pub fn is(&self, code: &str) -> bool {
        matches!(self, Failure::Refused(found) if found == code)
    }

    /// CPV-FR-ERRS: the typed code. The sentence holds the code of AWS and
    /// nothing else of its answer, because a message can echo the request.
    pub fn of(self, action: &str) -> ComputeError {
        let code = match self {
            Failure::Refused(code) => code,
            Failure::Silent(error) | Failure::Other(error) => return error,
        };
        crate::logging::log_warn(
            &crate::logging::Unpublished,
            &crate::logging::BUFFER,
            &[crate::logging::Domain::Backend, crate::logging::Domain::Remote],
            "compute request refused by AWS",
            crate::log_fields! { "action" => action, "code" => code.as_str() },
        );
        let (kind, sentence) = match code.as_str() {
            "UnauthorizedOperation" | "AccessDenied" | "AccessDeniedException" => (
                ERR_PERMISSION,
                format!("The AWS role does not permit {action}. Ask for this right, or sign in again with another role."),
            ),
            "InsufficientInstanceCapacity" | "InsufficientHostCapacity" => (
                ERR_CAPACITY,
                "AWS has no capacity for this instance type now. Choose another type or region, or try again later.".into(),
            ),
            "VcpuLimitExceeded" | "InstanceLimitExceeded" | "MaxSpotInstanceCountExceeded"
            | "VolumeLimitExceeded" | "VolumeModificationSizeLimitExceeded" | "PendingVerification" => (
                ERR_CAPACITY,
                format!("The AWS account reached a limit ({code}). Destroy a VM, or ask AWS for a higher limit."),
            ),
            "AuthFailure" | "OptInRequired" | "InvalidClientTokenId" | "SignatureDoesNotMatch"
            | "UnrecognizedClientException" | "InvalidSignatureException" | "Blocked" => (
                ERR_TOKEN_REJECTED,
                format!("AWS rejected the credentials ({code}). Check that the region is enabled for the account, and that the clock of this computer is correct."),
            ),
            "DefaultVpcDoesNotExist" | "MissingInput" | "VPCIdNotSpecified" => {
                (ERR_PROVIDER_INVALID, NO_DEFAULT_NETWORK.into())
            }
            "InvalidSubnetID.NotFound" | "InvalidSubnetID.Malformed" | "InvalidSubnet" => (
                ERR_PROVIDER_INVALID,
                "AWS has no such subnet in this region. Check the subnet in the provider settings.".into(),
            ),
            // AWP-FR-WLYO.
            "VolumeModificationRateExceeded" | "IncorrectModificationState" => (
                ERR_PROVIDER_INVALID,
                "AWS changed this disk a short time ago, and permits the next change only after some hours. Keep the size of the disk, or try again later.".into(),
            ),
            "InvalidInstanceAttributeValue" | "InvalidInstanceType" | "Unsupported" | "InvalidParameterCombination"
            | "InvalidParameterValue" => (
                ERR_PROVIDER_INVALID,
                format!("AWS refused the VM settings ({code}). Check the instance type, the image, and the subnet."),
            ),
            code if code.starts_with("InvalidAMI") || code == "ParameterNotFound" => (
                ERR_IMAGE_MISSING,
                "AWS does not have the image in this region. Check the provider settings.".into(),
            ),
            code => (ERR_PROVISIONING_FAILED, format!("AWS refused the request {action} ({code}).")),
        };
        ComputeError::new(kind, sentence)
    }
}

/// AWP-FR-RZAX.
pub const NO_DEFAULT_NETWORK: &str =
    "The AWS region has no default network. Enter the id of a subnet in the provider settings.";

/// Whether AWS refused credentials that are only too old.
fn is_expired(code: &str) -> bool {
    matches!(code, "RequestExpired" | "ExpiredToken" | "ExpiredTokenException")
}

/// The caller of one role in one region.
pub struct Client {
    pub services: Services,
    pub region: String,
    pub login: Arc<Login>,
    pub account: String,
    pub role: String,
    /// The pause between two tries, which a test makes short.
    pub pause: Duration,
}

struct Form<'a> {
    base: &'a str,
    region: &'a str,
    service: &'a str,
    content_type: &'static str,
    target: Option<&'a str>,
    body: Vec<u8>,
}

impl Client {
    fn send(&self, form: &Form<'_>) -> Result<Response, Failure> {
        let credentials =
            self.login.credentials(&self.account, &self.role).map_err(Failure::Other)?;
        let url = url::Url::parse(form.base).map_err(|_| {
            Failure::Other(ComputeError::new(ERR_PROVIDER_INVALID, "The AWS region is not valid."))
        })?;
        let port = url.port().map(|port| format!(":{port}")).unwrap_or_default();
        let host = format!("{}{port}", url.host_str().unwrap_or_default());
        let mut headers = vec![("content-type", form.content_type.to_string())];
        headers.extend(form.target.map(|target| ("x-amz-target", target.to_string())));
        let call = Call {
            region: form.region,
            service: form.service,
            host: &host,
            headers,
            body: &form.body,
        };
        let mut request = Request::post(url.as_str(), TIMEOUT)
            .body(form.content_type, form.body.clone())
            .max_redirects(0)
            .statuses_as_responses();
        if let Some(target) = form.target {
            request = request.header("x-amz-target", target);
        }
        for (name, value) in signed_headers(&call, &credentials, &timestamp(system_now_ms())) {
            request = request.credential(name, &value);
        }
        request.send().map_err(|error| {
            Failure::Silent(ComputeError::new(
                ERR_PROVISIONING_FAILED,
                format!("AWS did not answer: {error}."),
            ))
        })
    }

    /// Send a call, one more time with new credentials where they expired.
    fn call<T>(
        &self,
        form: Form<'_>,
        read: impl Fn(&Response) -> Result<T, String>,
    ) -> Result<T, Failure> {
        let first = read(&self.send(&form)?);
        match first {
            Err(code) if is_expired(&code) => {
                self.login.forget_credentials();
                read(&self.send(&form)?).map_err(Failure::Refused)
            }
            other => other.map_err(Failure::Refused),
        }
    }

    /// One action of the EC2 API.
    pub fn ec2(&self, action: &str, params: &[(String, String)]) -> Result<Element, Failure> {
        let mut form = url::form_urlencoded::Serializer::new(String::new());
        form.append_pair("Action", action).append_pair("Version", EC2_VERSION);
        form.extend_pairs(params);
        let form = Form {
            base: &self.services.ec2,
            region: &self.region,
            service: "ec2",
            content_type: "application/x-www-form-urlencoded; charset=utf-8",
            target: None,
            body: form.finish().into_bytes(),
        };
        self.call(form, |response| {
            let answer = Element::parse(&response.body);
            if (200..300).contains(&response.status) {
                return answer.ok_or_else(|| "UnreadableAnswer".to_string());
            }
            let code = answer.as_ref().map(|a| a.text("Errors/Error/Code")).unwrap_or_default();
            Err(code_or_status(code, response.status))
        })
    }

    /// Every entry of the list `list` of an EC2 action, over its pages.
    pub fn ec2_all(
        &self,
        action: &str,
        params: &[(String, String)],
        list: &str,
    ) -> Result<Vec<Element>, Failure> {
        let mut entries = Vec::new();
        let mut next = String::new();
        loop {
            let mut params = params.to_vec();
            if !next.is_empty() {
                params.push(("NextToken".to_string(), next.clone()));
            }
            let answer = self.ec2(action, &params)?;
            entries.extend(answer.items(list).cloned());
            let token = answer.text("nextToken");
            if token.is_empty() || token == next {
                return Ok(entries);
            }
            next = token.to_string();
        }
    }

    fn json(&self, form: Form<'_>) -> Result<Value, Failure> {
        self.call(form, |response| {
            let body: Value = serde_json::from_slice(&response.body).unwrap_or(Value::Null);
            if (200..300).contains(&response.status) {
                return Ok(body);
            }
            let code = body["__type"].as_str().unwrap_or_default();
            Err(code_or_status(code.rsplit('#').next().unwrap_or_default(), response.status))
        })
    }

    /// One public parameter of the region.
    pub fn parameter(&self, name: &str) -> Result<String, ComputeError> {
        let form = Form {
            base: &self.services.ssm,
            region: &self.region,
            service: "ssm",
            content_type: "application/x-amz-json-1.1",
            target: Some("AmazonSSM.GetParameter"),
            body: serde_json::json!({ "Name": name }).to_string().into_bytes(),
        };
        let body = self.json(form).map_err(|failure| failure.of("ssm:GetParameter"))?;
        let value = body["Parameter"]["Value"].as_str().map(str::to_string);
        value.ok_or_else(|| Failure::Refused("ParameterNotFound".into()).of("ssm:GetParameter"))
    }

    /// One page of the price list. AWP-FR-OKJR: AWS throttles many requests at
    /// one time, so a refused one waits longer each time.
    pub fn products(&self, request: &Value) -> Result<Value, ComputeError> {
        let mut again = 0;
        loop {
            match self.products_page(request) {
                Err(failure) if failure.is("ThrottlingException") && again < PRICE_RETRIES => {
                    again += 1;
                    std::thread::sleep(self.pause * again);
                }
                answer => return answer.map_err(|failure| failure.of("pricing:GetProducts")),
            }
        }
    }

    fn products_page(&self, request: &Value) -> Result<Value, Failure> {
        let form = Form {
            base: &self.services.pricing,
            region: PRICE_REGION,
            service: "pricing",
            content_type: "application/x-amz-json-1.1",
            target: Some("AWSPriceListService.GetProducts"),
            body: request.to_string().into_bytes(),
        };
        self.json(form)
    }
}

/// A code of AWS is a word. Any other text is not shown.
fn code_or_status(code: &str, status: u16) -> String {
    let plain = !code.is_empty()
        && code.len() <= 80
        && code.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'));
    if plain {
        code.to_string()
    } else {
        format!("status {status}")
    }
}

/// `prefix.N` parameters for a list of values.
pub fn numbered(prefix: &str, values: &[&str]) -> Vec<(String, String)> {
    let numbered = values.iter().enumerate();
    numbered.map(|(n, value)| (format!("{prefix}.{}", n + 1), value.to_string())).collect()
}

/// The filters of a `Describe` action.
pub fn filters(filters: &[(&str, &[&str])]) -> Vec<(String, String)> {
    let mut params = Vec::new();
    for (n, (name, values)) in filters.iter().enumerate() {
        let prefix = format!("Filter.{}", n + 1);
        params.push((format!("{prefix}.Name"), name.to_string()));
        params.extend(numbered(&format!("{prefix}.Value"), values));
    }
    params
}

pub fn pair(name: &str, value: impl Into<String>) -> (String, String) {
    (name.to_string(), value.into())
}
