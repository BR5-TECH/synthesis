//! The AWS adapter against a fake API on this computer.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use base64::Engine as _;
use serde_json::{json, Value};

use super::aws_login::{login, role_credentials};
use super::fake_api::{serve, Seen};
use super::MemorySecrets;
use crate::agentic::SecretString;
use crate::compute::aws::api::{Failure, Services};
use crate::compute::aws::login::RoleCredentials;
use crate::compute::aws::sign::{signed_headers, timestamp, Call};
use crate::compute::aws::{adapter, Aws, AwsSettings};
use crate::compute::provider::{ComputeProvider, CpuKind, MachineRequest, Power, Purpose, Resize};
use crate::compute::size::{DiskSize, MachineSize};
use crate::compute::{
    ERR_CAPACITY, ERR_IMAGE_MISSING, ERR_PERMISSION, ERR_PROVIDER_INVALID, ERR_PROVISIONING_FAILED,
    ERR_SSH_UNREACHABLE, ERR_TOKEN_REJECTED,
};

fn credentials(access_key: &str, secret: &str, token: &str) -> RoleCredentials {
    RoleCredentials {
        access_key: access_key.to_string(),
        secret_key: Arc::new(SecretString::new(secret.to_string())),
        session_token: Arc::new(SecretString::new(token.to_string())),
    }
}

/// The session token of the published test suite.
const SUITE_TOKEN: &str = "AQoDYXdzEPT//////////wEXAMPLEtc764bNrC9SAPBSM22wDOk4x4HIZ8j4FZTwdQWLWsKWHGBuFqwAeMicRXmxfpSPfIeoIYRqTflfKD8YUuwthAx7mSEI/qkPpKPi/kMcGdQrmGdeehM4IC1NtBmUpp2wUE8phUZampKsburEDy0KPkyQDYwT7WZ0wq5VSXDvp75YU9HFvlRd8Tx6q6fE8YQcHNVXAkiY9q6d+xo0rKwT38xVqr7ZD0u0iPPkUL64lIZbqBAz+scqKmlzm8FDrypNC9Yjc8fPOLn9FX9KSYvKTr4rvx3iSIlTJabIQwj2ICCR/oLxBA==";

// AWP-FR-HNGD: AWS accepts no call with another signature. These are the
// signatures of the test suite that AWS publishes.
#[test]
fn a_request_is_signed_as_aws_publishes_it() {
    let form = vec![("content-type", "application/x-www-form-urlencoded".to_string())];
    for (name, token, headers, body, names, signature) in [
        (
            "post-vanilla",
            "",
            vec![],
            "",
            "host;x-amz-date",
            "5da7c1a2acd57cee7505fc6676e4e544621c30862966e37dddb68e92efbe5d6b",
        ),
        (
            "post-x-www-form-urlencoded",
            "",
            form,
            "Param1=value1",
            "content-type;host;x-amz-date",
            "ff11897932ad3f4e8b18135d722051e5ac45fc38421b1da7b9d196a0fe09473a",
        ),
        (
            "post-sts-header-before",
            SUITE_TOKEN,
            vec![],
            "",
            "host;x-amz-date;x-amz-security-token",
            "85d96828115b5dc0cfc3bd16ad9e210dd772bbebba041836c64533a82be05ead",
        ),
    ] {
        let credentials =
            credentials("AKIDEXAMPLE", "wJalrXUtnFEMI/K7MDENG+bPxRfiCYEXAMPLEKEY", token);
        let call = Call {
            region: "us-east-1",
            service: "service",
            host: "example.amazonaws.com",
            headers,
            body: body.as_bytes(),
        };
        let signed = signed_headers(&call, &credentials, "20150830T123600Z");
        let expected = format!("AWS4-HMAC-SHA256 Credential=AKIDEXAMPLE/20150830/us-east-1/service/aws4_request, SignedHeaders={names}, Signature={signature}");
        assert_eq!(signed[0], ("authorization", expected), "{name}");
    }
    for (ms, text) in [
        (0, "19700101T000000Z"),
        (951_827_696_000, "20000229T123456Z"),
        (1_440_938_160_000, "20150830T123600Z"),
        (1_798_761_599_000, "20261231T235959Z"),
    ] {
        assert_eq!(timestamp(ms), text);
    }
}

type Form = BTreeMap<String, String>;

fn form(call: &Seen) -> Form {
    url::form_urlencoded::parse(call.body.as_bytes()).into_owned().collect()
}

fn instance(state: &str) -> String {
    format!(
        "<item><instanceId>i-1</instanceId><instanceState><code>0</code><name>{state}</name></instanceState>\
         <instanceType>m8g.large</instanceType><placement><availabilityZone>us-east-1b</availabilityZone></placement>\
         <ipAddress>192.0.2.7</ipAddress><launchTime>2026-12-24T10:00:00.000Z</launchTime><tagSet>\
         <item><key>Name</key><value>synth-a</value></item>\
         <item><key>synthesis-managed</key><value>true</value></item></tagSet></item>"
    )
}

fn described(state: &str) -> String {
    format!(
        "<R><reservationSet><item><instancesSet>{}</instancesSet></item></reservationSet></R>",
        instance(state)
    )
}

