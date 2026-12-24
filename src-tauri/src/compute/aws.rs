//! The AWS adapter of the compute provider port
//! (`specifications/core/AWP-aws-provider.md`).

pub mod api;
pub mod login;
mod network;
mod prices;
pub mod sign;

use std::sync::Arc;
use std::time::Duration;

use base64::Engine as _;
use serde::{Deserialize, Serialize};

use self::api::{filters, pair, Client, Element, Failure};
use super::provider::{
    ComputeProvider, MachineRequest, PriceQuote, Quote, ServerType, ServerTypeLocation,
    VendorMachine, LABEL_MANAGED, LABEL_OWNER,
};
use super::{ComputeError, ERR_IMAGE_MISSING, ERR_PROVIDER_INVALID, ERR_PROVISIONING_FAILED};

/// AWP-FR-WQQT.
pub const DEFAULT_REGION: &str = "us-east-1";
pub const DEFAULT_TYPE: &str = "m7i-flex.xlarge";
pub const DEFAULT_IMAGE: &str = "ubuntu-24.04";
pub const DEFAULT_DISK_GB: u32 = 80;
pub const DISK_GB: std::ops::RangeInclusive<u32> = 20..=1000;

/// The pause between two reads of a state that changes.
const PAUSE: Duration = Duration::from_secs(2);
/// AWP-FR-RZVO: the reads in 60 seconds.
const LISTED_READS: u32 = 30;
/// AWP-FR-XUNU.
const GONE_READS: u32 = 3;
/// AWP-FR-IZGF: the tries to start a VM that still stops.
const START_TRIES: u32 = 60;
/// The tries of a create call whose new firewall group AWS does not know yet.
const GROUP_TRIES: u32 = 5;
/// AWP-FR-NYXZ.
const PROCESSORS: std::ops::RangeInclusive<u64> = 2..=32;
const LEAST_MEMORY_GB: f64 = 4.0;

/// AWP-FR-OWLF: the settings that only this kind of provider has. They hold no
/// secret.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AwsSettings {
    pub start_url: String,
    /// The region of IAM Identity Center, which can differ from that of the VMs.
    pub sso_region: String,
    pub account_id: String,
    pub account_name: String,
    pub role_name: String,
    pub disk_gb: u32,
    /// Empty for the default network of the region.
    pub subnet_id: String,
}

/// Whether the text is the name of a region of the commercial partition.
pub fn is_region(text: &str) -> bool {
    let plain = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-';
    text.len() <= 32
        && text.split('-').count() >= 3
        && text.split('-').all(|part| !part.is_empty())
        && text.chars().all(plain)
        && !text.starts_with("cn-")
        && !text.starts_with("us-gov-")
}

pub struct Aws {
    pub client: Client,
    pub settings: AwsSettings,
    pub server_type: String,
    pub image: String,
    /// The pause of [`PAUSE`], which a test makes short.
    pub pause: Duration,
}

/// What a create call needs to know of the instance type and the image.
struct Plan {
    architecture: &'static str,
    image: String,
    /// The name of the root disk in the image.
    root_disk: String,
}

/// The architecture as Docker names it.
fn architecture_of(kind: &Element) -> Option<&'static str> {
    kind.items("processorInfo/supportedArchitectures").find_map(|entry| match entry.value() {
        "x86_64" => Some("amd64"),
        "arm64" => Some("arm64"),
        _ => None,
    })
}

/// The same as the names of EC2.
fn at_aws(architecture: &str) -> &'static str {
    if architecture == "arm64" {
        "arm64"
    } else {
        "x86_64"
    }
}

/// `None` where the instance ended or ends (AWP-FR-XUNU).
fn machine_of(instance: &Element) -> Option<VendorMachine> {
    let state = instance.text("instanceState/name");
    if matches!(state, "terminated" | "shutting-down") {
        return None;
    }
    let text = |path: &str| Some(instance.text(path).to_string()).filter(|text| !text.is_empty());
    let mut labels: std::collections::BTreeMap<String, String> = instance
        .items("tagSet")
        .map(|tag| (tag.text("key").to_string(), tag.text("value").to_string()))
        .collect();
    Some(VendorMachine {
        vendor_id: text("instanceId")?,
        name: labels.remove("Name").unwrap_or_default(),
        address: text("ipAddress"),
        running: state == "running",
        labels,
        created_at: text("launchTime"),
    })
}

