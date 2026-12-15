// Vendored from roblouie/gameboy-emulator@3089bf8
// emulator/src/cpu/internal-registers/cpu-flag-register.ts (ISC; see ../../UPSTREAM.md).
// TypeScript types stripped, imports rewritten to relative
// .js; local patches in ../../patches/. Do not edit by hand:
// re-vendor per UPSTREAM.md sync steps.
import { CpuRegister } from "./cpu-register.js";
export class CpuFlagRegister extends CpuRegister {
    get Z() {
        return (this.value >> 7);
    }
    set Z(newValue) {
        if (newValue === 1) {
            this.value |= 0b10000000;
        }
        else {
            this.value &= 0b01111111;
        }
    }
    get isResultZero() {
        return this.Z === 1;
    }
    set isResultZero(newValue) {
        this.Z = newValue ? 1 : 0;
    }
    get N() {
        return ((this.value >> 6) & 1);
    }
    set N(newValue) {
        if (newValue === 1) {
            this.value |= 0b01000000;
        }
        else {
            this.value &= 0b10111111;
        }
    }
    get isSubtraction() {
        return this.N === 1;
    }
    set isSubtraction(newValue) {
        this.N = newValue ? 1 : 0;
    }
    get H() {
        return ((this.value >> 5) & 1);
    }
    set H(newValue) {
        if (newValue === 1) {
            this.value |= 0b00100000;
        }
        else {
            this.value &= 0b11011111;
        }
    }
    get isHalfCarry() {
        return this.H === 1;
    }
    set isHalfCarry(newValue) {
        this.H = newValue ? 1 : 0;
    }
    get CY() {
        return ((this.value >> 4) & 1);
    }
    set CY(newValue) {
        if (newValue === 1) {
            this.value |= 0b00010000;
        }
        else {
            this.value &= 0b11101111;
        }
    }
    get isCarry() {
        return this.CY === 1;
    }
    set isCarry(newValue) {
        this.CY = newValue ? 1 : 0;
    }
}
