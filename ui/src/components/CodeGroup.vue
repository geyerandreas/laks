<script setup lang="ts">
import { computed, ref, useId } from 'vue';

interface CodeGroupItem {
  label: string;
  command: string;
}

const props = defineProps<{
  items: CodeGroupItem[];
  label: string;
}>();

const selectedIndex = ref(0);
const copiedCommand = ref<string | null>(null);
const copyError = ref(false);
const activeIndex = computed(() =>
  Math.min(selectedIndex.value, Math.max(props.items.length - 1, 0)),
);
const idPrefix = useId();

function tabId(index: number) {
  return `${idPrefix}-tab-${index}`;
}

function panelId(index: number) {
  return `${idPrefix}-panel-${index}`;
}

function selectTab(index: number) {
  selectedIndex.value = index;
  copyError.value = false;
}

async function copyCommand() {
  const command = props.items[activeIndex.value]?.command;
  if (!command) return;

  try {
    await navigator.clipboard.writeText(command);
    copiedCommand.value = command;
    copyError.value = false;
  } catch {
    copiedCommand.value = null;
    copyError.value = true;
  }
}

function onTabKeydown(event: KeyboardEvent, index: number) {
  let nextIndex: number;
  switch (event.key) {
    case 'ArrowRight':
      nextIndex = (index + 1) % props.items.length;
      break;
    case 'ArrowLeft':
      nextIndex = (index - 1 + props.items.length) % props.items.length;
      break;
    case 'Home':
      nextIndex = 0;
      break;
    case 'End':
      nextIndex = props.items.length - 1;
      break;
    default:
      return;
  }

  event.preventDefault();
  selectTab(nextIndex);
  document.getElementById(tabId(nextIndex))?.focus();
}
</script>

<template>
  <div
    v-if="items.length"
    class="overflow-hidden rounded-md border border-default"
  >
    <div
      class="flex items-center justify-between border-b border-default bg-elevated px-3"
    >
      <div role="tablist" :aria-label="label" class="flex gap-1">
        <button
          v-for="(item, index) in items"
          :id="tabId(index)"
          :key="item.label"
          type="button"
          role="tab"
          :aria-selected="activeIndex === index"
          :aria-controls="panelId(index)"
          :tabindex="activeIndex === index ? 0 : -1"
          class="relative -mb-px border-b-2 px-3 py-2 text-sm focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-primary"
          :class="
            activeIndex === index
              ? 'border-primary font-medium text-highlighted'
              : 'border-transparent text-muted hover:text-highlighted'
          "
          @click="selectTab(index)"
          @keydown="onTabKeydown($event, index)"
        >
          {{ item.label }}
        </button>
      </div>
      <UButton
        size="xs"
        color="neutral"
        variant="ghost"
        :icon="
          copiedCommand === items[activeIndex]?.command
            ? 'i-lucide-check'
            : 'i-lucide-copy'
        "
        :aria-label="
          copiedCommand === items[activeIndex]?.command
            ? 'Install command copied'
            : 'Copy install command'
        "
        @click="copyCommand"
      >
        {{ copiedCommand === items[activeIndex]?.command ? 'Copied' : 'Copy' }}
      </UButton>
    </div>
    <pre
      :id="panelId(activeIndex)"
      role="tabpanel"
      :aria-labelledby="tabId(activeIndex)"
      tabindex="0"
      class="overflow-x-auto bg-muted px-4 py-3 text-sm text-highlighted"
    ><code class="font-mono">{{ items[activeIndex]?.command }}</code></pre>
    <p
      v-if="copyError"
      role="alert"
      class="border-t border-default px-4 py-2 text-sm text-error"
    >
      Unable to copy the command. Select and copy it manually.
    </p>
  </div>
</template>
