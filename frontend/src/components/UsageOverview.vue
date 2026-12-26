<script setup lang="ts">
import HelpHint from "./HelpHint.vue";
import { computed, ref, onDeactivated } from "vue";
import UsageDetails from "./UsageDetails.vue";
import BoostIcon from "./BoostIcon.vue";
import { useUsageHistory } from "@/composables/useUsageHistory";
import {
  cacheHitRate,
  compactTokens,
  fullNumber,
  usd,
  type UsageMetric,
} from "@/lib/usage-heatmap";

import { usageGrowth } from "@/lib/usage-growth";
const props = defineProps<{ daily?: boolean }>();
const { history, loading, error, reload } = useUsageHistory(!props.daily);
defineExpose({ reload });
const selected = ref<UsageMetric>("tokens"),
  expanded = ref(false);
const usage = computed(() =>
  props.daily ? history.value?.todayUsage : history.value?.totals,
);
const comparisonHint = computed(() =>
  props.daily
    ? "今日截至当前与前1日全天比较，显示增减量；缓存命中率显示百分点（pp）变化。数值相同显示持平，缺少可比数据时显示暂无对比或暂无样本。"
    : "与昨日累计值比较，命中率按百分点计算。",
);
function growthLabel(metric: UsageMetric, growth: number | null) {
  if (growth == null) return metric === "cache" ? "暂无样本" : "暂无对比";
  if (growth === 0) return "持平";
  const magnitude = Math.abs(growth),
    sign = growth > 0 ? "+" : "−";
  if (metric === "cost")
    return magnitude < 0.01 ? `${sign}< $0.01` : `${sign}${usd(magnitude)}`;
  if (metric === "requests") return `${sign}${fullNumber(magnitude)} 次`;
  if (metric === "tokens") return `${sign}${compactTokens(magnitude)}`;
  return magnitude < 0.1
    ? `${sign}< 0.1 pp`
    : `${sign}${magnitude.toFixed(1)} pp`;
}
const metrics = computed(() =>
  [
    {
      id: "cost" as const,

      unit: "USD",
      label: props.daily ? "今日成本" : "总成本",
      value: usage.value ? usd(usage.value.estimatedCostUsd) : "—",
      hint: "按实际记录的模型计价估算，单位为美元（USD）；不等同于账单扣款。",
    },
    {
      id: "requests" as const,

      unit: "次",
      label: props.daily ? "今日请求数" : "总请求数",
      value: usage.value
        ? `${!props.daily && history.value?.hasUndatedHistory ? "≥ " : ""}${fullNumber(usage.value.requestCount)}`
        : "—",
      hint:
        !props.daily && history.value?.hasUndatedHistory
          ? "早期明细已归档，显示可确认的累计请求数下限。"
          : "包含已记录的成功与失败请求。",
    },
    {
      id: "tokens" as const,

      unit: "Tokens",
      label: "真实消耗 Tokens",
      value: usage.value ? compactTokens(usage.value.totalTokens) : "—",
      hint: "上游实际返回的总 Token，包含缓存输入；推理 Token 已计入输出，不重复累加。",
    },
    {
      id: "cache" as const,

      unit: "",
      label: "缓存命中率",
      value: usage.value ? cacheHitRate(usage.value) : "—",
      hint: "缓存命中的输入 Token ÷ 总输入 Token；没有输入用量时不计算命中率。",
    },
  ].map((metric) => {
    const growth = usageGrowth(history.value, !!props.daily, metric.id);
    return { ...metric, growth, growthLabel: growthLabel(metric.id, growth) };
  }),
);
function openMetric(metric: UsageMetric) {
  if (props.daily) return;
  selected.value = metric;
  expanded.value = true;
}
onDeactivated(() => {
  expanded.value = false;
});
</script>
<template>
  <section
    class="usage-overview"
    :class="{ 'daily-usage-overview': daily }"
    :aria-label="daily ? '今日用量汇总' : '密钥长期用量汇总'"
    :aria-busy="loading"
  >
    <div class="usage-summary-row">
      <article
        v-for="metric in metrics"
        :key="metric.id"
        class="usage-summary-metric"
        :class="{ selected: !daily && expanded && selected === metric.id }"
        :data-metric="metric.id"
        :aria-label="metric.label"
      >
        <div class="usage-card-heading">
          <span class="usage-summary-label"
            ><span class="usage-label-text">{{ metric.label }}</span
            ><HelpHint
              :label="metric.label"
              :icon="daily ? 'info' : 'circle-alert'"
              :text="`${metric.hint} ${comparisonHint}`"
          /></span>
        </div>
        <component
          :is="daily ? 'div' : 'button'"
          class="usage-metric-value"
          :type="daily ? undefined : 'button'"
          :aria-label="daily ? undefined : `查看${metric.label}用量明细`"
          :aria-pressed="daily ? undefined : expanded && selected === metric.id"
          @click="openMetric(metric.id)"
        >
          <strong>{{ metric.value }}</strong
          ><span v-if="metric.unit" class="usage-metric-unit">{{
            metric.unit
          }}</span>
        </component>
        <div class="usage-growth-row" :title="comparisonHint">
          <span>较前1日</span>
          <b
            class="usage-growth-value"
            :class="{
              positive: metric.growth != null && metric.growth > 0,
              negative: metric.growth != null && metric.growth < 0,
            }"
          >
            <svg
              v-if="metric.growth != null && metric.growth !== 0"
              width="9"
              height="9"
              viewBox="0 0 10 10"
              aria-hidden="true"
              class="usage-change-triangle"
            >
              <path
                :d="metric.growth > 0 ? 'M5 1 9.5 8H.5Z' : 'M.5 2h9L5 9Z'"
                fill="currentColor"
              /></svg
            >{{ metric.growthLabel }}
          </b>
        </div>
      </article>
    </div>
    <div v-if="error" class="usage-read-error" role="alert">
      {{ error }}<button class="text-button" @click="reload">重试</button>
    </div>
    <template v-if="!daily">
      <div class="usage-expand-line">
        <button
          class="usage-expand-button"
          :aria-label="expanded ? '收起用量明细' : '展开用量明细'"
          :aria-expanded="expanded"
          @click="expanded = !expanded"
        >
          用量明细
          <BoostIcon
            :name="expanded ? 'chevron-up' : 'chevron-down'"
            :size="16"
          />
        </button>
      </div>
      <template v-if="expanded && !error">
        <p v-if="loading && !history" class="muted" role="status">正在读取…</p>
        <UsageDetails v-if="history" :history="history" :metric="selected" />
      </template>
    </template>
  </section>
