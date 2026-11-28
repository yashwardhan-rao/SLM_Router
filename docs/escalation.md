# Escalation on a weak answer (design, not shipped)

**Goal.** Catch the hard prompts routing gets wrong. In the 2026-11-28 Groq eval, all 10 misroutes were hard prompts that matched no cue, scored under the classifier threshold, and were answered by the 1B model with reason `default`. A classifier will always miss some, so the idea is to check the local answer itself and retry one tier up when it looks weak.

**What exists on this branch.** `src/routing/escalate.rs`: `weak_answer(reply) -> Option<Weak>`, a pure check with three signals (empty, refusal opening, "I don't know" opening) for chat and `/v1/responses` bodies. It is not called from the request path.

## Proposed behaviour

- Opt-in: a new `routing.escalate` setting, `false` by default, so 1.x behaviour is unchanged.
- Only for non-streamed requests: bytes already sent to the client cannot be taken back.
- Only when the answer came from a tier chosen by `auto` routing: never on a forced model, never under `local-only`, and never from the top tier.
- One hop up, at most once per request. The weak answer is discarded, and the client sees only the second answer.
- An escalated answer pins the session to the higher tier, like any other auto-routed answer there.
- Cost: the local attempt's latency is added to every escalated request. The weak signals are cheap string checks, so requests that are not escalated cost nothing extra.

## Open decision: how to log it (blocks wiring it in)

The 1.0 log schema is frozen, and SPEC says that adding a field or a reason value bumps `v`. `stats` and `report` in 1.0 skip lines whose `v` is not 1, so a new `escalated` reason would make 1.0's own reports silently drop escalated requests. The options are:

1. **New reason `escalated` and `v: 2`.** This is the honest record. But a 1.0 binary reading a 1.1 log skips those lines, so the log version and the reader version must move together.
2. **Keep `v: 1` and the existing reason, and add an optional `escalated: true` field.** Older readers ignore unknown fields, so nothing breaks. But SPEC's "adding a field bumps `v`" rule would have to become "adding an optional field does not". That changes the promise.
3. **Log two lines per escalated request**, one per attempt, with the first marked as not served. Totals then count attempts rather than requests, so every summary in `stats` would need adjusting.

Recommendation: option 2, with the SPEC rule narrowed so optional fields don't bump `v` (the Stability section already says the schema "may gain optional additions"). The decision belongs to the maintainer.

## Measured: the text signals do not work (2026-11-29)

All 10 misrouted hard prompts and 30 easy prompts were sent to `llama3.2:1b` (`max_tokens` 400), and the replies were run through `weak_answer`. It flagged **0 of 10** misroutes and 0 of 30 easy answers. The 1B model never refuses or hedges on these prompts: it answers fluently and wrongly. For example, it expands LSM as "Level-Sorted Multi-Map" and calls a monad a pattern for "computations that can fail". Openings and refusals cannot catch confident errors.

Escalation is therefore shelved until a signal exists that can see answer quality: token log-probabilities from the local model, agreement between two samples, or a small judge. Each costs latency or a second call, and none has been measured. Meanwhile, the misrouted prompts show plain hard features (SQL with windows or streaks, "walk through the math", "compare X and Y for workload Z", "explain ... and why"), so improving the classifier is the cheaper next step.

## Also undecided

- **Do the signals help?** Measure before wiring them in. Run the eval's 10 misroutes, plus a sample of correctly routed local answers, through `weak_answer` against real `llama3.2:1b` replies. If it catches few of the misroutes, or flags many correct local answers, the signals need rethinking. A self-reported confidence score or a small judge model are the next options.
- **Ordering with failover.** Escalation happens after a full answer arrives, while failover happens before the first byte. They don't interact, but the log needs to show both when a request has both.
