import { expect, it } from "vitest";

import cases from "./plainHttp.cases.json";
import { isPlainRemote } from "./plainHttp";

// `is_plain_remote` of the backend reads the same cases.
it.each(cases)("RMA-FR-JKFE: whether $url is not encrypted", ({ url, plain }) => {
  expect(isPlainRemote(url)).toBe(plain);
});
