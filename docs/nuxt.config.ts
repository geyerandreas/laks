export default defineNuxtConfig({
  modules: ["@nuxt/eslint"],

  extends: ["docus"],

  app: {
    baseURL: process.env.NUXT_APP_BASE_URL ?? "/",
  },

  robots: {
    robotsTxt: process.env.NUXT_APP_BASE_URL === undefined,
  },

  agentDiscovery: {
    siteUrl:
      process.env.NUXT_AGENT_DISCOVERY_SITE_URL ?? "http://localhost:3000",
  },

  site: {
    url: process.env.NUXT_SITE_URL ?? "http://localhost:3000/",
    name: "laks: The self-hosted Python registry",
  },

  colorMode: {
    preference: "dark",
    fallback: "dark",
  },
});
