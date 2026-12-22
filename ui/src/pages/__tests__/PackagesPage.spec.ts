import { mount } from '@vue/test-utils';
import { nextTick, ref } from 'vue';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

const usePackageList = vi.hoisted(() => vi.fn());
vi.mock('@/composables/usePackages', () => ({ usePackageList }));

import PackagesPage from '../PackagesPage.vue';

const packageList = [
  {
    name: 'alpha-utils',
    latest_version: '1.2.0',
    uploaded_at: '2025-03-10T12:00:00Z',
    total_downloads: 12,
  },
  {
    name: 'beta-tools',
    latest_version: '2.0.0',
    uploaded_at: '2025-03-15T12:00:00Z',
    total_downloads: 47,
  },
  {
    name: 'gamma-client',
    latest_version: '0.9.0',
    uploaded_at: '2025-03-20T12:00:00Z',
    total_downloads: 5,
  },
  {
    name: 'delta-archive',
    latest_version: '3.0.0',
    uploaded_at: null,
    total_downloads: 0,
  },
];

function mountPage() {
  return mount(PackagesPage);
}

function visiblePackageNames(wrapper: ReturnType<typeof mountPage>) {
  return wrapper
    .findAll('tbody tr')
    .map(
      (row) => packageList.find((pkg) => row.text().includes(pkg.name))?.name,
    )
    .filter((name): name is string => Boolean(name));
}

describe('package list filtering', () => {
  beforeEach(() => {
    vi.useFakeTimers();
    vi.setSystemTime(new Date('2025-03-20T12:00:00Z'));
    Object.defineProperty(Element.prototype, 'scrollIntoView', {
      configurable: true,
      value: vi.fn(),
    });
    usePackageList.mockReturnValue({
      data: ref({ projects: packageList }),
      isFetching: ref(false),
      error: ref(null),
    });
  });

  afterEach(() => {
    vi.useRealTimers();
  });

  it('filters package rows by a case-insensitive name search', async () => {
    const wrapper = mountPage();
    const search = wrapper.find('input[aria-label="Search packages"]');

    expect(search.exists()).toBe(true);
    await search.setValue('BETA');

    expect(visiblePackageNames(wrapper)).toEqual(['beta-tools']);
  });

  it('tolerates small typos in package-name searches', async () => {
    const wrapper = mountPage();
    const search = wrapper.find('input[aria-label="Search packages"]');

    await search.setValue('btea');

    expect(visiblePackageNames(wrapper)).toEqual(['beta-tools']);
  });

  it('filters packages by the selected upload-date range', async () => {
    const wrapper = mountPage();
    const dateFilter = wrapper.find(
      'button[aria-label="Filter by upload date"]',
    );

    expect(dateFilter.exists()).toBe(true);
    await dateFilter.trigger('click');
    await nextTick();
    await vi.runOnlyPendingTimersAsync();
    const option = Array.from(
      document.body.querySelectorAll('[role="option"]'),
    ).find((element) => element.textContent?.includes('Last 7 days'));
    expect(option).toBeDefined();
    option!.dispatchEvent(new MouseEvent('click', { bubbles: true }));
    await nextTick();

    expect(visiblePackageNames(wrapper)).toEqual([
      'beta-tools',
      'gamma-client',
    ]);
  });

  it('can isolate packages without a known upload date', async () => {
    const wrapper = mountPage();
    const dateFilter = wrapper.find(
      'button[aria-label="Filter by upload date"]',
    );

    expect(dateFilter.exists()).toBe(true);
    await dateFilter.trigger('click');
    await nextTick();
    await vi.runOnlyPendingTimersAsync();
    const option = Array.from(
      document.body.querySelectorAll('[role="option"]'),
    ).find((element) => element.textContent?.includes('Unknown date'));
    expect(option).toBeDefined();
    option!.dispatchEvent(new MouseEvent('click', { bubbles: true }));
    await nextTick();

    expect(visiblePackageNames(wrapper)).toEqual(['delta-archive']);
  });

  it('reports a response without a projects list as invalid', () => {
    usePackageList.mockReturnValue({
      data: ref({}),
      isFetching: ref(false),
      error: ref(null),
    });

    const wrapper = mountPage();

    expect(wrapper.text()).toContain('Invalid Package Response');
  });
});
