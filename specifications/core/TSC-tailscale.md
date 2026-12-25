# Tailscale

**Spec code:** `TSC`
**HLD:** RE-4

## Intent
Many authors reach their computers and VMs through a Tailscale network, the tailnet, because it works from each place and needs no open port. This module reads the Tailscale that the author installed, so that the application can offer the computers of the tailnet, listen on the tailnet alone, and say when Tailscale is the cause of a failure. Tailscale is a network below the two transports of `RNC-remote-connection.md`, and no third transport. Out of scope: a Tailscale client in the application, a Tailscale key or account in the application, VMs of `CPV-compute-providers.md` that join the tailnet by themselves, and a Tailscale with no network device.

## Functional requirements

### Read the state
1. **TSC-FR-GULX** The application finds the Tailscale program on the search path, in its usual folders, and in the Tailscale application of macOS. It starts that program only as a command, so no Tailscale window opens.
2. **TSC-FR-WYCJ** Each computer reads its own Tailscale: the laptop for its connections, and the service of an environment for the host.
3. **TSC-FR-QLIL** One read takes at most 3 seconds. The answer of a Tailscale that runs can be used again for 10 seconds, and each other answer is not kept. A setup of direct connections and a pairing code read the state again.
4. **TSC-FR-IUPB** The state is `not_installed`, `stopped`, `needs_sign_in`, `running`, or `unknown`. A program that ends with an error is `stopped`, because it does not reach its service. An answer that the application cannot read is `unknown` and no error, because the vendor can change its format. A field that is absent makes only its own fact unknown.
5. **TSC-FR-XPVI** In the state `running`, the module gives the addresses of this computer in the tailnet, the IPv4 address first, and its name there.
6. **TSC-FR-TJLA** `list_tailscale_computers` gives the state of the laptop and the other computers of its tailnet, sorted by name with those that are online first. Each one has a name, an address, the operating system, and the facts if it is online and if it offers Tailscale SSH. The address is the name in the tailnet where the tailnet resolves names, and else the IP address. Not in the list are phones, the exit nodes of a VPN vendor, a computer whose key expired, and a computer that only sees this one through a share. The list has at most 500 entries.

### Use the state
7. **TSC-FR-FTCF** Where a host does not answer, its address is one of the tailnet, and Tailscale on this computer is `stopped` or `needs_sign_in`, the failure says so and says what to do. An address is one of the tailnet where it is in `100.64.0.0/10` or `fd7a:115c:a1e0::/48`, or where its name ends with `.ts.net` or with the last name of the tailnet that the application knows.
8. **TSC-FR-UURQ** The application changes nothing in Tailscale. It does not start it, stop it, sign it in, or change its settings.
9. **TSC-FR-OKNR** A place in the tailnet gives no trust. The host key check of `CPV-compute-providers.md` CPV-FR-HKEY and the pairing of `RNC-remote-connection.md` RNC-FR-TLSM apply there as in each other network.
10. **TSC-FR-HQUF** Where a surface reads another state than before, a log record holds the state and the number of computers. No record holds a name, an address, or an account.

## Contract surface

Commands: `list_tailscale_computers`.

```
list_tailscale_computers() -> {
  state,       // not_installed | stopped | needs_sign_in | running | unknown
  computers: [{ name, address, os, online, tailscaleSsh }]
}
```

## Non-functional requirements
- The module works on macOS, Linux, and Windows.
