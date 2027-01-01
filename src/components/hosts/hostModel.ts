/**
 * The rows of the host list, and the one field of another host
 * (`../../../specifications/ui/RNU-remote-environments-ui.md` RNU-FR-PUXI,
 * RNU-FR-WBQJ).
 */
import type {
  ComputeProvider,
  SshAuth,
  SshConfigHost,
  SshHostInput,
  TailscaleComputers,
} from "../../types";

/** The values of an SSH host that the author can enter. */
export interface SshFields {
  host: string;
  port: number;
  user: string;
  auth: SshAuth;
  keyPath: string;
  jumpHostId: string | null;
  proxyCommand: string | null;
  secret: string;
  passphrase: string;
}

/** CPV-FR-WQZD, CPV-FR-UJNO: the same defaults as those of `ssh`. */
export const NEW_HOST: SshFields = {
  host: "",
  port: 22,
  user: "",
  auth: "automatic",
  keyPath: "",
  jumpHostId: null,
  proxyCommand: null,
  secret: "",
  passphrase: "",
};

export function fieldsOf(host: ComputeProvider): SshFields {
  return {
    ...NEW_HOST,
    host: host.host,
    port: host.port,
    user: host.user,
    auth: host.auth ?? "stored_key",
    keyPath: host.keyPath ?? "",
    jumpHostId: host.jumpHostId ?? null,
    proxyCommand: host.proxyCommand ?? null,
  };
}

/** What a save takes. A value that the sign-in does not use does not go along. */
export function hostInput(label: string, fields: SshFields): SshHostInput {
  const { secret, passphrase, ...rest } = fields;
  const hasNoKey = rest.auth === "agent" || rest.auth === "tailscale";
  return {
    ...rest,
    label,
    secret: rest.auth === "stored_key" && secret.trim() ? secret : undefined,
    passphrase: hasNoKey ? undefined : passphrase || undefined,
  };
}

/** A sign-in that misses its own field cannot be tried. */
export const isSignInComplete = (fields: SshFields, hasStoredKey = false): boolean =>
  (fields.auth !== "key_file" || fields.keyPath.trim() !== "") &&
  (fields.auth !== "stored_key" || hasStoredKey || fields.secret.trim() !== "");

/** `user@host:port`, or `null` where the text names no host. */
export function parseHostText(text: string): Pick<SshFields, "host" | "port" | "user"> | null {
  const trimmed = text.trim();
  if (!trimmed || /\s/.test(trimmed)) return null;
  // A user of a directory can have an `@` in the name.
  const at = trimmed.lastIndexOf("@");
  const user = at < 0 ? "" : trimmed.slice(0, at);
  if (at === 0) return null;
  const rest = trimmed.slice(at + 1);
  const inBrackets = /^\[([^[\]]+)\](?::(.*))?$/.exec(rest);
  // More than one colon with no brackets is an IPv6 address with no port.
  const isBareIpv6 = !inBrackets && rest.split(":").length > 2;
  const plain = /^([^:[\]]+)(?::(.*))?$/.exec(rest);
  const [host, port] = inBrackets
    ? [inBrackets[1], inBrackets[2]]
    : isBareIpv6
      ? [rest, undefined]
      : [plain?.[1] ?? "", plain?.[2]];
  if (!host || (host.includes(":") && !/^[\da-f:.]+(?:%[\w.-]+)?$/i.test(host))) return null;
  if (port === undefined) return { host, port: 22, user };
  const number = /^\d+$/.test(port) ? Number(port) : 0;
  return number >= 1 && number <= 65535 ? { host, port: number, user } : null;
}

/** An address as the author writes it, with no part that is the default. */
export function hostText({ host, port, user }: Pick<SshFields, "host" | "port" | "user">): string {
  const name = host.includes(":") && port !== 22 ? `[${host}]` : host;
  return `${user ? `${user}@` : ""}${name}${port === 22 ? "" : `:${port}`}`;
}

