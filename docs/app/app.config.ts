export default defineAppConfig({
  header: {
    logo: {
      favicon: `${process.env.NUXT_APP_BASE_URL ?? "/"}favicon.svg`,
    },
  },
  ui: {
    colors: {
      primary: "salmon",
      neutral: "zinc",
    },
  },
  github: {
    url: "https://github.com/geyerandreas/laks",
    branch: "main",
    rootDir: "docs",
  },
});