fn kind(name: &str, architecture: &str, cores: u32, mib: u32) -> String {
    format!(
        "<item><instanceType>{name}</instanceType><processorInfo><supportedArchitectures>\
         <item>{architecture}</item></supportedArchitectures></processorInfo>\
         <vCpuInfo><defaultVCpus>{cores}</defaultVCpus></vCpuInfo>\
         <memoryInfo><sizeInMiB>{mib}</sizeInMiB></memoryInfo>{}</item>",
        match name.split('.').next() {
            Some("t3") => "<burstablePerformanceSupported>true</burstablePerformanceSupported>",
            Some("g6") => "<gpuInfo><totalGpuMemoryInMiB>1</totalGpuMemoryInMiB></gpuInfo>",
            Some("trn1") => "<inferenceAcceleratorInfo/>",
            Some("inf2") => "<neuronInfo/>",
            Some("f2") => "<fpgaInfo/>",
            Some("vt1") => "<mediaAcceleratorInfo/>",
            _ => "<burstablePerformanceSupported>false</burstablePerformanceSupported>",
        }
    )
}

fn refused(code: &str) -> (u16, String) {
    let message = "the secret request s3cret";
    (400, format!("<Response><Errors><Error><Code>{code}</Code><Message>{message}</Message></Error></Errors></Response>"))
}

fn product(attributes: Value, price: &str) -> String {
    json!({
        "product": { "attributes": attributes },
        "terms": { "OnDemand": { "T": { "priceDimensions": { "D": { "pricePerUnit": { "USD": price } } } } } },
    })
    .to_string()
}

/// The answers of an AWS account where all works. The key is the action, or the
/// target of a JSON call.
fn works(action: &str, call: &Seen) -> (u16, String) {
    let form = form(call);
    let answer = match action {
        "DescribeInstanceTypes" => format!(
            "<R><instanceTypeSet>{}{}{}{}{}{}{}{}{}{}{}</instanceTypeSet></R>",
            kind("m7i-flex.xlarge", "x86_64", 4, 16384),
            kind("m8g.large", "arm64", 2, 8192),
            kind("t3.small", "x86_64", 2, 2048),
            kind("trn1.2xlarge", "x86_64", 8, 32768),
            kind("m8g.16xlarge", "arm64", 64, 262144),
            kind("i7ie.large", "x86_64", 2, 16384),
            kind("t3.large", "x86_64", 2, 8192),
            kind("g6.xlarge", "x86_64", 4, 16384),
            kind("inf2.xlarge", "x86_64", 4, 16384),
            kind("f2.6xlarge", "x86_64", 4, 16384),
            kind("vt1.3xlarge", "x86_64", 4, 16384),
        ),
        "DescribeImages" => "<R><imagesSet><item><architecture>x86_64</architecture>\
             <rootDeviceName>/dev/sda1</rootDeviceName></item></imagesSet></R>"
            .to_string(),
        "DescribeVpcs" => "<R><vpcSet><item><vpcId>vpc-1</vpcId></item></vpcSet></R>".to_string(),
        "DescribeSecurityGroups" => "<R><securityGroupInfo/></R>".to_string(),
        "CreateSecurityGroup" => "<R><groupId>sg-1</groupId></R>".to_string(),
        "RunInstances" if form.contains_key("DryRun") => return refused("DryRunOperation"),
        "RunInstances" => format!("<R><instancesSet>{}</instancesSet></R>", instance("pending")),
        "DescribeInstances" => described("running"),
        "AmazonSSM.GetParameter" => json!({ "Parameter": { "Value": "ami-9" } }).to_string(),
        "AWSPriceListService.GetProducts" => {
            let list = if call.body.contains("volumeApiName") {
                vec![
                    product(json!({ "usagetype": "EBS:VolumeUsage.MULTI_AZ_1.gp3" }), "9"),
                    product(json!({ "usagetype": "EBS:VolumeUsage.gp3" }), "0.073"),
                    product(json!({ "usagetype": "EBS:VolumeP-IOPS.gp3a" }), "9"),
                    product(json!({ "usagetype": "EBS:VolumeP-IOPS.gp3" }), "0.0073"),
                    product(json!({ "usagetype": "EBS:VolumeP-Throughput.gp3" }), "74.752"),
                ]
            } else {
                vec![
                    product(json!({ "instanceType": "m7i-flex.xlarge" }), "0.2"),
                    product(json!({ "instanceType": "m8g.large" }), "0.1"),
                    product(json!({ "instanceType": "t3.small" }), "0.02"),
                    product(json!({ "instanceType": "trn1.2xlarge" }), "1.3"),
                    product(json!({ "instanceType": "m8g.16xlarge" }), "2.9"),
                    product(json!({ "instanceType": "i7ie.large" }), "0.3"),
                    product(json!({ "instanceType": "t3.large" }), "0.08"),
                    product(json!({ "instanceType": "g6.xlarge" }), "0.8"),
                    product(json!({ "instanceType": "inf2.xlarge" }), "0.8"),
                    product(json!({ "instanceType": "f2.6xlarge" }), "0.8"),
                    product(json!({ "instanceType": "vt1.3xlarge" }), "0.8"),
                ]
            };
            json!({ "PriceList": list }).to_string()
        }
        _ => "<R/>".to_string(),
    };
    (200, answer)
}

