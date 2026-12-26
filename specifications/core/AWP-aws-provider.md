# AWS provider

**Spec code:** `AWP`
**HLD:** GR-3

## Intent
The `aws` adapter gives an implementation run a disposable virtual machine (VM), or a remote environment a permanent one, on Amazon EC2. The author signs in through the browser with AWS IAM Identity Center, so the application stores no long-lived access key. The rules that each vendor obeys are in `CPV-compute-providers.md`; this specification holds only what is special to AWS: a login that expires, a firewall, and an address that changes. Out of scope: access keys, a login through a profile of the AWS CLI, spot prices, and the AWS partitions of China and the US government.

## Functional requirements

### Sign-in
1. **AWP-FR-BUQT** A sign-in needs the start URL and the region of IAM Identity Center. It registers a public client, opens the authorization page in the system browser, and uses the authorization code flow with PKCE `S256` and a random `state`.
1. **AWP-FR-MSRG** `list_aws_sign_ins` reads the AWS configuration file of the laptop (`AWS_CONFIG_FILE`, else `~/.aws/config`) and gives the start URL, the Identity Center region, the account, the role, and the region of each profile that has them, also through an `sso-session`. It reads no key, no credentials file, and no token of the AWS CLI, and equal entries are one.
1. **AWP-FR-ZFIO** These values only fill the form. The sign-in of AWP-FR-BUQT is the only login, and no operation uses a profile.
2. **AWP-FR-AQWX** The sign-in listens for the redirect on `127.0.0.1` alone, at a free port, on the path `/oauth/callback`. A request with another `state` does not end the wait.
3. **AWP-FR-GDXT** A sign-in with no valid redirect ends after 5 minutes. The author can cancel it. A new sign-in ends the one that waits.
4. **AWP-FR-RIIF** A completed sign-in gives the AWS accounts of the user, and the roles of an account on request.
5. **AWP-FR-WXNB** A sign-in stays in memory until the author saves the provider. The save puts the client registration and the refresh token in the secret vault. The access token and the role credentials are in memory only.
6. **AWP-FR-SIIM** The application gets a new access token with the refresh token before the old one expires, one request at a time for each provider. It stores a new refresh token at once, and keeps the stored one where the answer has none.
7. **AWP-FR-QVEK** Where AWS refuses the refresh, or the login has no refresh token, each operation of the provider fails with `login_required` until the author signs in again. A network failure is not a refusal.
8. **AWP-FR-NKZY** A role that the user does not have any more fails with `token_rejected`.

### Settings
9. **AWP-FR-OWLF** The record holds the start URL, the Identity Center region, the account id and name, the role, the AWS region, the size (per `MSZ-machine-size.md` MSZ-FR-XJMK), the image, and an optional subnet id. It holds no secret.
10. **AWP-FR-WQQT** The defaults are the region `us-east-1`, the type `m7i-flex.xlarge`, the image `ubuntu-24.04`, and a `gp3` disk of 80 GB at its base speed. The disk is from 20 GB to 65,536 GB, with 3,000 to 80,000 IOPS and a throughput of 125 to 2,000 MiB/s. It has at most 500 IOPS for each GB, and 0.25 MiB/s for each IOPS.
11. **AWP-FR-UMTE** The image `ubuntu-24.04` is the current image of Canonical for the architecture of the instance type. An AMI id is also an image, and its architecture must be that of the type.
12. **AWP-FR-OFAX** While the ledger holds a machine of the provider, a new sign-in, account, role, or region is accepted only where it reaches each of these machines. Otherwise the save fails with `provider_in_use`.

### Provisioning
13. **AWP-FR-TENY** The create call uses the machine name as its idempotency token, and puts the labels of CPV-FR-LABL and the name on the instance and on its disk as tags. A create call with no answer is sent again with the same token.
14. **AWP-FR-RZVO** The provisioning ends when AWS lists the new instance, or after 60 seconds.
    - *Why:* AWS can answer that a new instance does not exist, and the application would then forget a VM that costs money.
15. **AWP-FR-XUNU** An instance is gone only where AWS says that it is terminated or shuts down, or does not list it in three reads in a row.
16. **AWP-FR-SPIR** The VM permits the login of `root` with the client key of CPV-FR-EKEY, which its user-data holds. The application makes no key pair at AWS.
17. **AWP-FR-EDSY** The VM has no IAM role. Its metadata service accepts only version 2 requests, with a hop limit of 1.
18. **AWP-FR-NGLV** The disk is deleted with the VM. A VM that powers itself off stops and keeps its disk.
19. **AWP-FR-IZGF** A VM that stops is powered on after the stop is complete. It has a new address then.
19. **AWP-FR-WLYO** A change of the size waits until the instance is stopped, then changes the instance type and the volume. AWS permits a new change of a volume only after some hours, and that failure is `provider_invalid` with a sentence that says so.

