# UI development

The frontend is a Vue 3 single-page application built with Vite, TypeScript, and Bun.

```sh
cd ui
bun install
bun run dev
```

The development server uses port 3000 and proxies `/api` to the backend at `http://localhost:8080`.

To regenerate the checked-in API types, start the backend on port 8080 and run:

```sh
bun run generate:api-types
```

The generated types are written to `src/types/api.ts`. Do not edit that file
directly; regenerate it after changing the backend's OpenAPI schema.
For example, import a schema with `import type { UserPublic } from '@/types/api'`.

```sh
bun run lint
bun run format:check
bun run typecheck
bun run test:unit
bun run build
```
