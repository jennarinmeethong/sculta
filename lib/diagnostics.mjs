/** One diagnostic for a script that failed to evaluate; same classification as the native server. */
export function scriptDiagnostics(message) {
  const part = /invariant violation on '([^']*)'/.exec(message)?.[1];
  const code =
    part !== undefined || message.includes("SCULTA_BOOLEAN_APPROXIMATE")
      ? "VALIDATION_FAILED"
      : /work limit|time limit|maximum statement limit/.test(message)
        ? "RESOURCE_LIMIT"
        : "INVALID_INPUT";
  const line = /line (\d+)/.exec(message)?.[1];
  const limit = /\(max_(work_faces|eval_ms)=(\d+), observed=(\d+)\)/.exec(message);
  const exceeded = code === "RESOURCE_LIMIT" ? limit : null;
  return {
    diagnostics: [
      {
        code,
        gate: part ? (message.includes("SCULTA_BOOLEAN_APPROXIMATE") ? "dimensional" : "topology") : null,
        expected: exceeded ? Number(exceeded[2]) : null,
        observed: exceeded ? Number(exceeded[3]) : null,
        unit: exceeded ? (exceeded[1] === "eval_ms" ? "ms" : "faces") : null,
        severity: "error",
        message,
        entity_ids: part === undefined ? [] : [part],
        line: line === undefined ? null : Number(line),
      },
    ],
  };
}
