import { useApi } from '@/composables/useApi';

export interface Profile {
  name: string;
  email: string;
  email_verified: boolean;
  isAdmin?: boolean;
}

const baseUrl = '/api/v1/identity/me';

export const useUserProfile = () => {
  return useApi<Profile>(`${baseUrl}`).get().json();
};

export const useUpdateUserProfile = (
  profile: Pick<Profile, 'name' | 'email'>,
) => {
  return useApi<Profile>(`${baseUrl}/update`, {
    immediate: false,
  })
    .post(profile)
    .json();
};
