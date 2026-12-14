// herdr-cm patch 0007: inline partial-JSON parser (new code,
// not upstream). Upstream pi-ai imports `partial-json`
// (CommonJS) from utils/json-parse.js to parse streaming
// tool-call arguments; a CJS dependency cannot load in the
// mod realm, so json-parse.js imports this ESM replacement
// instead. It is a small tolerant recursive-descent parser
// written for herdr-cm: complete JSON parses exactly, and a
// truncated tail keeps what is already determined —
// finished object/array entries, a partial string's prefix,
// a partial number's value so far. An incomplete literal
// (tru/fals/nul) or a key with no value yet is dropped, not
// guessed. Anything structurally invalid throws, and the
// caller (parseStreamingJson) falls back to {}.

class PartialParser {
    constructor(text) {
        this.text = text;
        this.pos = 0;
    }
    peek() {
        return this.text[this.pos];
    }
    skipWs() {
        while (this.pos < this.text.length &&
            " \t\n\r".includes(this.text[this.pos]))
            this.pos++;
    }
    expect(ch) {
        if (this.peek() !== ch)
            throw new Error(`partial-json: expected ${ch} at ${this.pos}`);
        this.pos++;
    }
    parseValue() {
        this.skipWs();
        const ch = this.peek();
        if (ch === undefined)
            throw new Error("partial-json: unexpected end");
        if (ch === "{")
            return this.parseObject();
        if (ch === "[")
            return this.parseArray();
        if (ch === '"')
            return this.parseString();
        if (ch === "-" || (ch >= "0" && ch <= "9"))
            return this.parseNumber();
        return this.parseLiteral();
    }
    parseObject() {
        this.expect("{");
        const out = {};
        for (;;) {
            this.skipWs();
            if (this.peek() === "}") {
                this.pos++;
                return out;
            }
            if (this.peek() === undefined)
                return out;
            let key;
            try {
                key = this.parseString();
            }
            catch (_e) {
                return out;
            }
            this.skipWs();
            if (this.peek() !== ":")
                return out;
            this.pos++;
            this.skipWs();
            if (this.peek() === undefined)
                return out;
            try {
                out[key] = this.parseValue();
            }
            catch (_e) {
                return out;
            }
            this.skipWs();
            if (this.peek() === ",") {
                this.pos++;
                continue;
            }
            if (this.peek() === "}") {
                this.pos++;
                return out;
            }
            if (this.peek() === undefined)
                return out;
            throw new Error(`partial-json: expected , or } at ${this.pos}`);
        }
    }
    parseArray() {
        this.expect("[");
        const out = [];
        for (;;) {
            this.skipWs();
            if (this.peek() === "]") {
                this.pos++;
                return out;
            }
            if (this.peek() === undefined)
                return out;
            try {
                out.push(this.parseValue());
            }
            catch (_e) {
                return out;
            }
            this.skipWs();
            if (this.peek() === ",") {
                this.pos++;
                continue;
            }
            if (this.peek() === "]") {
                this.pos++;
                return out;
            }
            if (this.peek() === undefined)
                return out;
            throw new Error(`partial-json: expected , or ] at ${this.pos}`);
        }
    }
    parseString() {
        this.expect('"');
        let out = "";
        while (this.pos < this.text.length) {
            const ch = this.text[this.pos++];
            if (ch === '"')
                return out;
            if (ch !== "\\") {
                out += ch;
                continue;
            }
            const esc = this.text[this.pos++];
            if (esc === undefined)
                return out;
            switch (esc) {
                case '"': out += '"'; break;
                case "\\": out += "\\"; break;
                case "/": out += "/"; break;
                case "b": out += "\b"; break;
                case "f": out += "\f"; break;
                case "n": out += "\n"; break;
                case "r": out += "\r"; break;
                case "t": out += "\t"; break;
                case "u": {
                    const hex = this.text.slice(this.pos, this.pos + 4);
                    if (!/^[0-9a-fA-F]{4}$/.test(hex))
                        return out;
                    out += String.fromCharCode(parseInt(hex, 16));
                    this.pos += 4;
                    break;
                }
                default:
                    throw new Error(`partial-json: bad escape \\${esc}`);
            }
        }
        return out;
    }
    parseNumber() {
        const start = this.pos;
        if (this.peek() === "-")
            this.pos++;
        while (this.pos < this.text.length &&
            /[0-9.eE+-]/.test(this.text[this.pos]))
            this.pos++;
        const raw = this.text.slice(start, this.pos);
        const value = Number(raw);
        if (Number.isFinite(value))
            return value;
        // Truncated exponent / decimal point: keep the value so far.
        const trimmed = raw.replace(/[eE][+-]?$/, "").replace(/\.$/, "");
        const fallback = Number(trimmed);
        if (trimmed && Number.isFinite(fallback))
            return fallback;
        throw new Error(`partial-json: bad number ${raw}`);
    }
    parseLiteral() {
        for (const [word, value] of [["true", true], ["false", false], ["null", null]]) {
            if (this.text.startsWith(word, this.pos)) {
                this.pos += word.length;
                return value;
            }
        }
        throw new Error(`partial-json: bad literal at ${this.pos}`);
    }
}

export function parse(text) {
    if (typeof text !== "string")
        throw new Error("partial-json: input must be a string");
    const parser = new PartialParser(text);
    const value = parser.parseValue();
    parser.skipWs();
    if (parser.pos < text.length)
        throw new Error(`partial-json: trailing input at ${parser.pos}`);
    return value;
}
