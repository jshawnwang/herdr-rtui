// herdr-cm patch 0006: env/auth stub (replaces upstream
// env-api-keys.js). Keys are host-side in herdr-cm (the host
// llmComplete binding / host fetch reads api_key_env); mod JS
// never resolves a key from the environment, so discovery
// always finds nothing. The ANTHROPIC_* name constants keep
// their upstream values for any caller that references them.
// Upstream's guarded Node fs/os/path dynamic imports are gone.
export const ANTHROPIC_AUTH_TOKEN_ENV = "ANTHROPIC_AUTH_TOKEN";
export const ANTHROPIC_OAUTH_TOKEN_ENV = "ANTHROPIC_OAUTH_TOKEN";
export const ANTHROPIC_API_KEY_ENV = "ANTHROPIC_API_KEY";
export const ANTHROPIC_FEDERATION_RULE_ID_ENV = "ANTHROPIC_FEDERATION_RULE_ID";
export const ANTHROPIC_ORGANIZATION_ID_ENV = "ANTHROPIC_ORGANIZATION_ID";
export const ANTHROPIC_SERVICE_ACCOUNT_ID_ENV = "ANTHROPIC_SERVICE_ACCOUNT_ID";
export const ANTHROPIC_IDENTITY_TOKEN_FILE_ENV = "ANTHROPIC_IDENTITY_TOKEN_FILE";
export const ANTHROPIC_WORKSPACE_ID_ENV = "ANTHROPIC_WORKSPACE_ID";
export function findEnvKeys(_provider, _env) {
    return undefined;
}
export function getEnvApiKey(_provider, _env) {
    return undefined;
}
//# sourceMappingURL=env-api-keys.js.map
