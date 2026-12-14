// herdr-cm patch 0006: auth-resolution stub (replaces
// upstream auth/resolve.js). Stored credentials, OAuth
// refresh, and env/ambient auth are host-side in herdr-cm;
// mod JS holds no credential, so resolution finds no auth
// (models.js then reports the provider as unauthenticated
// instead of reading a key) and OAuth refresh is a clear
// error. ModelsError is re-exported as upstream does.
import { ModelsError } from "../utils/models-error.js";
export { ModelsError } from "../utils/models-error.js";
export function resolveProviderAuth(_provider, _credentials, _authContext, _overrides) {
    return Promise.resolve(undefined);
}
export async function refreshStoredOAuthCredential(_credentials, providerId, _oauth, _needsRefresh, _signal) {
    throw new ModelsError("oauth", `OAuth refresh is host-side in herdr-cm; mod JS holds no credential for ${providerId}`);
}
//# sourceMappingURL=resolve.js.map
