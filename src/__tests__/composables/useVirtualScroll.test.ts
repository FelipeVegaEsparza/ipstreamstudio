import { describe, it, expect } from "vitest";
import { ref } from "vue";
import { useVirtualScroll } from "@/composables/useVirtualScroll";

describe("useVirtualScroll", () => {
  it("computes visible items based on itemHeight", () => {
    const items = ref(Array.from({ length: 1000 }, (_, i) => ({ id: i })));
    const container = ref(null as HTMLElement | null);
    const vs = useVirtualScroll(container, items, 36, 6);
    expect(vs.totalHeight.value).toBe(36_000);
    expect(vs.visibleItems.value.length).toBeGreaterThan(0);
    expect(vs.offsetY.value).toBe(0);
  });

  it("clamps endIndex", () => {
    const items = ref([{ id: 1 }, { id: 2 }, { id: 3 }]);
    const container = ref(null as HTMLElement | null);
    const vs = useVirtualScroll(container, items, 36, 6);
    expect(vs.visibleItems.value.length).toBe(3);
  });
});
