// herdr-cm new code (patches 0003/0004, not upstream pi-ai):
// host-fetch transport shared by the vendored OpenAI-
// completions and Anthropic-messages API modules, replacing
// the provider SDK clients. Contract: the injected fetch is
// called as fetch(url, { method, headers, body, signal?,
// timeoutMs? }) and resolves a Response-shaped value
// { status, headers, body, text? } where headers is a plain
// record or Headers-like (entries()/get()) and body is a
// web ReadableStream (getReader()), an async iterable of
// Uint8Array/string chunks, a string, or Uint8Array. A real
// fetch Response satisfies this. In herdr-cm the fetch is
// host-provided and injects auth host-side: no API key is
// passed through mod JS (see lib/pi-ai.js). Without an
// injected fetch, globalThis.fetch is used if present.

export class HostFetchApiError extends Error {
    constructor(message, { status, type, error, headers, body } = {}) {
        super(message);
        this.name = "APIError";
        this.status = status;
        this.type = type;
        this.error = error;
        this.headers = headers;
        this.body = body;
    }
}

export function headersToPlainRecord(headers) {
    const record = {};
    if (!headers)
        return record;
    if (typeof headers.entries === "function") {
        for (const [key, value] of headers.entries())
            record[key] = value;
        return record;
    }
    for (const [key, value] of Object.entries(headers)) {
        if (value !== null && value !== undefined)
            record[key] = value;
    }
    return record;
}

// Wrap a plain record so vendored code can call
// headers.entries() / headers.get(name). Prefer the real
// Headers when the realm has one (provider-retry checks
// `error.headers instanceof Headers`).
export function wrapHeaders(headers) {
    if (headers && typeof headers.entries === "function" &&
        typeof headers.get === "function")
        return headers;
    const record = headersToPlainRecord(headers);
    if (typeof Headers !== "undefined") {
        try {
            return new Headers(record);
        }
        catch (_e) { /* fall through to the plain wrapper */ }
    }
    const lower = new Map(Object.entries(record)
        .map(([k, v]) => [k.toLowerCase(), v]));
    return {
        get: (name) => lower.get(String(name).toLowerCase()) ?? null,
        entries: function* () { yield* Object.entries(record); },
    };
}

export function joinUrl(baseUrl, path) {
    const base = String(baseUrl || "").replace(/\/+$/, "");
    if (base.endsWith(path))
        return base;
    return base + path;
}

function toBytes(chunk) {
    if (typeof chunk !== "string")
        return chunk;
    if (typeof TextEncoder !== "undefined")
        return new TextEncoder().encode(chunk);
    const bytes = [];
    for (let i = 0; i < chunk.length; i++) {
        let cp = chunk.codePointAt(i);
        if (cp > 0xffff) i++;
        if (cp < 0x80) bytes.push(cp);
        else if (cp < 0x800) bytes.push(0xc0 | (cp >> 6), 0x80 | (cp & 0x3f));
        else if (cp < 0x10000) bytes.push(0xe0 | (cp >> 12), 0x80 | ((cp >> 6) & 0x3f), 0x80 | (cp & 0x3f));
        else bytes.push(0xf0 | (cp >> 18), 0x80 | ((cp >> 12) & 0x3f), 0x80 | ((cp >> 6) & 0x3f), 0x80 | (cp & 0x3f));
    }
    return new Uint8Array(bytes);
}

export async function* iterateBodyBytes(body) {
    if (body === null || body === undefined)
        return;
    if (typeof body === "string") {
        yield toBytes(body);
        return;
    }
    if (body instanceof Uint8Array) {
        yield body;
        return;
    }
    if (typeof body.getReader === "function") {
        const reader = body.getReader();
        try {
            for (;;) {
                const { value, done } = await reader.read();
                if (done)
                    break;
                if (value !== undefined)
                    yield toBytes(value);
            }
        }
        finally {
            try { reader.releaseLock(); } catch (_e) { /* already released */ }
        }
        return;
    }
    if (typeof body[Symbol.asyncIterator] === "function") {
        for await (const chunk of body)
            yield toBytes(chunk);
        return;
    }
    throw new Error("host fetch response body is not a stream");
}

export async function readBodyText(response) {
    if (typeof response.text === "function")
        return await response.text();
    let text = "";
    const decoder = typeof TextDecoder !== "undefined"
        ? new TextDecoder() : null;
    for await (const chunk of iterateBodyBytes(response.body)) {
        text += typeof chunk === "string" ? chunk
            : decoder ? decoder.decode(chunk, { stream: true })
            : String.fromCharCode(...chunk);
    }
    if (decoder)
        text += decoder.decode();
    return text;
}

// Normalize a host-fetch response: wrapped headers, ok flag,
// text()/json() over the body stream, and a body the SSE
// readers can consume (getReader over the byte iterator).
export function normalizeHostResponse(response) {
    if (!response || typeof response.status !== "number")
        throw new Error("host fetch returned a malformed response (no status)");
    const headers = wrapHeaders(response.headers);
    let body = response.body;
    if (body && typeof body.getReader !== "function") {
        const iterator = iterateBodyBytes(body)[Symbol.asyncIterator]();
        body = {
            getReader: () => ({
                read: () => iterator.next()
                    .then(({ value, done }) => ({ value: value === undefined ? value : toBytes(value), done })),
                releaseLock: () => {},
            }),
        };
    }
    return {
        status: response.status,
        ok: response.ok ?? (response.status >= 200 && response.status < 300),
        headers,
        body,
        text: () => readBodyText(response),
        json: async () => JSON.parse(await readBodyText(response)),
    };
}

// POST JSON through the injected fetch; on a non-2xx status
// throw an APIError-shaped error (status/type/message/body)
// so vendored retry + fallback checks keep working.
export async function postHostFetch(fetchFn, url, headers, payload, requestOptions, ErrorClass = HostFetchApiError) {
    const doFetch = fetchFn ?? globalThis.fetch;
    if (typeof doFetch !== "function")
        throw new Error("no host fetch available: pi-ai transport needs an injected fetch (keys stay host-side)");
    const response = normalizeHostResponse(await doFetch(url, {
        method: "POST",
        headers,
        body: JSON.stringify(payload),
        ...(requestOptions?.signal ? { signal: requestOptions.signal } : {}),
        ...(requestOptions?.timeout !== undefined
            ? { timeoutMs: requestOptions.timeout } : {}),
    }));
    if (response.ok)
        return response;
    const text = await response.text().catch(() => "");
    let parsed;
    try { parsed = JSON.parse(text); } catch (_e) { /* plain text body */ }
    const detail = parsed?.error?.message || parsed?.message || text;
    throw new ErrorClass(
        detail ? `${response.status} ${detail}` : `${response.status} status code (no body)`, {
            status: response.status,
            type: parsed?.error?.type || parsed?.type,
            error: parsed,
            headers: response.headers,
            body: text,
        });
}
