import { mount } from '@vue/test-utils';
import { ref } from 'vue';
import { beforeEach, describe, expect, it, vi } from 'vitest';

const usePackageList = vi.hoisted(() => vi.fn());
vi.mock('@/composables/usePackages', () => ({ usePackageList }));

import OverviewPage from '../OverviewPage.vue';

describe('dashboard totals', () => {
  beforeEach(() => {
    usePackageList.mockReturnValue({
      data: ref({
        projects: [
          {
            name: 'first-package',
            latest_version: '1.0',
            uploaded_at: '2025-01-01T00:00:00Z',
            total_downloads: 125,
          },
          {
            name: 'second-package',
            latest_version: '2.0',
            uploaded_at: '2025-01-02T00:00:00Z',
            total_downloads: 875,
          },
        ],
      }),
      isFetching: ref(false),
      error: ref(null),
    });
  });

  it('uses the package API data for package and download totals', () => {
    const wrapper = mount(OverviewPage);
    const text = wrapper.text();

    expect(usePackageList).toHaveBeenCalledOnce();
    expect(text).toContain('2');
    expect(text).toContain('1,000');
  });
});
