// Vendored from roblouie/gameboy-emulator@3089bf8
// emulator/src/cpu/internal-registers/cpu-register.ts (ISC; see ../../UPSTREAM.md).
// TypeScript types stripped, imports rewritten to relative
// .js; local patches in ../../patches/. Do not edit by hand:
// re-vendor per UPSTREAM.md sync steps.
export class CpuRegister {
    constructor(name, offset, dataView, code) {
        this.name = name;
        this.offset = offset;
        this.dataView = dataView;
        this.code = code;
    }
    get value() {
        return this.dataView[this.offset];
    }
    set value(newValue) {
        this.dataView[this.offset] = newValue;
    }
}
export class DoubleCpuRegister extends CpuRegister {
    get value() {
        return this.dataView[this.offset] | (this.dataView[this.offset + 1] << 8);
    }
    set value(newValue) {
        this.dataView[this.offset] = newValue & 0xff;
        this.dataView[this.offset + 1] = (newValue >> 8) & 0xff;
    }
}