struct Cloud {
    aws: Aws,
    seen: Arc<Mutex<Vec<Seen>>>,
}

impl Cloud {
    /// An adapter whose account answers with `answer`, and with [`works`] where
    /// that gives `None`. The number is the count of the calls of this action.
    fn new(
        mut answer: impl FnMut(&str, usize, &Form) -> Option<(u16, String)> + Send + 'static,
    ) -> Self {
        let mut counts: BTreeMap<String, usize> = BTreeMap::new();
        let (base, seen) = serve(move |call| {
            match call.line.split('?').next().unwrap() {
                "POST /token" => {
                    let token = json!({ "accessToken": "a", "expiresIn": 3600 });
                    return (200, token.to_string());
                }
                "GET /federation/credentials" => {
                    return (200, role_credentials("AKID").to_string())
                }
                "GET /" => {
                    return answer("address", 1, &Form::new())
                        .unwrap_or((200, "203.0.113.5\n".into()))
                }
                _ => {}
            }
            let form = form(call);
            let target = call.headers.get("x-amz-target").cloned();
            let action = target.unwrap_or_else(|| form["Action"].clone());
            let count = counts.entry(action.clone()).or_default();
            *count += 1;
            answer(&action, *count, &form).unwrap_or_else(|| works(&action, call))
        });
        let settings = AwsSettings {
            account_id: "111111111111".to_string(),
            role_name: "Admin".to_string(),
            ..Default::default()
        };
        let login = Arc::new(login(&base, Arc::new(MemorySecrets::default())));
        let size = MachineSize {
            server_type: "m7i-flex.xlarge".to_string(),
            disk: Some(DiskSize { gb: 100, ..Default::default() }),
        };
        let mut aws = adapter(login, settings, "us-east-1", size, "ubuntu-24.04");
        aws.client.services =
            Services { ec2: base.clone(), ssm: base.clone(), pricing: base.clone(), address: base };
        aws.client.pause = Duration::from_millis(1);
        Self { aws, seen }
    }

    /// The parameters of each call of an action.
    fn calls(&self, action: &str) -> Vec<Form> {
        let calls = self.seen.lock().unwrap().iter().map(form).collect::<Vec<_>>();
        calls.into_iter().filter(|form| form.get("Action").is_some_and(|a| a == action)).collect()
    }
}

fn request() -> MachineRequest {
    MachineRequest {
        name: "synth-a".to_string(),
        labels: [("synthesis-managed", "true"), ("synthesis-owner", "me")]
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .into(),
        user_data: "#cloud-config\nssh_pwauth: false\n".to_string(),
        public_key: "ssh-ed25519 AAAA synth-a".to_string(),
        ..Default::default()
    }
}

