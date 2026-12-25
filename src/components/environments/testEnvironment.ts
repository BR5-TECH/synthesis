/** Fixed answers of the backend for the tests of this folder. */
import type { Environment, EnvironmentHost } from "../../types";

export const HOST: EnvironmentHost = {
  environment: "b01d",
  name: "build-box",
  user: "me",
  os: "linux",
  arch: "x86_64",
  build: "4f2a9c77aa",
  buildTime: 1,
  locked: false,
  hasSettings: true,
};

export function environment(over: Partial<Environment> = {}): Environment {
  return {
    id: "b01d",
    name: "Build box",
    os: "linux",
    way: "automatic",
    sshHost: "h1",
    state: "connected",
    step: null,
    transport: "ssh",
    address: "build.example.com",
    approval: null,
    failure: null,
    nextTryMs: null,
    host: HOST,
    delayMs: 12,
    slow: false,
    keyNotKept: false,
    ...over,
  };
}

export const OFFLINE: Partial<Environment> = {
  state: "disconnected",
  transport: null,
  address: null,
  host: null,
};
