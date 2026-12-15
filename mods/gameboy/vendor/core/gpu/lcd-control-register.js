// Vendored from roblouie/gameboy-emulator@3089bf8
// emulator/src/gpu/lcd-control-register.ts (ISC; see ../../UPSTREAM.md).
// TypeScript types stripped, imports rewritten to relative
// .js; local patches in ../../patches/. Do not edit by hand:
// re-vendor per UPSTREAM.md sync steps.
import { getBit } from "../helpers/binary-helpers.js";
import { SimpleByteRegister } from "../helpers/simple-byte-register.js";
export class LcdControlRegister extends SimpleByteRegister {
    constructor() {
        super(...arguments);
        this.offset = 0xff40;
    }
    get isBackgroundDisplayOn() {
        return getBit(this.value, 0) === 1;
    }
    get isObjOn() {
        return getBit(this.value, 1) === 1;
    }
    get objectHeight() {
        const objectBlockCompositionFlag = getBit(this.value, 2);
        return objectBlockCompositionFlag === 0 ? 8 : 16;
    }
    get backgroundCodeArea() {
        return getBit(this.value, 3);
    }
    get backgroundCharacterData() {
        return getBit(this.value, 4);
    }
    get windowCharacterData() {
        return this.backgroundCharacterData;
    }
    get isWindowingOn() {
        return getBit(this.value, 5) === 1;
    }
    get windowCodeArea() {
        return getBit(this.value, 6);
    }
    get windowTileMapStartAddress() {
        return this.windowCodeArea === 0 ? 0x1800 : 0x1C00;
    }
    get backgroundTileMapStartAddress() {
        return this.backgroundCodeArea === 0 ? 0x1800 : 0x1C00;
    }
    get backgroundCharacterDataStartAddress() {
        return this.backgroundCharacterData === 0 ? 0x0800 : 0x0000;
    }
    get isLCDControllerOperating() {
        return getBit(this.value, 7) === 1;
    }
}
