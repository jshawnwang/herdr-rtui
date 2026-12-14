// herdr-cm patch 0005: telemetry stub (replaces upstream
// telemetry.js). Upstream imports @earendil-works/pi-telemetry
// for typed spans/metrics; herdr-cm ships no telemetry sink
// and mod JS must not phone home, so observeModelRequest is
// a no-op with the same shape models.js consumes
// ({ onEvent, onResult }). AI_TELEMETRY_SCHEMA keeps the
// name models.js re-exports, as inert data.
export const AI_TELEMETRY_SCHEMA = Object.freeze({
    version: 1,
    spans: {},
    metrics: {},
});
export function observeModelRequest(_requestedModel, _options, _poll) {
    return {
        onEvent(_event) {},
        onResult(_message) {},
    };
}
//# sourceMappingURL=telemetry.js.map
