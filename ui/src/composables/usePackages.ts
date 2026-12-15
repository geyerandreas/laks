import { api } from '@/api';
import type { ProjectDetailsLaksJson } from '@/types/api';

export const packageDetails = (name: string) => {
  const url = `/api/v1/registry/simple/${encodeURIComponent(name)}/`;

  return api<ProjectDetailsLaksJson>(url, {
    headers: { accept: 'application/vnd.laks.v1+json' },
  });
};