// CPV-FR-WDIX, AWP-FR-TENY, AWP-FR-UMTE, AWP-FR-SPIR, AWP-FR-EDSY, AWP-FR-NGLV,
// AWP-FR-OBZW, AWP-FR-LEFN, CPV-FR-NOSC: the create call of a VM and the
// firewall that it gets.
#[test]
fn a_vm_is_created_behind_a_firewall_for_this_computer() {
    let cloud = Cloud::new(|_, _, _| None);
    let made = cloud.aws.provision(&request()).unwrap();
    assert_eq!((&*made.vendor_id, made.power), ("i-1", Power::Starting));
    let address = cloud.aws.wait_ready("i-1", &|| false, Duration::from_secs(5)).unwrap();
    assert_eq!(address, "192.0.2.7");

    let create = cloud.calls("RunInstances").remove(0);
    for (name, value) in [
        ("ClientToken", "synth-a"),
        ("ImageId", "ami-9"),
        ("InstanceType", "m7i-flex.xlarge"),
        ("InstanceInitiatedShutdownBehavior", "stop"),
        ("BlockDeviceMapping.1.DeviceName", "/dev/sda1"),
        ("BlockDeviceMapping.1.Ebs.VolumeSize", "100"),
        ("BlockDeviceMapping.1.Ebs.VolumeType", "gp3"),
        ("BlockDeviceMapping.1.Ebs.DeleteOnTermination", "true"),
        ("MetadataOptions.HttpTokens", "required"),
        ("MetadataOptions.HttpPutResponseHopLimit", "1"),
        ("NetworkInterface.1.AssociatePublicIpAddress", "true"),
        ("NetworkInterface.1.SecurityGroupId.1", "sg-1"),
        ("TagSpecification.1.ResourceType", "instance"),
        ("TagSpecification.1.Tag.1.Key", "Name"),
        ("TagSpecification.1.Tag.1.Value", "synth-a"),
        ("TagSpecification.2.ResourceType", "volume"),
        ("TagSpecification.2.Tag.3.Value", "me"),
    ] {
        assert_eq!(create.get(name).map(String::as_str), Some(value), "{name}");
    }
    assert!(!create.contains_key("CreditSpecification.CpuCredits"), "it is not burstable");
    // The base speed of the disk is that of AWS.
    assert!(!create.keys().any(|name| name.ends_with("Iops") || name.ends_with("Throughput")));
    assert!(!create.keys().any(|name| name.starts_with("IamInstanceProfile") || name == "KeyName"));
    let data = base64::engine::general_purpose::STANDARD.decode(&create["UserData"]).unwrap();
    assert_eq!(
        String::from_utf8(data).unwrap(),
        "#cloud-config\nssh_pwauth: false\ndisable_root: false\nssh_authorized_keys:\n  - ssh-ed25519 AAAA synth-a\n"
    );

    assert_eq!(cloud.calls("CreateSecurityGroup")[0]["GroupName"], "synthesis-me");
    let rules = cloud.calls("AuthorizeSecurityGroupIngress");
    assert_eq!(rules.len(), 1);
    assert_eq!(rules[0]["IpPermissions.1.IpRanges.1.CidrIp"], "203.0.113.5/32");
    for (name, value) in [("IpProtocol", "tcp"), ("FromPort", "22"), ("ToPort", "22")] {
        assert_eq!(rules[0][&format!("IpPermissions.1.{name}")], value, "{name}");
    }
    assert_eq!(cloud.calls("CreateSecurityGroup")[0]["VpcId"], "vpc-1");
    let wanted = cloud.calls("DescribeSecurityGroups").remove(0);
    assert_eq!((&*wanted["Filter.2.Name"], &*wanted["Filter.2.Value.1"]), ("vpc-id", "vpc-1"));

    let seen = cloud.seen.lock().unwrap();
    assert!(seen.iter().all(|call| !call.body.contains("s3cret") && !call.line.contains("s3cret")));
    let image = seen.iter().find(|call| call.body.contains("/aws/service/canonical")).unwrap();
    assert!(image.body.contains("/24.04/") && image.body.contains("/amd64/"), "{}", image.body);
    // What is signed is what is sent, for each service.
    let credentials = credentials("AKID", "s3cret", "session");
    let mut services = std::collections::BTreeSet::new();
    for call in seen.iter().filter(|call| call.headers.contains_key("x-amz-date")) {
        let service = call.headers["authorization"].split('/').nth(3).unwrap();
        services.insert(service);
        let sent = |name: &'static str| Some((name, call.headers.get(name)?.clone()));
        let again = Call {
            region: "us-east-1",
            service,
            host: &call.headers["host"],
            headers: ["content-type", "x-amz-target"].into_iter().filter_map(sent).collect(),
            body: call.body.as_bytes(),
        };
        let signed = signed_headers(&again, &credentials, &call.headers["x-amz-date"]);
        assert_eq!(signed[0].1, call.headers["authorization"], "{}", call.body);
        assert_eq!(call.headers["x-amz-security-token"], "session");
    }
    assert_eq!(services.into_iter().collect::<Vec<_>>(), ["ec2", "ssm"]);
}

// AWP-FR-RZAX, AWP-FR-OBZW, AWP-FR-UMTE, AWP-FR-WQQT: a VM in a chosen subnet uses the group
// that its network has, an AMI id is used as it is, and the disk has its speed.
#[test]
fn a_vm_goes_in_the_chosen_subnet_with_the_chosen_image() {
    let mut cloud = Cloud::new(|action, _, _| match action {
        "DescribeSubnets" => Some((
            200,
            "<R><subnetSet><item><vpcId>vpc-2</vpcId></item></subnetSet></R>".to_string(),
        )),
        "DescribeSecurityGroups" => Some((200, group(&[("22", "203.0.113.5/32")]))),
        _ => None,
    });
    cloud.aws.settings.subnet_id = "subnet-1".to_string();
    cloud.aws.image = "ami-7".to_string();
    cloud.aws.disk = DiskSize { gb: 100, iops: Some(4_000), throughput_mib: Some(1_000) };
    cloud.aws.provision(&request()).unwrap();
    let create = cloud.calls("RunInstances").remove(0);
    let disk = |field: &str| &*create[&format!("BlockDeviceMapping.1.Ebs.{field}")];
    assert_eq!((disk("Iops"), disk("Throughput")), ("4000", "1000"));
    assert_eq!(
        (&*create["NetworkInterface.1.SubnetId"], &*create["ImageId"]),
        ("subnet-1", "ami-7")
    );
    assert_eq!(cloud.calls("DescribeSecurityGroups")[0]["Filter.2.Value.1"], "vpc-2");
    for action in ["DescribeVpcs", "CreateSecurityGroup", "AuthorizeSecurityGroupIngress"] {
        assert!(cloud.calls(action).is_empty(), "{action}");
    }
    let seen = cloud.seen.lock().unwrap();
    assert!(!seen.iter().any(|call| call.body.contains("/aws/service/canonical")));
}

