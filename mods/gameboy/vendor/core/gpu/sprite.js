// Vendored from roblouie/gameboy-emulator@3089bf8
// emulator/src/gpu/sprite.ts (ISC; see ../../UPSTREAM.md).
// TypeScript types stripped, imports rewritten to relative
// .js; local patches in ../../patches/. Do not edit by hand:
// re-vendor per UPSTREAM.md sync steps.
export class Sprite {
    constructor(oam, spriteNumber) {
        this.oam = oam;
        this.index = spriteNumber * 4;
    }
    get y() {
        return this.oam[this.index];
    }
    get x() {
        return this.oam[this.index + 1];
    }
    get tile() {
        return this.oam[this.index + 2];
    }
    get flags() {
        return this.oam[this.index + 3];
    }
}
