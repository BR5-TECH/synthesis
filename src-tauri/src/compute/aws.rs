//! The AWS adapter of the compute provider port
//! (`specifications/core/AWP-aws-provider.md`).

pub mod api;
pub mod config_file;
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
    ComputeProvider, CpuKind, MachineRequest, Power, PriceQuote, Purpose, Quote, Resize,
    ServerType, ServerTypeLocation, VendorMachine, LABEL_HOST, LABEL_MANAGED,
};
use super::size::{AreaFacts, DiskRules, DiskSize, Limits, MachineSize};
use super::{ComputeError, ERR_IMAGE_MISSING, ERR_PROVIDER_INVALID, ERR_PROVISIONING_FAILED};

/// AWP-FR-WQQT.
pub const DEFAULT_REGION: &str = "us-east-1";
pub const DEFAULT_TYPE: &str = "m7i-flex.xlarge";
pub const DEFAULT_IMAGE: &str = "ubuntu-24.04";
pub const DEFAULT_DISK: DiskSize = DiskSize { gb: 80, iops: None, throughput_mib: None };
/// What AWS permits for a `gp3` disk. The lowest speeds are the base speeds,
/// which the price of the size includes.
pub const DISK_RULES: DiskRules = DiskRules {
    gb: Limits { min: 20, max: 65_536 },
    iops: Some(Limits { min: BASE_IOPS, max: 80_000 }),
    throughput_mib: Some(Limits { min: BASE_THROUGHPUT_MIB, max: 2_000 }),
    iops_per_gb: Some(500.0),
    throughput_per_iops: Some(0.25),
};
/// MSZ-FR-ZDER: the regions of each area, in the order of use. The regions that
/// an account must turn on first come last.
pub const AREAS: &[AreaFacts] = &[
    AreaFacts {
        area: "europe",
        locations: &[
            "eu-central-1",
            "eu-west-1",
            "eu-west-3",
            "eu-north-1",
            "eu-west-2",
            "eu-south-1",
            "eu-south-2",
            "eu-central-2",
        ],
    },
    AreaFacts {
        area: "north_america",
        locations: &[
            "us-east-1",
            "us-east-2",
            "us-west-2",
            "ca-central-1",
            "us-west-1",
            "ca-west-1",
            "mx-central-1",
        ],
    },
    AreaFacts { area: "south_america", locations: &["sa-east-1"] },
    AreaFacts {
        area: "asia",
        locations: &[
            "ap-southeast-1",
            "ap-northeast-1",
            "ap-south-1",
            "ap-northeast-2",
            "ap-northeast-3",
            "ap-east-1",
            "ap-south-2",
            "ap-southeast-3",
            "ap-southeast-5",
            "ap-southeast-7",
            "ap-east-2",
        ],
    },
    AreaFacts {
        area: "oceania",
        locations: &["ap-southeast-2", "ap-southeast-4", "ap-southeast-6"],
    },
    AreaFacts { area: "middle_east", locations: &["me-central-1", "me-south-1", "il-central-1"] },
    AreaFacts { area: "africa", locations: &["af-south-1"] },
];
const BASE_IOPS: u32 = 3_000;
const BASE_THROUGHPUT_MIB: u32 = 125;

/// The pause between two reads of a state that changes.
const PAUSE: Duration = Duration::from_secs(2);
/// AWP-FR-RZVO: the reads in 60 seconds.
const LISTED_READS: u32 = 30;
/// AWP-FR-XUNU.
const GONE_READS: u32 = 3;
/// AWP-FR-IZGF, AWP-FR-WLYO: the tries of an action on a VM that still stops.
const STATE_TRIES: u32 = 60;
/// The tries of a create call whose new firewall group AWS does not know yet.
const GROUP_TRIES: u32 = 5;
/// AWP-FR-NYXZ.
const LEAST_MEMORY_GB: f64 = 4.0;
/// The parts of a type that say that it has an accelerator.
const ACCELERATORS: [&str; 5] =
    ["gpuInfo", "inferenceAcceleratorInfo", "fpgaInfo", "mediaAcceleratorInfo", "neuronInfo"];