// AWP-FR-TENY, AWP-FR-RZVO, CPV-FR-IDEM: a create call with no answer is sent
// again with the same token, a firewall that AWS does not know yet is waited
// for, and the provisioning ends when AWS lists the VM.
#[test]
fn a_create_call_is_repeated_and_the_vm_is_waited_for() {
    let cloud = Cloud::new(|action, count, _| match (action, count) {
        ("RunInstances", 1) => Some((0, String::new())),
        ("RunInstances", 2) => Some(refused("InvalidGroup.NotFound")),
        ("DescribeInstances", 1 | 2) => Some((200, "<R><reservationSet/></R>".to_string())),
        ("DescribeInstances", 3) => Some((500, String::new())),
        _ => None,
    });
    assert_eq!(cloud.aws.provision(&request()).unwrap().vendor_id, "i-1");
    let creates = cloud.calls("RunInstances");
    assert_eq!(creates.len(), 3);
    assert!(creates.iter().all(|create| *create == creates[0]));
    assert_eq!(cloud.calls("DescribeInstances").len(), 4);

    // A VM that AWS does not list in time is still the VM of this call.
    let cloud = Cloud::new(|action, _, _| {
        (action == "DescribeInstances").then(|| (200, "<R><reservationSet/></R>".to_string()))
    });
    assert_eq!(cloud.aws.provision(&request()).unwrap().vendor_id, "i-1");
    assert_eq!(cloud.calls("DescribeInstances").len(), 30);
}

// AWP-FR-XUNU, AWP-FR-NGLV: which answers mean that a VM is gone. A delete of
// one that is gone succeeds.
#[test]
fn a_vm_is_gone_only_where_aws_is_sure() {
    // The states that the reads give in turn. The last one stays.
    for (name, states, gone, running) in [
        ("running", vec!["running"], false, true),
        ("starts", vec!["pending"], false, false),
        ("stopped", vec!["stopped"], false, false),
        ("ended", vec!["terminated"], true, false),
        ("ends", vec!["shutting-down"], true, false),
        ("not listed two times", vec!["", "", "running"], false, true),
        ("not listed", vec![""], true, false),
    ] {
        let cloud = Cloud::new(move |action, count, _| match action {
            "DescribeInstances" => {
                let state = states.get(count - 1).or(states.last()).unwrap();
                let empty = || "<R><reservationSet/></R>".to_string();
                Some((200, if state.is_empty() { empty() } else { described(state) }))
            }
            "TerminateInstances" => Some(refused("InvalidInstanceID.NotFound")),
            _ => None,
        });
        let found = cloud.aws.status("i-1").unwrap();
        assert_eq!(found.is_none(), gone, "{name}");
        assert_eq!(found.is_some_and(|vm| vm.is_running()), running, "{name}");
        assert_eq!(cloud.aws.destroy("i-1").is_ok(), gone, "{name}");
        assert_eq!(cloud.aws.list(Purpose::Run).unwrap().len(), usize::from(!gone), "{name}");
        assert_eq!(cloud.aws.find("synth-a").unwrap().is_none(), gone, "{name}");
        let asked = cloud.calls("DescribeInstances");
        let filter =
            |call: &Form| (call["Filter.1.Name"].clone(), call["Filter.1.Value.1"].clone());
        let own = |name: &str, value: &str| (name.to_string(), value.to_string());
        assert_eq!(filter(&asked[0]), own("instance-id", "i-1"), "{name}");
        assert_eq!(filter(&asked[asked.len() - 2]), own("tag:synthesis-managed", "true"), "{name}");
        assert_eq!(filter(&asked[asked.len() - 1]), own("tag:Name", "synth-a"), "{name}");
    }

    let refuses = Cloud::new(|action, _, _| {
        (action == "DescribeInstances").then(|| refused("UnauthorizedOperation"))
    });
    assert_eq!(refuses.aws.status("i-1").unwrap_err().code, ERR_PERMISSION);
    let accepts = Cloud::new(|_, _, _| None);
    accepts.aws.destroy("i-1").unwrap();
    assert_eq!(accepts.calls("TerminateInstances")[0]["InstanceId.1"], "i-1");
}

// AWP-FR-IZGF: a VM that still stops is started after it stopped. A VM that
// ends while it starts is no VM to wait for.
#[test]
fn a_vm_that_stops_is_started_later() {
    let cloud = Cloud::new(|action, count, _| match (action, count) {
        ("StartInstances", 1 | 2) => Some(refused("IncorrectInstanceState")),
        ("DescribeInstances", 1) => Some((200, described("pending"))),
        ("DescribeInstances", _) => Some((200, described("terminated"))),
        _ => None,
    });
    cloud.aws.start("i-1").unwrap();
    assert_eq!(cloud.calls("StartInstances").len(), 3);
    let ended = cloud.aws.wait_ready("i-1", &|| false, Duration::from_secs(30)).unwrap_err();
    assert_eq!(ended.code, ERR_PROVISIONING_FAILED);
}

