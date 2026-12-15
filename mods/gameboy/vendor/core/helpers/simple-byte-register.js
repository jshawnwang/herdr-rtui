// Vendored from roblouie/gameboy-emulator@3089bf8
// emulator/src/helpers/simple-byte-register.ts (ISC; see ../../UPSTREAM.md).
// TypeScript types stripped, imports rewritten to relative
// .js; local patches in ../../patches/. Do not edit by hand:
// re-vendor per UPSTREAM.md sync steps.
export class SimpleByteRegister {
    constructor(offset) {
        this.byteValue = 0;
        this.offset = offset;
    }
    set value(newVal) {
        this.byteValue = newVal & 0xff;
    }
    get value() {
        return this.byteValue;
    }
}