/// The IAM actions of the adapter (AWP, "Contract surface").
pub const PERMISSIONS: [&str; 19] = [
    "ec2:RunInstances",
    "ec2:CreateTags",
    "ec2:DescribeInstances",
    "ec2:StartInstances",
    "ec2:StopInstances",
    "ec2:ModifyInstanceAttribute",
    "ec2:DescribeVolumes",
    "ec2:ModifyVolume",
    "ec2:TerminateInstances",
    "ec2:DescribeInstanceTypes",
    "ec2:DescribeImages",
    "ec2:DescribeVpcs",
    "ec2:DescribeSubnets",
    "ec2:DescribeSecurityGroups",
    "ec2:CreateSecurityGroup",
    "ec2:AuthorizeSecurityGroupIngress",
    "ec2:RevokeSecurityGroupIngress",
    "ssm:GetParameter",
    "pricing:GetProducts",
];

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
    /// The disk of a record of an earlier version, or 0
    /// (`ProviderRecord::settled`).
    #[serde(skip_serializing_if = "is_zero")]
    pub disk_gb: u32,
    /// Empty for the default network of the region.
    pub subnet_id: String,
}

fn is_zero(number: &u32) -> bool {
    *number == 0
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
    pub disk: DiskSize,
    pub image: String,
}

/// What a create call needs to know of the instance type and the image.
struct Plan {
    architecture: &'static str,
    image: String,
    /// The name of the root disk in the image.
    root_disk: String,
    burstable: bool,
}

/// The architecture as Docker names it.
fn architecture_of(kind: &Element) -> Option<&'static str> {
    kind.items("processorInfo/supportedArchitectures").find_map(|entry| match entry.value() {
        "x86_64" => Some("amd64"),
        "arm64" => Some("arm64"),
        _ => None,
    })
}

/// AWP-FR-CYFS: AWS bills the processor time above the baseline.
fn is_burstable(kind: &Element) -> bool {
    kind.text("burstablePerformanceSupported") == "true"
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
        power: match state {
            "running" => Power::Running,
            "pending" => Power::Starting,
            "stopping" => Power::Stopping,
            _ => Power::Stopped,
        },
        labels,
        created_at: text("launchTime"),
        server_type: text("instanceType"),
        location: text("placement/availabilityZone")
            .map(|zone| zone.trim_end_matches(|c: char| c.is_ascii_lowercase()).to_string()),
    })
}

fn memory_gb_of(kind: &Element) -> f64 {
    kind.text("memoryInfo/sizeInMiB").parse::<f64>().unwrap_or_default() / 1024.0
}

