/**
 * OAV-FR-XFLC: the API view follows the theme of the application.
 *
 * Swagger UI carries a dark theme of its own, under the class `dark-mode` on
 * `<html>`. The application states its theme as `data-theme` on `<html>`. This
 * rewrites the dark rules of the Swagger UI stylesheet to that attribute, so
 * the API view changes with the theme and no class of the application is
 * touched. The rule that paints `<html>` itself is removed: the Swagger UI
 * styles apply inside the API view alone.
 */
export function scopeSwaggerCss(css: string): string {
  return css
    .replace(/html\.dark-mode\{[^}]*\}/g, "")
    .split("html.dark-mode ")
    .join('[data-theme="dark"] ')
    .split(":where(.dark-mode,.dark-mode *)")
    .join(':where([data-theme="dark"] *)');
}

let injected = false;

/** Add the scoped Swagger UI stylesheet to the document, once. */
export function injectSwaggerCss(css: string): void {
  if (injected || typeof document === "undefined") return;
  injected = true;
  const style = document.createElement("style");
  style.dataset.openapiSwagger = "";
  style.textContent = scopeSwaggerCss(css);
  document.head.appendChild(style);
}
