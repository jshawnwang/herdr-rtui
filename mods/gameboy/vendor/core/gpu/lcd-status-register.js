// Vendored from roblouie/gameboy-emulator@3089bf8
// emulator/src/gpu/lcd-status-register.ts (ISC; see ../../UPSTREAM.md).
// TypeScript types stripped, imports rewritten to relative
// .js; local patches in ../../patches/. Do not edit by hand:
// re-vendor per UPSTREAM.md sync steps.
import { getBit, setBit } from "../helpers/binary-helpers.js";
import { SimpleByteRegister } from "../helpers/simple-byte-register.js";
export class LcdStatusRegister extends SimpleByteRegister {
    get mode() {
        return this.value & 0b11;
    }
    set mode(newMode) {
        let stat = this.value;
        stat = setBit(stat, 0, newMode & 0b1);
        stat = setBit(stat, 1, (newMode >> 1) & 0b1);
        this.value = stat;
    }
    get isLineYCompareMatching() {
        return getBit(this.value, 2) === 1;
    }
    set isLineYCompareMatching(isMatching) {
        this.value = setBit(this.value, 2, isMatching ? 1 : 0);
    }
    get isHBlankInterruptSelected() {
        return getBit(this.value, 3);
    }
    get isLineYMatchingInterruptSelected() {
        return getBit(this.value, 6);
    }
}