// AWP-FR-WLYO, CPV-FR-IDEQ: the type changes after the instance is stopped, and then
// the disk that came with it. A second change of the disk is too early.
#[test]
fn a_change_of_the_size_waits_for_the_stop() {
    let cloud = Cloud::new(|action, count, _| match (action, count) {
        ("ModifyInstanceAttribute", 1 | 2) => Some(refused("IncorrectInstanceState")),
        ("DescribeVolumes", _) => Some((
            200,
            "<R><volumeSet><item><volumeId>vol-1</volumeId></item></volumeSet></R>".to_string(),
        )),
        ("ModifyVolume", 2) => Some(refused("VolumeModificationRateExceeded")),
        _ => None,
    });
    let size = |disk_gb| Resize { server_type: "m8g.large".to_string(), disk_gb };
    cloud.aws.stop("i-1", false).unwrap();
    assert_eq!(cloud.calls("StopInstances")[0]["InstanceId.1"], "i-1");
    cloud.aws.resize("i-1", &size(None)).unwrap();
    let changes = cloud.calls("ModifyInstanceAttribute");
    assert_eq!((changes.len(), &*changes[2]["InstanceType.Value"]), (3, "m8g.large"));
    assert!(cloud.calls("ModifyVolume").is_empty(), "the disk stays");
    cloud.aws.resize("i-1", &size(Some(200))).unwrap();
    let volume = cloud.calls("ModifyVolume").remove(0);
    assert_eq!((&*volume["VolumeId"], &*volume["Size"]), ("vol-1", "200"));
    assert_eq!(cloud.calls("DescribeVolumes")[0]["Filter.2.Value.1"], "synthesis-host");
    let early = cloud.aws.resize("i-1", &size(Some(300))).unwrap_err();
    assert_eq!(early.code, ERR_PROVIDER_INVALID);
    assert!(early.message.contains("after some hours"), "{early}");
}

// AWP-FR-ZUMF, CLH-FR-ESOH: a cloud host has a firewall of its own, which follows the
// address of this computer too, and the scan finds it by its own label.
#[test]
fn a_cloud_host_has_a_firewall_of_its_own() {
    let cloud = Cloud::new(|_, _, _| None);
    let labels = [("synthesis-host", "h"), ("synthesis-host-owner", "me")];
    let labels = labels.map(|(k, v)| (k.to_string(), v.to_string())).into();
    let host = MachineRequest { purpose: Purpose::Host, labels, ..request() };
    cloud.aws.provision(&host).unwrap();
    assert_eq!(cloud.calls("CreateSecurityGroup")[0]["GroupName"], "synthesis-hosts-me");
    cloud.aws.allow_access(Purpose::Host, "me").unwrap();
    let asked = cloud.calls("DescribeSecurityGroups");
    assert_eq!(asked.last().unwrap()["Filter.1.Value.1"], "synthesis-hosts-me");
    // CLH-FR-RXVQ: what the price of a VM with no record needs.
    let found = cloud.aws.list(Purpose::Host).unwrap().remove(0);
    let size = (found.server_type.as_deref(), found.location.as_deref());
    assert_eq!(size, (Some("m8g.large"), Some("us-east-1")));
    let listed = cloud.calls("DescribeInstances").pop().unwrap();
    assert_eq!(
        (&*listed["Filter.1.Name"], &*listed["Filter.1.Value.1"]),
        ("tag-key", "synthesis-host")
    );
}

fn group(rules: &[(&str, &str)]) -> String {
    let rule = |(port, range): &(&str, &str)| {
        format!(
            "<item><ipProtocol>tcp</ipProtocol><fromPort>{port}</fromPort><toPort>{port}</toPort>\
             <ipRanges><item><cidrIp>{range}</cidrIp></item></ipRanges></item>"
        )
    };
    let rules: String = rules.iter().map(rule).collect();
    format!("<R><securityGroupInfo><item><groupId>sg-1</groupId><ipPermissions>{rules}</ipPermissions></item></securityGroupInfo></R>")
}

// AWP-FR-SKVD, AWP-FR-LEFN: the new rule comes before the old one goes, and a
// rule that is right costs no change.
#[test]
fn the_firewall_follows_the_address_of_this_computer() {
    let own = ("22", "203.0.113.5/32");
    for (name, rules, added, removed) in [
        ("the same address", vec![own], 0, vec![]),
        ("another address", vec![("22", "198.51.100.1/32")], 1, vec!["198.51.100.1/32"]),
        ("a rule of somebody else", vec![own, ("80", "0.0.0.0/0")], 0, vec!["0.0.0.0/0"]),
        ("no rule", vec![], 1, vec![]),
    ] {
        let listed = group(&rules);
        let cloud = Cloud::new(move |action, _, _| match action {
            "DescribeSecurityGroups" => Some((200, listed.clone())),
            _ => None,
        });
        assert_eq!(cloud.aws.allow_access(Purpose::Run, "me").unwrap(), added == 1, "{name}");
        assert_eq!(cloud.calls("AuthorizeSecurityGroupIngress").len(), added, "{name}");
        let gone: Vec<String> = cloud
            .calls("RevokeSecurityGroupIngress")
            .iter()
            .map(|call| call["IpPermissions.1.IpRanges.1.CidrIp"].clone())
            .collect();
        assert_eq!(gone, removed, "{name}");
        let actions: Vec<_> = cloud.seen.lock().unwrap().iter().map(form).collect();
        let at =
            |name: &str| actions.iter().position(|a| a.get("Action").is_some_and(|x| x == name));
        if let (Some(add), Some(remove)) =
            (at("AuthorizeSecurityGroupIngress"), at("RevokeSecurityGroupIngress"))
        {
            assert!(add < remove, "{name}");
        }
    }

    let six = "<R><securityGroupInfo><item><groupId>sg-1</groupId><ipPermissions><item>\
         <ipProtocol>-1</ipProtocol><ipv6Ranges><item><cidrIpv6>::/0</cidrIpv6></item></ipv6Ranges>\
         </item></ipPermissions></item></securityGroupInfo></R>";
    let open = Cloud::new(move |action, _, _| {
        (action == "DescribeSecurityGroups").then(|| (200, six.to_string()))
    });
    open.aws.allow_access(Purpose::Run, "me").unwrap();
    let gone = open.calls("RevokeSecurityGroupIngress").remove(0);
    assert_eq!(gone["IpPermissions.1.Ipv6Ranges.1.CidrIpv6"], "::/0");
    assert!(!gone.contains_key("IpPermissions.1.FromPort"));

    let unknown = Cloud::new(|action, _, _| match action {
        "DescribeSecurityGroups" => Some((200, group(&[]))),
        "address" => Some((200, "<html>".to_string())),
        _ => None,
    });
    assert_eq!(unknown.aws.allow_access(Purpose::Run, "me").unwrap_err().code, ERR_SSH_UNREACHABLE);
    assert!(unknown.calls("AuthorizeSecurityGroupIngress").is_empty());
}

