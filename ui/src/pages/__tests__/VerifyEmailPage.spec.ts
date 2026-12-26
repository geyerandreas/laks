import { flushPromises, mount } from '@vue/test-utils';
import { beforeEach, describe, expect, it, vi } from 'vitest';

const api = vi.hoisted(() => vi.fn());
const route = vi.hoisted(() => ({ query: { token: 'a'.repeat(64) } }));
vi.mock('@/api', () => ({ api, apiBase: '' }));
vi.mock('vue-router', () => ({
  useRoute: () => route,
  RouterLink: { template: '<a><slot /></a>' },
}));

import VerifyEmailPage from '../VerifyEmailPage.vue';

function mountPage() {
  return mount(VerifyEmailPage, {
    global: {
      stubs: {
        UPageCard: { template: '<div><slot /></div>' },
        UButton: {
          props: ['label', 'disabled'],
          template: '<button :disabled="disabled">{{ label }}</button>',
        },
        ULink: { template: '<a><slot /></a>' },
      },
    },
  });
}

describe('email verification page', () => {
  beforeEach(() => {
    api.mockReset();
    route.query.token = 'a'.repeat(64);
  });

  it('only submits after confirmation and shows success', async () => {
    api.mockResolvedValue({});
    const wrapper = mountPage();
    expect(api).not.toHaveBeenCalled();
    await wrapper.get('button').trigger('click');
    await flushPromises();
    expect(api).toHaveBeenCalledWith('/api/v1/identity/verify-email', {
      method: 'POST',
      body: { token: 'a'.repeat(64) },
    });
    expect(wrapper.text()).toContain('successfully verified');
  });

  it('shows an error when verification fails', async () => {
    api.mockRejectedValue({ response: { status: 400 } });
    const wrapper = mountPage();
    await wrapper.get('button').trigger('click');
    await flushPromises();
    expect(wrapper.get('[role="alert"]').text()).toContain(
      'invalid or has expired',
    );
  });

  it('rejects malformed links without making a request', async () => {
    route.query.token = 'invalid';
    const wrapper = mountPage();
    await wrapper.get('button').trigger('click');
    expect(api).not.toHaveBeenCalled();
    expect(wrapper.get('[role="alert"]').text()).toContain(
      'invalid or has expired',
    );
  });
});