export interface HostSources {
  saved: readonly ComputeProvider[];
  config: readonly SshConfigHost[];
  /** `null` until Tailscale answers. */
  tailnet: TailscaleComputers | null;
  /** MPU-FR-CQCS: rows that a move has before the hosts. */
  known?: readonly KnownPlace[];
}

/** A place that needs no connection to choose: this computer or an environment. */
export interface KnownPlace {
  kind: "laptop" | "environment";
  id: string;
  name: string;
  /** The state in words. */
  text: string;
  /** The saved SSH host of the environment, which then has no row of its own. */
  sshHost?: string;
}

export type HostChoice =
  | { kind: "laptop"; name: string }
  | { kind: "environment"; id: string; name: string }
  | { kind: "saved"; id: string; name: string }
  | { kind: "config"; alias: string; name: string }
  | { kind: "new"; input: SshHostInput; name: string };

export type HostGroup = "laptop" | "environment" | "saved" | "config" | "tailnet";

export interface HostRow {
  key: string;
  group: HostGroup;
  name: string;
  address: string;
  /** The address is a sentence. */
  isText?: boolean;
  offline: boolean;
  choice: HostChoice;
}

/** RNU-FR-PUXI: more rows than this have a filter field. */
export const ROWS_WITH_NO_FILTER = 8;

const plainName = (name: string) => name.trim().toLowerCase().replace(/\.$/, "");

/** The names that a computer has in each group, to find it again in the next one. */
const placeOf = (host: string, port: number) => `${plainName(host)}:${port}`;

export function hostRows({ saved: all, config, tailnet, known = [] }: HostSources): HostRow[] {
  const saved = all.filter((host) => !known.some((place) => place.sshHost === host.id));
  const seen = new Set<string>();
  /** A host behind another one can have an address that is not its own alone. */
  const keyOf = (host: string, port: number, through: string | false) =>
    through ? `${placeOf(host, port)} ${plainName(through)}` : placeOf(host, port);
  const rows: HostRow[] = known.map(({ kind, id, name, text }) => ({
    key: `${kind}:${id}`,
    group: kind,
    name,
    address: text,
    isText: true,
    offline: false,
    choice: kind === "laptop" ? { kind, name } : { kind, id, name },
  }));
  for (const host of saved) {
    rows.push({
      key: `saved:${host.id}`,
      group: "saved",
      name: host.label,
      address: hostText(host),
      offline: false,
      choice: { kind: "saved", id: host.id, name: host.label },
    });
  }
  // An environment stands for its host in each group.
  for (const host of all) {
    seen.add(keyOf(host.host, host.port, !!(host.jumpHostId || host.proxyCommand) && host.label));
  }
  const configKeys = config.map((entry) => ({
    entry,
    key: keyOf(entry.host, entry.port, !!(entry.jump || entry.proxyCommand) && entry.alias),
  }));
  for (const { entry, key } of configKeys) {
    if (seen.has(key)) continue;
    rows.push({
      key: `config:${entry.alias}`,
      group: "config",
      name: entry.alias,
      address: hostText(entry),
      offline: false,
      choice: { kind: "config", alias: entry.alias, name: entry.alias },
    });
  }
  // Two entries of the file can name one computer, and the author sees both.
  for (const { key } of configKeys) seen.add(key);
  for (const computer of tailnet?.computers ?? []) {
    if (seen.has(placeOf(computer.address, 22)) || seen.has(placeOf(computer.name, 22))) continue;
    rows.push({
      key: `tailnet:${computer.address}`,
      group: "tailnet",
      name: computer.name,
      address: computer.address,
      offline: !computer.online,
      choice: {
        kind: "new",
        name: computer.name,
        input: hostInput(computer.name, {
          ...NEW_HOST,
          host: computer.address,
          auth: computer.tailscaleSsh ? "tailscale" : "automatic",
        }),
      },
    });
  }
  return rows;
}

export function matchingRows(rows: readonly HostRow[], filter: string): readonly HostRow[] {
  const text = filter.trim().toLowerCase();
  if (!text) return rows;
  return rows.filter(
    ({ name, address }) =>
      name.toLowerCase().includes(text) || address.toLowerCase().includes(text),
  );
}