/// AWP-FR-SPIR: the user-data of each vendor, and what EC2 images need on top
/// so that `root` can log in with the client key.
fn user_data(request: &MachineRequest) -> String {
    format!(
        "{}\ndisable_root: false\nssh_authorized_keys:\n  - {}\n",
        request.user_data.trim_end(),
        request.public_key.trim()
    )
}

impl Aws {
    /// The instance type as AWS describes it.
    fn kind(&self) -> Result<Element, ComputeError> {
        let params = [pair("InstanceType.1", &self.server_type)];
        let answer = self
            .client
            .ec2("DescribeInstanceTypes", &params)
            .map_err(|failure| failure.of("ec2:DescribeInstanceTypes"))?;
        let found = answer.items("instanceTypeSet").next().cloned();
        found.ok_or_else(|| {
            Failure::Refused("InvalidInstanceType".into()).of("ec2:DescribeInstanceTypes")
        })
    }

    /// AWP-FR-UMTE.
    fn plan(&self) -> Result<Plan, ComputeError> {
        let architecture = architecture_of(&self.kind()?).ok_or_else(|| {
            ComputeError::new(
                ERR_PROVIDER_INVALID,
                "This instance type cannot run Linux for amd64 or arm64. Choose another type.",
            )
        })?;
        let image = match self.image.strip_prefix("ubuntu-") {
            Some(release) => self.client.parameter(&format!(
                "/aws/service/canonical/ubuntu/server/{release}/stable/current/{architecture}/hvm/ebs-gp3/ami-id"
            ))?,
            None => self.image.clone(),
        };
        let answer = self
            .client
            .ec2("DescribeImages", &[pair("ImageId.1", &image)])
            .map_err(|failure| failure.of("ec2:DescribeImages"))?;
        let Some(found) = answer.items("imagesSet").next() else {
            return Err(ComputeError::new(
                ERR_IMAGE_MISSING,
                "AWS does not have the image in this region. Check the provider settings.",
            ));
        };
        if found.text("architecture") != at_aws(architecture) || found.text("platform") == "windows"
        {
            return Err(ComputeError::new(
                ERR_PROVIDER_INVALID,
                format!("The image is not a Linux image for the architecture of the instance type ({architecture}). Choose another image or type."),
            ));
        }
        Ok(Plan { architecture, image, root_disk: found.text("rootDeviceName").to_string() })
    }

    /// The parameters of a create call, with no firewall group and no names.
    fn create(&self, plan: &Plan) -> Vec<(String, String)> {
        let mut params = vec![
            pair("ImageId", &plan.image),
            pair("InstanceType", &self.server_type),
            pair("MinCount", "1"),
            pair("MaxCount", "1"),
            // AWP-FR-NGLV: the watchdog ends the cost of the VM, and the disk
            // keeps the edits.
            pair("InstanceInitiatedShutdownBehavior", "stop"),
            pair("BlockDeviceMapping.1.DeviceName", &plan.root_disk),
            pair("BlockDeviceMapping.1.Ebs.VolumeSize", self.settings.disk_gb.to_string()),
            pair("BlockDeviceMapping.1.Ebs.VolumeType", "gp3"),
            pair("BlockDeviceMapping.1.Ebs.DeleteOnTermination", "true"),
            // AWP-FR-EDSY.
            pair("MetadataOptions.HttpTokens", "required"),
            pair("MetadataOptions.HttpPutResponseHopLimit", "1"),
            pair("NetworkInterface.1.DeviceIndex", "0"),
            pair("NetworkInterface.1.AssociatePublicIpAddress", "true"),
            pair("NetworkInterface.1.DeleteOnTermination", "true"),
        ];
        if !self.settings.subnet_id.is_empty() {
            params.push(pair("NetworkInterface.1.SubnetId", &self.settings.subnet_id));
        }
        params
    }

