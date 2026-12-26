<script setup lang="ts">
import { computed, ref, toRef, watch } from "vue";
import BoostIcon from "./BoostIcon.vue";
import HelpHint from "./HelpHint.vue";
import UsageTrendPlot from "./UsageTrendPlot.vue";
import { useUsageHours } from "@/composables/useUsageHours";
import type { UsageHistoryDay } from "@/types";
import { sumUsage, type UsageMetric } from "@/lib/usage-heatmap";
import {
  daysInRange,
  filterModels,
  formatSample,
  metricLabels,
  metricSample,
  modelLabel,
  modelSeries,
  usagePlot,
  type UsageRange,
  type UsageSeries,
} from "@/lib/usage-models";

const props = defineProps<{
  days: UsageHistoryDay[];
  metric: UsageMetric;
  range: UsageRange;
  colors: Map<string, string>;
  focus: string[];
  pending: boolean;
}>();
const emit = defineEmits<{
  preset: [n: number];
  toggle: [model: string];
  reset: [];
  close: [];
}>();
const { hours, loading, failed, retry } = useUsageHours(
  toRef(props, "range"),
  toRef(props, "days"),
);
const points = computed(() => daysInRange(props.days, props.range));
const count = computed(() => points.value.length);
const label = computed(() => {
  const { start, end } = props.range;
  if (start === end) return end;
  return (
    start.slice(5).replace("-", "/") + "–" + end.slice(5).replace("-", "/")
  );
});
const summary = computed(() =>
  sumUsage(points.value.map((d) => filterModels(d, props.focus))),
);
const total = computed(() => metricSample(summary.value, props.metric));
const rows = computed(() =>
  modelSeries(points.value, props.metric, props.colors, props.focus),
);
const active = (model: string) =>
  !props.focus.length || props.focus.includes(model);
const bars = ref(false);
const chart = computed(() =>
  usagePlot(points.value, rows.value, props.metric, hours.value),
);
const visible = computed(() =>
  chart.value.series.filter((row) => row.total != null),
);
const cursor = ref<number | null>(null);
const inspected = ref<string | null>(null);
function inspect(index: number | null, model: string | null) {
  cursor.value = index;
  inspected.value = model;
}
watch([() => props.range, () => props.metric, bars], () => inspect(null, null));
const selectedPoint = computed(() =>
  visible.value.find((row) => row.model === inspected.value),
);
const header = computed(() => {
  const index = cursor.value;
  const metric =
    props.metric === "tokens" ? "Tokens" : metricLabels[props.metric];
  if (index != null && chart.value.labels[index]) {
    const series = selectedPoint.value;
    return {
      name:
        chart.value.labels[index] +
        (series ? " · " + modelLabel(series.model) : ""),
      value: series
        ? formatSample(series.values[index], props.metric, true)
        : "",
      cost: series?.costs[index],
      color: series?.color,
    };
  }
  return {
    name: metric,
    value: formatSample(total.value, props.metric, true),
    cost: summary.value.estimatedCostUsd,
    color: undefined,
  };
});
const scale = computed(() =>
  props.metric === "cache"
    ? 100
    : rows.value.reduce((sum, r) => sum + (r.total ?? 0), 0),
);
function percent(row: UsageSeries) {
  return (
    (scale.value && row.total
      ? Math.min(100, (100 * row.total) / scale.value)
      : 0) + "%"
  );
}
function nameAndValue(row: UsageSeries) {
  const amount = formatSample(row.total, props.metric, true);
  return [
    modelLabel(row.model),
    amount,
    props.metric === "cost" ? "" : formatSample(row.cost, "cost", true),
  ]
    .filter(Boolean)
    .join(" · ");
}
const tip = computed(() =>
  props.pending
    ? "移动预览，再点确认。双击锁定单日。"
    : "双击选当日，点两天选区间。模型可多选。",
);
</script>
<template>
  <header>
    <strong :title="range.start + ' — ' + range.end">{{ label }}</strong>
    <HelpHint icon="circle-alert" label="模型用量" :text="tip" />
    <div class="range-options" role="group" aria-label="日期浮卡时间范围">
      <button
        v-for="n in [1, 3, 7, 30]"
        :key="n"
        type="button"
        :aria-label="n === 1 ? '单日' : '近 ' + n + ' 天'"
        :aria-pressed="count === n"
        @click="emit('preset', n)"
      >
        {{ n === 1 ? "日" : n + "天" }}
      </button>
    </div>
    <button
      type="button"
      class="icon"
      aria-label="关闭日期浮卡"
      @click="emit('close')"
    >
      <BoostIcon name="x" :size="12" />
    </button>
  </header>
  <div class="reading">
    <span
      class="measure"
      :title="header.name"
      :style="{ color: header.color }"
      >{{ header.name }}</span
    >
    <b>{{ header.value }}</b>
    <b
      class="price"
      v-if="metric !== 'cost' && header.cost != null"
      :title="'预估费用 ' + formatSample(header.cost, 'cost', true)"
      >{{ formatSample(header.cost, "cost") }}</b
    >
    <span class="actions">
      <button
        v-if="focus.length"
        type="button"
        class="reset"
        @click="emit('reset')"
      >
        全部
      </button>
      <button
        type="button"
        class="icon"
        :aria-label="bars ? '查看模型曲线' : '查看模型分布'"
        :aria-pressed="bars"
        @click="bars = !bars"
      >
        <BoostIcon :name="bars ? 'activity' : 'menu'" :size="13" />
      </button>
    </span>
  </div>
  <div v-if="!rows.length" class="empty" role="status">暂无用量</div>
  <template v-else>
    <template v-if="!bars">
      <div v-if="loading" class="waiting" role="status">读取分时用量…</div>
      <button
        v-else-if="failed && count === 1"
        class="waiting retry"
        type="button"
        @click="retry"
      >
        读取失败，重试
      </button>
      <div v-else-if="count === 1 && !hours" class="waiting" role="status">
        暂无分时数据
      </div>
      <UsageTrendPlot
        v-else
        :series="visible"
        :selected="focus"
        :labels="chart.labels"
        :metric="metric"
        @inspect="inspect"
        @toggle="emit('toggle', $event)"
      />
    </template>
    <div
      class="legends"
      :class="{ bars, compact: !bars && rows.length > 2 }"
      role="group"
      aria-label="点选模型，可多选"
    >
      <button
        v-for="row in rows"
        :key="row.model"
        type="button"
        class="model"
        :class="{ dim: !active(row.model), inspected: inspected === row.model }"
        :data-model="row.model"
        :title="nameAndValue(row)"
        :aria-label="nameAndValue(row)"
        :aria-pressed="focus.includes(row.model)"
        :style="{ '--line': row.color }"
        @click="emit('toggle', row.model)"
      >
        <i class="dot"></i>
        <span class="name">{{ modelLabel(row.model) }}</span>
        <span class="track"><i :style="{ width: percent(row) }"></i></span>
        <b>{{ formatSample(row.total, metric) }}</b>
        <b v-if="metric !== 'cost'" class="price">{{
          formatSample(row.cost, "cost")
        }}</b>
      </button>
    </div>
  </template>
