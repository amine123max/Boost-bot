<script setup lang="ts">
import {
  computed,
  nextTick,
  onBeforeUnmount,
  onMounted,
  ref,
  shallowRef,
  watch,
} from "vue";
import { usageCardPosition, usageCardSize } from "@/lib/usage-card-position";
import HelpHint from "./HelpHint.vue";
import UsageCalendar from "./UsageCalendar.vue";
import UsageDayTooltip from "./UsageDayTooltip.vue";
import type { UsageHistory } from "@/types";
import {
  cacheHitRate,
  compactTokens,
  fullNumber,
  sumUsage,
  type UsageMetric,
} from "@/lib/usage-heatmap";
import {
  attributedDays,
  filterModels,
  formatSample,
  inRange,
  modelColors,
  orderedRange,
  recentRange,
  type UsageRange,
} from "@/lib/usage-models";

const props = defineProps<{ history: UsageHistory; metric: UsageMetric }>();
const calendar = ref<InstanceType<typeof UsageCalendar>>();
const card = ref<HTMLElement>();
const anchor = shallowRef<HTMLElement | null>(null);
const anchorVisible = ref(false);
const position = ref({ left: 0, top: 0 });
let pointerOffset: { x: number; y: number } | null = null;
const selected = ref<UsageRange>(recentRange(props.history.today, 7));
const pending = ref<string | null>(null);
const preview = ref<string | null>(null);
const pinned = ref(false);
const focus = ref<string[]>([]);
const days = computed(() => attributedDays(props.history.days));
const colors = computed(() => modelColors(days.value));
const filtered = computed(() =>
  focus.value.length
    ? days.value.map((d) => filterModels(d, focus.value))
    : days.value,
);
// One range drives the outline, readout, model breakdown and hourly request.
// Keep the first click intact while the pointer explores either side of it.
const shown = computed(() => {
  if (!preview.value) return selected.value;
  return pending.value
    ? orderedRange(pending.value, preview.value)
    : recentRange(preview.value, 1);
});
const summary = computed(() =>
  sumUsage(filtered.value.filter((d) => inRange(d.day, shown.value))),
);
const cardRange = computed(() => (anchor.value ? shown.value : null));
let timer: ReturnType<typeof setTimeout> | undefined;
function stay() {
  clearTimeout(timer);
}
function dismiss() {
  stay();
  pinned.value = false;
  preview.value = null;
  anchor.value = null;
  pointerOffset = null;
  pending.value = null;
}
function leave() {
  stay();
  if (!pinned.value)
    timer = setTimeout(() => {
      if (!pinned.value && !card.value?.contains(document.activeElement))
        dismiss();
    }, 180);
}
function locate() {
  const el = anchor.value;
  const clip = el?.closest(".usage-calendar-scroll")?.getBoundingClientRect();
  if (!el || !clip) return;
  const rect = el.getBoundingClientRect();
  // A resize can briefly move the cell outside the scroller before the
  // calendar has restored its scroll position. Keep the pinned date and focus.
  anchorVisible.value =
    rect.right >= clip.left &&
    rect.left <= clip.right &&
    rect.bottom >= 0 &&
    rect.top <= window.innerHeight;
  if (!anchorVisible.value) return;
  const rowStep =
    rect.height + parseFloat(getComputedStyle(el.parentElement!).rowGap);
  const pointer = {
    x: rect.left + (pointerOffset?.x ?? rect.width / 2),
    y: rect.top + (pointerOffset?.y ?? rect.height / 2),
  };
  const cells = el.parentElement!;
  const bounds = (day: string) =>
    cells
      .querySelector<HTMLElement>('button[data-day="' + day + '"]')
      ?.getBoundingClientRect();
  const range = shown.value;
  const selection =
    range.start === range.end
      ? rect
      : {
          left: bounds(range.start)?.left ?? rect.left,
          right: bounds(range.end)?.right ?? rect.right,
          top: rect.top,
          bottom: rect.bottom,
        };
  position.value = usageCardPosition(
    pointer,
    rect,
    { width: window.innerWidth, height: window.innerHeight },
    (clip.left + clip.right) / 2,
    rowStep,
    selection,
  );
}
function attach(el: HTMLElement, event?: MouseEvent | FocusEvent) {
  stay();
  if (
    event instanceof MouseEvent &&
    (event.type !== "click" || event.detail > 0)
  ) {
    const r = el.getBoundingClientRect();
    pointerOffset = { x: event.clientX - r.left, y: event.clientY - r.top };
  } else if (anchor.value !== el) pointerOffset = null;
  anchor.value = el;
  locate();
}
function inspectDay(
  day: string,
  el: HTMLElement,
  event: MouseEvent | FocusEvent,
) {
  if (pinned.value && !pending.value) return;
  preview.value = day === pending.value ? null : day;
  attach(el, event);
}
function previewUnderCard(event: MouseEvent) {
  if (!pending.value || event.buttons) return;
  // Direct card actions are available on the first date. While extending
  // the range, fast pointer jumps can cross the card in a single event.
  if (
    !preview.value &&
    (event.target as Element).closest('button,[role="button"],[role="slider"]')
  )
    return;
  const el = document
    .elementsFromPoint(event.clientX, event.clientY)
    .find(
      (e): e is HTMLButtonElement =>
        e instanceof HTMLButtonElement &&
        e.parentElement === anchor.value?.parentElement &&
        !!e.dataset.day &&
        !e.disabled,
    );
  if (el) inspectDay(el.dataset.day!, el, event);
}
function pick(day: string, el: HTMLElement, event: MouseEvent) {
  // dblclick follows two clicks. Override both, including a range that
  // was in progress before the double-click, without delaying single clicks.
  const single = event.type === "dblclick";
  const start = single ? null : pending.value;
  selected.value = start ? orderedRange(start, day) : recentRange(day, 1);
  pending.value = single || start ? null : day;
  pinned.value = true;
  preview.value = null;
  attach(el, event);
}
function reopen() {
  const el = calendar.value?.getCell(selected.value.end);
  if (el) {
    preview.value = null;
    pinned.value = true;
    attach(el);
  }
}
function preset(length: number) {
  selected.value = recentRange(shown.value.end, length);
  pending.value = null;
  reopen();
}
function toggle(model: string) {
  if (preview.value && !pending.value) {
    selected.value = shown.value;
    preview.value = null;
  }
  focus.value = focus.value.includes(model)
    ? focus.value.filter((m) => m !== model)
    : [...focus.value, model];
  pinned.value = true;
  stay();
}
function outside(event: PointerEvent) {
  const el = event.target as Element;
  if (
    !anchor.value ||
    card.value?.contains(el) ||
    el.closest(".usage-cell,.usage-metric-value,.usage-range-summary")
  )
    return;
  if (el.closest(".usage-calendar-scroll")) return;
  dismiss();
}
function escape(event: KeyboardEvent) {
  if (event.key !== "Escape" || !anchor.value) return;
  if (card.value?.contains(document.activeElement))
    anchor.value.focus({ preventScroll: true });
  dismiss();
}
function enterCard(event: KeyboardEvent) {
  const first = card.value?.querySelector<HTMLElement>("button[aria-pressed]");
  if (!first) return;
  event.preventDefault();
  first.focus();
  stay();
}
watch(
  () => props.metric,
  () => void nextTick(reopen),
);
watch(
  () => props.history.today,
  (today, yesterday) => {
    if (!pending.value && selected.value.end === yesterday) {
      selected.value = recentRange(
        today,
        Math.round(
          (Date.parse(yesterday) - Date.parse(selected.value.start)) / 86400000,
        ) + 1,
      );
      if (anchor.value) void nextTick(reopen);
    }
  },
);
watch(colors, (next) => {
  focus.value = focus.value.filter((model) => next.has(model));
});
onMounted(async () => {
  window.addEventListener("resize", locate);
  window.addEventListener("scroll", locate, true);
  document.addEventListener("pointerdown", outside);
  document.addEventListener("keydown", escape);
  await nextTick();
  const el = calendar.value?.getCell(selected.value.end);
  if (el) attach(el);
});
onBeforeUnmount(() => {
  stay();
  window.removeEventListener("resize", locate);
  window.removeEventListener("scroll", locate, true);
  document.removeEventListener("pointerdown", outside);
  document.removeEventListener("keydown", escape);
});
</script>
<template>
  <section class="usage-history-content">
    <h3>
      用量热力图<HelpHint
        icon="circle-alert"
        label="用量热力图"
        text="双击锁定单日。点两天选区间。"
      />
    </h3>
    <div class="usage-range-summary" aria-live="polite">
      <button type="button" @click="reopen" aria-label="查看选区模型用量">
        {{ shown.start
        }}<template v-if="shown.end !== shown.start">
          — {{ shown.end }}</template
        >
      </button>
      <span
        >{{ compactTokens(summary.totalTokens) }} Tokens ·
        {{ fullNumber(summary.requestCount) }} 次请求 ·
        {{ formatSample(summary.estimatedCostUsd, "cost") }} ·
        {{ cacheHitRate(summary) }}</span
      >
      <button
        v-if="focus.length"
        class="reset"
        type="button"
        @click="focus = []"
      >
        全部模型
      </button>
    </div>
    <UsageCalendar
      ref="calendar"
      :today="history.today"
      :days="filtered"
      :metric="metric"
      :range="shown"
      @pick="pick"
      @preview="inspectDay"
      @leave="leave"
      @scroll="locate"
      @enter-card="enterCard"
    />
    <Teleport to="body">
      <div
        ref="card"
        v-if="cardRange"
        v-show="anchorVisible"
        class="usage-day-tooltip"
        role="dialog"
        aria-label="日期模型用量"
        :style="{
          left: position.left + 'px',
          top: position.top + 'px',
          width: usageCardSize.width + 'px',
          height: usageCardSize.height + 'px',
        }"
        @mouseenter="stay"
        @mousemove.capture="previewUnderCard"
        @mouseleave="leave"
        @focusin="stay"
        @focusout="leave"
      >
        <UsageDayTooltip
          :days="days"
          :metric="metric"
          :range="cardRange"
          :colors="colors"
          :focus="focus"
          :pending="!!pending"
          @preset="preset"
          @toggle="toggle"
          @reset="focus = []"
          @close="dismiss"
        />
      </div>
    </Teleport>
  </section>
