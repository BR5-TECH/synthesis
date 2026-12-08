// The link rules of a document of the collection (`DTV-document-text-viewer.md`
// DTV-FR-CRWD, DTV-FR-OSQM, DTV-FR-FOEG) and the path form the collection
// keys a document by (`DCL-documents-collection.md` DCL-FR-QKJO).
import { describe, expect, it } from "vitest";

import { classifyDocumentLink, normaliseAbsolutePath } from "./markdownLinks";

const DOC = "/refs/specs/notes.md";

describe("normaliseAbsolutePath (DCL-FR-QKJO)", () => {
  it.each([
    ["/a/b/c.md", "/a/b/c.md"],
    ["/a/./b//c.md", "/a/b/c.md"],
    ["/a/b/../c.md", "/a/c.md"],
    ["/../../c.md", "/c.md"],
    ["/a/b/", "/a/b"],
    ["\\a\\b\\c.md", "/a/b/c.md"],
    ["C:\\x\\..\\y\\z.md", "C:/y/z.md"],
    ["c:/../z.md", "c:/z.md"],
    ["/", "/"],
  ])("DCL-FR-QKJO: %s is %s", (input, expected) => {
    expect(normaliseAbsolutePath(input)).toBe(expected);
  });
});

describe("classifyDocumentLink (DTV-FR-CRWD, DTV-FR-OSQM, DTV-FR-FOEG)", () => {
  it("DTV-FR-CRWD: http, https, and mailto are external", () => {
    for (const url of ["http://a.b/c", "https://a.b/c?x=1#y", "mailto:a@b.c"]) {
      expect(classifyDocumentLink(url, DOC)).toEqual({ kind: "external", url });
    }
  });

  it("DTV-FR-OSQM: a fragment alone is a fragment, decoded", () => {
    expect(classifyDocumentLink("#set-up", DOC)).toEqual({ kind: "fragment", fragment: "set-up" });
    expect(classifyDocumentLink("#a%20b", DOC)).toEqual({ kind: "fragment", fragment: "a b" });
  });

  it("DTV-FR-CRWD: an empty destination, and a lone #, name nothing", () => {
    expect(classifyDocumentLink("", DOC)).toEqual({ kind: "none" });
    expect(classifyDocumentLink("   ", DOC)).toEqual({ kind: "none" });
    expect(classifyDocumentLink("#", DOC)).toEqual({ kind: "none" });
  });

  it("DTV-FR-FOEG: a relative path starts from the folder of the document", () => {
    expect(classifyDocumentLink("other.md", DOC)).toEqual({
      kind: "file",
      path: "/refs/specs/other.md",
      fragment: null,
    });
    expect(classifyDocumentLink("./sub/x.md#Top", DOC)).toEqual({
      kind: "file",
      path: "/refs/specs/sub/x.md",
      fragment: "Top",
    });
    expect(classifyDocumentLink("../up.md", DOC)).toEqual({
      kind: "file",
      path: "/refs/up.md",
      fragment: null,
    });
  });

  it("DTV-FR-FOEG: a path never goes above the root, and a query is dropped", () => {
    expect(classifyDocumentLink("../../../../x.md?v=2", DOC)).toEqual({
      kind: "file",
      path: "/x.md",
      fragment: null,
    });
  });

  it("DTV-FR-FOEG: an absolute path stays as it is, normalised", () => {
    expect(classifyDocumentLink("/other/./y.md", DOC)).toEqual({
      kind: "file",
      path: "/other/y.md",
      fragment: null,
    });
    expect(classifyDocumentLink("C:\\docs\\z.md", "C:/refs/a.md")).toEqual({
      kind: "file",
      path: "C:/docs/z.md",
      fragment: null,
    });
  });

  it("DTV-FR-FOEG: a relative path in a document on a drive keeps the drive", () => {
    expect(classifyDocumentLink("b.md", "C:\\refs\\a.md")).toEqual({
      kind: "file",
      path: "C:/refs/b.md",
      fragment: null,
    });
  });

  it("DTV-FR-FOEG: a path with spaces is decoded", () => {
    expect(classifyDocumentLink("my%20file.md", DOC)).toEqual({
      kind: "file",
      path: "/refs/specs/my file.md",
      fragment: null,
    });
  });

  it("DTV-FR-FOEG: every other scheme is refused", () => {
    for (const href of ["javascript:alert(1)", "ftp://x.y/z", "file:///etc/passwd", "data:text/html,x"]) {
      expect(classifyDocumentLink(href, DOC)).toEqual({ kind: "refused", reason: "scheme" });
    }
  });
});
