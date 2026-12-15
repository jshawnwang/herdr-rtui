// Vendored from roblouie/gameboy-emulator@3089bf8
// emulator/src/cpu/timer-controller.ts (ISC; see ../../UPSTREAM.md).
// TypeScript types stripped, imports rewritten to relative
// .js; local patches in ../../patches/. Do not edit by hand:
// re-vendor per UPSTREAM.md sync steps.
import { SimpleByteRegister } from "../helpers/simple-byte-register.js";
export class TimerController {
    constructor(interruptController) {
        this.div = 0;
        this.tima = new SimpleByteRegister(0xff05);
        this.tma = new SimpleByteRegister(0xff06);
        this.tac = new SimpleByteRegister(0xff07);
        this.isReloadPending = false;
        this.reloadDelay = 0;
        this.interruptController = interruptController;
    }
    writeDiv() {
        const oldSignal = this.timerClockSignal(this.div, this.tac.value);
        this.div = 0;
        const newSignal = this.timerClockSignal(this.div, this.tac.value);
        if (oldSignal === 1 && newSignal === 0) {
            this.tickTimaOnce();
        }
    }
    writeTac(value) {
        const oldSignal = this.timerClockSignal(this.div, this.tac.value);
        this.tac.value = value & 0x07;
        const newSignal = this.timerClockSignal(this.div, this.tac.value);
        if (oldSignal === 1 && newSignal === 0) {
            this.tickTimaOnce();
        }
    }
    writeTima(value) {
        this.tima.value = value;
        if (this.isReloadPending) {
            this.isReloadPending = false;
            this.reloadDelay = 0;
        }
    }
    readDiv() {
        return (this.div >> 8) & 0xff;
    }
    updateTimers(cycles) {
        // herdr-rtui patch 0004: batched timer (see patches/).
        let remaining = cycles;
        while (remaining > 0) {
            if (this.isReloadPending) {
                // Exact per-cycle path until the reload fires.
                const tac = this.tac.value;
                const oldSignal = this.timerClockSignal(this.div, tac);
                this.div = (this.div + 1) & 0xffff;
                const newSignal = this.timerClockSignal(this.div, tac);
                if (oldSignal === 1 && newSignal === 0) {
                    this.tickTimaOnce();
                }
                this.tickReloadDelayOnce();
                remaining--;
                continue;
            }
            const tac = this.tac.value;
            if ((tac & 0b100) === 0) {
                this.div = (this.div + remaining) & 0xffff;
                return;
            }
            const bit = this.clockBitForTac(tac);
            const period = 1 << (bit + 1);
            const half = 1 << bit;
            // Cycles until the selected DIV bit first falls.
            const first = ((this.div >> bit) & 1)
                ? half - (this.div & (half - 1))
                : period - (this.div & (period - 1));
            if (remaining < first) {
                this.div = (this.div + remaining) & 0xffff;
                return;
            }
            const edges = 1 + Math.floor((remaining - first) / period);
            let consumed = remaining;
            for (let e = 0; e < edges; e++) {
                this.tickTimaOnce();
                if (this.isReloadPending) {
                    // Overflow at this edge: advance DIV to it and
                    // let the per-cycle path handle the reload.
                    consumed = first + e * period;
                    break;
                }
            }
            this.div = (this.div + consumed) & 0xffff;
            remaining -= consumed;
        }
    }
    tickTimaOnce() {
        if (this.tima.value === 0xff) {
            this.tima.value = 0;
            this.isReloadPending = true;
            this.reloadDelay = 4;
        }
        else {
            this.tima.value++;
        }
    }
    clockBitForTac(tac) {
        switch (tac & 0b11) {
            case 0: return 9;
            case 1: return 3;
            case 2: return 5;
            case 3: return 7;
        }
        return 9;
    }
    timerClockSignal(div, tac) {
        const isEnabled = (tac & 0b100) !== 0;
        if (!isEnabled)
            return 0;
        const bit = this.clockBitForTac(tac);
        return (div >> bit) & 1;
    }
    tickReloadDelayOnce() {
        if (!this.isReloadPending)
            return;
        this.reloadDelay--;
        if (this.reloadDelay === 0) {
            this.tima.value = this.tma.value;
            this.interruptController.triggerTimerInterruptRequest();
            this.isReloadPending = false;
        }
    }
}
