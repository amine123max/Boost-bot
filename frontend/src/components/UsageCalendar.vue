<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, ref, watch } from "vue";
import {
  cacheHitRate,
  calendarTimeline,
  fullNumber,
  type UsageMetric,
} from "@/lib/usage-heatmap";
import { formatSample, inRange, type UsageRange } from "@/lib/usage-models";
import type { UsageHistoryDay } from "@/types";

const props = defineProps<{
  today: string;
  days: UsageHistoryDay[];
  metric: UsageMetric;
  range: UsageRange;
}>();
const emit = defineEmits<{
  pick: [day: string, element: HTMLElement, event: MouseEvent];
  preview: [day: string, element: HTMLElement, event: MouseEvent | FocusEvent];
  leave: [];
  scroll: [];
  enterCard: [event: KeyboardEvent];
}>();
const timeline = computed(() =>
  calendarTimeline(props.today, props.days, props.metric),
);
const calendarScroller = ref<HTMLDivElement>();
const viewportWidth = ref(742);
const step = computed(() => Math.max(20, (viewportWidth.value - 6) / 53));

const focusDay = ref(props.today);
let followingLatest = true;
let resizeObserver: ResizeObserver | undefined;
async function measureCalendar() {
  const element = calendarScroller.value;
  if (!element) return;
  viewportWidth.value = element.clientWidth;
  await nextTick();
  if (followingLatest)
    element.scrollLeft = element.scrollWidth - element.clientWidth;
  emit("scroll");
}
watch(
  calendarScroller,
  (element) => {
    resizeObserver?.disconnect();
    if (!element) return;
    resizeObserver = new ResizeObserver(() => void measureCalendar());
    resizeObserver.observe(element);
    void measureCalendar();
  },
  { flush: "post" },
);
watch(
  () => [timeline.value?.start, timeline.value?.weeks, timeline.value?.end],
  () => void nextTick(measureCalendar),
);
onBeforeUnmount(() => resizeObserver?.disconnect());

function getCell(day: string) {
  const el = calendarScroller.value;
  if (!el) return null;
  const target = el.querySelector<HTMLButtonElement>(
    'button[data-day="' + day + '"]',
  );
  if (!target) return null;
  const bounds = target.getBoundingClientRect();
  const area = el.getBoundingClientRect();
  if (bounds.right + 3 > area.right || bounds.left - 3 < area.left) {
    el.scrollLeft += bounds.right - area.right + 3;
  }
  return target;
}
defineExpose({ getCell });
function calendarScrolled() {
  const element = calendarScroller.value;
  if (!element) return;

  followingLatest =
    element.scrollWidth - element.clientWidth - element.scrollLeft < 2;
  emit("scroll");
}
function calendarWheel(event: WheelEvent) {
  const element = calendarScroller.value;
  if (
    !element ||
    event.ctrlKey ||
    Math.abs(event.deltaX) >= Math.abs(event.deltaY)
  )
    return;
  const next = Math.max(
    0,
    Math.min(
      element.scrollWidth - element.clientWidth,
      element.scrollLeft +
        event.deltaY *
          (event.deltaMode === 1
            ? 16
            : event.deltaMode === 2
              ? element.clientWidth
              : 1),
    ),
  );
  if (next !== element.scrollLeft) {
    event.preventDefault();
    element.scrollLeft = next;
  }
}

