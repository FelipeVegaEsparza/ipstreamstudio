import { computed, onBeforeUnmount, onMounted, ref, type Ref } from "vue";

export function useVirtualScroll<T>(
  container: Ref<HTMLElement | null>,
  items: Ref<T[]>,
  itemHeight: number,
  overscan = 6,
) {
  const scrollTop = ref(0);
  const viewportHeight = ref(0);

  function onScroll() {
    if (container.value) {
      scrollTop.value = container.value.scrollTop;
    }
  }

  const totalHeight = computed(() => items.value.length * itemHeight);
  const startIndex = computed(() =>
    Math.max(0, Math.floor(scrollTop.value / itemHeight) - overscan),
  );
  const visibleCount = computed(() =>
    Math.ceil(viewportHeight.value / itemHeight) + overscan * 2,
  );
  const endIndex = computed(() =>
    Math.min(items.value.length, startIndex.value + visibleCount.value),
  );
  const offsetY = computed(() => startIndex.value * itemHeight);
  const visibleItems = computed(() =>
    items.value.slice(startIndex.value, endIndex.value),
  );

  let ro: ResizeObserver | null = null;
  onMounted(() => {
    if (container.value) {
      viewportHeight.value = container.value.clientHeight;
      ro = new ResizeObserver(() => {
        if (container.value) viewportHeight.value = container.value.clientHeight;
      });
      ro.observe(container.value);
    }
  });
  onBeforeUnmount(() => {
    if (ro) ro.disconnect();
  });

  return { scrollTop, viewportHeight, totalHeight, offsetY, visibleItems, onScroll };
}
