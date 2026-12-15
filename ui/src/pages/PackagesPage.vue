<script setup lang="ts">
import type { TableColumn } from '@nuxt/ui';
import { useFetch } from '@vueuse/core';
import { computed } from 'vue';

// TODO: Add proper typing for the API response
// eslint-disable-next-line @typescript-eslint/no-explicit-any
const { data, isFetching, error } = useFetch<any>('/api/v1/registry/simple/', {
  headers: {
    accept: 'application/vnd.laks.v1+json',
  },
}).json();

const columns = [
  { accessorKey: 'name', header: 'Package Name' },
  { accessorKey: 'version', header: 'Latest Version' },
  { accessorKey: 'uploadedAt', header: 'Last Uploaded' },
  { accessorKey: 'downloads', header: 'Total Downloads' },
  { id: 'actions', header: '' },
];

const packages = computed(() => {
  // eslint-disable-next-line @typescript-eslint/no-explicit-any
  return data.value.projects.map((pkg: any) => ({
    id: pkg.id || pkg.name, // Fallback to name if id is not present
    name: pkg.name,
    version: pkg.latest_version || 'N/A', // Fallback to 'N/A' if latest_version is not present
    uploadedAt: pkg.uploaded_at || 'Unknown', // Fallback to 'Unknown' if uploaded_at is not present
    downloads: pkg.total_downloads ?? 0,
  }));
});

type Package = (typeof packages.value)[number];

// Dynamic action items for rows
const actionItems = (row: Package) => [
  [
    {
      label: 'View Documentation',
      icon: 'i-lucide-file-text',
      onSelect: () => console.log('Docs for', row.name),
    },
    {
      label: 'Copy pip command',
      icon: 'i-lucide-clipboard',
      onSelect: () =>
        navigator.clipboard.writeText(
          `pip install ${row.name}==${row.version}`,
        ),
    },
  ],
  [
    {
      label: 'Yank Version',
      icon: 'i-lucide-triangle-alert',
      color: 'warning',
    },
    { label: 'Delete Package', icon: 'i-lucide-trash-2', color: 'error' },
  ],
];
</script>

<template>
  <div class="space-y-6">
    <div>
      <h2
        class="text-2xl font-bold tracking-tight text-gray-900 dark:text-white"
      >
        Your Uploaded Packages
      </h2>
      <p class="text-gray-500 dark:text-gray-400">
        A list of all the Python packages you've uploaded to your private
        repository, along with their latest versions, upload dates, and download
        counts.
      </p>
    </div>

    <UEmpty
      v-if="isFetching"
      variant="naked"
      class="mb-4"
      :loading="isFetching"
      title="Loading packages..."
    />

    <UAlert
      v-else-if="error"
      icon="i-lucide-alert-circle"
      color="error"
      variant="soft"
      title="Error Fetching Packages"
      description="There was an error while fetching your packages. Please try again later."
      class="my-6"
    />

    <UCard v-else-if="data && data.projects.length > 0" class="overflow-hidden">
      <UTable :data="packages" :columns="columns as TableColumn<Package>[]">
        <!-- Custom Template for Name Column -->
        <template #name-cell="{ row }">
          <div class="flex items-center gap-2">
            <UIcon name="i-lucide-package" class="w-5 h-5 text-gray-400" />
            <RouterLink
              :to="`/package/${encodeURIComponent(row.original.name)}/details`"
              class="font-medium text-highlighted hover:text-primary focus-visible:outline-2 focus-visible:outline-primary"
            >
              {{ row.original.name }}
            </RouterLink>
          </div>
        </template>

        <!-- Custom Template for Latest Version Badge -->
        <template #version-cell="{ row }">
          <UBadge size="xs" variant="subtle" color="primary">
            {{ row.original.version }}
          </UBadge>
        </template>

        <!-- Action Buttons for individual packages -->
        <template #actions-cell="{ row }">
          <UDropdownMenu :items="actionItems(row.original)">
            <UButton color="neutral" variant="ghost" icon="i-lucide-ellipsis" />
          </UDropdownMenu>
        </template>
      </UTable>
    </UCard>

    <UAlert
      v-else
      icon="i-lucide-package"
      color="primary"
      variant="soft"
      title="No Packages Found"
      description="You haven't uploaded any packages yet. Start by uploading your first Python package to your private repository."
      class="my-6"
    />
  </div>
</template>
