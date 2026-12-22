<script setup lang="ts">
import type { TableColumn } from '@nuxt/ui';
import { computed, ref } from 'vue';
import { usePackageList } from '@/composables/usePackages';

const { data, isFetching, error } = usePackageList();
const search = ref('');
const uploadDateFilter = ref('all');
const projectList = computed(() =>
  Array.isArray(data.value?.projects) ? data.value.projects : [],
);
const hasInvalidResponse = computed(
  () => data.value !== null && !Array.isArray(data.value.projects),
);

const dateFilters = [
  { label: 'Any upload date', value: 'all' },
  { label: 'Last 7 days', value: '7' },
  { label: 'Last 30 days', value: '30' },
  { label: 'Last 90 days', value: '90' },
  { label: 'Older than 90 days', value: 'older' },
  { label: 'Unknown date', value: 'unknown' },
];

const columns = [
  { accessorKey: 'name', header: 'Package Name' },
  { accessorKey: 'version', header: 'Latest Version' },
  { accessorKey: 'uploadedAt', header: 'Last Uploaded' },
  { accessorKey: 'downloads', header: 'Total Downloads' },
  { id: 'actions', header: '' },
];

interface PackageRow {
  id: string;
  name: string;
  version: string;
  uploadedAt: string | null;
  downloads: number;
}

const packages = computed<PackageRow[]>(() => {
  const query = search.value.trim().toLocaleLowerCase();
  const now = Date.now();
  const filter = uploadDateFilter.value;

  return projectList.value
    .map((pkg) => ({
      id: pkg.name,
      name: pkg.name,
      version: pkg.latest_version || 'N/A',
      uploadedAt: pkg.uploaded_at || null,
      downloads: pkg.total_downloads,
    }))
    .filter((pkg) => matchesSearch(pkg, query))
    .filter((pkg) => matchesUploadDate(pkg.uploadedAt, filter, now));
});

type Package = PackageRow;

const actionItems = (row: Package) => [
  [
    {
      label: 'Copy pip command',
      icon: 'i-lucide-clipboard',
      onSelect: () =>
        navigator.clipboard.writeText(
          `pip install ${row.name}==${row.version}`,
        ),
    },
  ],
];

const numberFormat = new Intl.NumberFormat();
const dateFormat = new Intl.DateTimeFormat(undefined, {
  dateStyle: 'medium',
});

function matchesSearch(pkg: Package, query: string) {
  if (!query) return true;
  const searchable = [
    pkg.name,
    pkg.version,
    pkg.uploadedAt ?? '',
    String(pkg.downloads),
  ]
    .join(' ')
    .toLocaleLowerCase();
  if (searchable.includes(query)) return true;

  const words = [pkg.name, pkg.version]
    .join(' ')
    .toLocaleLowerCase()
    .split(/[\s._-]+/);
  return query.split(/\s+/).every((term) => {
    const maxDistance = term.length < 6 ? 1 : 2;
    return words.some((word) => editDistanceAtMost(term, word, maxDistance));
  });
}

function editDistanceAtMost(left: string, right: string, limit: number) {
  if (Math.abs(left.length - right.length) > limit) return false;
  let previous = Array.from({ length: right.length + 1 }, (_, index) => index);
  let previousPrevious: number[] = [];

  for (let row = 1; row <= left.length; row += 1) {
    const current = [row];
    let minimum = row;
    for (let column = 1; column <= right.length; column += 1) {
      let distance = Math.min(
        (current[column - 1] ?? Infinity) + 1,
        (previous[column] ?? Infinity) + 1,
        (previous[column - 1] ?? Infinity) +
          (left.charAt(row - 1) === right.charAt(column - 1) ? 0 : 1),
      );
      if (
        row > 1 &&
        column > 1 &&
        left.charAt(row - 1) === right.charAt(column - 2) &&
        left.charAt(row - 2) === right.charAt(column - 1)
      ) {
        distance = Math.min(
          distance,
          (previousPrevious[column - 2] ?? Infinity) + 1,
        );
      }
      current[column] = distance;
      minimum = Math.min(minimum, current[column] ?? Infinity);
    }
    if (minimum > limit) return false;
    previousPrevious = previous;
    previous = current;
  }

  return (previous[right.length] ?? Infinity) <= limit;
}

function matchesUploadDate(
  uploadedAt: string | null,
  filter: string,
  now: number,
) {
  if (filter === 'all') return true;
  if (!uploadedAt) return filter === 'unknown';

  const timestamp = Date.parse(uploadedAt);
  if (!Number.isFinite(timestamp)) return filter === 'unknown';
  if (filter === 'unknown') return false;

  const ageInDays = (now - timestamp) / 86_400_000;
  if (filter === 'older') return ageInDays > 90;
  const days = Number(filter);
  return ageInDays >= 0 && ageInDays <= days;
}

function formatUploadDate(uploadedAt: string | null) {
  if (!uploadedAt) return 'Unknown';
  const date = new Date(uploadedAt);
  return Number.isNaN(date.getTime()) ? 'Unknown' : dateFormat.format(date);
}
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

    <div class="flex flex-col gap-3 sm:flex-row">
      <UInput
        v-model="search"
        icon="i-lucide-search"
        placeholder="Search package names or versions"
        aria-label="Search packages"
        class="sm:flex-1"
      />
      <USelectMenu
        v-model="uploadDateFilter"
        :items="dateFilters"
        value-key="value"
        aria-label="Filter by upload date"
        class="sm:w-56"
      />
    </div>

    <UEmpty
      v-if="isFetching"
      variant="naked"
      class="mb-4"
      :loading="isFetching"
      title="Loading packages..."
    />

    <UAlert
      v-else-if="error || hasInvalidResponse"
      icon="i-lucide-alert-circle"
      color="error"
      variant="soft"
      :title="
        hasInvalidResponse
          ? 'Invalid Package Response'
          : 'Error Fetching Packages'
      "
      :description="
        hasInvalidResponse
          ? 'The package list response was invalid. Please try again later.'
          : 'There was an error while fetching your packages. Please try again later.'
      "
      class="my-6"
    />

    <UCard v-else-if="data && packages.length > 0" class="overflow-hidden">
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

        <template #uploadedAt-cell="{ row }">
          {{ formatUploadDate(row.original.uploadedAt) }}
        </template>

        <template #downloads-cell="{ row }">
          {{ numberFormat.format(row.original.downloads) }}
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
      :title="projectList.length ? 'No Matching Packages' : 'No Packages Found'"
      :description="
        projectList.length
          ? 'Try another package name or upload-date filter.'
          : 'You haven’t uploaded any packages yet.'
      "
      class="my-6"
    />
  </div>
</template>
