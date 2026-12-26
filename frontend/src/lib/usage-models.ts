import type {
  DashboardTokenUsage,
  UsageHistoryDay,
  UsageHistoryModel,
  UsageModelHours,
} from "@/types";
import {
  cachePercent,
  compactTokens,
  emptyUsage,
  fullNumber,
  metricValue,
  shiftDay,
  sumUsage,
  usd,
  type UsageMetric,
} from "./usage-heatmap";

export interface UsageRange {
  start: string;
  end: string;
}
export const metricLabels: Record<UsageMetric, string> = {
  tokens: "消耗 Tokens",
  cost: "成本",
  requests: "请求数",
  cache: "缓存命中率",
};
export function recentRange(today: string, length: number): UsageRange {
  return { start: shiftDay(today, 1 - length), end: today };
}
export function orderedRange(a: string, b: string): UsageRange {
  return a < b ? { start: a, end: b } : { start: b, end: a };
}
export function inRange(day: string, range: UsageRange) {
  return day >= range.start && day <= range.end;
}
export function metricSample(usage: DashboardTokenUsage, metric: UsageMetric) {
  return metric === "cache" ? cachePercent(usage) : metricValue(usage, metric);
}
export function formatSample(
  value: number | null,
  metric: UsageMetric,
  exact = false,
) {
  if (value == null) return "—";
  if (metric === "cache") return value.toFixed(1) + "%";
  if (metric === "cost") {
    if (value > 0 && value < 0.01)
      return exact ? "$" + Number(value.toPrecision(3)) : "< $0.01";
    return usd(value);
  }
  return exact || metric === "requests"
    ? fullNumber(value)
    : compactTokens(value);
}

// An empty key cannot collide with a model identifier returned by the API.
export function modelLabel(model: string) {
  return model || "未记录模型";
}
export function attributedDays(days: UsageHistoryDay[]): UsageHistoryDay[] {
  return days.map((day) => {
    const known = sumUsage(day.models);
    const remainder = emptyUsage();
    for (const key of [
      "inputTokens",
      "cachedInputTokens",
      "totalTokens",
      "requestCount",
      "estimatedCostUsd",
    ] as const) {
      remainder[key] = Math.max(0, day.usage[key] - known[key]);
    }
    // SQL groups by key and by model can add floating-point costs in different orders.
    if (remainder.estimatedCostUsd < 1e-9) remainder.estimatedCostUsd = 0;
    if (!Object.values(remainder).some((n) => n > 0)) return day;
    return { ...day, models: [...day.models, { model: "", usage: remainder }] };
  });
}
export function filterModels(
  day: UsageHistoryDay,
  focus: string[],
): UsageHistoryDay {
  if (!focus.length) return day;
  const models = day.models.filter(({ model }) => focus.includes(model));
  return { day: day.day, models, usage: sumUsage(models) };
}

