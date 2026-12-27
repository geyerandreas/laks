import { DOMWrapper, flushPromises, mount } from '@vue/test-utils';
import { nextTick, ref } from 'vue';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

const { api, usePackageList } = vi.hoisted(() => ({
  api: vi.fn(),
  usePackageList: vi.fn(),
}));
vi.mock('@/api', () => ({ api }));
vi.mock('@/composables/usePackages', () => ({ usePackageList }));

import TokensPage from '../settings/TokensPage.vue';

describe('token package selection', () => {
  beforeEach(() => {
    api.mockReset();
    api.mockResolvedValue([]);
    usePackageList.mockReturnValue({
      data: ref({
        projects: [{ name: 'alpha-package' }, { name: 'beta-package' }],
      }),
      isFetching: ref(false),
      error: ref(null),
    });
    Object.defineProperty(Element.prototype, 'scrollIntoView', {
      configurable: true,
      value: vi.fn(),
    });
  });

  afterEach(() => {
    document.body.innerHTML = '';
  });

  async function openForm() {
    const wrapper = mount(TokensPage, { attachTo: document.body });
    await flushPromises();
    await wrapper.get('button').trigger('click');
    await nextTick();
    return wrapper;
  }

  it('searches and submits only existing packages', async () => {
    const wrapper = await openForm();
    const name = document.querySelector<HTMLInputElement>(
      'input[placeholder="GitHub Actions"]',
    )!;
    name.value = 'CI';
    name.dispatchEvent(new Event('input', { bubbles: true }));

    const select = Array.from(document.querySelectorAll('button')).find(
      (button) => button.textContent?.includes('Select packages'),
    )!;
    select.click();
    await flushPromises();

    const search = document.querySelector<HTMLInputElement>(
      'input[placeholder="Search packages"]',
    )!;
    await new DOMWrapper(search).setValue('beta');
    await flushPromises();
    expect(document.body.textContent).toContain('beta-package');
    expect(document.body.textContent).not.toContain('alpha-package');
    const beta = Array.from(document.querySelectorAll('[role="option"]')).find(
      (option) => option.textContent?.includes('beta-package'),
    )!;
    beta.dispatchEvent(new MouseEvent('click', { bubbles: true }));
    await nextTick();

    await new DOMWrapper(search).setValue('future-package');
    await flushPromises();
    expect(document.querySelectorAll('[role="option"]')).toHaveLength(0);

    await new DOMWrapper(search).setValue('alpha');
    await flushPromises();
    const alpha = Array.from(document.querySelectorAll('[role="option"]')).find(
      (option) => option.textContent?.includes('alpha-package'),
    )!;
    alpha.dispatchEvent(new MouseEvent('click', { bubbles: true }));
    await nextTick();

    document
      .querySelector('form')!
      .dispatchEvent(new Event('submit', { bubbles: true, cancelable: true }));
    await flushPromises();
    expect(api).toHaveBeenCalledWith(
      '/api/v1/tokens',
      expect.objectContaining({
        method: 'POST',
        body: expect.objectContaining({
          allowedPackages: ['beta-package', 'alpha-package'],
        }),
      }),
    );
    wrapper.unmount();
  });

  it('sends null for unrestricted access and reports package loading errors', async () => {
    usePackageList.mockReturnValue({
      data: ref(null),
      isFetching: ref(false),
      error: ref(new Error('Network error')),
    });
    const wrapper = await openForm();
    expect(document.body.textContent).toContain('Unable to load packages');
    const name = document.querySelector<HTMLInputElement>(
      'input[placeholder="GitHub Actions"]',
    )!;
    name.value = 'CI';
    name.dispatchEvent(new Event('input', { bubbles: true }));
    document
      .querySelector('form')!
      .dispatchEvent(new Event('submit', { bubbles: true, cancelable: true }));
    await flushPromises();
    expect(api).toHaveBeenCalledWith(
      '/api/v1/tokens',
      expect.objectContaining({
        body: expect.objectContaining({ allowedPackages: null }),
      }),
    );
    wrapper.unmount();
  });
});
