# Consumption and performance periods are whole UTC days ending today

**Context.** The 2026-12-21 decision (`2026-12-21-a-message-to-a-run-that-is-over-and-the-periods-of-the-pages.md`)
defined the consumption and performance periods as the last `days × 24 h` up to now, while still grouping rows by
UTC day. Because the start fell in the middle of a day, the chart drew `days + 1` bars (8 bars for « 7 d », 31 for
« 30 d ») with a partial first day.

**Choice.** Supersedes the second bullet of the 2026-12-21 decision:
- Both `GET /api/ops/consumption` and `GET /api/ops/performance` cover `days` **whole UTC days** ending with the
  current UTC day (`from = floor(now / 86_400_000) * 86_400_000 - (days - 1) * 86_400_000`, `to = now + 1`).
- Totals and charts use that exact same window, so « 7 d » draws 7 bars, « 30 d » draws 30 bars, and « 90 d » draws
  90 bars.
- The current UTC day is included as the last bar and marked as « in progress » / « en cours ».
- The frontend passes `data.to - 1` (since `to` is exclusive) to `utcDays` so a timestamp at the last millisecond of
  a day never spills into tomorrow.

**Why not the alternatives.** Keeping `days × 24 h` with `days + 1` bars leaves a misleading partial first day on a
view labeled « 7 d » or « 30 d ». Using local browser time for the day boundary would make the API totals and the
browser bars disagree across time zones; keeping UTC everywhere keeps the backend, CLI and web UI identical.