    /// AWP-FR-TENY.
    fn run(&self, params: &[(String, String)]) -> Result<VendorMachine, ComputeError> {
        let mut asked_again = false;
        let mut tries = 1;
        loop {
            match self.client.ec2("RunInstances", params) {
                Ok(answer) => {
                    return answer.items("instancesSet").find_map(machine_of).ok_or_else(|| {
                        ComputeError::new(ERR_PROVISIONING_FAILED, "AWS answered with no VM.")
                    })
                }
                // The call can have made the VM. The same token gives it.
                Err(Failure::Silent(_)) if !asked_again => asked_again = true,
                Err(failure) if failure.is("InvalidGroup.NotFound") && tries < GROUP_TRIES => {
                    tries += 1
                }
                Err(failure) => return Err(failure.of("ec2:RunInstances")),
            }
            std::thread::sleep(self.pause);
        }
    }

    /// The instances that the filter accepts, with those that ended as `None`.
    fn instances(
        &self,
        wanted: &[(&str, &[&str])],
    ) -> Result<Vec<Option<VendorMachine>>, ComputeError> {
        let reservations = self
            .client
            .ec2_all("DescribeInstances", &filters(wanted), "reservationSet")
            .map_err(|failure| failure.of("ec2:DescribeInstances"))?;
        Ok(reservations.iter().flat_map(|r| r.items("instancesSet")).map(machine_of).collect())
    }

    /// `None` where AWS does not list the instance, which can be too early.
    fn listed(&self, vendor_id: &str) -> Result<Option<Option<VendorMachine>>, ComputeError> {
        Ok(self.instances(&[("instance-id", &[vendor_id])])?.into_iter().next())
    }
}

impl ComputeProvider for Aws {
    /// AWP-FR-HNGD.
    fn quote(&self) -> Result<Quote, ComputeError> {
        let plan = self.plan()?;
        network::network(&self.client, &self.settings.subnet_id)?;
        let hourly = prices::instance(&self.client, &self.server_type)?
            + prices::extras(&self.client, self.settings.disk_gb)?;
        let mut dry_run = self.create(&plan);
        dry_run.push(pair("DryRun", "true"));
        match self.client.ec2("RunInstances", &dry_run) {
            Err(failure) if !failure.is("DryRunOperation") => {
                return Err(failure.of("ec2:RunInstances"))
            }
            _ => {}
        }
        Ok(Quote {
            price: PriceQuote { hourly, currency: prices::CURRENCY.to_string() },
            architecture: Some(plan.architecture.to_string()),
        })
    }

    /// AWP-FR-NYXZ.
    fn server_types(&self) -> Result<Vec<ServerType>, ComputeError> {
        let mut params = filters(&[
            ("current-generation", &["true"]),
            ("bare-metal", &["false"]),
            ("instance-type", &["m*", "c*", "r*", "t*"]),
        ]);
        params.push(pair("MaxResults", "100"));
        let kinds = self
            .client
            .ec2_all("DescribeInstanceTypes", &params, "instanceTypeSet")
            .map_err(|failure| failure.of("ec2:DescribeInstanceTypes"))?;
        let cores_of = |kind: &Element| kind.text("vCpuInfo/defaultVCpus").parse::<u64>().ok();
        let counts: std::collections::BTreeSet<u64> =
            kinds.iter().filter_map(cores_of).filter(|n| PROCESSORS.contains(n)).collect();
        let hourly = prices::by_processors(&self.client, &counts)?;
        let extras = prices::extras(&self.client, self.settings.disk_gb)?;
        let type_of = |kind: &Element| {
            let name = kind.text("instanceType");
            // Another family starts with the same letter, for example `trn1`.
            name.chars().nth(1).filter(char::is_ascii_digit)?;
            let memory_gb = kind.text("memoryInfo/sizeInMiB").parse::<f64>().ok()? / 1024.0;
            let cores = cores_of(kind)?;
            if memory_gb < LEAST_MEMORY_GB || !PROCESSORS.contains(&cores) {
                return None;
            }
            Some(ServerType {
                name: name.to_string(),
                architecture: architecture_of(kind)?.to_string(),
                cores,
                memory_gb,
                currency: prices::CURRENCY.to_string(),
                locations: vec![ServerTypeLocation {
                    name: self.client.region.clone(),
                    hourly: hourly.get(name)? + extras,
                    offered: true,
                }],
            })
        };
        let mut types: Vec<ServerType> = kinds.iter().filter_map(type_of).collect();
        types.sort_by(|a, b| {
            let price = |t: &ServerType| t.locations[0].hourly;
            a.cores.cmp(&b.cores).then(price(a).total_cmp(&price(b))).then(a.name.cmp(&b.name))
        });
        Ok(types)
    }

