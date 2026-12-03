import { createFetch } from '@vueuse/core';
import { apiBase } from '@/api';

export const useApi = createFetch({
  baseUrl: apiBase,
  fetchOptions: {
    credentials: 'include',
  },
});