/// AWP-FR-NYXZ: whether the list of types holds this one.
fn suits(kind: &Element) -> bool {
    architecture_of(kind).is_some()
        && memory_gb_of(kind) >= LEAST_MEMORY_GB
        && ACCELERATORS.iter().all(|part| kind.at(part).is_none())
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
        let kind = self.kind()?;
        let architecture = architecture_of(&kind).ok_or_else(|| {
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
        Ok(Plan {
            architecture,
            image,
            root_disk: found.text("rootDeviceName").to_string(),
            burstable: is_burstable(&kind),
        })
    }

    /// AWP-FR-KWXS: the refusal of a create call.
    fn refused(&self, failure: Failure) -> ComputeError {
        if failure.is("Unsupported") {
            let subnet = match self.settings.subnet_id.as_str() {
                "" => "of the default network",
                id => id,
            };
            return ComputeError::new(
                ERR_PROVIDER_INVALID,
                format!("AWS does not offer the instance type {} in the zone of the subnet {subnet}. Choose another type or another subnet.", self.server_type),
            );
        }
        failure.of("ec2:RunInstances")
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
            pair("BlockDeviceMapping.1.Ebs.VolumeSize", self.disk.gb.to_string()),
            pair("BlockDeviceMapping.1.Ebs.VolumeType", "gp3"),
            pair("BlockDeviceMapping.1.Ebs.DeleteOnTermination", "true"),
            // AWP-FR-EDSY.
            pair("MetadataOptions.HttpTokens", "required"),
            pair("MetadataOptions.HttpPutResponseHopLimit", "1"),
            pair("NetworkInterface.1.DeviceIndex", "0"),
            pair("NetworkInterface.1.AssociatePublicIpAddress", "true"),
            pair("NetworkInterface.1.DeleteOnTermination", "true"),
        ];
        // AWP-FR-CYFS: not each burstable family has this as its default.
        if plan.burstable {
            params.push(pair("CreditSpecification.CpuCredits", "unlimited"));
        }
        let disk = "BlockDeviceMapping.1.Ebs";
        params.extend(self.disk.iops.map(|n| pair(&format!("{disk}.Iops"), n.to_string())));
        params.extend(
            self.disk.throughput_mib.map(|n| pair(&format!("{disk}.Throughput"), n.to_string())),
        );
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
                Err(failure) => return Err(self.refused(failure)),
            }
            std::thread::sleep(self.client.pause);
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

    /// AWP-FR-IZGF, AWP-FR-WLYO: call an action, again while the instance is on
    /// its way to another state.
    fn when_settled(
        &self,
        action: &str,
        right: &str,
        params: &[(String, String)],
    ) -> Result<(), ComputeError> {
        let mut tries = 1;
        loop {
            match self.client.ec2(action, params) {
                Err(failure) if failure.is("IncorrectInstanceState") && tries < STATE_TRIES => {
                    tries += 1;
                    std::thread::sleep(self.client.pause);
                }
                answer => return answer.map(|_| ()).map_err(|failure| failure.of(right)),
            }
        }
    }

    /// The disk that came with a cloud host, and not one that the author added.
    fn disk_of(&self, vendor_id: &str) -> Result<String, ComputeError> {
        let wanted =
            filters(&[("attachment.instance-id", &[vendor_id]), ("tag-key", &[LABEL_HOST])]);
        let volumes = self
            .client
            .ec2_all("DescribeVolumes", &wanted, "volumeSet")
            .map_err(|failure| failure.of("ec2:DescribeVolumes"))?;
        let found = volumes.first().map(|volume| volume.text("volumeId").to_string());
        found.ok_or_else(|| {
            ComputeError::new(ERR_PROVISIONING_FAILED, "AWS does not list the disk of the VM.")
        })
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
            + prices::disk(&self.client, &self.disk)?
            + prices::ADDRESS_HOURLY;
        let mut dry_run = self.create(&plan);
        dry_run.push(pair("DryRun", "true"));
        match self.client.ec2("RunInstances", &dry_run) {
            Err(failure) if !failure.is("DryRunOperation") => return Err(self.refused(failure)),
            _ => {}
        }
        Ok(Quote {
            price: PriceQuote { hourly, currency: prices::CURRENCY.to_string() },
            architecture: Some(plan.architecture.to_string()),
            extra_cost: plan.burstable,
        })
    }

    /// AWP-FR-NYXZ.
    fn server_types(&self) -> Result<Vec<ServerType>, ComputeError> {
        let mut params = filters(&[
            ("current-generation", &["true"]),
            ("bare-metal", &["false"]),
            ("supported-usage-class", &["on-demand"]),
        ]);
        params.push(pair("MaxResults", "100"));
        let kinds = self
            .client
            .ec2_all("DescribeInstanceTypes", &params, "instanceTypeSet")
            .map_err(|failure| failure.of("ec2:DescribeInstanceTypes"))?;
        let cores_of = |kind: &Element| kind.text("vCpuInfo/defaultVCpus").parse::<u64>().ok();
        let counts: std::collections::BTreeSet<u64> =
            kinds.iter().filter(|kind| suits(kind)).filter_map(cores_of).collect();
        let hourly = prices::by_processors(&self.client, &counts)?;
        let type_of = |kind: &Element| {
            let name = kind.text("instanceType");
            let burstable = is_burstable(kind);
            Some(ServerType {
                name: name.to_string(),
                architecture: architecture_of(kind)?.to_string(),
                cores: cores_of(kind)?,
                memory_gb: memory_gb_of(kind),
                disk_gb: None,
                cpu: burstable.then_some(CpuKind::Burstable),
                extra_cost: burstable,
                currency: prices::CURRENCY.to_string(),
                locations: vec![ServerTypeLocation {
                    name: self.client.region.clone(),
                    hourly: hourly.get(name)? + prices::ADDRESS_HOURLY,
                    monthly: None,
                    offered: true,
                }],
            })
        };
        let mut types: Vec<ServerType> =
            kinds.iter().filter(|kind| suits(kind)).filter_map(type_of).collect();
        types.sort_by(|a, b| {
            let price = |t: &ServerType| t.locations[0].hourly;
            a.cores.cmp(&b.cores).then(price(a).total_cmp(&price(b))).then(a.name.cmp(&b.name))
        });
        Ok(types)
    }

    fn disk_gb_hourly(&self) -> Result<f64, ComputeError> {
        prices::disk(&self.client, &DiskSize { gb: 1, ..Default::default() })
    }

    fn poll(&self) -> Duration {
        self.client.pause
    }

    fn allow_access(&self, purpose: Purpose, owner: &str) -> Result<bool, ComputeError> {
        network::allow(&self.client, purpose, owner)
    }

    fn provision(&self, request: &MachineRequest) -> Result<VendorMachine, ComputeError> {
        let plan = self.plan()?;
        let label = request.purpose.owner_label();
        let owner = request.labels.get(label).map(String::as_str).unwrap_or_default();
        let network = network::network(&self.client, &self.settings.subnet_id)?;
        let group = network::group_in(&self.client, request.purpose, owner, &network)?;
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
            std::thread::sleep(self.client.pause);
        }
        Ok(made)
    }

    fn status(&self, vendor_id: &str) -> Result<Option<VendorMachine>, ComputeError> {
        for read in 1..=GONE_READS {
            if let Some(found) = self.listed(vendor_id)? {
                return Ok(found);
            }
            if read < GONE_READS {
                std::thread::sleep(self.client.pause);
            }
        }
        Ok(None)
    }

    fn find(&self, name: &str) -> Result<Option<VendorMachine>, ComputeError> {
        Ok(self.instances(&[("tag:Name", &[name])])?.into_iter().flatten().next())
    }

    /// AWP-FR-IZGF.
    fn start(&self, vendor_id: &str) -> Result<(), ComputeError> {
        let params = [pair("InstanceId.1", vendor_id)];
        self.when_settled("StartInstances", "ec2:StartInstances", &params)
    }

    fn stop(&self, vendor_id: &str, force: bool) -> Result<(), ComputeError> {
        let params = [pair("InstanceId.1", vendor_id), pair("Force", force.to_string())];
        let stopped = self.client.ec2("StopInstances", &params);
        stopped.map(|_| ()).map_err(|failure| failure.of("ec2:StopInstances"))
    }

    /// AWP-FR-WLYO: the type first, because only a disk cannot go back.
    fn resize(&self, vendor_id: &str, size: &Resize) -> Result<(), ComputeError> {
        self.when_settled(
            "ModifyInstanceAttribute",
            "ec2:ModifyInstanceAttribute",
            &[pair("InstanceId", vendor_id), pair("InstanceType.Value", &size.server_type)],
        )?;
        let Some(gb) = size.disk_gb else { return Ok(()) };
        let params = [pair("VolumeId", self.disk_of(vendor_id)?), pair("Size", gb.to_string())];
        let grown = self.client.ec2("ModifyVolume", &params);
        grown.map(|_| ()).map_err(|failure| failure.of("ec2:ModifyVolume"))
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

    fn list(&self, purpose: Purpose) -> Result<Vec<VendorMachine>, ComputeError> {
        let managed = format!("tag:{LABEL_MANAGED}");
        let wanted: (&str, &[&str]) = match purpose {
            Purpose::Run => (&managed, &["true"]),
            Purpose::Host => ("tag-key", &[LABEL_HOST]),
        };
        Ok(self.instances(&[wanted])?.into_iter().flatten().collect())
    }
}

/// The adapter of a provider record.
pub fn adapter(
    login: Arc<login::Login>,
    settings: AwsSettings,
    region: &str,
    size: MachineSize,
    image: &str,
) -> Aws {
    Aws {
        client: Client {
            services: api::Services::of(region),
            region: region.to_string(),
            login,
            account: settings.account_id.clone(),
            role: settings.role_name.clone(),
            pause: PAUSE,
        },
        settings,
        server_type: size.server_type,
        disk: size.disk.unwrap_or(DEFAULT_DISK),
        image: image.to_string(),
    }
}
