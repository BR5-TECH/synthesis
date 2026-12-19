/*
 * OpenAPI view stand-in (OAV-openapi-view.md, OHR-openapi-http-request.md),
 * for UI auditing only.
 *
 * `api/petstore.yaml` is an OpenAPI 3.0 document, so an Editor tab on it opens
 * on the API view. `send_http_request` answers each request with a canned 200
 * JSON response that echoes the method and the URL. The last request is on
 * `window.__lastHttpRequest`, so a script can read what the view sent.
 * `?httpError` makes each request fail with a `network` error (OAV-FR-GFIU).
 */

import { NOT_HANDLED } from "./mock-github-polling";

export const OPENAPI_PATH = "api/petstore.yaml";

export const OPENAPI_NODE = {
  id: "api",
  name: "api",
  path: "api",
  nodeKind: "folder",
  hasArtifacts: false,
  children: [{ id: OPENAPI_PATH, name: "petstore.yaml", path: OPENAPI_PATH, nodeKind: "file" }],
};

export const PETSTORE_OPENAPI_BODY = `openapi: 3.0.3
info:
  title: Petstore
  version: "1.0.0"
  description: A small pet store, so the API view has operations to show.
servers:
  - url: https://petstore.example/v1
tags:
  - name: pets
    description: Everything about the pets.
paths:
  /pets:
    get:
      tags: [pets]
      summary: List all pets
      operationId: listPets
      parameters:
        - name: limit
          in: query
          description: How many items to return at one time (max 100).
          required: false
          schema:
            type: integer
            format: int32
      responses:
        "200":
          description: A page of pets.
          content:
            application/json:
              schema:
                $ref: "#/components/schemas/Pets"
        default:
          description: Unexpected error.
          content:
            application/json:
              schema:
                $ref: "#/components/schemas/Error"
    post:
      tags: [pets]
      summary: Create a pet
      operationId: createPet
      requestBody:
        required: true
        content:
          application/json:
            schema:
              $ref: "#/components/schemas/Pet"
      responses:
        "201":
          description: The pet is created.
  /pets/{petId}:
    get:
      tags: [pets]
      summary: Info for a specific pet
      operationId: showPetById
      parameters:
        - name: petId
          in: path
          required: true
          description: The id of the pet to retrieve.
          schema:
            type: string
      responses:
        "200":
          description: The pet.
          content:
            application/json:
              schema:
                $ref: "#/components/schemas/Pet"
    delete:
      tags: [pets]
      summary: Remove a pet
      operationId: deletePet
      parameters:
        - name: petId
          in: path
          required: true
          schema:
            type: string
      responses:
        "204":
          description: The pet is removed.
  /owners:
    get:
      tags: [owners]
      summary: List owners (external ref)
      responses:
        "200":
          description: The owners.
          content:
            application/json:
              schema:
                $ref: "https://schemas.example/owner.json"
components:
  schemas:
    Pet:
      type: object
      required: [id, name]
      properties:
        id:
          type: integer
          format: int64
        name:
          type: string
        tag:
          type: string
    Pets:
      type: array
      maxItems: 100
      items:
        $ref: "#/components/schemas/Pet"
    Error:
      type: object
      required: [code, message]
      properties:
        code:
          type: integer
          format: int32
        message:
          type: string
`;

const toBase64 = (text: string) => btoa(unescape(encodeURIComponent(text)));

/** Handle one OpenAPI command, or answer NOT_HANDLED. */
export function openApiInvoke(cmd: string, a: any): unknown {
  if (cmd !== "send_http_request") return NOT_HANDLED;
  const request = a.request ?? {};
  (globalThis as Record<string, unknown>).__lastHttpRequest = request;
  if (new URLSearchParams(location.search).has("httpError")) {
    return Promise.reject({ kind: "network", message: "connection refused (harness)" });
  }
  const body = JSON.stringify(
    [{ id: 1, name: "Rex", tag: "dog", echo: `${request.method} ${request.url}` }],
    null,
    2,
  );
  return {
    status: 200,
    statusText: "OK",
    url: request.url,
    headers: [
      ["content-type", "application/json"],
      ["x-harness", "mock"],
    ],
    bodyBase64: toBase64(body),
    truncated: false,
  };
}
