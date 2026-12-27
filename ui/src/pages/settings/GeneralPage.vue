<script setup lang="ts">
import {
  useUserProfile,
  useUpdateUserProfile,
  type Profile,
} from '@/composables/useUserProfile';
import { api } from '@/api';
import { computed, reactive, ref, watch } from 'vue';
import { useRouter } from 'vue-router';

const toast = useToast();
const router = useRouter();

const profile = reactive<Pick<Profile, 'name' | 'email'>>({
  name: '',
  email: '',
});
const resendPending = ref(false);

const password = reactive({ current: '', next: '', confirmation: '' });
const passwordChangePending = ref(false);
const canChangePassword = computed(
  () =>
    password.current.length > 0 &&
    password.next.length >= 8 &&
    password.next === password.confirmation &&
    !passwordChangePending.value,
);

const { data, isFetching, error } = useUserProfile();

watch(
  data,
  (loadedProfile) => {
    if (loadedProfile) {
      profile.name = loadedProfile.name;
      profile.email = loadedProfile.email;
    }
  },
  { immediate: true },
);

const {
  execute: updateProfile,
  data: updatedProfile,
  isFetching: updateProfilePending,
} = useUpdateUserProfile(profile);

const saveProfile = async () => {
  try {
    await updateProfile(true);
    if (updatedProfile.value) data.value = updatedProfile.value;
    toast.add({
      title: 'Profile updated',
      description: 'Your profile has been successfully updated.',
      color: 'success',
    });
  } catch {
    toast.add({
      title: 'Failed to update profile',
      description: 'An error occurred while updating your profile.',
      color: 'error',
    });
  }
};

const resendVerification = async () => {
  if (!data.value || resendPending.value) return;

  resendPending.value = true;
  try {
    await api('/api/v1/identity/resend-verification', {
      method: 'POST',
      body: { email: data.value.email },
    });
    toast.add({
      title: 'Verification requested',
      description:
        'If your account is eligible, a verification email will be sent.',
      color: 'success',
    });
  } catch {
    toast.add({
      title: 'Failed to request verification',
      description: 'Please try again later.',
      color: 'error',
    });
  } finally {
    resendPending.value = false;
  }
};

const changePassword = async () => {
  if (!canChangePassword.value) return;

  passwordChangePending.value = true;
  try {
    await api('/api/v1/identity/change-password', {
      method: 'POST',
      body: {
        currentPassword: password.current,
        newPassword: password.next,
      },
    });

    password.current = '';
    password.next = '';
    password.confirmation = '';
    toast.add({
      title: 'Password updated',
      description: 'Sign in again to continue. Other sessions were signed out.',
      color: 'success',
    });
    await router.push('/login');
  } catch (error: unknown) {
    const status =
      typeof error === 'object' &&
      error !== null &&
      'response' in error &&
      typeof error.response === 'object' &&
      error.response !== null &&
      'status' in error.response &&
      typeof error.response.status === 'number'
        ? error.response.status
        : undefined;

    toast.add({
      title: 'Failed to update password',
      description:
        status === 401
          ? 'The current password is incorrect.'
          : status === 400
            ? 'The new password must be at least 8 characters.'
            : 'An error occurred while updating your password.',
      color: 'error',
    });
  } finally {
    passwordChangePending.value = false;
  }
};
</script>

<template>
  <div class="space-y-6">
    <UEmpty
      v-if="isFetching"
      icon="i-lucide-file"
      loading
      loading-icon="i-lucide-loader"
      title="Loading profile"
    />

    <UAlert
      v-if="error || (!isFetching && !data)"
      color="error"
      variant="subtle"
      icon="i-lucide-alert-circle"
      title="Failed to load profile"
      description="Your current details cannot be loaded, and changes cannot be saved or your account deleted yet."
    />

    <template v-if="data && !isFetching && !error">
      <div>
        <h2 class="text-2xl font-bold tracking-tight text-highlighted">
          General
        </h2>
        <p class="text-muted">Manage your account details and password.</p>
      </div>

      <UCard>
        <template #header>
          <h3 class="font-semibold text-highlighted">Profile</h3>
          <p class="text-sm text-muted">Update your name and email address.</p>
        </template>

        <div class="space-y-4">
          <UFormField label="Name" name="name">
            <UInput
              v-model="profile.name"
              class="w-full"
              autocomplete="name"
              placeholder="Your name"
            />
          </UFormField>
          <UFormField label="Email address" name="email">
            <UInput
              v-model="profile.email"
              class="w-full"
              type="email"
              autocomplete="email"
              placeholder="you@example.com"
            />
          </UFormField>
          <UAlert
            v-if="!data.email_verified"
            color="warning"
            variant="subtle"
            icon="i-lucide-mail-warning"
            title="Email address not verified"
            :description="`Verify ${data.email} using the link in your email.`"
          />
          <UButton
            v-if="!data.email_verified"
            label="Resend verification email"
            variant="soft"
            :loading="resendPending"
            :disabled="resendPending"
            @click="resendVerification"
          />
          <UButton
            label="Save changes"
            @click="saveProfile"
            :loading="updateProfilePending"
          />
        </div>
      </UCard>

      <UCard>
        <template #header>
          <h3 class="font-semibold text-highlighted">Password</h3>
          <p class="text-sm text-muted">Change your account password.</p>
        </template>

        <div class="space-y-4">
          <UFormField label="Current password" name="current">
            <UInput
              v-model="password.current"
              class="w-full"
              type="password"
              autocomplete="current-password"
            />
          </UFormField>
          <UFormField label="New password" name="next">
            <UInput
              v-model="password.next"
              class="w-full"
              type="password"
              autocomplete="new-password"
            />
          </UFormField>
          <UFormField label="Confirm new password" name="confirmation">
            <UInput
              v-model="password.confirmation"
              class="w-full"
              type="password"
              autocomplete="new-password"
            />
          </UFormField>
          <UButton
            label="Update password"
            :loading="passwordChangePending"
            :disabled="!canChangePassword"
            @click="changePassword"
          />
        </div>
      </UCard>

      <UCard>
        <template #header>
          <h3 class="font-semibold text-highlighted">Delete account</h3>
          <p class="text-sm text-muted">
            Permanently delete your account and its access to the repository.
          </p>
        </template>

        <UButton label="Delete account" color="error" variant="soft" disabled />
      </UCard>
    </template>
  </div>
</template>
