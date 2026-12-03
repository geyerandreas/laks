import { $fetch } from 'ofetch';

// for local development VITE_API_BASE has to be set to the backend URL, e.g. http://localhost:8080
export const apiBase = (import.meta.env.VITE_API_BASE || '').replace(
  /\/+$/,
  '',
);

export const api = $fetch.create({
  baseURL: apiBase,
  credentials: 'include',
});
