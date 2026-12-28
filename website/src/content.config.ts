import { defineCollection } from "astro:content";
import { z } from "astro/zod";
import { docsLoader } from "@astrojs/starlight/loaders";
import { docsSchema } from "@astrojs/starlight/schema";

export const collections = {
  docs: defineCollection({
    loader: docsLoader(),
    schema: docsSchema({
      extend: z.object({
        // DOC-FR-NVEB: the page shows the description below its title.
        description: z.string(),
        // The specifications that the page explains. The site does not show them.
        specs: z.array(z.string().regex(/^[A-Z]{3}$/)),
      }),
    }),
  }),
};