let drag: { id: number; x: number; left: number; moved: boolean } | null = null;
function startDrag(event: PointerEvent) {
  if (event.pointerType !== "mouse" || event.button !== 0) return;
  drag = {
    id: event.pointerId,
    x: event.clientX,
    left: calendarScroller.value!.scrollLeft,
    moved: false,
  };
}
function moveDrag(event: PointerEvent) {
  if (drag?.id !== event.pointerId) return;
  if (!event.buttons) return endDrag();
  const delta = drag.x - event.clientX;
  if (!drag.moved && Math.abs(delta) <= 4) return;
  if (!drag.moved) {
    drag.moved = true;
    // Capture only a real drag. Capturing on pointerdown retargets day clicks.
    calendarScroller.value!.setPointerCapture(event.pointerId);
  }
  event.preventDefault();
  emit("scroll");
  calendarScroller.value!.scrollLeft = drag.left + delta;
}
function endDrag() {
  drag = null;
}
function showDay(event: MouseEvent | FocusEvent, day: string) {
  if (drag?.moved || (event instanceof MouseEvent && event.buttons)) return;
  const element = event.currentTarget as HTMLElement;
  if (event.type === "focus" && !element.matches(":focus-visible")) return;
  if (event.type === "focus") focusDay.value = day;
  emit("preview", day, element, event);
}
function pickDay(event: MouseEvent, day: string) {
  focusDay.value = day;
  emit("pick", day, event.currentTarget as HTMLElement, event);
}
function cellLabel(cell: UsageHistoryDay) {
  return [
    cell.day,
    fullNumber(cell.usage.requestCount) + " 次请求",
    fullNumber(cell.usage.totalTokens) + " Tokens",
    formatSample(cell.usage.estimatedCostUsd, "cost"),
    "缓存命中率 " + cacheHitRate(cell.usage),
  ].join("，");
}
function moveCell(event: KeyboardEvent) {
  const offset = (
    { ArrowUp: -1, ArrowDown: 1, ArrowLeft: -7, ArrowRight: 7 } as Record<
      string,
      number
    >
  )[event.key];
  if (offset === undefined) return;
  const element = event.currentTarget as HTMLElement;
  const cells = Array.from(
    element.parentElement!.querySelectorAll<HTMLButtonElement>(
      "button:not(:disabled)",
    ),
  );
  const target = cells[cells.indexOf(element as HTMLButtonElement) + offset];
  if (target) {
    event.preventDefault();
    target.focus();
  }
}
</script>
<template>
  <div class="usage-heatmap">
    <div class="usage-calendar" :style="{ '--usage-step': `${step}px` }">
      <div class="usage-weekdays" aria-hidden="true">
        <span>周一</span><span></span><span>周三</span><span></span
        ><span>周五</span><span></span><span>周日</span>
      </div>
      <div
        ref="calendarScroller"
        class="usage-calendar-scroll"
        role="region"
        aria-label="用量时间轴"
        tabindex="0"
        @scroll="calendarScrolled"
        @wheel="calendarWheel"
        @pointerdown="startDrag"
        @pointermove="moveDrag"
        @pointerup="endDrag"
        @pointercancel="endDrag"
        @pointerleave="endDrag"
        @lostpointercapture="endDrag"
      >
        <div
          class="usage-timeline"
          :style="{
            width: `${timeline.weeks * step - 5}px`,
            '--usage-weeks': timeline.weeks,
          }"
        >
          <div class="usage-months">
            <span
              v-for="month in timeline.months"
              :key="month.column"
              :style="{ gridColumn: month.column }"
              >{{ month.label }}</span
            >
          </div>
          <div
            class="usage-cells"
            role="group"
            aria-label="每日用量，使用方向键浏览"
          >
            <button
              v-for="cell in timeline.cells"
              :key="cell.day"
              v-memo="[cell, cell.day === focusDay, inRange(cell.day, range)]"
              class="usage-cell"
              :class="{ 'future-day': cell.future }"
              :data-level="cell.level"
              :data-day="cell.day"
              :disabled="cell.future"
              :aria-pressed="!cell.future && inRange(cell.day, range)"
              :aria-label="cellLabel(cell)"
              :tabindex="cell.day === focusDay ? 0 : -1"
              @mousemove="showDay($event, cell.day)"
              @mouseleave="emit('leave')"
              @focus="showDay($event, cell.day)"
              @blur="emit('leave')"
              @keydown="moveCell"
              @keydown.tab.exact="emit('enterCard', $event)"
              @click="pickDay($event, cell.day)"
              @dblclick.prevent="pickDay($event, cell.day)"
            ></button>
          </div>
        </div>
      </div>
    </div>
    <div class="usage-heatmap-footer">
      <div class="usage-color-legend" aria-label="用量颜色从少到多">
        <span>少</span
        ><i
          v-for="level in [0, 1, 2, 3, 4]"
          :key="level"
          class="usage-cell"
          :data-level="level"
        ></i
        ><span>多</span>
      </div>
    </div>
  </div>
