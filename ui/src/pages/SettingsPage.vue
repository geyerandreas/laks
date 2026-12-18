<script setup lang="ts">
import type { NavigationMenuItem } from '@nuxt/ui';

const links = [
  [
    {
      label: 'General',
      icon: 'i-lucide-user',
      to: '/settings/general',
      exact: true,
    },
    {
      label: 'Users',
      icon: 'i-lucide-users',
      to: '/settings/users',
    },
    {
      label: 'API tokens',
      icon: 'i-lucide-key-round',
      to: '/settings/tokens',
    },
  ],
] satisfies NavigationMenuItem[][];
</script>

<template>
  <div>
    <UNavigationMenu :items="links" variant="pill" highlight class="-mt-8" />

    <USeparator class="-mt-px pb-4" />

    <RouterView />
  </div>
</template>