// Colors are assigned across the entire history, independent of the visible
// time window, metric and current legend selection.
const palette = [
  "#80baff",
  "#ff9953",
  "#35c9a0",
  "#ba99ff",
  "#f579a9",
  "#e6c054",
  "#52cbe9",
  "#a3c76d",
];
export function modelColors(days: UsageHistoryDay[]) {
  const models = new Set<string>();
  for (const day of days)
    for (const entry of day.models) if (entry.model) models.add(entry.model);
  const colors = new Map<string, string>([["", "var(--muted)"]]);
  [...models].forEach((model, i) => {
    const base =
      palette[i] ?? "hsl(" + Math.round((i * 137.508) % 360) + " 69% 62%)";
    colors.set(model, "color-mix(in srgb, " + base + " 82%, var(--text))");
  });
  return colors;
}
export interface UsageSeries {
  model: string;
  color: string;
  total: number | null;
  cost: number;
  values: (number | null)[];
  costs: (number | null)[];
}
export function modelSeries(
  days: UsageHistoryDay[],
  metric: UsageMetric,
  colors: Map<string, string>,
  focus: string[] = [],
): UsageSeries[] {
  const byModel = new Map<
    string,
    { rows: UsageHistoryModel[]; values: (number | null)[]; costs: number[] }
  >();
  function ensure(model: string) {
    if (!byModel.has(model))
      byModel.set(model, {
        rows: [],
        values: Array(days.length).fill(metric === "cache" ? null : 0),
        costs: Array(days.length).fill(0),
      });
    return byModel.get(model)!;
  }
  for (const model of focus) ensure(model);
  days.forEach((day, i) => {
    for (const entry of day.models) {
      const series = ensure(entry.model);
      series.values[i] = metricSample(entry.usage, metric);
      series.costs[i] = entry.usage.estimatedCostUsd;
      series.rows.push(entry);
    }
  });
  return Array.from(byModel, ([model, { rows, values, costs }]) => {
    const usage = sumUsage(rows);
    return {
      model,
      color: colors.get(model) ?? "var(--muted)",
      values,
      costs,
      total: metricSample(usage, metric),
      cost: usage.estimatedCostUsd,
    };
  }).sort(
    (a, b) =>
      (b.total ?? -1) - (a.total ?? -1) || a.model.localeCompare(b.model),
  );
}

export function daysInRange(days: UsageHistoryDay[], range: UsageRange) {
  const byDay = new Map(days.map((day) => [day.day, day]));
  const points: UsageHistoryDay[] = [];
  for (let day = range.start; day <= range.end; day = shiftDay(day, 1)) {
    points.push(byDay.get(day) ?? { day, usage: emptyUsage(), models: [] });
  }
  return points;
}

// Build the chart from observed buckets, never a synthetic subdivision of a daily total.
// The source timestamp and the "current hour" both use the service's local timezone.
export function usagePlot(
  days: UsageHistoryDay[],
  series: UsageSeries[],
  metric: UsageMetric,
  hourly: UsageModelHours | null,
) {
  const dateLabel = (day: string) => day.slice(5).replace("-", "/");
  if (!hourly || days.length > 7) {
    return {
      series,
      labels: days.map((point) => dateLabel(point.day)),
      interval: 24,
    };
  }
  const interval = days.length === 1 ? 1 : days.length <= 3 ? 3 : 6;
  const byBucket = new Map<string, Map<string, UsageHistoryModel[]>>();
  for (const record of hourly.hours) {
    const key = record.day + "@" + Math.floor(record.hour / interval);
    if (!byBucket.has(key)) byBucket.set(key, new Map());
    const group = byBucket.get(key)!;
    if (!group.has(record.model)) group.set(record.model, []);
    group.get(record.model)!.push(record);
  }
  const buckets: {
    label: string;
    models?: Map<string, UsageHistoryModel[]>;
  }[] = [];
  for (const { day } of days) {
    const last = day === hourly.today ? hourly.currentHour : 23;
    for (let hour = 0; hour <= last; hour += interval) {
      buckets.push({
        label:
          (days.length > 1 ? dateLabel(day) + " " : "") +
          String(hour).padStart(2, "0") +
          ":00",
        models: byBucket.get(day + "@" + hour / interval),
      });
    }
  }
  return {
    interval,
    labels: buckets.map((bucket) => bucket.label),
    series: series.map((row) => {
      const costs: (number | null)[] = [];
      const values = buckets.map(({ models }) => {
        const rows = models?.get(row.model);
        // Earlier day-only aggregates have no known allocation by hour.
        if (!row.model && !rows) {
          costs.push(null);
          return null;
        }
        const usage = rows ? sumUsage(rows) : null;
        costs.push(usage?.estimatedCostUsd ?? 0);
        return usage
          ? metricSample(usage, metric)
          : metric === "cache"
            ? null
            : 0;
      });
      return { ...row, values, costs };
    }),
  };
}