</template>
<style scoped>
.usage-overview {
  min-width: 0;
  position: relative;
  margin-bottom: 22px;
}
.daily-usage-overview {
  margin-bottom: 0;
}
.usage-summary-row {
  display: grid;
  grid-template-columns: repeat(4, minmax(0, 1fr));
  gap: 14px;
}
.usage-summary-metric {
  border: 1px solid var(--border);
  border-radius: 10px;
  background: var(--card);
  text-align: left;
  padding: 17px 18px 13px;
  display: flex;
  flex-direction: column;
  align-items: flex-start;
  gap: 17px;
  min-width: 0;
  position: relative;
  color: var(--text);
  transition: border-color 0.15s;
}
.usage-card-heading {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
  width: 100%;
}
.usage-summary-metric.selected {
  border-color: color-mix(in srgb, var(--blue) 60%, var(--border));
}
.usage-summary-label {
  font-size: calc(13px * var(--font-scale));
  font-weight: 500;
  color: var(--muted);
  display: flex;
  align-items: center;
  gap: 1px;
  min-width: 0;
}
.usage-label-text {
  white-space: nowrap;
}
.usage-metric-value {
  display: flex;
  align-items: baseline;
  flex-wrap: wrap;
  gap: 6px;
  width: 100%;
  padding: 0;
  margin: 0;
  border: 0;
  border-radius: 4px;
  background: transparent;
  color: var(--text);
  text-align: left;
  min-width: 0;
}
button.usage-metric-value:hover {
  color: var(--blue);
  background: transparent;
}
button.usage-metric-value:focus-visible {
  outline: 2px solid var(--blue);
  outline-offset: 5px;
}
.usage-metric-unit {
  font-size: calc(11px * var(--font-scale));
  color: var(--muted);
  font-weight: 400;
}
.usage-summary-metric strong {
  font-size: clamp(24px, 2.25vw, 32px);
  font-weight: 600;
  line-height: 1.2;
  letter-spacing: -0.6px;
  font-variant-numeric: tabular-nums;
  max-width: 100%;
  overflow-wrap: anywhere;
}
.usage-growth-row {
  display: flex;
  align-items: center;
  justify-content: space-between;
  flex-wrap: wrap;
  width: 100%;
  gap: 5px 8px;
  border-top: 1px solid color-mix(in srgb, var(--border) 65%, transparent);
  padding-top: 11px;
  margin-top: auto;
  font-size: calc(11px * var(--font-scale));
  color: var(--muted);
}
.usage-growth-value {
  display: inline-flex;
  align-items: center;
  gap: 3px;
  font-weight: 500;
  font-variant-numeric: tabular-nums;
}
.usage-growth-value.positive {
  color: var(--red);
}
.usage-growth-value.negative {
  color: var(--green);
}
.usage-expand-line {
  display: flex;
  justify-content: center;
  margin-top: 12px;
}
.usage-expand-button {
  min-height: 28px;
  border: 0;
  border-radius: 6px;
  display: inline-flex;
  align-items: center;
  gap: 6px;
  padding: 4px 10px;
  background: transparent;
  color: var(--muted);
  font-size: calc(11px * var(--font-scale));
}
.usage-expand-button:hover {
  color: var(--text);
  background: var(--surface);
}
button.usage-metric-value::after {
  content: "";
  position: absolute;
  inset: 0;
  border-radius: 10px;
}
.usage-summary-label :deep(.help-hint) {
  position: relative;
  z-index: 1;
}
.usage-read-error {
  padding: 12px 20px;
  display: flex;
  justify-content: space-between;
  align-items: center;
  gap: 12px;
  color: var(--red);
  font-size: 13px;
  margin-top: 12px;
  border: 1px solid var(--border);
  border-radius: 8px;
  background: var(--card);
}
@media (max-width: 1100px) {
  .usage-summary-row {
    gap: 10px;
  }
  .usage-summary-metric {
    padding: 15px 14px 12px;
  }
}
@media (max-width: 760px) {
  .usage-summary-row {
    grid-template-columns: repeat(2, minmax(0, 1fr));
  }
  .usage-summary-metric {
    padding: 17px 16px 13px;
    gap: 15px;
  }
  .usage-summary-metric strong {
    font-size: 24px;
  }
  .usage-summary-label {
    font-size: 12px;
  }
}
@media (max-width: 420px) {
  .usage-summary-metric {
    padding: 14px 12px 11px;
  }
  .usage-summary-label {
    font-size: 11px;
  }
  .usage-summary-label :deep(.help-hint) {
    margin-inline-start: 2px;
  }
  .usage-summary-label :deep(.help-hint-trigger) {
    width: 16px;
  }
  .usage-summary-metric strong {
    font-size: clamp(18px, 5vw, 22px);
  }
  .usage-growth-row {
    column-gap: 4px;
  }
}
</style>
