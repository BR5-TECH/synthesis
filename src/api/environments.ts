/**
 * Remote environments (`../../specifications/core/RNC-remote-connection.md` and
 * `../../specifications/core/RNV-remote-environments.md`, "Contract surface").
 *
 * One part of the typed wrappers over the backend's `#[tauri::command]` set;
 * `./index.ts` carries the whole rule these files are written under.
 */
import { invoke } from "./invoke";
import type {
  CloneableProject,
  EnvironmentInstall,
  ComputeProvider,
  ConnectAnswer,
  ConnectInput,
  DirectSetup,
  EndedRun,
  Environment,
  EnvironmentStatus,
  EnvironmentWay,
  HostFolder,
  PairedLaptop,
  SecretMode,
  SettingsGroup,
  SettingsLeft,
  SshConfigHost,
  TailscaleComputers,
} from "../types";

// --- The laptop -----------------------------------------------------------

export const listEnvironments = () => invoke<Environment[]>("list_environments");

export const connectEnvironment = (input: ConnectInput) =>
  invoke<ConnectAnswer>("connect_environment", { input });

/** Without an id, cancel the connection to a new host. */
export const disconnectEnvironment = (environment: string | null) =>
  invoke<void>("disconnect_environment", { environment });

/** RNC-FR-RETR. Without an id, look at each connection. */
export const retryEnvironment = (environment: string | null) =>
  invoke<void>("retry_environment", { environment });

export const saveEnvironment = (environment: {
  id: string;
  name: string;
  way: EnvironmentWay;
  sshHost: string | null;
  ownAddresses: string[];
}) => invoke<Environment>("save_environment", { environment });

export const removeEnvironment = (environment: string) =>
  invoke<void>("remove_environment", { environment });

/** `address` is one that the code does not name (RNC-FR-PAIR). */
export const pairEnvironment = (code: string, address: string | null) =>
  invoke<ConnectAnswer>("pair_environment", { code, address });

export const listSshConfigHosts = () => invoke<SshConfigHost[]>("list_ssh_config_hosts");

export const listLaptopSshHosts = () => invoke<ComputeProvider[]>("list_laptop_ssh_hosts");

export const listTailscaleComputers = () =>
  invoke<TailscaleComputers>("list_tailscale_computers");

export const updateEnvironmentService = (environment: string) =>
  invoke<ConnectAnswer>("update_environment_service", { environment });

/** `secretsOnly` keeps the settings of a record that the host has. */
export const copySettingsToEnvironment = (
  environment: string,
  groups: SettingsGroup[],
  secretsOnly = false,
) =>
  invoke<SettingsLeft[]>("copy_settings_to_environment", { environment, groups, secretsOnly });

export const listEnvironmentWindows = () => invoke<string[]>("list_environment_windows");

// --- The service ----------------------------------------------------------

export const environmentStatus = (environment: string) =>
  invoke<EnvironmentStatus>("environment_status", { environment });

/** RNV-FR-FLDR. An empty path is the home folder of the user. */
export const listEnvironmentFolder = (environment: string, path: string, files = false) =>
  invoke<HostFolder>("list_environment_folder", { environment, path, files });

/** RNV-FR-CIUW. */
export const listProjectsToClone = () => invoke<CloneableProject[]>("list_projects_to_clone");

/** RNV-FR-KTYA: only on an act of the author. `password` is for `sudo` on the host. */
export const installEnvironmentTools = (
  environment: string,
  what: "docker" | "linger",
  password: string | null = null,
) => invoke<EnvironmentInstall>("install_environment_tools", { environment, what, password });

/** RNV-FR-XGPE: with no folder, the clone in the home folder is made or found. */
export const cloneEnvironmentRepository = (environment: string, url: string, folder?: string) =>
  invoke<{ path: string }>("clone_environment_repository", { environment, url, folder });

/** RNV-FR-FLDR: make a folder for a new project. */
export const createEnvironmentFolder = (environment: string, folder: string, name: string) =>
  invoke<{ path: string }>("create_environment_folder", { environment, folder, name });

/** RNV-FR-CHNG: the groups whose secrets changed here after their copy. */
export const listChangedSettings = (environment: string) =>
  invoke<SettingsGroup[]>("list_changed_settings", { environment });

export const stopEnvironmentProject = (environment: string, project: string) =>
  invoke<void>("stop_environment_project", { environment, project });

export const stopEnvironment = (environment: string) =>
  invoke<void>("stop_environment", { environment });

export const setEnvironmentSecretMode = (environment: string, mode: SecretMode) =>
  invoke<EnvironmentStatus>("set_environment_secret_mode", { environment, mode });

export const resetEnvironmentSecrets = (environment: string) =>
  invoke<EnvironmentStatus>("reset_environment_secrets", { environment });

export const listEndedWhileAway = (environment: string, project: string) =>
  invoke<EndedRun[]>("list_ended_while_away", { environment, project });

export const createPairingCode = (environment: string) =>
  invoke<{ code: string; validMs: number }>("create_pairing_code", { environment });

export const pairConnectedLaptop = (environment: string) =>
  invoke<EnvironmentStatus>("pair_connected_laptop", { environment });

export const listPairedLaptops = (environment: string) =>
  invoke<PairedLaptop[]>("list_paired_laptops", { environment });

export const removePairedLaptop = (environment: string, laptop: string) =>
  invoke<PairedLaptop[]>("remove_paired_laptop", { environment, laptop });

export const setDirectConnections = (environment: string, direct: DirectSetup) =>
  invoke<EnvironmentStatus>("set_direct_connections", { environment, direct });