// AWP-FR-TIXM, AWP-FR-HNGD, AWP-FR-RKQY, AWP-FR-RZAX, AWP-FR-UMTE, AWP-FR-KWXS, AWP-FR-CYFS: the test
// adds the prices, creates nothing, and names what is wrong.
#[test]
fn the_test_prices_a_vm_and_checks_the_rights() {
    let cloud = Cloud::new(|_, _, _| None);
    let quote = cloud.aws.quote().unwrap();
    // 0.2 for the VM, 100 GB at 0.073 for 730 hours, and 0.005 for the address.
    assert!((quote.price.hourly - 0.215).abs() < 1e-9, "{}", quote.price.hourly);
    assert_eq!(quote.price.currency, "USD");
    assert_eq!(quote.architecture.as_deref(), Some("amd64"));
    let creates = cloud.calls("RunInstances");
    assert_eq!((creates.len(), &*creates[0]["DryRun"]), (1, "true"));
    assert!(cloud.calls("CreateSecurityGroup").is_empty());
    let prices = cloud
        .seen
        .lock()
        .unwrap()
        .iter()
        .find(|c| c.body.contains("capacitystatus"))
        .unwrap()
        .body
        .clone();
    for field in ["regionCode", "operatingSystem", "tenancy", "preInstalledSw", "instanceType"] {
        assert!(prices.contains(field), "{field}: {prices}");
    }

    // 1000 IOPS at 0.0073 for 730 hours, and 900 MiB/s at 0.073.
    let mut fast = Cloud::new(|_, _, _| None);
    fast.aws.disk = DiskSize { gb: 100, iops: Some(4_000), throughput_mib: Some(1_025) };
    let faster = fast.aws.quote().unwrap().price.hourly;
    assert!((faster - 0.315).abs() < 1e-9, "{faster}");

    // AWP-FR-CYFS, MSZ-FR-GRME.
    assert!(!quote.extra_cost);
    let burstable = Cloud::new(|action, _, _| {
        let types = kind("t3.large", "x86_64", 2, 8192);
        (action == "DescribeInstanceTypes")
            .then(|| (200, format!("<R><instanceTypeSet>{types}</instanceTypeSet></R>")))
    });
    assert!(burstable.aws.quote().unwrap().extra_cost);
    let create = burstable.calls("RunInstances").remove(0);
    assert_eq!(create["CreditSpecification.CpuCredits"], "unlimited");

    let arm = "<R><imagesSet><item><architecture>arm64</architecture></item></imagesSet></R>";
    for (action, answer, code, says) in [
        ("RunInstances", refused("UnauthorizedOperation"), ERR_PERMISSION, "ec2:RunInstances"),
        (
            "RunInstances",
            refused("Unsupported"),
            ERR_PROVIDER_INVALID,
            "m7i-flex.xlarge in the zone of the subnet of the default network",
        ),
        ("DescribeVpcs", (200, "<R><vpcSet/></R>".to_string()), ERR_PROVIDER_INVALID, "subnet"),
        ("DescribeImages", (200, arm.to_string()), ERR_PROVIDER_INVALID, "amd64"),
        ("DescribeImages", (200, "<R><imagesSet/></R>".into()), ERR_IMAGE_MISSING, "image"),
        ("DescribeInstanceTypes", refused("InvalidInstanceType"), ERR_PROVIDER_INVALID, "type"),
        (
            "AWSPriceListService.GetProducts",
            (400, json!({ "__type": "com.amazon#AccessDeniedException" }).to_string()),
            ERR_PERMISSION,
            "pricing:GetProducts",
        ),
    ] {
        let cloud = Cloud::new(move |asked, _, _| (asked == action).then(|| answer.clone()));
        let error = cloud.aws.quote().unwrap_err();
        assert_eq!(error.code, code, "{action}: {error}");
        assert!(error.message.contains(says) && !error.message.contains("s3cret"), "{error}");
    }
}