### Network
20. **AWP-FR-OBZW** The VMs of one installation use one security group for each network (VPC), named `synthesis-` and the id of the installation. The application makes the group where it does not exist.
20. **AWP-FR-ZUMF** The cloud hosts of one installation use a security group of their own, named `synthesis-hosts-` and the id of the installation. AWP-FR-LEFN and AWP-FR-SKVD apply to it.
21. **AWP-FR-LEFN** The group permits only TCP port 22, and only from the public IPv4 address of this computer. The application reads that address from `https://checkip.amazonaws.com` with no proxy.
22. **AWP-FR-SKVD** Before a provisioning, before a connection to a held VM, and for each held VM that does not answer, the application compares the rule with its address. Where they differ, it adds the new rule and then removes the old one.
23. **AWP-FR-RZAX** With no subnet id, the VM is in the default network of the region. Where the region has none, the operation fails with `provider_invalid`, and its sentence says to enter a subnet.

### Price and test
24. **AWP-FR-TIXM** The hourly price is the on-demand Linux price of the instance type, plus the price of its disk for one hour, plus the price of a public IPv4 address. The price of the disk includes the IOPS and the throughput above the base speed. The currency is USD.
25. **AWP-FR-HNGD** The connection test checks the sign-in, the type, the image, the network, and the price. It also checks with a dry run that the role can create a VM, and creates nothing.
26. **AWP-FR-NYXZ** The list of types holds each current type of the chosen region that runs Linux on demand and has at least 4 GB of memory, with its hourly price without the disk. It holds no bare metal type and no type with a GPU or another accelerator. The author can enter the name of such a type.
27. **AWP-FR-CYFS** A burstable type keeps the credit option `unlimited` of AWS, which bills processor time above the baseline. Its price says that AWS can bill more (per `MSZ-machine-size.md` MSZ-FR-GRME).
    - *Why:* The option `standard` slows a build down to a part of the processor.
27. **AWP-FR-KWXS** Where AWS does not offer the type in the zone of the subnet, the failure is `provider_invalid`, and its sentence names the instance type and the subnet.
27. **AWP-FR-OKJR** A request of prices that AWS throttles is sent again, at most 4 times. At most 6 requests of prices run at the same time.
27. **AWP-FR-RKQY** An operation that the role does not permit fails with `permission_missing`, and its sentence names the IAM action.
27. **AWP-FR-TUVC** The facts of the kind (per `MSZ-machine-size.md` MSZ-FR-PPCK) hold each IAM action of the section *Contract surface*, so that a surface can show the full policy that the role needs.
28. **AWP-FR-BVFF** A lack of capacity and a processor limit of the account are `capacity_unavailable`. The sentence of an AWS failure holds no text of the AWS answer other than its error code.

## Contract surface

The role needs these IAM actions: `ec2:RunInstances`, `ec2:CreateTags`, `ec2:DescribeInstances`, `ec2:StartInstances`, `ec2:StopInstances`, `ec2:ModifyInstanceAttribute`, `ec2:DescribeVolumes`, `ec2:ModifyVolume`, `ec2:TerminateInstances`, `ec2:DescribeInstanceTypes`, `ec2:DescribeImages`, `ec2:DescribeVpcs`, `ec2:DescribeSubnets`, `ec2:DescribeSecurityGroups`, `ec2:CreateSecurityGroup`, `ec2:AuthorizeSecurityGroupIngress`, `ec2:RevokeSecurityGroupIngress`, `ssm:GetParameter`, and `pricing:GetProducts`.

The command `list_aws_sign_ins` runs on the laptop, also for a window of a remote environment. The other commands are in `CPV-compute-providers.md`.

```
list_aws_sign_ins() -> [{ name, startUrl, ssoRegion, accountId, roleName, region }]
```

## Non-functional requirements
- Each request goes through the one HTTP path of the application (per `AAP-ai-api-integrations.md` AAP-FR-DTJA). No AWS SDK and no AWS CLI is necessary.
- The security group costs nothing, and stays in the AWS account after the provider is removed.
- A log record holds the operation and the error code, and no account id, token, or address.
