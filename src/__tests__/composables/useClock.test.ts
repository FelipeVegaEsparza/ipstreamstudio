import { describe, it, expect } from "vitest";
import { defineComponent, h, nextTick } from "vue";
import { mount } from "@vue/test-utils";
import { useClock } from "@/composables/useClock";

function captureClock(): { time: { value: string } } {
  const captured: { time: { value: string } } = { time: { value: "" } };
  const Probe = defineComponent({
    setup() {
      const r = useClock();
      captured.time = r.time;
      return () => h("div");
    },
  });
  mount(Probe);
  return captured;
}

describe("useClock", () => {
  it("formats HH:MM:SS", () => {
    const r = captureClock();
    expect(r.time.value).toMatch(/^\d{2}:\d{2}:\d{2}$/);
  });

  it("starts with the current wall clock", async () => {
    const r = captureClock();
    await nextTick();
    const expected = (() => {
      const d = new Date();
      return `${String(d.getHours()).padStart(2, "0")}:${String(d.getMinutes()).padStart(2, "0")}:${String(d.getSeconds()).padStart(2, "0")}`;
    })();
    const [h1, m1, s1] = r.time.value.split(":").map(Number);
    const [h2, m2, s2] = expected.split(":").map(Number);
    const got = h1! * 3600 + m1! * 60 + s1!;
    const exp = h2! * 3600 + m2! * 60 + s2!;
    expect(Math.abs(got - exp)).toBeLessThan(2);
  });
});
