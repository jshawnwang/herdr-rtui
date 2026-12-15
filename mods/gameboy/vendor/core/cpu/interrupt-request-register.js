// Vendored from roblouie/gameboy-emulator@3089bf8
// emulator/src/cpu/interrupt-request-register.ts (ISC; see ../../UPSTREAM.md).
// TypeScript types stripped, imports rewritten to relative
// .js; local patches in ../../patches/. Do not edit by hand:
// re-vendor per UPSTREAM.md sync steps.
import { clearBit, setBit } from "../helpers/binary-helpers.js";
import { SimpleByteRegister } from "../helpers/simple-byte-register.js";
export class InterruptController extends SimpleByteRegister {
    constructor() {
        super(0xff0f);
    }
    triggerVBlankInterruptRequest() {
        this.value = setBit(this.value, 0, 1);
    }
    triggerLcdStatusInterruptRequest() {
        this.value = setBit(this.value, 1, 1);
    }
    triggerTimerInterruptRequest() {
        this.value = setBit(this.value, 2, 1);
    }
    clearVBlankInterruptRequest() {
        this.value = clearBit(this.value, 0);
    }
    clearLcdStatusInterruptRequest() {
        this.value = clearBit(this.value, 1);
    }
    clearTimerOverflowInterruptRequest() {
        this.value = clearBit(this.value, 2);
    }
    clearSerialTransferInterruptRequest() {
        this.value = clearBit(this.value, 3);
    }
    clearP10P13NegativeEdgeInterruptRequest() {
        this.value = clearBit(this.value, 4);
    }
    getInterruptFlags(flagValue) {
        return {
            isVerticalBlanking: (flagValue & 0b1) === 1,
            isLCDStatus: ((flagValue >> 1) & 0b1) === 1,
            isTimerOverflow: ((flagValue >> 2) & 0b1) === 1,
            isSerialTransferCompletion: ((flagValue >> 3) & 0b1) === 1,
            isP10P13NegativeEdge: ((flagValue >> 4) & 0b1) === 1
        };
    }
}
