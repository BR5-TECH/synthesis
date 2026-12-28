import { defineRouteMiddleware } from "@astrojs/starlight/route-data";
import { settingsPage } from "./data/settings";

/** The settings page makes its headings from data, so its outline is made here. */
export const onRequest = defineRouteMiddleware((context) => {
  const route = context.locals.starlightRoute;
  if (route.id !== "reference/settings" || !route.toc) return;
  route.toc.items.push(
    ...settingsPage().map((topic) => ({ depth: 2, slug: topic.id, text: topic.label, children: [] })),
  );
});