// AWP-FR-NYXZ, AWP-FR-CYFS, AWP-FR-OKJR, CPV-FR-SYAH, MSZ-FR-YDYV, MSZ-FR-LQPV,
// MSZ-FR-GRME: each type that suits a run is listed, with its price without
// the disk, also where AWS throttles the price list at first.
#[test]
fn the_types_of_the_region_are_listed_with_their_price() {
    const PRICES: &str = "AWSPriceListService.GetProducts";
    let cloud = Cloud::new(|action, count, _| {
        (action == PRICES && count <= 4)
            .then(|| (400, json!({ "__type": "ThrottlingException" }).to_string()))
    });
    let types = cloud.aws.server_types().unwrap();
    let shown: Vec<_> =
        types.iter().map(|t| (&*t.name, &*t.architecture, t.cores, t.memory_gb, t.cpu)).collect();
    let burstable = Some(CpuKind::Burstable);
    assert_eq!(
        shown,
        [
            ("t3.large", "amd64", 2, 8.0, burstable),
            ("m8g.large", "arm64", 2, 8.0, None),
            ("i7ie.large", "amd64", 2, 16.0, None),
            ("m7i-flex.xlarge", "amd64", 4, 16.0, None),
            ("m8g.16xlarge", "arm64", 64, 256.0, None),
        ]
    );
    assert_eq!(types.iter().map(|t| t.extra_cost).collect::<Vec<_>>()[..2], [true, false]);
    assert_eq!(types[1].locations[0].name, "us-east-1");
    assert!((types[1].locations[0].hourly - 0.105).abs() < 1e-9);
    // CLH-FR-FWUP, CLH-FR-YNAF: an offer has the price that the check gives.
    let offered = types[3].locations[0].hourly + 100.0 * cloud.aws.disk_gb_hourly().unwrap();
    assert!((offered - cloud.aws.quote().unwrap().price.hourly).abs() < 1e-9);
    let asked = cloud.calls("DescribeInstanceTypes").remove(0);
    let filters: Vec<_> = (1..=4)
        .filter_map(|n| {
            let name = asked.get(&format!("Filter.{n}.Name"))?;
            Some((name.as_str(), asked[&format!("Filter.{n}.Value.1")].as_str()))
        })
        .collect();
    let wanted = [
        ("current-generation", "true"),
        ("bare-metal", "false"),
        ("supported-usage-class", "on-demand"),
    ];
    assert_eq!(filters, wanted);

    // Each of the 6 workers sends one request 5 times and stops.
    let refused = Cloud::new(|action, _, _| match action {
        PRICES => Some((400, json!({ "__type": "ThrottlingException" }).to_string())),
        "DescribeInstanceTypes" => {
            let types: String =
                (1..=8).map(|n| kind(&format!("m8g.{n}xlarge"), "arm64", 4 * n, 16384)).collect();
            Some((200, format!("<R><instanceTypeSet>{types}</instanceTypeSet></R>")))
        }
        _ => None,
    });
    assert_eq!(refused.aws.server_types().unwrap_err().code, ERR_PROVISIONING_FAILED);
    let prices = |call: &&Seen| call.headers.get("x-amz-target").is_some_and(|t| t == PRICES);
    assert_eq!(refused.seen.lock().unwrap().iter().filter(prices).count(), 30);
}

// AWP-FR-SIIM: credentials that AWS calls too old are replaced one time.
#[test]
fn expired_credentials_are_replaced_one_time() {
    let cloud = Cloud::new(|action, count, _| match (action, count) {
        ("DescribeInstances", 1) => Some(refused("RequestExpired")),
        _ => None,
    });
    assert!(cloud.aws.status("i-1").unwrap().is_some());
    let line = |call: &&Seen| call.line.starts_with("GET /federation/credentials");
    assert_eq!(cloud.seen.lock().unwrap().iter().filter(line).count(), 2);
}

// AWP-FR-RKQY, AWP-FR-BVFF, CPV-FR-ERRS: the typed code of each refusal.
#[test]
fn a_refusal_of_aws_is_typed() {
    for (code, expected) in [
        ("InsufficientInstanceCapacity", ERR_CAPACITY),
        ("VcpuLimitExceeded", ERR_CAPACITY),
        ("UnauthorizedOperation", ERR_PERMISSION),
        ("AuthFailure", ERR_TOKEN_REJECTED),
        ("DefaultVpcDoesNotExist", ERR_PROVIDER_INVALID),
        ("InvalidSubnetID.NotFound", ERR_PROVIDER_INVALID),
        ("InvalidAMIID.NotFound", ERR_IMAGE_MISSING),
        ("RequestLimitExceeded", ERR_PROVISIONING_FAILED),
    ] {
        let error = Failure::Refused(code.to_string()).of("ec2:RunInstances");
        assert_eq!(error.code, expected, "{code}");
    }
}
