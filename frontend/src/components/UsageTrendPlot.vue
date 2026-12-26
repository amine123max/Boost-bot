<script setup lang="ts">
import { computed, ref, useId, watch } from "vue";
import { usageCurve } from "@/lib/usage-curve";
import { compactTokens, type UsageMetric } from "@/lib/usage-heatmap";
import {
  formatSample,
  metricLabels,
  modelLabel,
  type UsageSeries,
} from "@/lib/usage-models";

const props = defineProps<{
  series: UsageSeries[];
  selected: string[];
  labels: string[];
  metric: UsageMetric;
}>();
const emit = defineEmits<{
  toggle: [model: string];
  inspect: [index: number | null, model: string | null];
}>();

const id = useId();
const width = 228,
  height = 50,
  top = 5.5,
  base = 36.5,
  right = width - 4;
const last = computed(() => props.labels.length - 1);
const cursor = ref<number | null>(null);
const active = ref<string | null>(null);
// Keep other curves available for a second click without changing the scale.
function highlighted(model: string) {
  if (active.value != null) return active.value === model;
  return !props.selected.length || props.selected.includes(model);
}
const peak = computed(() => {
  if (props.metric === "cache") return 100;
  let maximum = 0;
  for (const row of props.series)
    for (const v of row.values)
      if (v != null && Number.isFinite(v)) maximum = Math.max(maximum, v);
  if (maximum === 0) return 1;
  const unit = 10 ** (Math.floor(Math.log10(maximum)) - 1);
  return Number((Math.ceil(maximum / unit) * unit).toPrecision(2));
});
const upperTick = computed(() => {
  const value = peak.value;
  if (props.metric === "cache") return "100%";
  if (props.metric !== "cost") return compactTokens(value);
  const amount =
    value >= 1000
      ? compactTokens(value)
      : value < 0.001
        ? value.toExponential()
        : String(value);
  return "$" + amount;
});
const left = computed(() => Math.max(15, 5 + upperTick.value.length * 5.4));
const x = (i: number) =>
  left.value + (right - left.value) * (last.value ? i / last.value : 0.5);
const y = (value: number) => base - ((base - top) * value) / peak.value;
const rows = computed(() =>
  props.series
    .map((row, n) => ({
      ...row,
      gradient: id + "-fade-" + n,
      ...usageCurve(row.values, x, y, base),
    }))
    .filter((row) => row.marks.length),
);
const ticks = computed(() => {
  const labels = props.labels;
  const n = last.value;
  if (n <= 0) return n === 0 ? [0] : [];
  const mid = Math.round(n / 2);
  const half = labels[mid].length / 2;
  const fits =
    x(mid) - x(0) > (labels[0].length + half) * 5.4 + 4 &&
    x(n) - x(mid) > (labels[n].length + half) * 5.4 + 4;
  return n > 1 && fits ? [0, mid, n] : [0, n];
});
const spoken = computed(() => {
  const index = cursor.value ?? last.value;
  const row = rows.value.find((r) => r.model === active.value);
  if (!row) return props.labels[index];
  const parts = [
    props.labels[index],
    modelLabel(row.model),
    formatSample(row.values[index], props.metric, true),
  ];
  if (props.metric !== "cost" && row.costs[index] != null)
    parts.push(formatSample(row.costs[index], "cost", true));
  return parts.join("，");
});

function inspect(i: number | null, model: string | null) {
  if (i === cursor.value && model === active.value) return;
  cursor.value = i;
  active.value = model;
  emit("inspect", i, model);
}
function leave() {
  inspect(null, null);
}
watch(
  [() => props.labels[0], () => props.labels.at(-1), last, () => props.metric],
  leave,
);
watch(rows, (newRows) => {
  if (active.value != null && !newRows.some((r) => r.model === active.value))
    leave();
});

function point(event: MouseEvent) {
  const box = (event.currentTarget as SVGSVGElement).getBoundingClientRect();
  if (!box.width || !box.height || last.value < 0) return null;
  const px = ((event.clientX - box.left) * width) / box.width;
  const py = ((event.clientY - box.top) * height) / box.height;
  const at =
    Math.min(1, Math.max(0, (px - left.value) / (right - left.value))) *
    last.value;
  const i = Math.round(at);
  let nearest: string | null = null;
  let distance = 6;
  for (const row of rows.value) {
    const h = row.heightAt(at);
    const v = row.values[i];
    const d = Math.min(
      h == null ? Infinity : Math.hypot(x(at) - px, h - py),
      v == null ? Infinity : Math.hypot(x(i) - px, y(v) - py),
    );
    if (d < distance) {
      nearest = row.model;
      distance = d;
    }
  }
  inspect(i, nearest);
  return nearest;
}
function toggle(event: MouseEvent) {
  const model = point(event);
  if (model != null) emit("toggle", model);
}
function navigate(event: KeyboardEvent) {
  if (!rows.value.length) return;
  let index = cursor.value ?? last.value;
  let n = Math.max(
    0,
    rows.value.findIndex((row) => row.model === active.value),
  );
  switch (event.key) {
    case "ArrowLeft":
      index--;
      break;
    case "ArrowRight":
      index++;
      break;
    case "ArrowUp":
      n--;
      break;
    case "ArrowDown":
      n++;
      break;
    case "Home":
      index = 0;
      break;
    case "End":
      index = last.value;
      break;
    case "Enter":
    case " ":
      event.preventDefault();
      if (!event.repeat) emit("toggle", rows.value[n].model);
      return;
    case "Escape":
      leave();
      return;
    default:
      return;
  }
  event.preventDefault();
  const count = rows.value.length;
  inspect(
    Math.max(0, Math.min(last.value, index)),
    rows.value[(n + count) % count].model,
  );
}
function focus(event: FocusEvent) {
  if ((event.currentTarget as SVGSVGElement).matches(":focus-visible"))
    inspect(last.value, rows.value[0]?.model ?? null);
}
</script>

