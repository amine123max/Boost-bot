import { ref, shallowRef, watch, type Ref } from "vue";
import type { UsageHistoryDay, UsageModelHours } from "@/types";
import { dashboardClient } from "@/lib/api/dashboard-client";
import { shiftDay } from "@/lib/usage-heatmap";
import type { UsageRange } from "@/lib/usage-models";

// A small, component-scoped cache absorbs pointer movement inside a week.
// The next history snapshot invalidates it, including on account changes.
export function useUsageHours(
  range: Ref<UsageRange | null>,
  days: Ref<UsageHistoryDay[]>,
) {
  const hours = shallowRef<UsageModelHours | null>(null);
  const loading = ref(false),
    failed = ref(false),
    attempt = ref(0);
  let cache: { from: string; to: string; data: UsageModelHours } | null = null;
  watch(
    days,
    () => {
      cache = null;
    },
    { flush: "sync" },
  );
  watch(
    [range, days, attempt],
    ([selected, history], _, onCleanup) => {
      hours.value = null;
      loading.value = false;
      failed.value = false;
      if (!selected || selected.start < shiftDay(selected.end, -6)) return;
      if (
        !history.some(
          (d) =>
            d.day >= selected.start &&
            d.day <= selected.end &&
            d.models.length > 0,
        )
      )
        return;
      if (cache && selected.start >= cache.from && selected.end <= cache.to) {
        hours.value = cache.data;
        return;
      }
      let cancelled = false;
      loading.value = true;
      const to = selected.end,
        from = shiftDay(to, -6);
      const timer = setTimeout(async () => {
        try {
          const data = await dashboardClient.getUsageModelHours(from, to);
          if (cancelled) return;
          cache = { from, to, data };
          hours.value = data;
        } catch {
          if (!cancelled) failed.value = true;
        } finally {
          if (!cancelled) loading.value = false;
        }
      }, 100);
      onCleanup(() => {
        cancelled = true;
        clearTimeout(timer);
      });
    },
    { immediate: true },
  );
  return { hours, loading, failed, retry: () => attempt.value++ };
}
