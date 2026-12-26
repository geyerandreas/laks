import { beforeEach, describe, expect, it, vi } from 'vitest';

const api = vi.hoisted(() =>
  vi.fn<(path: string, options?: { method: string }) => Promise<object>>(),
);
vi.mock('@/api', () => ({ api, apiBase: '' }));

import router from '../index';
import { useAuth } from '@/composables/useAuth';

describe('authentication navigation', () => {
  beforeEach(() => {
    api.mockReset();
  });

  it('redirects unauthenticated users to login and permits registration', async () => {
    api.mockRejectedValue(new Error('unauthorized'));
    await router.push('/settings/users');
    expect(api).toHaveBeenCalledWith('/api/v1/identity/me');
    expect(router.currentRoute.value.path).toBe('/login');
    expect(useAuth().isAuthenticated.value).toBe(false);
    await router.push('/register');
    expect(router.currentRoute.value.path).toBe('/register');
  });

  it('redirects authenticated users away from login and resolves settings and dashboard', async () => {
    api.mockResolvedValue({});
    await router.push('/login');
    expect(api).toHaveBeenCalledWith('/api/v1/identity/me');
    expect(router.currentRoute.value.path).toBe('/');
    expect(useAuth().isAuthenticated.value).toBe(true);
    await router.push('/settings');
    expect(router.currentRoute.value.path).toBe('/settings/general');
    await router.push('/dashboard');
    expect(router.currentRoute.value.path).toBe('/');
  });

  it('clears authentication after logout', async () => {
    api.mockResolvedValue({});
    const auth = useAuth();
    await auth.refreshAuthStatus();
    await auth.logout();
    expect(api).toHaveBeenCalledWith('/api/v1/identity/logout', {
      method: 'POST',
    });
    expect(auth.isAuthenticated.value).toBe(false);
    expect(auth.isLoggingOut.value).toBe(false);
  });

  it('allows the verification page for both signed-in and signed-out users', async () => {
    api.mockResolvedValue({});
    await router.push('/verify-email?token=example');
    expect(router.currentRoute.value.fullPath).toBe(
      '/verify-email?token=example',
    );
    api.mockRejectedValue(new Error('unauthorized'));
    await router.push('/verify-email?token=another');
    expect(router.currentRoute.value.fullPath).toBe(
      '/verify-email?token=another',
    );
  });
});
