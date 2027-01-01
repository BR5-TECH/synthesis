/**
 * Typed wrappers over every backend `#[tauri::command]`.
 *
 * This is the single place command-name strings live on the frontend: every
 * component calls a function here rather than `invoke("...")` directly, so a
 * rename or a wrong argument shape is a compile error at one site instead of a
 * silent runtime failure scattered across the UI. Each wrapper mirrors a command
 * registered in `src-tauri/src/lib.rs`'s `generate_handler!`.
 *
 * Event subscriptions (the backend-emitted channels) live in `../events`.
 *
 * The wrappers stand in one file per backend area rather than in one file, and
 * this re-exports all of them, so a caller writes `from "../api"` whichever
 * area it reaches and no call site names an area at all. A wrapper belongs to
 * the area whose Rust module registers its command.
 */
export * from "./content";
export * from "./conversation";
export * from "./devcontainer";
export * from "./docker";
export * from "./isolation";
export * from "./documents";
export * from "./documentExport";
export * from "./agentSurfaces";
export * from "./documentImages";
export * from "./embeddings";
export * from "./ticketSearch";
export * from "./flowPlan";
export * from "./delegation";
export * from "./delivery";
export * from "./factory";
export * from "./reconcile";
export * from "./remoteConnectivity";
export * from "./tasks";
export * from "./editRedirect";
export * from "./newTaskProposals";
export * from "./assistedWork";
export * from "./git";
export * from "./httpRequest";
export * from "./githubPolling";
export * from "./integrations";
export * from "./protocolBackends";
export * from "./library";
export * from "./mapPlan";
export * from "./externalAgents";
export * from "./intake";
export * from "./mcp";
export * from "./remoteAgents";
export * from "./memory";
export * from "./modelDowngrades";
export * from "./openspec";
export * from "./changeRuns";
export * from "./changeProposals";
export * from "./changeHistory";
export * from "./panels";
export * from "./project";
export * from "./projectWindows";
export * from "./streams";
export * from "./voice";
export * from "./terminals";
export * from "./diagnostics";
export * from "./synthesisStore";
export * from "./conflicts";
export * from "./drift";
export * from "./compute";
export * from "./environments";
export * from "./moves";
export * from "./cloudHosts";
export * from "./entityHistory";