</template>
<style scoped>
.usage-history-content {
  margin-top: 12px;
  border: 1px solid var(--border);
  border-radius: 10px;
  background: var(--card);
  padding: 20px 22px 17px;
  min-width: 0;
}
h3 {
  display: flex;
  align-items: center;
  font-size: calc(15px * var(--font-scale));
  font-weight: 600;
  margin-bottom: 15px;
}
.usage-range-summary {
  display: flex;
  gap: 14px;
  align-items: baseline;
  flex-wrap: wrap;
  font-size: calc(13px * var(--font-scale));
  margin-bottom: 12px;
  color: var(--muted);
}
.usage-range-summary button {
  padding: 0;
  font-weight: 600;
  color: var(--text);
  background: none;
  font-variant-numeric: tabular-nums;
}
.usage-range-summary button:hover,
.usage-range-summary .reset {
  color: var(--blue);
}
.usage-day-tooltip {
  position: fixed;
  z-index: 10000;
  border: 1px solid var(--border);
  border-radius: 9px;
  background: var(--dialog);
  box-shadow: var(--shadow);
  color: var(--text);
  padding: 5px 9px;
  font-size: 11px;
  line-height: 1.3;
  font-variant-numeric: tabular-nums;
}
@media (max-width: 760px) {
  .usage-history-content {
    padding: 25px 16px 16px;
  }
  .usage-range-summary {
    gap: 6px;
  }
}
</style>
