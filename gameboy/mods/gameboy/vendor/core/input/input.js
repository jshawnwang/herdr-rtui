// Vendored from roblouie/gameboy-emulator@3089bf8
// emulator/src/input/input.ts (ISC; see ../../UPSTREAM.md).
// TypeScript types stripped, imports rewritten to relative
// .js; local patches in ../../patches/. Do not edit by hand:
// re-vendor per UPSTREAM.md sync steps.
import { getBit, setBit } from "../helpers/binary-helpers.js";
export class Input {
    constructor() {
        this.isPressingUp = false;
        this.isPressingDown = false;
        this.isPressingLeft = false;
        this.isPressingRight = false;
        this.isPressingSelect = false;
        this.isPressingStart = false;
        this.isPressingA = false;
        this.isPressingB = false;
        this.isPollingDirections = false;
        this.isPollingButtons = false;
    }
    setInputToCheck(byte) {
        this.isPollingButtons = getBit(byte, 4) === 1;
        this.isPollingDirections = getBit(byte, 5) === 1;
    }
    reportInput() {
        let inputValue = 0b1111;
        if (this.isPollingDirections) {
            inputValue = setBit(inputValue, 0, this.isPressingRight ? 0 : 1);
            inputValue = setBit(inputValue, 1, this.isPressingLeft ? 0 : 1);
            inputValue = setBit(inputValue, 2, this.isPressingUp ? 0 : 1);
            inputValue = setBit(inputValue, 3, this.isPressingDown ? 0 : 1);
        }
        if (this.isPollingButtons) {
            inputValue = setBit(inputValue, 0, this.isPressingA ? 0 : 1);
            inputValue = setBit(inputValue, 1, this.isPressingB ? 0 : 1);
            inputValue = setBit(inputValue, 2, this.isPressingSelect ? 0 : 1);
            inputValue = setBit(inputValue, 3, this.isPressingStart ? 0 : 1);
        }
        inputValue = setBit(inputValue, 4, this.isPollingButtons ? 0 : 1);
        inputValue = setBit(inputValue, 5, this.isPollingDirections ? 0 : 1);
        return inputValue;
    }
}
export const input = new Input();