</template>
<style scoped>
header,
.reading,
.actions,
.range-options,
button,
.model {
  display: flex;
  align-items: center;
}
header {
  height: 19px;
  gap: 2px;
}
header strong {
  font-size: 11.5px;
  font-weight: 600;
  white-space: nowrap;
  letter-spacing: -0.1px;
}
header :deep(.help-hint) {
  margin-left: 0;
}
header :deep(.help-hint-trigger) {
  width: 16px;
  height: 16px;
}
.range-options {
  margin-left: auto;
  gap: 1px;
  padding: 1px;
  border-radius: 5px;
  background: var(--input);
}
button {
  border: 0;
  padding: 0;
  background: none;
  color: var(--muted);
  font-size: 10px;
  justify-content: center;
  border-radius: 4px;
}
button:hover,
button[aria-pressed="true"] {
  background: var(--hover);
  color: var(--text);
}
button:focus-visible {
  outline-offset: -1px;
}
.range-options button {
  min-width: 19px;
  padding: 0 3px;
  height: 17px;
  white-space: nowrap;
}
.range-options button[aria-pressed="true"] {
  font-weight: 600;
}
.icon {
  width: 16px;
  height: 16px;
  flex-shrink: 0;
}
.reading {
  height: 17px;
  gap: 5px;
  white-space: nowrap;
  font-size: 10.5px;
  color: var(--muted);
}
.measure,
.name {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  min-width: 0;
}
b {
  color: var(--text);
  font-weight: 500;
}
.actions {
  margin-left: auto;
  gap: 4px;
}
.reset {
  padding: 0 3px;
  color: var(--blue);
}
.legends {
  height: 39px;
  display: grid;
  grid-template-columns: minmax(0, 1fr);
  align-content: start;
  grid-auto-rows: 18px;
  gap: 1px 5px;
  overflow: auto;
  overscroll-behavior: contain;
  scrollbar-width: thin;
}
.legends.compact {
  grid-auto-rows: 13px;
  gap: 0;
}
.legends.bars {
  height: 89px;
  grid-auto-rows: 17px;
}
.model {
  justify-content: flex-start;
  gap: 5px;
  text-align: left;
  min-width: 0;
  position: relative;
  padding: 0 2px;
}
.model:hover,
.model.inspected,
.model[aria-pressed="true"] {
  color: var(--text);
  background: var(--hover);
}
.model.dim {
  opacity: 0.55;
}
.model b {
  font-variant-numeric: tabular-nums;
  margin-left: auto;
  white-space: nowrap;
}
.dot {
  width: 6px;
  height: 6px;
  background: var(--line);
  border-radius: 50%;
  flex-shrink: 0;
}
.name {
  width: 37%;
}
.track {
  height: 4px;
  background: var(--hover);
  border-radius: 3px;
  flex: 1;
}
.track i {
  height: 100%;
  display: block;
  border-radius: 3px;
  background: var(--line);
}
.compact .model {
  gap: 4px;
  line-height: 1.1;
}
.model b {
  text-align: right;
  min-width: 40px;
}
.model .price {
  min-width: 43px;
}
.price {
  color: var(--text);
}
.reading .price {
  border-left: 1px solid var(--border);
  padding-left: 6px;
}
.track {
  min-width: 8px;
}
.empty,
.waiting {
  height: 89px;
  display: grid;
  place-items: center;
  color: var(--muted);
}
.waiting {
  height: 50px;
  width: 100%;
}
.retry {
  color: var(--blue);
}
</style>
