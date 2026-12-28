/**
 * The delivery operations: the delivery source and its settings
 * (`DSR-delivery-source.md`), the plan held on GitHub
 * (`GDP-github-delivery-plan.md`), and the per-machine layout and view
 * (`DMS-delivery-machine-state.md`).
 *
 * One part of the typed wrappers over the backend's `#[tauri::command]` set;
 * `./index.ts` carries the whole rule these files are written under.
 */
import { invoke } from "./invoke";
import type {
  DeliveryLayout,
  DeliveryView,
  DeliveryMilestones,
  DeliverySettings,
  DeliverySource,
  DeliveryExportResult,
  GithubDeliveryEdit,
  GithubDeliveryPlan,
  GithubEditAnswer,
  GithubPlanIssueRead,
  PublishResult,
} from "../types/delivery";

/** DSR contract surface: `"get delivery settings"`. */
export const getDeliverySettings = () => invoke<DeliverySettings>("get_delivery_settings");

/** DSR-FR-NFFP, DSR-FR-CPYM: `"set delivery settings (settings)"`. */
export const setDeliverySettings = (settings: DeliverySettings) =>
  invoke<DeliverySettings>("set_delivery_settings", { settings });

/** DSR-FR-AECK: `"get delivery source"`. */
export const getDeliverySource = () => invoke<DeliverySource>("get_delivery_source");

/** DSR-FR-AKUD: `"take delivery plan notice"`. It answers a notice one time. */
export const takeDeliveryPlanNotice = () =>
  invoke<{ from: string; differs: boolean } | null>("take_delivery_plan_notice");

/** DSR-FR-RCLA: `"publish delivery to github"`. */
export const publishDeliveryToGithub = () =>
  invoke<PublishResult>("publish_delivery_to_github");

/** DSR-FR-OIAS: `"export delivery to file"`. */
export const exportDeliveryToFile = () => invoke<DeliveryExportResult>("export_delivery_to_file");

/** DSR-FR-OJLB: `"load delivery milestones (refresh)"`. */
export const loadDeliveryMilestones = (refresh: boolean) =>
  invoke<DeliveryMilestones>("load_delivery_milestones", { refresh });

/** GDP-FR-QSHX: `"load github delivery plan (refresh)"`. */
export const loadGithubDeliveryPlan = (refresh: boolean) =>
  invoke<GithubDeliveryPlan>("load_github_delivery_plan", { refresh });

/** GDP-FR-VNNU, GDP-FR-GBDF: `"apply github delivery edit (edit, seen)"`. */
export const applyGithubDeliveryEdit = (edit: GithubDeliveryEdit, seen?: { value: string | null }) =>
  invoke<GithubEditAnswer>("apply_github_delivery_edit", seen === undefined ? { edit } : { edit, seen });

/** GDP-FR-WQEN / GDP-FR-KRMB: `"read github plan issue (number)"`. */
export const readGithubPlanIssue = (number: number) =>
  invoke<GithubPlanIssueRead>("read_github_plan_issue", { number });

/** GDP-FR-PIAQ: `"open tracker link (url)"`. */
export const openTrackerLink = (url: string) => invoke<void>("open_tracker_link", { url });

/** DMS-FR-DPXR: `"load delivery layout (scope)"`. */
export const loadDeliveryLayout = (scope: string) =>
  invoke<DeliveryLayout>("load_delivery_layout", { scope });

/** DMS-FR-XAZV: `"save delivery layout (scope, layout)"`. */
export const saveDeliveryLayout = (scope: string, layout: DeliveryLayout) =>
  invoke<void>("save_delivery_layout", { scope, layout });

/** DMS-FR-JBKN: `"load delivery view (scope)"`. */
export const loadDeliveryView = (scope: string) => invoke<DeliveryView>("load_delivery_view", { scope });

/** DMS-FR-TICX: `"save delivery view (scope, view)"`. */
export const saveDeliveryView = (scope: string, view: DeliveryView) =>
  invoke<void>("save_delivery_view", { scope, view });
