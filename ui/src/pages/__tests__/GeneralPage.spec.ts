import { flushPromises, mount } from '@vue/test-utils';
import { ref } from 'vue';
import { beforeEach, describe, expect, it, vi } from 'vitest';

const api = vi.hoisted(() => vi.fn());
const useUserProfile = vi.hoisted(() => vi.fn());
const useUpdateUserProfile = vi.hoisted(() => vi.fn());
vi.mock('@/api', () => ({ api, apiBase: '' }));
vi.mock('@/composables/useUserProfile', () => ({
  useUserProfile,
  useUpdateUserProfile,
}));
vi.mock('vue-router', () => ({
  useRouter: () => ({ push: vi.fn() }),
  RouterLink: { template: '<a><slot /></a>' },
}));

import GeneralPage from '../settings/GeneralPage.vue';

describe('profile email verification', () => {
  const savedProfile = ref({
    name: 'Test User',
    email: 'saved@example.com',
    email_verified: false,
  });

  beforeEach(() => {
    api.mockReset();
    savedProfile.value = {
      name: 'Test User',
      email: 'saved@example.com',
      email_verified: false,
    };
    useUserProfile.mockReturnValue({
      data: savedProfile,
      isFetching: ref(false),
      error: ref(null),
    });
    useUpdateUserProfile.mockReturnValue({
      execute: vi.fn(),
      data: ref(null),
      isFetching: ref(false),
    });
  });

  it('shows an unverified warning and resends to the saved email', async () => {
    api.mockResolvedValue({});
    const wrapper = mount(GeneralPage);
    expect(wrapper.text()).toContain('Email address not verified');
    await wrapper.get('input[type="email"]').setValue('unsaved@example.com');
    const button = wrapper
      .findAll('button')
      .find((item) => item.text().includes('Resend verification email'));
    expect(button).toBeDefined();
    await button!.trigger('click');
    await flushPromises();
    expect(api).toHaveBeenCalledWith('/api/v1/identity/resend-verification', {
      method: 'POST',
      body: { email: 'saved@example.com' },
    });
  });

  it('does not show the warning or resend action for a verified email', () => {
    savedProfile.value.email_verified = true;
    const wrapper = mount(GeneralPage);
    expect(wrapper.text()).not.toContain('Email address not verified');
    expect(wrapper.text()).not.toContain('Resend verification email');
  });

  it('updates verification status when the saved email changes', async () => {
    savedProfile.value.email_verified = true;
    const updatedProfile = ref({
      name: 'Test User',
      email: 'new@example.com',
      email_verified: false,
    });
    useUpdateUserProfile.mockReturnValue({
      execute: vi.fn().mockResolvedValue(undefined),
      data: updatedProfile,
      isFetching: ref(false),
    });
    const wrapper = mount(GeneralPage);
    await wrapper.get('input[type="email"]').setValue('new@example.com');
    const button = wrapper
      .findAll('button')
      .find((item) => item.text().includes('Save changes'));
    expect(button).toBeDefined();
    await button!.trigger('click');
    await flushPromises();
    expect(wrapper.text()).toContain('Email address not verified');
    expect(wrapper.text()).toContain('new@example.com');
  });
});
