// herdr-cm patch 0006: env stub (replaces upstream
// utils/provider-env.js). No process.env / Bun sandbox /
// a Node fs require in the mod realm: provider env values
// (keys, federation ids, cache-retention overrides) are
// host-side, so every lookup is undefined and callers take
// their no-env defaults.
export function getProviderEnvValue(_name, _env) {
    return undefined;
}
//# sourceMappingURL=provider-env.js.map