<template>
  <svg
    v-if="rows.length && labels.length"
    class="usage-trend-plot"
    :class="{ selectable: active != null }"
    viewBox="0 0 228 50"
    preserveAspectRatio="none"
    role="slider"
    tabindex="0"
    :aria-label="
      metricLabels[metric] + '趋势，左右浏览时间，上下切换模型，回车选择'
    "
    :aria-valuemin="1"
    :aria-valuemax="labels.length"
    :aria-valuenow="(cursor ?? last) + 1"
    :aria-valuetext="spoken"
    @pointermove="point"
    @pointerdown="point"
    @pointerleave="leave"
    @pointercancel="leave"
    @click.stop="toggle"
    @focus="focus"
    @blur="leave"
    @keydown="navigate"
  >
    <defs>
      <linearGradient
        v-for="row in rows"
        :id="row.gradient"
        :key="row.model"
        gradientUnits="userSpaceOnUse"
        x1="0"
        :y1="top"
        x2="0"
        :y2="base"
      >
        <stop offset="0" :stop-color="row.color" stop-opacity=".19" />
        <stop offset="1" :stop-color="row.color" stop-opacity=".01" />
      </linearGradient>
    </defs>
    <g class="plot-axis">
      <line
        v-for="v in [top, (top + base) / 2, base]"
        :key="v"
        :x1="left"
        :x2="right"
        :y1="v"
        :y2="v"
        :stroke-dasharray="v === base ? undefined : '2 2'"
      />
      <text :x="left - 4" :y="top + 3" text-anchor="end">{{ upperTick }}</text>
      <text :x="left - 4" :y="base + 2" text-anchor="end">0</text>
      <text
        v-for="i in ticks"
        :key="i"
        :x="x(i)"
        y="47"
        :text-anchor="
          last === 0
            ? 'middle'
            : i === 0
              ? 'start'
              : i === last
                ? 'end'
                : 'middle'
        "
      >
        {{ labels[i] }}
      </text>
    </g>
    <path
      v-for="row in rows"
      :key="row.model"
      :d="row.area"
      :fill="'url(#' + row.gradient + ')'"
      :opacity="highlighted(row.model) ? 1 : 0.12"
    />
    <line
      v-if="cursor != null"
      :x1="x(cursor)"
      :x2="x(cursor)"
      :y1="top - 2"
      :y2="base + 1"
      stroke="var(--muted)"
      stroke-width=".9"
      stroke-dasharray="2 2"
    />
    <g
      v-for="row in rows"
      :key="row.model"
      :data-model="row.model"
      :opacity="highlighted(row.model) ? 1 : 0.35"
    >
      <path
        class="model-curve"
        :d="row.line"
        :stroke="row.color"
        fill="none"
        :stroke-width="active === row.model ? 2 : 1.45"
        stroke-linejoin="round"
        stroke-linecap="round"
      />
      <circle
        v-for="m in row.marks"
        :key="m.index"
        :cx="m.x"
        :cy="m.y"
        r="1.8"
        :fill="row.color"
        stroke="var(--dialog)"
        stroke-width=".7"
      />
      <circle
        v-if="cursor != null && row.values[cursor] != null"
        :cx="x(cursor)"
        :cy="y(row.values[cursor]!)"
        :r="active === row.model ? 3.1 : 2.5"
        :fill="row.color"
        stroke="var(--dialog)"
        stroke-width="1"
      />
    </g>
  </svg>
  <div v-else class="usage-trend-plot no-samples" role="status">
    暂无分时数据
  </div>
</template>
<style scoped>
.usage-trend-plot {
  display: block;
  width: 100%;
  height: 50px;
  flex: none;
  cursor: crosshair;
  touch-action: pan-y;
  font-variant-numeric: tabular-nums;
}
.usage-trend-plot.selectable {
  cursor: pointer;
}
.usage-trend-plot:focus-visible {
  outline-offset: 0;
  border-radius: 4px;
}
.plot-axis {
  fill: var(--muted);
  font-size: 9px;
}
.plot-axis line {
  stroke: color-mix(in srgb, var(--muted) 33%, transparent);
  stroke-width: 0.7;
}
.no-samples {
  display: grid;
  place-items: center;
  color: var(--muted);
  font-size: 11px;
  cursor: default;
}
</style>
