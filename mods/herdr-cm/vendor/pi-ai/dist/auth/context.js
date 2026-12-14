// herdr-cm patch 0006: auth-context stub (replaces upstream
// auth/context.js). No process.env and no Node fs /
// Node os file checks in the mod realm; auth resolution is
// host-side, so the default context finds no env value and
// no file.
export function defaultProviderAuthContext() {
    return {
        async env(_name) {
            return undefined;
        },
        async fileExists(_path) {
            return false;
        },
    };
}
//# sourceMappingURL=context.js.map