    fn poll(&self) -> Duration {
        self.pause
    }

    fn allow_access(&self, owner: &str) -> Result<bool, ComputeError> {
        network::allow(&self.client, owner)
    }

    fn provision(&self, request: &MachineRequest) -> Result<VendorMachine, ComputeError> {
        let plan = self.plan()?;
        let owner = request.labels.get(LABEL_OWNER).map(String::as_str).unwrap_or_default();
        let network = network::network(&self.client, &self.settings.subnet_id)?;
        let group = network::group_in(&self.client, owner, &network)?;
        let mut params = self.create(&plan);
        let data = base64::engine::general_purpose::STANDARD.encode(user_data(request));
        params.extend([
            pair("ClientToken", &request.name),
            pair("NetworkInterface.1.SecurityGroupId.1", group),
            pair("UserData", data),
        ]);
        let name = [("Name", request.name.as_str())];
        let tags: Vec<(&str, &str)> =
            name.into_iter().chain(request.labels.iter().map(|(k, v)| (&**k, &**v))).collect();
        for (n, resource) in ["instance", "volume"].iter().enumerate() {
            let prefix = format!("TagSpecification.{}", n + 1);
            params.push(pair(&format!("{prefix}.ResourceType"), *resource));
            for (t, (key, value)) in tags.iter().enumerate() {
                params.push(pair(&format!("{prefix}.Tag.{}.Key", t + 1), *key));
                params.push(pair(&format!("{prefix}.Tag.{}.Value", t + 1), *value));
            }
        }
        let made = self.run(&params)?;
        // AWP-FR-RZVO: a failed read here must not lose the id of the VM.
        for _ in 0..LISTED_READS {
            if matches!(self.listed(&made.vendor_id), Ok(Some(_))) {
                break;
            }
            std::thread::sleep(self.pause);
        }
        Ok(made)
    }

    fn status(&self, vendor_id: &str) -> Result<Option<VendorMachine>, ComputeError> {
        for read in 1..=GONE_READS {
            if let Some(found) = self.listed(vendor_id)? {
                return Ok(found);
            }
            if read < GONE_READS {
                std::thread::sleep(self.pause);
            }
        }
        Ok(None)
    }

    fn find(&self, name: &str) -> Result<Option<VendorMachine>, ComputeError> {
        Ok(self.instances(&[("tag:Name", &[name])])?.into_iter().flatten().next())
    }

    /// AWP-FR-IZGF.
    fn start(&self, vendor_id: &str) -> Result<(), ComputeError> {
        let mut tries = 1;
        loop {
            match self.client.ec2("StartInstances", &[pair("InstanceId.1", vendor_id)]) {
                Err(failure) if failure.is("IncorrectInstanceState") && tries < START_TRIES => {
                    tries += 1;
                    std::thread::sleep(self.pause);
                }
                answer => {
                    return answer.map(|_| ()).map_err(|failure| failure.of("ec2:StartInstances"))
                }
            }
        }
    }

    fn destroy(&self, vendor_id: &str) -> Result<(), ComputeError> {
        match self.client.ec2("TerminateInstances", &[pair("InstanceId.1", vendor_id)]) {
            Ok(_) => Ok(()),
            Err(failure) if failure.is("InvalidInstanceID.NotFound") => {
                match self.status(vendor_id)? {
                    None => Ok(()),
                    Some(_) => Err(failure.of("ec2:TerminateInstances")),
                }
            }
            Err(failure) => Err(failure.of("ec2:TerminateInstances")),
        }
    }

    fn list(&self) -> Result<Vec<VendorMachine>, ComputeError> {
        let managed = format!("tag:{LABEL_MANAGED}");
        Ok(self.instances(&[(&managed, &["true"])])?.into_iter().flatten().collect())
    }
}

/// The adapter of a provider record.
pub fn adapter(
    login: Arc<login::Login>,
    settings: AwsSettings,
    region: &str,
    server_type: &str,
    image: &str,
) -> Aws {
    Aws {
        client: Client {
            services: api::Services::of(region),
            region: region.to_string(),
            login,
            account: settings.account_id.clone(),
            role: settings.role_name.clone(),
        },
        settings,
        server_type: server_type.to_string(),
        image: image.to_string(),
        pause: PAUSE,
    }
}
