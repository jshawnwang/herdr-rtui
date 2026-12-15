// Vendored from roblouie/gameboy-emulator@3089bf8
// emulator/src/memory/memory.ts (ISC; see ../../UPSTREAM.md).
// TypeScript types stripped, imports rewritten to relative
// .js; local patches in ../../patches/. Do not edit by hand:
// re-vendor per UPSTREAM.md sync steps.
import { Cartridge } from "../cartridge/cartridge.js";
import { input } from "../input/input.js";
import { convertUint8ToInt8 } from "../helpers/binary-helpers.js";
export class Memory {
    constructor(gpu, interruptController, timerController) {
        this.cartridge = new Cartridge(new DataView(new ArrayBuffer(0)));
        // herdr-rtui patch 0001: APU stripped; shadow bytes for
        // 0xff10-0xff3f (sound registers + wave RAM), see patches/.
        this.apuShadow = new Uint8Array(0x30);
        this.lastDmaValue = 0;
        // herdr-rtui patch 0004: cached IE register (0xffff) so
        // the CPU interrupt check avoids a full readByte per
        // instruction. Kept in sync in writeByte below.
        this.interruptEnable = 0;
        this.memoryBuffer = new ArrayBuffer(0x10000);
        this.memoryBytes = new Uint8Array(this.memoryBuffer);
        this.gpu = gpu;
        this.interruptController = interruptController;
        this.timerController = timerController;
    }
    insertCartridge(cartridge) {
        this.cartridge = cartridge;
    }
    reset() {
        this.memoryBytes.fill(0, 0, this.memoryBytes.length - 1);
    }
    readByte(address) {
        if ((address <= 0x7fff || (address >= 0xa000 && address <= 0xbfff))) {
            return this.cartridge.readByte(address);
        }
        if ((address >= 0x8000 && address <= 0x9fff)) {
            return this.gpu.vram[address - 0x8000];
        }
        if ((address >= 0xfe00 && address <= 0xfe9f)) {
            return this.gpu.oam[address - 0xfe00];
        }
        if ((address >= 0xff30 && address <= 0xff3f)) {
            return this.apuShadow[address - 0xff10];
        }
        if ((address >= 0xff00 && address <= 0xff7f)) {
            // APU registers: shadow bytes (patch 0001)
            if (address >= 0xff10 && address <= 0xff26) {
                return this.apuShadow[address - 0xff10];
            }
            switch (address) {
                // Input
                case 0xff00: return input.reportInput();
                // Timers
                case 0xff04: return this.timerController.readDiv();
                case 0xff05: return this.timerController.tima.value;
                case 0xff06: return this.timerController.tma.value;
                case 0xff07: return this.timerController.tac.value;
                // GPU
                case 0xff40: return this.gpu.lcdControl.value;
                case 0xff41: return this.gpu.lcdStatus.value;
                case 0xff42: return this.gpu.scrollY.value;
                case 0xff43: return this.gpu.scrollX.value;
                case 0xff44: return this.gpu.lineY.value;
                case 0xff45: return this.gpu.lineYCompare.value;
                case 0xff46: return this.lastDmaValue;
                case 0xff47: return this.gpu.backgroundPalette.value;
                case 0xff48: return this.gpu.objectPalettes[0].value;
                case 0xff49: return this.gpu.objectPalettes[1].value;
                case 0xff4a: return this.gpu.windowY.value;
                case 0xff4b: return this.gpu.windowX.value;
                // Interrupt
                case 0xff0f: return this.interruptController.value;
                default: return 0xff;
            }
        }
        return this.memoryBytes[address];
    }
    readSignedByte(address) {
        if ((address <= 0x7fff || (address >= 0xa000 && address <= 0xbfff))) {
            return this.cartridge.readSignedByte(address);
        }
        else {
            const value = this.readByte(address);
            return convertUint8ToInt8(value);
        }
    }
    readWord(address) {
        if ((address <= 0x7fff || (address >= 0xa000 && address <= 0xbfff))) {
            return this.cartridge.readWord(address);
        }
        else {
            const lo = this.readByte(address);
            const hi = this.readByte((address + 1) & 0xFFFF);
            return lo | (hi << 8);
        }
    }
    writeByte(address, value) {
        if ((address <= 0x7fff || (address >= 0xa000 && address <= 0xbfff))) {
            this.cartridge.writeByte(address, value);
            return;
        }
        if ((address >= 0x8000 && address <= 0x9fff)) {
            this.gpu.vram[address - 0x8000] = value;
            return;
        }
        if ((address >= 0xfe00 && address <= 0xfe9f)) {
            this.gpu.oam[address - 0xfe00] = value;
            return;
        }
        if ((address >= 0xff30 && address <= 0xff3f)) {
            this.apuShadow[address - 0xff10] = value;
            return;
        }
        if ((address >= 0xff00 && address <= 0xff7f)) {
            // APU registers: shadow bytes (patch 0001)
            if (address >= 0xff10 && address <= 0xff26) {
                this.apuShadow[address - 0xff10] = value;
                return;
            }
            switch (address) {
                // Input
                case 0xff00:
                    input.setInputToCheck(value);
                    return;
                // Timers
                case 0xff04:
                    this.timerController.writeDiv();
                    return;
                case 0xff05:
                    this.timerController.writeTima(value);
                    return;
                case 0xff06:
                    this.timerController.tma.value = value;
                    return;
                case 0xff07:
                    this.timerController.writeTac(value);
                    return;
                // GPU
                case 0xff40:
                    this.gpu.lcdControl.value = value;
                    return;
                case 0xff41:
                    this.gpu.lcdStatus.value = value;
                    return;
                case 0xff42:
                    this.gpu.scrollY.value = value;
                    return;
                case 0xff43:
                    this.gpu.scrollX.value = value;
                    return;
                case 0xff44: return; // line y readonly
                case 0xff45:
                    this.gpu.writeLyc(value);
                    return;
                case 0xff46:
                    this.dmaTransfer(value);
                    return;
                case 0xff47:
                    this.gpu.backgroundPalette.value = value;
                    return;
                case 0xff48:
                    this.gpu.objectPalettes[0].value = value;
                    return;
                case 0xff49:
                    this.gpu.objectPalettes[1].value = value;
                    return;
                case 0xff4a:
                    this.gpu.windowY.value = value;
                    return;
                case 0xff4b:
                    this.gpu.windowX.value = value;
                    return;
                // Interrupt
                case 0xff0f:
                    this.interruptController.value = value;
                    return;
            }
        }
        if (address === 0xffff)
            this.interruptEnable = value;
        this.memoryBytes[address] = value;
    }
    writeWord(address, value) {
        if ((address <= 0x7fff || (address >= 0xa000 && address <= 0xbfff))) {
            this.cartridge.writeWord(address, value);
        }
        else {
            this.writeByte(address, value & 0xFF);
            this.writeByte((address + 1) & 0xFFFF, (value >> 8) & 0xFF);
        }
    }
    isAccessingOam(address) {
        return address >= 0xfe00 && address <= 0xfe9f;
    }
    isAccessingVram(address) {
        return address >= 0x8000 && address <= 0x9fff;
    }
    isAccessingCartridge(address) {
        return address <= 0x7FFF || (address >= 0xA000 && address <= 0xBFFF);
    }
    isAccessingExternalRegisters(address) {
        return address >= 0xff00 && address <= 0xff7f;
    }
    isAccessingWaveRam(address) {
        return address >= 0xff30 && address <= 0xff3f;
    }
    dmaTransfer(value) {
        this.lastDmaValue = value;
        const startAddress = value * 0x100;
        const bytesToTransfer = this.gpu.oam.length;
        for (let byteIndex = 0; byteIndex < bytesToTransfer; byteIndex++) {
            const value = this.readByte(startAddress + byteIndex);
            this.writeByte(0xfe00 + byteIndex, value);
        }
    }
}
