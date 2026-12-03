# UI development

The frontend is a Vue 3 single-page application built with Vite, TypeScript, and Bun.

```sh
cd ui
bun install
bun run dev
```

The development server uses port 3000 and proxies `/api` to the backend at `http://localhost:8080`.

```sh
bun run lint
bun run format:check
bun run typecheck
bun run test:unit
bun run build
```
