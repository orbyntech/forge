// @ts-check
import { defineConfig } from "astro/config";
import starlight from "@astrojs/starlight";
import starlightLinksValidator from "starlight-links-validator";
import sitemap from "@astrojs/sitemap";
import { satteri } from "@astrojs/markdown-satteri";
import { diagrams } from "./src/plugins/diagrams.mjs";

export default defineConfig({
  // Served under forge.orbyntech.com/docs/ next to the website (website/).
  // Links in content are written with the /docs/ prefix.
  site: "https://forge.orbyntech.com",
  base: "/docs",
  // ```diagram blocks become HTML diagrams (src/plugins/diagrams.mjs).
  markdown: { processor: satteri({ mdastPlugins: [diagrams] }) },
  integrations: [
    sitemap(),
    starlight({
      title: "Orbyn Forge",
      logo: { src: "./src/assets/forge-mark.svg" },
      favicon: "/favicon.svg",
      customCss: [
        // Self-hosted fonts (same type system as orbyntech.com).
        "@fontsource/inter/400.css",
        "@fontsource/inter/500.css",
        "@fontsource/inter/600.css",
        "@fontsource/plus-jakarta-sans/700.css",
        "@fontsource/plus-jakarta-sans/800.css",
        "@fontsource/jetbrains-mono/400.css",
        "@fontsource/jetbrains-mono/600.css",
        "./src/styles/forge.css",
        "./src/styles/diagrams.css",
      ],
      components: { SiteTitle: "./src/components/SiteTitle.astro", SocialIcons: "./src/components/SiteNav.astro" },
      social: [
        { icon: "github", label: "Releases on GitHub", href: "https://github.com/orbyntech/forge" },
      ],
      description: "One secure workspace to access, deploy and operate applications across Windows and Linux.",
      lastUpdated: false,
      // Code blocks are navy "screens" in both light and dark mode, so always use a dark syntax theme.
      expressiveCode: { themes: ["github-dark-default"], useStarlightUiThemeColors: false },
      // Fails the build on a link to a page or heading that does not exist.
      plugins: [starlightLinksValidator()],
      sidebar: [
        { label: "Getting started", items: [{ autogenerate: { directory: "getting-started" } }] },
        { label: "Concepts", items: [{ autogenerate: { directory: "concepts" } }] },
        { label: "Guides", items: [{ autogenerate: { directory: "guides" } }] },
        { label: "Reference", items: [{ autogenerate: { directory: "reference" } }] },
        { label: "Security", items: [{ autogenerate: { directory: "security" } }] },
        { label: "Development", items: [{ autogenerate: { directory: "development" } }] },
      ],
    }),
  ],
});
