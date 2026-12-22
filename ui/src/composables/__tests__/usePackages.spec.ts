import { flushPromises } from '@vue/test-utils';
import { describe, expect, it, vi } from 'vitest';

const api = vi.hoisted(() => vi.fn());
vi.mock('@/api', () => ({ api }));

import { usePackageList } from '../usePackages';

describe('usePackageList', () => {
  it('requests the registry package list endpoint', async () => {
    api.mockResolvedValue({ meta: { _version: '1.0' }, projects: [] });

    usePackageList();
    await flushPromises();

    expect(api).toHaveBeenCalledWith('/api/v1/registry/', {
      headers: { accept: 'application/vnd.laks.v1+json' },
    });
  });
});
