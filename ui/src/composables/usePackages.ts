import { useAsyncState } from '@vueuse/core';
import { api } from '@/api';
import type { LaksProjectListJson, ProjectDetailsLaksJson } from '@/types/api';

export const usePackageList = () => {
  const { state, isLoading, error } = useAsyncState(
    () =>
      api<LaksProjectListJson>('/api/v1/registry/simple/', {
        headers: { accept: 'application/vnd.laks.v1+json' },
      }),
    null,
  );

  return { data: state, isFetching: isLoading, error };
};

export const packageDetails = (name: string) => {
  const url = `/api/v1/registry/simple/${encodeURIComponent(name)}/`;

  return api<ProjectDetailsLaksJson>(url, {
    headers: { accept: 'application/vnd.laks.v1+json' },
  });
};
