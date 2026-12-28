import { defineConfig } from "astro/config";
import starlight from "@astrojs/starlight";
import starlightLinksValidator from "starlight-links-validator";
import { SECTIONS } from "./src/data/nav.mjs";

export default defineConfig({
  site: "https://br5-tech.github.io",
  // DOC-FR-BZKE: GitHub Pages serves the site below the name of the repository.
  base: "/synthesis",
  trailingSlash: "always",
  integrations: [
    starlight({
      title: "Synthesis docs",
      description: "How to install, set up, and use Synthesis.",
      logo: { src: "./src/assets/mark.png", alt: "" },
      favicon: "/favicon.png",
      social: [{ icon: "github", label: "GitHub", href: "https://github.com/BR5-TECH/synthesis" }],
      sidebar: SECTIONS.map(([label, items]) => ({ label, items, collapsed: label !== "Start" })),
      customCss: [
        "@fontsource-variable/inter",
        "@fontsource-variable/jetbrains-mono",
        "./src/styles/tokens.css",
        "./src/styles/site.css",
      ],
      components: { PageTitle: "./src/components/PageTitle.astro" },
      routeMiddleware: "./src/routeData.ts",
      expressiveCode: { styleOverrides: { borderRadius: "7px" } },
      // DOC-FR-AFOT.
      plugins: [starlightLinksValidator()],
    }),
  ],
});
