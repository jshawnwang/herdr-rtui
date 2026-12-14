// Generated from the vendored pi-ai catalog snapshot
// (vendor/pi-ai/dist/providers/data/{anthropic,openai}.json,
// @earendil-works/pi-ai 1.10.0, MIT): chat models only,
// inputLimits dropped. The mod realm cannot import JSON, so
// the snapshot also ships in this JS form; regenerate on
// vendor sync (vendor/UPSTREAM.md) and keep both in step.
// OpenAI entries catalogue the Responses API upstream; the
// adapter re-labels them openai-completions for the vendored
// completions transport (same baseUrl/cost).
export const PI_AI_CATALOG = {
 "anthropic/claude-fable-5": {
  "api": "anthropic-messages",
  "baseUrl": "https://api.anthropic.com",
  "compat": {
   "allowedFallbackModels": [
    {
     "cost": {
      "cacheRead": 0.5,
      "cacheWrite": 6.25,
      "input": 5,
      "output": 25
     },
     "model": "claude-opus-4-8",
     "provider": "anthropic"
    },
    {
     "cost": {
      "cacheRead": 0.5,
      "cacheWrite": 6.25,
      "input": 5,
      "output": 25
     },
     "model": "claude-opus-5",
     "provider": "anthropic"
    }
   ],
   "forceAdaptiveThinking": true,
   "supportsMidConvoSystemMessages": true,
   "supportsMidConvoToolChanges": true,
   "supportsStrictTools": true
  },
  "contextWindow": 1000000,
  "cost": {
   "cacheRead": 1,
   "cacheWrite": 12.5,
   "input": 10,
   "output": 50
  },
  "id": "claude-fable-5",
  "input": [
   "text",
   "image"
  ],
  "maxTokens": 128000,
  "name": "Claude Fable 5",
  "promptCache": {
   "long": 3600,
   "short": 300
  },
  "provider": "anthropic",
  "reasoning": true,
  "thinkingLevelMap": {
   "max": "max",
   "off": null,
   "xhigh": "xhigh"
  },
  "type": "chat"
 },
 "anthropic/claude-fable-5-1": {
  "api": "anthropic-messages",
  "baseUrl": "https://api.anthropic.com",
  "compat": {
   "forceAdaptiveThinking": true,
   "supportsMidConvoEffort": true,
   "supportsMidConvoSystemMessages": true,
   "supportsMidConvoToolChanges": true,
   "supportsStrictTools": true
  },
  "contextWindow": 1000000,
  "cost": {
   "cacheRead": 0.25,
   "cacheWrite": 12.5,
   "input": 10,
   "output": 50
  },
  "id": "claude-fable-5-1",
  "input": [
   "text",
   "image"
  ],
  "maxTokens": 128000,
  "name": "Claude Fable 5.1",
  "promptCache": {
   "long": 3600,
   "short": 300
  },
  "provider": "anthropic",
  "reasoning": true,
  "thinkingLevelMap": {
   "max": "max",
   "off": null,
   "xhigh": "xhigh"
  },
  "type": "chat"
 },
 "anthropic/claude-fable-5-2": {
  "api": "anthropic-messages",
  "baseUrl": "https://api.anthropic.com",
  "compat": {
   "allowedFallbackModels": [
    {
     "cost": {
      "cacheRead": 0.5,
      "cacheWrite": 6.25,
      "input": 5,
      "output": 25
     },
     "model": "claude-opus-5",
     "provider": "anthropic"
    }
   ],
   "forceAdaptiveThinking": true,
   "supportsMidConvoEffort": true,
   "supportsMidConvoSystemMessages": true,
   "supportsMidConvoToolChanges": true,
   "supportsStrictTools": true
  },
  "contextWindow": 1000000,
  "cost": {
   "cacheRead": 0.2,
   "cacheWrite": 10,
   "input": 8,
   "output": 40
  },
  "id": "claude-fable-5-2",
  "input": [
   "text",
   "image"
  ],
  "maxTokens": 128000,
  "name": "Claude Fable 5.2",
  "promptCache": {
   "long": 3600,
   "short": 300
  },
  "provider": "anthropic",
  "reasoning": true,
  "thinkingLevelMap": {
   "max": "max",
   "off": null,
   "xhigh": "xhigh"
  },
  "type": "chat"
 },
 "anthropic/claude-haiku-4-5": {
  "api": "anthropic-messages",
  "baseUrl": "https://api.anthropic.com",
  "compat": {
   "supportsStrictTools": true
  },
  "contextWindow": 200000,
  "cost": {
   "cacheRead": 0.1,
   "cacheWrite": 1.25,
   "input": 1,
   "output": 5
  },
  "id": "claude-haiku-4-5",
  "input": [
   "text",
   "image"
  ],
  "maxTokens": 64000,
  "name": "Claude Haiku 4.5 (latest)",
  "promptCache": {
   "long": 3600,
   "short": 300
  },
  "provider": "anthropic",
  "reasoning": true,
  "type": "chat"
 },
 "anthropic/claude-haiku-4-5-20251001": {
  "api": "anthropic-messages",
  "baseUrl": "https://api.anthropic.com",
  "compat": {
   "supportsStrictTools": true
  },
  "contextWindow": 200000,
  "cost": {
   "cacheRead": 0.1,
   "cacheWrite": 1.25,
   "input": 1,
   "output": 5
  },
  "id": "claude-haiku-4-5-20251001",
  "input": [
   "text",
   "image"
  ],
  "maxTokens": 64000,
  "name": "Claude Haiku 4.5",
  "promptCache": {
   "long": 3600,
   "short": 300
  },
  "provider": "anthropic",
  "reasoning": true,
  "type": "chat"
 },
 "anthropic/claude-haiku-5-5": {
  "api": "anthropic-messages",
  "baseUrl": "https://api.anthropic.com",
  "compat": {
   "forceAdaptiveThinking": true,
   "supportsMidConvoEffort": true,
   "supportsMidConvoSystemMessages": true,
   "supportsMidConvoToolChanges": true,
   "supportsStrictTools": true,
   "supportsTemperature": false
  },
  "contextWindow": 1000000,
  "cost": {
   "cacheRead": 0.01,
   "cacheWrite": 0.125,
   "input": 0.1,
   "output": 0.5,
   "tiers": [
    {
     "cacheRead": 0.05,
     "cacheWrite": 0.625,
     "input": 0.5,
     "inputTokensAbove": 100000,
     "output": 2.5
    }
   ]
  },
  "id": "claude-haiku-5-5",
  "input": [
   "text",
   "image"
  ],
  "maxTokens": 128000,
  "name": "Claude Haiku 5.5",
  "promptCache": {
   "long": 3600,
   "short": 300
  },
  "provider": "anthropic",
  "reasoning": true,
  "thinkingLevelMap": {
   "high": "high",
   "low": "low",
   "max": "max",
   "medium": "medium",
   "minimal": null,
   "xhigh": "xhigh"
  },
  "type": "chat"
 },
 "anthropic/claude-opus-4-5": {
  "api": "anthropic-messages",
  "baseUrl": "https://api.anthropic.com",
  "compat": {
   "supportsStrictTools": true
  },
  "contextWindow": 200000,
  "cost": {
   "cacheRead": 0.5,
   "cacheWrite": 6.25,
   "input": 5,
   "output": 25
  },
  "id": "claude-opus-4-5",
  "input": [
   "text",
   "image"
  ],
  "maxTokens": 64000,
  "name": "Claude Opus 4.5 (latest)",
  "promptCache": {
   "long": 3600,
   "short": 300
  },
  "provider": "anthropic",
  "reasoning": true,
  "type": "chat"
 },
 "anthropic/claude-opus-4-5-20251101": {
  "api": "anthropic-messages",
  "baseUrl": "https://api.anthropic.com",
  "compat": {
   "supportsStrictTools": true
  },
  "contextWindow": 200000,
  "cost": {
   "cacheRead": 0.5,
   "cacheWrite": 6.25,
   "input": 5,
   "output": 25
  },
  "id": "claude-opus-4-5-20251101",
  "input": [
   "text",
   "image"
  ],
  "maxTokens": 64000,
  "name": "Claude Opus 4.5",
  "promptCache": {
   "long": 3600,
   "short": 300
  },
  "provider": "anthropic",
  "reasoning": true,
  "type": "chat"
 },
 "anthropic/claude-opus-4-6": {
  "api": "anthropic-messages",
  "baseUrl": "https://api.anthropic.com",
  "compat": {
   "forceAdaptiveThinking": true,
   "supportsStrictTools": true
  },
  "contextWindow": 1000000,
  "cost": {
   "cacheRead": 0.5,
   "cacheWrite": 6.25,
   "input": 5,
   "output": 25
  },
  "id": "claude-opus-4-6",
  "input": [
   "text",
   "image"
  ],
  "maxTokens": 128000,
  "name": "Claude Opus 4.6",
  "promptCache": {
   "long": 3600,
   "short": 300
  },
  "provider": "anthropic",
  "reasoning": true,
  "thinkingLevelMap": {
   "max": "max"
  },
  "type": "chat"
 },
 "anthropic/claude-opus-4-7": {
  "api": "anthropic-messages",
  "baseUrl": "https://api.anthropic.com",
  "compat": {
   "forceAdaptiveThinking": true,
   "supportsStrictTools": true,
   "supportsTemperature": false
  },
  "contextWindow": 1000000,
  "cost": {
   "cacheRead": 0.5,
   "cacheWrite": 6.25,
   "input": 5,
   "output": 25
  },
  "id": "claude-opus-4-7",
  "input": [
   "text",
   "image"
  ],
  "maxTokens": 128000,
  "name": "Claude Opus 4.7",
  "promptCache": {
   "long": 3600,
   "short": 300
  },
  "provider": "anthropic",
  "reasoning": true,
  "thinkingLevelMap": {
   "max": "max",
   "xhigh": "xhigh"
  },
  "type": "chat"
 },
 "anthropic/claude-opus-4-8": {
  "api": "anthropic-messages",
  "baseUrl": "https://api.anthropic.com",
  "compat": {
   "forceAdaptiveThinking": true,
   "supportsMidConvoSystemMessages": true,
   "supportsMidConvoToolChanges": true,
   "supportsStrictTools": true,
   "supportsTemperature": false
  },
  "contextWindow": 1000000,
  "cost": {
   "cacheRead": 0.5,
   "cacheWrite": 6.25,
   "input": 5,
   "output": 25
  },
  "id": "claude-opus-4-8",
  "input": [
   "text",
   "image"
  ],
  "maxTokens": 128000,
  "name": "Claude Opus 4.8",
  "promptCache": {
   "long": 3600,
   "short": 300
  },
  "provider": "anthropic",
  "reasoning": true,
  "thinkingLevelMap": {
   "max": "max",
   "xhigh": "xhigh"
  },
  "type": "chat"
 },
 "anthropic/claude-opus-5": {
  "api": "anthropic-messages",
  "baseUrl": "https://api.anthropic.com",
  "compat": {
   "forceAdaptiveThinking": true,
   "supportsMidConvoEffort": true,
   "supportsMidConvoSystemMessages": true,
   "supportsMidConvoToolChanges": true,
   "supportsStrictTools": true,
   "supportsTemperature": false
  },
  "contextWindow": 1000000,
  "cost": {
   "cacheRead": 0.5,
   "cacheWrite": 6.25,
   "input": 5,
   "output": 25
  },
  "id": "claude-opus-5",
  "input": [
   "text",
   "image"
  ],
  "maxTokens": 128000,
  "name": "Claude Opus 5",
  "promptCache": {
   "long": 3600,
   "short": 300
  },
  "provider": "anthropic",
  "reasoning": true,
  "thinkingLevelMap": {
   "max": "max",
   "xhigh": "xhigh"
  },
  "type": "chat"
 },
 "anthropic/claude-opus-5-5": {
  "api": "anthropic-messages",
  "baseUrl": "https://api.anthropic.com",
  "compat": {
   "forceAdaptiveThinking": true,
   "supportsMidConvoEffort": true,
   "supportsMidConvoSystemMessages": true,
   "supportsMidConvoToolChanges": true,
   "supportsStrictTools": true,
   "supportsTemperature": false
  },
  "contextWindow": 1000000,
  "cost": {
   "cacheRead": 0.2,
   "cacheWrite": 5,
   "input": 4,
   "output": 20
  },
  "id": "claude-opus-5-5",
  "input": [
   "text",
   "image"
  ],
  "maxTokens": 128000,
  "name": "Claude Opus 5.5",
  "promptCache": {
   "long": 3600,
   "short": 300
  },
  "provider": "anthropic",
  "reasoning": true,
  "thinkingLevelMap": {
   "high": "high",
   "low": "low",
   "max": "max",
   "medium": "medium",
   "minimal": null,
   "off": null,
   "xhigh": "xhigh"
  },
  "type": "chat"
 },
 "anthropic/claude-sonnet-4-6": {
  "api": "anthropic-messages",
  "baseUrl": "https://api.anthropic.com",
  "compat": {
   "forceAdaptiveThinking": true,
   "supportsStrictTools": true
  },
  "contextWindow": 1000000,
  "cost": {
   "cacheRead": 0.3,
   "cacheWrite": 3.75,
   "input": 3,
   "output": 15
  },
  "id": "claude-sonnet-4-6",
  "input": [
   "text",
   "image"
  ],
  "maxTokens": 128000,
  "name": "Claude Sonnet 4.6",
  "promptCache": {
   "long": 3600,
   "short": 300
  },
  "provider": "anthropic",
  "reasoning": true,
  "thinkingLevelMap": {
   "max": "max"
  },
  "type": "chat"
 },
 "anthropic/claude-sonnet-5": {
  "api": "anthropic-messages",
  "baseUrl": "https://api.anthropic.com",
  "compat": {
   "forceAdaptiveThinking": true,
   "supportsStrictTools": true,
   "supportsTemperature": false
  },
  "contextWindow": 1000000,
  "cost": {
   "cacheRead": 0.2,
   "cacheWrite": 2.5,
   "input": 2,
   "output": 10
  },
  "id": "claude-sonnet-5",
  "input": [
   "text",
   "image"
  ],
  "maxTokens": 128000,
  "name": "Claude Sonnet 5",
  "promptCache": {
   "long": 3600,
   "short": 300
  },
  "provider": "anthropic",
  "reasoning": true,
  "thinkingLevelMap": {
   "max": "max",
   "xhigh": "xhigh"
  },
  "type": "chat"
 },
 "anthropic/claude-sonnet-5-5": {
  "api": "anthropic-messages",
  "baseUrl": "https://api.anthropic.com",
  "compat": {
   "forceAdaptiveThinking": true,
   "supportsMidConvoEffort": true,
   "supportsMidConvoSystemMessages": true,
   "supportsMidConvoToolChanges": true,
   "supportsStrictTools": true,
   "supportsTemperature": false
  },
  "contextWindow": 1000000,
  "cost": {
   "cacheRead": 0.1,
   "cacheWrite": 2.5,
   "input": 2,
   "output": 10
  },
  "id": "claude-sonnet-5-5",
  "input": [
   "text",
   "image"
  ],
  "maxTokens": 128000,
  "name": "Claude Sonnet 5.5",
  "promptCache": {
   "long": 3600,
   "short": 300
  },
  "provider": "anthropic",
  "reasoning": true,
  "thinkingLevelMap": {
   "high": "high",
   "low": "low",
   "max": "max",
   "medium": "medium",
   "minimal": null,
   "off": null,
   "xhigh": "xhigh"
  },
  "type": "chat"
 },
 "openai/chat-latest": {
  "api": "openai-responses",
  "baseUrl": "https://api.openai.com/v1",
  "compat": {
   "supportsStrictMode": true
  },
  "contextWindow": 400000,
  "cost": {
   "cacheRead": 0.5,
   "cacheWrite": 0,
   "input": 5,
   "output": 30
  },
  "id": "chat-latest",
  "input": [
   "text",
   "image"
  ],
  "maxTokens": 128000,
  "name": "Chat Latest",
  "provider": "openai",
  "reasoning": true,
  "type": "chat"
 },
 "openai/gpt-4.1": {
  "api": "openai-responses",
  "baseUrl": "https://api.openai.com/v1",
  "compat": {
   "supportsStrictMode": true
  },
  "contextWindow": 1047576,
  "cost": {
   "cacheRead": 0.5,
   "cacheWrite": 0,
   "input": 2,
   "output": 8
  },
  "id": "gpt-4.1",
  "input": [
   "text",
   "image"
  ],
  "maxTokens": 32768,
  "name": "GPT-4.1",
  "provider": "openai",
  "reasoning": false,
  "type": "chat"
 },
 "openai/gpt-4.1-mini": {
  "api": "openai-responses",
  "baseUrl": "https://api.openai.com/v1",
  "compat": {
   "supportsStrictMode": true
  },
  "contextWindow": 1047576,
  "cost": {
   "cacheRead": 0.1,
   "cacheWrite": 0,
   "input": 0.4,
   "output": 1.6
  },
  "id": "gpt-4.1-mini",
  "input": [
   "text",
   "image"
  ],
  "maxTokens": 32768,
  "name": "GPT-4.1 mini",
  "provider": "openai",
  "reasoning": false,
  "type": "chat"
 },
 "openai/gpt-4o": {
  "api": "openai-responses",
  "baseUrl": "https://api.openai.com/v1",
  "compat": {
   "supportsStrictMode": true
  },
  "contextWindow": 128000,
  "cost": {
   "cacheRead": 1.25,
   "cacheWrite": 0,
   "input": 2.5,
   "output": 10
  },
  "id": "gpt-4o",
  "input": [
   "text",
   "image"
  ],
  "maxTokens": 16384,
  "name": "GPT-4o",
  "provider": "openai",
  "reasoning": false,
  "type": "chat"
 },
 "openai/gpt-4o-2024-08-06": {
  "api": "openai-responses",
  "baseUrl": "https://api.openai.com/v1",
  "compat": {
   "supportsStrictMode": true
  },
  "contextWindow": 128000,
  "cost": {
   "cacheRead": 1.25,
   "cacheWrite": 0,
   "input": 2.5,
   "output": 10
  },
  "id": "gpt-4o-2024-08-06",
  "input": [
   "text",
   "image"
  ],
  "maxTokens": 16384,
  "name": "GPT-4o (2024-08-06)",
  "provider": "openai",
  "reasoning": false,
  "type": "chat"
 },
 "openai/gpt-4o-2024-11-20": {
  "api": "openai-responses",
  "baseUrl": "https://api.openai.com/v1",
  "compat": {
   "supportsStrictMode": true
  },
  "contextWindow": 128000,
  "cost": {
   "cacheRead": 1.25,
   "cacheWrite": 0,
   "input": 2.5,
   "output": 10
  },
  "id": "gpt-4o-2024-11-20",
  "input": [
   "text",
   "image"
  ],
  "maxTokens": 16384,
  "name": "GPT-4o (2024-11-20)",
  "provider": "openai",
  "reasoning": false,
  "type": "chat"
 },
 "openai/gpt-4o-mini": {
  "api": "openai-responses",
  "baseUrl": "https://api.openai.com/v1",
  "compat": {
   "supportsStrictMode": true
  },
  "contextWindow": 128000,
  "cost": {
   "cacheRead": 0.075,
   "cacheWrite": 0,
   "input": 0.15,
   "output": 0.6
  },
  "id": "gpt-4o-mini",
  "input": [
   "text",
   "image"
  ],
  "maxTokens": 16384,
  "name": "GPT-4o mini",
  "provider": "openai",
  "reasoning": false,
  "type": "chat"
 },
 "openai/gpt-5": {
  "api": "openai-responses",
  "baseUrl": "https://api.openai.com/v1",
  "compat": {
   "supportsOpenAIGrammarTools": true,
   "supportsStrictMode": true
  },
  "contextWindow": 400000,
  "cost": {
   "cacheRead": 0.125,
   "cacheWrite": 0,
   "input": 1.25,
   "output": 10
  },
  "id": "gpt-5",
  "input": [
   "text",
   "image"
  ],
  "maxTokens": 128000,
  "name": "GPT-5",
  "provider": "openai",
  "reasoning": true,
  "thinkingLevelMap": {
   "high": "high",
   "low": "low",
   "max": null,
   "medium": "medium",
   "minimal": "minimal",
   "off": null,
   "xhigh": null
  },
  "type": "chat"
 },
 "openai/gpt-5-mini": {
  "api": "openai-responses",
  "baseUrl": "https://api.openai.com/v1",
  "compat": {
   "supportsOpenAIGrammarTools": true,
   "supportsStrictMode": true
  },
  "contextWindow": 400000,
  "cost": {
   "cacheRead": 0.025,
   "cacheWrite": 0,
   "input": 0.25,
   "output": 2
  },
  "id": "gpt-5-mini",
  "input": [
   "text",
   "image"
  ],
  "maxTokens": 128000,
  "name": "GPT-5 Mini",
  "provider": "openai",
  "reasoning": true,
  "thinkingLevelMap": {
   "high": "high",
   "low": "low",
   "max": null,
   "medium": "medium",
   "minimal": "minimal",
   "off": null,
   "xhigh": null
  },
  "type": "chat"
 },
 "openai/gpt-5-nano": {
  "api": "openai-responses",
  "baseUrl": "https://api.openai.com/v1",
  "compat": {
   "supportsOpenAIGrammarTools": true,
   "supportsStrictMode": true
  },
  "contextWindow": 400000,
  "cost": {
   "cacheRead": 0.005,
   "cacheWrite": 0,
   "input": 0.05,
   "output": 0.4
  },
  "id": "gpt-5-nano",
  "input": [
   "text",
   "image"
  ],
  "maxTokens": 128000,
  "name": "GPT-5 Nano",
  "provider": "openai",
  "reasoning": true,
  "thinkingLevelMap": {
   "high": "high",
   "low": "low",
   "max": null,
   "medium": "medium",
   "minimal": "minimal",
   "off": null,
   "xhigh": null
  },
  "type": "chat"
 },
 "openai/gpt-5-pro": {
  "api": "openai-responses",
  "baseUrl": "https://api.openai.com/v1",
  "compat": {
   "supportsOpenAIGrammarTools": true,
   "supportsStrictMode": true
  },
  "contextWindow": 400000,
  "cost": {
   "cacheRead": 0,
   "cacheWrite": 0,
   "input": 15,
   "output": 120
  },
  "id": "gpt-5-pro",
  "input": [
   "text",
   "image"
  ],
  "maxTokens": 128000,
  "name": "GPT-5 Pro",
  "provider": "openai",
  "reasoning": true,
  "thinkingLevelMap": {
   "high": "high",
   "low": null,
   "max": null,
   "medium": null,
   "minimal": null,
   "off": null,
   "xhigh": null
  },
  "type": "chat"
 },
 "openai/gpt-5.1": {
  "api": "openai-responses",
  "baseUrl": "https://api.openai.com/v1",
  "compat": {
   "supportsOpenAIGrammarTools": true,
   "supportsStrictMode": true
  },
  "contextWindow": 400000,
  "cost": {
   "cacheRead": 0.125,
   "cacheWrite": 0,
   "input": 1.25,
   "output": 10
  },
  "id": "gpt-5.1",
  "input": [
   "text",
   "image"
  ],
  "maxTokens": 128000,
  "name": "GPT-5.1",
  "provider": "openai",
  "reasoning": true,
  "thinkingLevelMap": {
   "high": "high",
   "low": "low",
   "max": null,
   "medium": "medium",
   "minimal": null,
   "off": "none",
   "xhigh": null
  },
  "type": "chat"
 },
 "openai/gpt-5.2": {
  "api": "openai-responses",
  "baseUrl": "https://api.openai.com/v1",
  "compat": {
   "supportsOpenAIGrammarTools": true,
   "supportsStrictMode": true
  },
  "contextWindow": 400000,
  "cost": {
   "cacheRead": 0.175,
   "cacheWrite": 0,
   "input": 1.75,
   "output": 14
  },
  "id": "gpt-5.2",
  "input": [
   "text",
   "image"
  ],
  "maxTokens": 128000,
  "name": "GPT-5.2",
  "provider": "openai",
  "reasoning": true,
  "thinkingLevelMap": {
   "high": "high",
   "low": "low",
   "max": null,
   "medium": "medium",
   "minimal": null,
   "off": "none",
   "xhigh": "xhigh"
  },
  "type": "chat"
 },
 "openai/gpt-5.2-pro": {
  "api": "openai-responses",
  "baseUrl": "https://api.openai.com/v1",
  "compat": {
   "supportsOpenAIGrammarTools": true,
   "supportsStrictMode": true
  },
  "contextWindow": 400000,
  "cost": {
   "cacheRead": 0,
   "cacheWrite": 0,
   "input": 21,
   "output": 168
  },
  "id": "gpt-5.2-pro",
  "input": [
   "text",
   "image"
  ],
  "maxTokens": 128000,
  "name": "GPT-5.2 Pro",
  "provider": "openai",
  "reasoning": true,
  "thinkingLevelMap": {
   "high": "high",
   "low": null,
   "max": null,
   "medium": "medium",
   "minimal": null,
   "off": null,
   "xhigh": "xhigh"
  },
  "type": "chat"
 },
 "openai/gpt-5.3-codex": {
  "api": "openai-responses",
  "baseUrl": "https://api.openai.com/v1",
  "compat": {
   "supportsOpenAIGrammarTools": true,
   "supportsStrictMode": true
  },
  "contextWindow": 400000,
  "cost": {
   "cacheRead": 0.175,
   "cacheWrite": 0,
   "input": 1.75,
   "output": 14
  },
  "id": "gpt-5.3-codex",
  "input": [
   "text",
   "image"
  ],
  "maxTokens": 128000,
  "name": "GPT-5.3 Codex",
  "provider": "openai",
  "reasoning": true,
  "thinkingLevelMap": {
   "high": "high",
   "low": "low",
   "max": null,
   "medium": "medium",
   "minimal": null,
   "off": "none",
   "xhigh": "xhigh"
  },
  "type": "chat"
 },
 "openai/gpt-5.4": {
  "api": "openai-responses",
  "baseUrl": "https://api.openai.com/v1",
  "compat": {
   "supportsMidConvoSystemMessages": true,
   "supportsOpenAIGrammarTools": true,
   "supportsStrictMode": true
  },
  "contextWindow": 272000,
  "cost": {
   "cacheRead": 0.25,
   "cacheWrite": 0,
   "input": 2.5,
   "output": 15,
   "tiers": [
    {
     "cacheRead": 0.5,
     "cacheWrite": 0,
     "input": 5,
     "inputTokensAbove": 272000,
     "output": 22.5
    }
   ]
  },
  "id": "gpt-5.4",
  "input": [
   "text",
   "image"
  ],
  "maxTokens": 128000,
  "name": "GPT-5.4",
  "provider": "openai",
  "reasoning": true,
  "thinkingLevelMap": {
   "high": "high",
   "low": "low",
   "max": null,
   "medium": "medium",
   "minimal": null,
   "off": "none",
   "xhigh": "xhigh"
  },
  "type": "chat"
 },
 "openai/gpt-5.4-mini": {
  "api": "openai-responses",
  "baseUrl": "https://api.openai.com/v1",
  "compat": {
   "supportsMidConvoSystemMessages": true,
   "supportsOpenAIGrammarTools": true,
   "supportsStrictMode": true
  },
  "contextWindow": 400000,
  "cost": {
   "cacheRead": 0.075,
   "cacheWrite": 0,
   "input": 0.75,
   "output": 4.5
  },
  "id": "gpt-5.4-mini",
  "input": [
   "text",
   "image"
  ],
  "maxTokens": 128000,
  "name": "GPT-5.4 mini",
  "provider": "openai",
  "reasoning": true,
  "thinkingLevelMap": {
   "high": "high",
   "low": "low",
   "max": null,
   "medium": "medium",
   "minimal": null,
   "off": "none",
   "xhigh": "xhigh"
  },
  "type": "chat"
 },
 "openai/gpt-5.4-nano": {
  "api": "openai-responses",
  "baseUrl": "https://api.openai.com/v1",
  "compat": {
   "supportsOpenAIGrammarTools": true,
   "supportsStrictMode": true
  },
  "contextWindow": 400000,
  "cost": {
   "cacheRead": 0.02,
   "cacheWrite": 0,
   "input": 0.2,
   "output": 1.25
  },
  "id": "gpt-5.4-nano",
  "input": [
   "text",
   "image"
  ],
  "maxTokens": 128000,
  "name": "GPT-5.4 nano",
  "provider": "openai",
  "reasoning": true,
  "thinkingLevelMap": {
   "high": "high",
   "low": "low",
   "max": null,
   "medium": "medium",
   "minimal": null,
   "off": "none",
   "xhigh": "xhigh"
  },
  "type": "chat"
 },
 "openai/gpt-5.4-pro": {
  "api": "openai-responses",
  "baseUrl": "https://api.openai.com/v1",
  "compat": {
   "supportsMidConvoSystemMessages": true,
   "supportsOpenAIGrammarTools": true,
   "supportsStrictMode": true
  },
  "contextWindow": 1050000,
  "cost": {
   "cacheRead": 0,
   "cacheWrite": 0,
   "input": 30,
   "output": 180,
   "tiers": [
    {
     "cacheRead": 0,
     "cacheWrite": 0,
     "input": 60,
     "inputTokensAbove": 272000,
     "output": 270
    }
   ]
  },
  "id": "gpt-5.4-pro",
  "input": [
   "text",
   "image"
  ],
  "maxTokens": 128000,
  "name": "GPT-5.4 Pro",
  "provider": "openai",
  "reasoning": true,
  "thinkingLevelMap": {
   "high": "high",
   "low": null,
   "max": null,
   "medium": "medium",
   "minimal": null,
   "off": null,
   "xhigh": "xhigh"
  },
  "type": "chat"
 },
 "openai/gpt-5.5": {
  "api": "openai-responses",
  "baseUrl": "https://api.openai.com/v1",
  "compat": {
   "supportsMidConvoSystemMessages": true,
   "supportsOpenAIGrammarTools": true,
   "supportsStrictMode": true
  },
  "contextWindow": 272000,
  "cost": {
   "cacheRead": 0.5,
   "cacheWrite": 0,
   "input": 5,
   "output": 30,
   "tiers": [
    {
     "cacheRead": 1,
     "cacheWrite": 0,
     "input": 10,
     "inputTokensAbove": 272000,
     "output": 45
    }
   ]
  },
  "id": "gpt-5.5",
  "input": [
   "text",
   "image"
  ],
  "maxTokens": 128000,
  "name": "GPT-5.5",
  "provider": "openai",
  "reasoning": true,
  "thinkingLevelMap": {
   "high": "high",
   "low": "low",
   "max": null,
   "medium": "medium",
   "minimal": null,
   "off": "none",
   "xhigh": "xhigh"
  },
  "type": "chat"
 },
 "openai/gpt-5.5-pro": {
  "api": "openai-responses",
  "baseUrl": "https://api.openai.com/v1",
  "compat": {
   "supportsOpenAIGrammarTools": true,
   "supportsStrictMode": true
  },
  "contextWindow": 1050000,
  "cost": {
   "cacheRead": 0,
   "cacheWrite": 0,
   "input": 30,
   "output": 180,
   "tiers": [
    {
     "cacheRead": 0,
     "cacheWrite": 0,
     "input": 60,
     "inputTokensAbove": 272000,
     "output": 270
    }
   ]
  },
  "id": "gpt-5.5-pro",
  "input": [
   "text",
   "image"
  ],
  "maxTokens": 128000,
  "name": "GPT-5.5 Pro",
  "provider": "openai",
  "reasoning": true,
  "thinkingLevelMap": {
   "high": "high",
   "low": null,
   "max": null,
   "medium": "medium",
   "minimal": null,
   "off": null,
   "xhigh": "xhigh"
  },
  "type": "chat"
 },
 "openai/gpt-5.6-cyber": {
  "api": "openai-responses",
  "baseUrl": "https://api.openai.com/v1",
  "compat": {
   "supportsExplicitPromptCacheMode": true,
   "supportsOpenAIGrammarTools": true,
   "supportsStrictMode": true
  },
  "contextWindow": 400000,
  "cost": {
   "cacheRead": 1.25,
   "cacheWrite": 15.625,
   "input": 12.5,
   "output": 75
  },
  "id": "gpt-5.6-cyber",
  "input": [
   "text",
   "image"
  ],
  "maxTokens": 128000,
  "name": "GPT-5.6 Cyber",
  "provider": "openai",
  "reasoning": true,
  "thinkingLevelMap": {
   "high": "high",
   "low": "low",
   "max": "max",
   "medium": "medium",
   "minimal": null,
   "off": null,
   "xhigh": "xhigh"
  },
  "type": "chat"
 },
 "openai/gpt-5.6-luna": {
  "api": "openai-responses",
  "baseUrl": "https://api.openai.com/v1",
  "compat": {
   "supportsAdditionalTools": true,
   "supportsExplicitPromptCacheMode": true,
   "supportsMidConvoSystemMessages": true,
   "supportsOpenAIGrammarTools": true,
   "supportsStrictMode": true,
   "supportsToolSearch": true
  },
  "contextWindow": 272000,
  "cost": {
   "cacheRead": 0.02,
   "cacheWrite": 0.25,
   "input": 0.2,
   "output": 1.2,
   "tiers": [
    {
     "cacheRead": 0.04,
     "cacheWrite": 0.5,
     "input": 0.4,
     "inputTokensAbove": 272000,
     "output": 1.8
    }
   ]
  },
  "id": "gpt-5.6-luna",
  "input": [
   "text",
   "image"
  ],
  "maxTokens": 128000,
  "name": "GPT-5.6 Luna",
  "provider": "openai",
  "reasoning": true,
  "thinkingLevelMap": {
   "high": "high",
   "low": "low",
   "max": "max",
   "medium": "medium",
   "minimal": null,
   "off": "none",
   "xhigh": "xhigh"
  },
  "type": "chat"
 },
 "openai/gpt-5.6-sol": {
  "api": "openai-responses",
  "baseUrl": "https://api.openai.com/v1",
  "compat": {
   "supportsAdditionalTools": true,
   "supportsExplicitPromptCacheMode": true,
   "supportsMidConvoSystemMessages": true,
   "supportsOpenAIGrammarTools": true,
   "supportsStrictMode": true,
   "supportsToolSearch": true
  },
  "contextWindow": 272000,
  "cost": {
   "cacheRead": 0.4,
   "cacheWrite": 5,
   "input": 4,
   "output": 20,
   "tiers": [
    {
     "cacheRead": 0.8,
     "cacheWrite": 10,
     "input": 8,
     "inputTokensAbove": 272000,
     "output": 30
    }
   ]
  },
  "id": "gpt-5.6-sol",
  "input": [
   "text",
   "image"
  ],
  "maxTokens": 128000,
  "name": "GPT-5.6 Sol",
  "provider": "openai",
  "reasoning": true,
  "thinkingLevelMap": {
   "high": "high",
   "low": "low",
   "max": "max",
   "medium": "medium",
   "minimal": null,
   "off": "none",
   "xhigh": "xhigh"
  },
  "type": "chat"
 },
 "openai/gpt-5.6-terra": {
  "api": "openai-responses",
  "baseUrl": "https://api.openai.com/v1",
  "compat": {
   "supportsAdditionalTools": true,
   "supportsExplicitPromptCacheMode": true,
   "supportsMidConvoSystemMessages": true,
   "supportsOpenAIGrammarTools": true,
   "supportsStrictMode": true,
   "supportsToolSearch": true
  },
  "contextWindow": 272000,
  "cost": {
   "cacheRead": 0.2,
   "cacheWrite": 2.5,
   "input": 2,
   "output": 12,
   "tiers": [
    {
     "cacheRead": 0.4,
     "cacheWrite": 5,
     "input": 4,
     "inputTokensAbove": 272000,
     "output": 18
    }
   ]
  },
  "id": "gpt-5.6-terra",
  "input": [
   "text",
   "image"
  ],
  "maxTokens": 128000,
  "name": "GPT-5.6 Terra",
  "provider": "openai",
  "reasoning": true,
  "thinkingLevelMap": {
   "high": "high",
   "low": "low",
   "max": "max",
   "medium": "medium",
   "minimal": null,
   "off": "none",
   "xhigh": "xhigh"
  },
  "type": "chat"
 },
 "openai/gpt-6-astra": {
  "api": "openai-responses",
  "baseUrl": "https://api.openai.com/v1",
  "compat": {
   "supportsAdditionalTools": true,
   "supportsExplicitPromptCacheMode": true,
   "supportsMidConvoEffort": true,
   "supportsMidConvoSystemMessages": true,
   "supportsOpenAIGrammarTools": true,
   "supportsStrictMode": true,
   "supportsToolSearch": true
  },
  "contextWindow": 272000,
  "cost": {
   "cacheRead": 1,
   "cacheWrite": 12.5,
   "input": 10,
   "output": 50,
   "tiers": [
    {
     "cacheRead": 2,
     "cacheWrite": 25,
     "input": 20,
     "inputTokensAbove": 272000,
     "output": 75
    }
   ]
  },
  "id": "gpt-6-astra",
  "input": [
   "text",
   "image"
  ],
  "maxTokens": 128000,
  "name": "GPT-6 Astra",
  "provider": "openai",
  "reasoning": true,
  "thinkingLevelMap": {
   "high": "high",
   "low": "low",
   "max": "max",
   "medium": "medium",
   "minimal": null,
   "off": null,
   "xhigh": "xhigh"
  },
  "type": "chat"
 },
 "openai/gpt-6-astra-healthcare": {
  "api": "openai-responses",
  "baseUrl": "https://api.openai.com/v1",
  "compat": {
   "supportsOpenAIGrammarTools": true,
   "supportsStrictMode": true
  },
  "contextWindow": 1050000,
  "cost": {
   "cacheRead": 1,
   "cacheWrite": 0,
   "input": 10,
   "output": 50,
   "tiers": [
    {
     "cacheRead": 2,
     "cacheWrite": 0,
     "input": 20,
     "inputTokensAbove": 272000,
     "output": 75
    }
   ]
  },
  "id": "gpt-6-astra-healthcare",
  "input": [
   "text",
   "image"
  ],
  "maxTokens": 128000,
  "name": "GPT-6 Astra Healthcare",
  "provider": "openai",
  "reasoning": true,
  "thinkingLevelMap": {
   "high": "high",
   "low": "low",
   "max": "max",
   "medium": "medium",
   "minimal": null,
   "off": null,
   "xhigh": "xhigh"
  },
  "type": "chat"
 },
 "openai/gpt-6-cyber": {
  "api": "openai-responses",
  "baseUrl": "https://api.openai.com/v1",
  "compat": {
   "supportsExplicitPromptCacheMode": true,
   "supportsOpenAIGrammarTools": true,
   "supportsStrictMode": true
  },
  "contextWindow": 1050000,
  "cost": {
   "cacheRead": 2,
   "cacheWrite": 25,
   "input": 20,
   "output": 100,
   "tiers": [
    {
     "cacheRead": 4,
     "cacheWrite": 50,
     "input": 40,
     "inputTokensAbove": 272000,
     "output": 150
    }
   ]
  },
  "id": "gpt-6-cyber",
  "input": [
   "text",
   "image"
  ],
  "maxTokens": 128000,
  "name": "GPT-6 Cyber",
  "provider": "openai",
  "reasoning": true,
  "thinkingLevelMap": {
   "high": "high",
   "low": "low",
   "max": "max",
   "medium": "medium",
   "minimal": null,
   "off": null,
   "xhigh": "xhigh"
  },
  "type": "chat"
 },
 "openai/gpt-6-luna": {
  "api": "openai-responses",
  "baseUrl": "https://api.openai.com/v1",
  "compat": {
   "supportsAdditionalTools": true,
   "supportsExplicitPromptCacheMode": true,
   "supportsMidConvoEffort": true,
   "supportsMidConvoSystemMessages": true,
   "supportsOpenAIGrammarTools": true,
   "supportsStrictMode": true,
   "supportsToolSearch": true
  },
  "contextWindow": 272000,
  "cost": {
   "cacheRead": 0.01,
   "cacheWrite": 0.125,
   "input": 0.1,
   "output": 0.5,
   "tiers": [
    {
     "cacheRead": 0.02,
     "cacheWrite": 0.25,
     "input": 0.2,
     "inputTokensAbove": 272000,
     "output": 0.75
    }
   ]
  },
  "id": "gpt-6-luna",
  "input": [
   "text",
   "image"
  ],
  "maxTokens": 128000,
  "name": "GPT-6 Luna",
  "provider": "openai",
  "reasoning": true,
  "thinkingLevelMap": {
   "high": "high",
   "low": "low",
   "max": "max",
   "medium": "medium",
   "minimal": null,
   "off": "none",
   "xhigh": "xhigh"
  },
  "type": "chat"
 },
 "openai/gpt-6-sol": {
  "api": "openai-responses",
  "baseUrl": "https://api.openai.com/v1",
  "compat": {
   "supportsAdditionalTools": true,
   "supportsExplicitPromptCacheMode": true,
   "supportsMidConvoEffort": true,
   "supportsMidConvoSystemMessages": true,
   "supportsOpenAIGrammarTools": true,
   "supportsStrictMode": true,
   "supportsToolSearch": true
  },
  "contextWindow": 272000,
  "cost": {
   "cacheRead": 0.2,
   "cacheWrite": 2.5,
   "input": 2,
   "output": 10,
   "tiers": [
    {
     "cacheRead": 0.4,
     "cacheWrite": 5,
     "input": 4,
     "inputTokensAbove": 272000,
     "output": 15
    }
   ]
  },
  "id": "gpt-6-sol",
  "input": [
   "text",
   "image"
  ],
  "maxTokens": 128000,
  "name": "GPT-6 Sol",
  "provider": "openai",
  "reasoning": true,
  "thinkingLevelMap": {
   "high": "high",
   "low": "low",
   "max": "max",
   "medium": "medium",
   "minimal": null,
   "off": "none",
   "xhigh": "xhigh"
  },
  "type": "chat"
 },
 "openai/gpt-6.1-sol": {
  "api": "openai-responses",
  "baseUrl": "https://api.openai.com/v1",
  "compat": {
   "supportsAdditionalTools": true,
   "supportsExplicitPromptCacheMode": true,
   "supportsMidConvoEffort": true,
   "supportsMidConvoSystemMessages": true,
   "supportsOpenAIGrammarTools": true,
   "supportsStrictMode": true,
   "supportsToolSearch": true
  },
  "contextWindow": 272000,
  "cost": {
   "cacheRead": 0.1,
   "cacheWrite": 2.5,
   "input": 2,
   "output": 10,
   "tiers": [
    {
     "cacheRead": 0.2,
     "cacheWrite": 5,
     "input": 4,
     "inputTokensAbove": 272000,
     "output": 15
    }
   ]
  },
  "id": "gpt-6.1-sol",
  "input": [
   "text",
   "image"
  ],
  "maxTokens": 128000,
  "name": "GPT-6.1 Sol",
  "provider": "openai",
  "reasoning": true,
  "thinkingLevelMap": {
   "high": "high",
   "low": "low",
   "max": "max",
   "medium": "medium",
   "minimal": null,
   "off": null,
   "xhigh": "xhigh"
  },
  "type": "chat"
 },
 "openai/gpt-6.1-sol-healthcare": {
  "api": "openai-responses",
  "baseUrl": "https://api.openai.com/v1",
  "compat": {
   "supportsOpenAIGrammarTools": true,
   "supportsStrictMode": true
  },
  "contextWindow": 1050000,
  "cost": {
   "cacheRead": 0.1,
   "cacheWrite": 0,
   "input": 2,
   "output": 10,
   "tiers": [
    {
     "cacheRead": 0.2,
     "cacheWrite": 0,
     "input": 4,
     "inputTokensAbove": 272000,
     "output": 15
    }
   ]
  },
  "id": "gpt-6.1-sol-healthcare",
  "input": [
   "text",
   "image"
  ],
  "maxTokens": 128000,
  "name": "GPT-6.1 Sol Healthcare",
  "provider": "openai",
  "reasoning": true,
  "thinkingLevelMap": {
   "high": "high",
   "low": "low",
   "max": "max",
   "medium": "medium",
   "minimal": null,
   "off": null,
   "xhigh": "xhigh"
  },
  "type": "chat"
 },
 "openai/gpt-6.1-terra": {
  "api": "openai-responses",
  "baseUrl": "https://api.openai.com/v1",
  "compat": {
   "supportsAdditionalTools": true,
   "supportsExplicitPromptCacheMode": true,
   "supportsMidConvoEffort": true,
   "supportsMidConvoSystemMessages": true,
   "supportsOpenAIGrammarTools": true,
   "supportsStrictMode": true,
   "supportsToolSearch": true
  },
  "contextWindow": 272000,
  "cost": {
   "cacheRead": 0.05,
   "cacheWrite": 1.25,
   "input": 1,
   "output": 5,
   "tiers": [
    {
     "cacheRead": 0.1,
     "cacheWrite": 2.5,
     "input": 2,
     "inputTokensAbove": 272000,
     "output": 7.5
    }
   ]
  },
  "id": "gpt-6.1-terra",
  "input": [
   "text",
   "image"
  ],
  "maxTokens": 128000,
  "name": "GPT-6.1 Terra",
  "provider": "openai",
  "reasoning": true,
  "thinkingLevelMap": {
   "high": "high",
   "low": "low",
   "max": "max",
   "medium": "medium",
   "minimal": null,
   "off": "none",
   "xhigh": "xhigh"
  },
  "type": "chat"
 },
 "openai/gpt-6.2-astra": {
  "api": "openai-responses",
  "baseUrl": "https://api.openai.com/v1",
  "compat": {
   "supportsAdditionalTools": true,
   "supportsExplicitPromptCacheMode": true,
   "supportsMidConvoEffort": true,
   "supportsMidConvoSystemMessages": true,
   "supportsOpenAIGrammarTools": true,
   "supportsStrictMode": true,
   "supportsToolSearch": true
  },
  "contextWindow": 272000,
  "cost": {
   "cacheRead": 0.4,
   "cacheWrite": 10,
   "input": 8,
   "output": 40,
   "tiers": [
    {
     "cacheRead": 0.8,
     "cacheWrite": 20,
     "input": 16,
     "inputTokensAbove": 272000,
     "output": 60
    }
   ]
  },
  "id": "gpt-6.2-astra",
  "input": [
   "text",
   "image"
  ],
  "maxTokens": 128000,
  "name": "GPT-6.2 Astra",
  "provider": "openai",
  "reasoning": true,
  "thinkingLevelMap": {
   "high": "high",
   "low": "low",
   "max": "max",
   "medium": "medium",
   "minimal": null,
   "off": null,
   "xhigh": "xhigh"
  },
  "type": "chat"
 },
 "openai/gpt-6.2-astra-healthcare": {
  "api": "openai-responses",
  "baseUrl": "https://api.openai.com/v1",
  "compat": {
   "supportsExplicitPromptCacheMode": true,
   "supportsOpenAIGrammarTools": true,
   "supportsStrictMode": true
  },
  "contextWindow": 1050000,
  "cost": {
   "cacheRead": 0.4,
   "cacheWrite": 10,
   "input": 8,
   "output": 40,
   "tiers": [
    {
     "cacheRead": 0.8,
     "cacheWrite": 20,
     "input": 16,
     "inputTokensAbove": 272000,
     "output": 60
    }
   ]
  },
  "id": "gpt-6.2-astra-healthcare",
  "input": [
   "text",
   "image"
  ],
  "maxTokens": 128000,
  "name": "GPT-6.2 Astra Healthcare",
  "provider": "openai",
  "reasoning": true,
  "thinkingLevelMap": {
   "high": "high",
   "low": "low",
   "max": "max",
   "medium": "medium",
   "minimal": null,
   "off": null,
   "xhigh": "xhigh"
  },
  "type": "chat"
 },
 "openai/gpt-6.2-sol": {
  "api": "openai-responses",
  "baseUrl": "https://api.openai.com/v1",
  "compat": {
   "supportsAdditionalTools": true,
   "supportsExplicitPromptCacheMode": true,
   "supportsMidConvoEffort": true,
   "supportsMidConvoSystemMessages": true,
   "supportsOpenAIGrammarTools": true,
   "supportsStrictMode": true,
   "supportsToolSearch": true
  },
  "contextWindow": 272000,
  "cost": {
   "cacheRead": 0.1,
   "cacheWrite": 2.5,
   "input": 2,
   "output": 10,
   "tiers": [
    {
     "cacheRead": 0.2,
     "cacheWrite": 5,
     "input": 4,
     "inputTokensAbove": 272000,
     "output": 15
    }
   ]
  },
  "id": "gpt-6.2-sol",
  "input": [
   "text",
   "image"
  ],
  "maxTokens": 128000,
  "name": "GPT-6.2 Sol",
  "provider": "openai",
  "reasoning": true,
  "thinkingLevelMap": {
   "high": "high",
   "low": "low",
   "max": "max",
   "medium": "medium",
   "minimal": null,
   "off": null,
   "xhigh": "xhigh"
  },
  "type": "chat"
 },
 "openai/gpt-6.2-sol-healthcare": {
  "api": "openai-responses",
  "baseUrl": "https://api.openai.com/v1",
  "compat": {
   "supportsExplicitPromptCacheMode": true,
   "supportsOpenAIGrammarTools": true,
   "supportsStrictMode": true
  },
  "contextWindow": 1050000,
  "cost": {
   "cacheRead": 0.1,
   "cacheWrite": 2.5,
   "input": 2,
   "output": 10,
   "tiers": [
    {
     "cacheRead": 0.2,
     "cacheWrite": 5,
     "input": 4,
     "inputTokensAbove": 272000,
     "output": 15
    }
   ]
  },
  "id": "gpt-6.2-sol-healthcare",
  "input": [
   "text",
   "image"
  ],
  "maxTokens": 128000,
  "name": "GPT-6.2 Sol Healthcare",
  "provider": "openai",
  "reasoning": true,
  "thinkingLevelMap": {
   "high": "high",
   "low": "low",
   "max": "max",
   "medium": "medium",
   "minimal": null,
   "off": null,
   "xhigh": "xhigh"
  },
  "type": "chat"
 },
 "openai/gpt-6.3-astra": {
  "api": "openai-responses",
  "baseUrl": "https://api.openai.com/v1",
  "compat": {
   "supportsAdditionalTools": true,
   "supportsExplicitPromptCacheMode": true,
   "supportsMidConvoEffort": true,
   "supportsMidConvoSystemMessages": true,
   "supportsOpenAIGrammarTools": true,
   "supportsStrictMode": true,
   "supportsToolSearch": true
  },
  "contextWindow": 272000,
  "cost": {
   "cacheRead": 0.4,
   "cacheWrite": 10,
   "input": 8,
   "output": 40,
   "tiers": [
    {
     "cacheRead": 0.8,
     "cacheWrite": 20,
     "input": 16,
     "inputTokensAbove": 272000,
     "output": 60
    }
   ]
  },
  "id": "gpt-6.3-astra",
  "input": [
   "text",
   "image"
  ],
  "maxTokens": 128000,
  "name": "GPT-6.3 Astra",
  "provider": "openai",
  "reasoning": true,
  "thinkingLevelMap": {
   "high": "high",
   "low": "low",
   "max": "max",
   "medium": "medium",
   "minimal": null,
   "off": null,
   "xhigh": "xhigh"
  },
  "type": "chat"
 },
 "openai/gpt-daybreak-blue-latest": {
  "api": "openai-responses",
  "baseUrl": "https://api.openai.com/v1",
  "compat": {
   "supportsExplicitPromptCacheMode": true,
   "supportsStrictMode": true
  },
  "contextWindow": 1050000,
  "cost": {
   "cacheRead": 0.5,
   "cacheWrite": 6.25,
   "input": 5,
   "output": 30,
   "tiers": [
    {
     "cacheRead": 1,
     "cacheWrite": 12.5,
     "input": 10,
     "inputTokensAbove": 272000,
     "output": 45
    }
   ]
  },
  "id": "gpt-daybreak-blue-latest",
  "input": [
   "text",
   "image"
  ],
  "maxTokens": 128000,
  "name": "Daybreak Blue",
  "provider": "openai",
  "reasoning": true,
  "thinkingLevelMap": {
   "high": "high",
   "low": "low",
   "max": "max",
   "medium": "medium",
   "minimal": null,
   "off": "none",
   "xhigh": "xhigh"
  },
  "type": "chat"
 },
 "openai/gpt-daybreak-red-latest": {
  "api": "openai-responses",
  "baseUrl": "https://api.openai.com/v1",
  "compat": {
   "supportsExplicitPromptCacheMode": true,
   "supportsStrictMode": true
  },
  "contextWindow": 400000,
  "cost": {
   "cacheRead": 1.25,
   "cacheWrite": 15.625,
   "input": 12.5,
   "output": 75
  },
  "id": "gpt-daybreak-red-latest",
  "input": [
   "text",
   "image"
  ],
  "maxTokens": 128000,
  "name": "Daybreak Red",
  "provider": "openai",
  "reasoning": true,
  "thinkingLevelMap": {
   "high": "high",
   "low": "low",
   "max": "max",
   "medium": "medium",
   "minimal": null,
   "off": "none",
   "xhigh": "xhigh"
  },
  "type": "chat"
 },
 "openai/o3": {
  "api": "openai-responses",
  "baseUrl": "https://api.openai.com/v1",
  "compat": {
   "supportsStrictMode": true
  },
  "contextWindow": 200000,
  "cost": {
   "cacheRead": 0.5,
   "cacheWrite": 0,
   "input": 2,
   "output": 8
  },
  "id": "o3",
  "input": [
   "text",
   "image"
  ],
  "maxTokens": 100000,
  "name": "o3",
  "provider": "openai",
  "reasoning": true,
  "thinkingLevelMap": {
   "high": "high",
   "low": "low",
   "max": null,
   "medium": "medium",
   "minimal": null,
   "off": null,
   "xhigh": null
  },
  "type": "chat"
 },
 "openai/o3-pro": {
  "api": "openai-responses",
  "baseUrl": "https://api.openai.com/v1",
  "compat": {
   "supportsStrictMode": true
  },
  "contextWindow": 200000,
  "cost": {
   "cacheRead": 0,
   "cacheWrite": 0,
   "input": 20,
   "output": 80
  },
  "id": "o3-pro",
  "input": [
   "text",
   "image"
  ],
  "maxTokens": 100000,
  "name": "o3-pro",
  "provider": "openai",
  "reasoning": true,
  "thinkingLevelMap": {
   "high": "high",
   "low": "low",
   "max": null,
   "medium": "medium",
   "minimal": null,
   "off": null,
   "xhigh": null
  },
  "type": "chat"
 }
};
