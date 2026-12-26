// The time buckets are equally spaced. A harmonic-mean tangent keeps each
// cubic inside its two observed values and flattens it at a local extremum.
function tangent(before: number | null, y: number, after: number | null) {
  if (before == null) return (after ?? y) - y;
  if (after == null) return y - before;
  const a = y - before;
  const b = after - y;
  return a * b > 0 ? (2 * a * b) / (a + b) : 0;
}

export function usageCurve(
  values: (number | null)[],
  x: (index: number) => number,
  y: (value: number) => number,
  baseline: number,
) {
  const points = values.map((value) =>
    value == null || !Number.isFinite(value) ? null : y(value),
  );
  const slopes = points.map((v, i) =>
    v == null ? 0 : tangent(points[i - 1], v, points[i + 1]),
  );
  const marks: { index: number; x: number; y: number }[] = [];
  let line = "";
  let area = "";
  let run = "";
  let start = 0;
  const xy = (i: number, v: number) => x(i).toFixed(2) + "," + v.toFixed(2);
  points.forEach((v, i) => {
    if (v == null) return;
    const previous = points[i - 1];
    const end = points[i + 1] == null;
    if (previous == null) {
      start = i;
      run = "M" + xy(i, v);
    } else {
      run +=
        "C" +
        xy(i - 2 / 3, previous + slopes[i - 1] / 3) +
        " " +
        xy(i - 1 / 3, v - slopes[i] / 3) +
        " " +
        xy(i, v);
    }
    if (points.length <= 8 || start === i || end)
      marks.push({ index: i, x: x(i), y: v });
    if (end && start < i) {
      line += run;
      area += run + "V" + baseline + "H" + x(start).toFixed(2) + "Z";
    }
  });

  // Hit testing uses the same cubic as the SVG, including its gaps. This
  // avoids wide transparent strokes stealing clicks from adjacent models.
  function heightAt(index: number) {
    const i = Math.floor(index);
    const t = index - i;
    const a = points[i];
    const b = points[i + 1];
    if (t === 0) return a ?? null;
    if (a == null || b == null) return null;
    return (
      a +
      t * t * (3 - 2 * t) * (b - a) +
      t * (1 - t) * ((1 - t) * slopes[i] - t * slopes[i + 1])
    );
  }
  return { line, area, marks, heightAt };
}