</template>
<style scoped>
.usage-heatmap {
  --heat-0: var(--surface);
  --heat-1: #17472c;
  --heat-2: #216b3b;
  --heat-3: #2e974f;
  --heat-4: #4ade80;

  min-width: 0;
}
:global(:root[data-theme="light"] .usage-heatmap) {
  --heat-0: #eeeff1;
  --heat-1: #c4eacb;
  --heat-2: #86ce98;
  --heat-3: #47aa65;
  --heat-4: #17803d;
}
.usage-calendar-scroll {
  overflow-x: auto;
  overflow-y: hidden;
  scrollbar-width: none;
  -ms-overflow-style: none;
  min-width: 0;
  cursor: grab;
  touch-action: pan-x pan-y;
  user-select: none;
}
.usage-calendar-scroll::-webkit-scrollbar {
  display: none;
}
.usage-calendar-scroll:active {
  cursor: grabbing;
}
.usage-calendar {
  display: grid;
  grid-template-columns: 30px minmax(0, 1fr);
  column-gap: 9px;
  min-width: 0;
}
.usage-timeline {
  display: grid;
  grid-template-rows: 24px auto;
  margin: 0 3px 3px;
}
.usage-months {
  display: grid;
  grid-template-columns: repeat(var(--usage-weeks), minmax(0, 1fr));
  gap: 5px;
  color: var(--muted);
  font-size: calc(12px * var(--font-scale));
  line-height: 16px;
}
.usage-months span {
  white-space: nowrap;
  width: max-content;
}
.usage-weekdays {
  padding-top: 24px;
  display: grid;
  grid-template-rows: repeat(7, calc(var(--usage-step) - 5px));
  gap: 5px;
  font-size: calc(11px * var(--font-scale));
  color: var(--muted);
  align-items: center;
}
.usage-cells {
  display: grid;
  grid-template-rows: repeat(7, calc(var(--usage-step) - 5px));
  grid-auto-flow: column;
  grid-template-columns: repeat(var(--usage-weeks), minmax(0, 1fr));
  gap: 5px;
}
.usage-cell {
  display: block;
  aspect-ratio: 1;
  border: 0;
  border-radius: 3px;
  min-width: 0;
  min-height: 0;
  padding: 0;
  background: var(--heat-0);
  transition: background-color 0.15s;
}
button.usage-cell[aria-pressed="true"],
button.usage-cell:focus-visible {
  outline: 2px solid #fff;
  outline-offset: 1px;
  box-shadow: 0 0 0 1px #151515;
  z-index: 1;
}
button.usage-cell:focus-visible,
button.usage-cell:hover {
  box-shadow:
    0 0 0 1px #151515,
    inset 0 0 0 1.5px var(--blue);
}
.usage-cell[data-level="1"] {
  background: var(--heat-1);
}
.usage-cell[data-level="2"] {
  background: var(--heat-2);
}
.usage-cell[data-level="3"] {
  background: var(--heat-3);
}
.usage-cell[data-level="4"] {
  background: var(--heat-4);
}
.usage-cell.future-day {
  visibility: hidden;
}
.usage-heatmap-footer {
  display: flex;
  align-items: center;
  justify-content: flex-end;
  margin-top: 11px;
  gap: 15px;
  font-size: calc(12px * var(--font-scale));
}
.usage-color-legend {
  display: flex;
  align-items: center;
  gap: 5px;
  color: var(--muted);
  white-space: nowrap;
}
.usage-color-legend .usage-cell {
  width: 12px;
  height: 12px;
  flex-shrink: 0;
  border-radius: 2px;
}
.usage-color-legend span:first-child {
  margin-right: 3px;
}
.usage-color-legend span:last-child {
  margin-left: 3px;
}
</style>
