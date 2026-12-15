// Vendored from roblouie/gameboy-emulator@3089bf8
// emulator/src/cartridge/cartridge.ts (ISC; see ../../UPSTREAM.md).
// TypeScript types stripped, imports rewritten to relative
// .js; local patches in ../../patches/. Do not edit by hand:
// re-vendor per UPSTREAM.md sync steps.
import { CartridgeType } from "./cartridge-type.enum.js";
export class Cartridge {
    constructor(gameDataView) {
        this.gameDataView = gameDataView;
        this.gameBytes = new Uint8Array(gameDataView.buffer);
        const sizes = [0x08000, 0x010000, 0x020000, 0x040000,
            0x080000, 0x100000, 0x200000, 4096, 8192];
        this.cachedRomSize = sizes[this.gameBytes[0x148]];
    }
    readByte(address) {
        return this.gameBytes[address];
    }
    readSignedByte(address) {
        const v = this.gameBytes[address];
        return v > 127 ? v - 256 : v;
    }
    readWord(address) {
        return this.gameBytes[address] | (this.gameBytes[address + 1] << 8);
    }
    writeByte(address, value) {
        return;
    }
    writeWord(address, value) {
        return;
    }
    get title() {
        const titleAreaStartOffset = 0x134;
        const titleAreaEndOffset = 0x143;
        const titleBytes = this.gameBytes.subarray(titleAreaStartOffset, titleAreaEndOffset);
        let title = "";
        for (const byte of titleBytes) {
            if (byte === 0)
                break;
            title += String.fromCharCode(byte);
        }
        return title;
    }
    get typeName() {
        const typeOffset = 0x147;
        const typeCode = this.gameDataView.getUint8(typeOffset);
        return CartridgeType[typeCode];
    }
    get type() {
        const typeOffset = 0x147;
        return this.gameDataView.getUint8(typeOffset);
    }
    get romSize() {
        const sizeOffset = 0x148;
        const sizeCode = this.gameDataView.getUint8(sizeOffset);
        const sizes = [
            0x08000,
            0x010000,
            0x020000,
            0x040000,
            0x080000,
            0x100000,
            0x200000,
            4096,
            8192,
        ];
        return sizes[sizeCode];
    }
    get ramSize() {
        const sizeOffset = 0x149;
        const sizeCode = this.gameDataView.getUint8(sizeOffset);
        const sizes = [
            0,
            0x002000,
            0x008000,
            0x032000,
            0x128000,
            0x512000,
        ];
        return sizes[sizeCode];
    }
    get versionNumber() {
        const versionNumberOffset = 0x14c;
        return this.gameDataView.getUint8(versionNumberOffset);
    }
    get hasSaveableRam() {
        return Cartridge.TypesWithBatterySave.includes(this.type);
    }
}
Cartridge.EntryPointOffset = 0x100;
Cartridge.TypesWithBatterySave = [
    CartridgeType.ROM_RAM_BATTERY,
    CartridgeType.MBC1_RAM_BATTERY,
    CartridgeType.MBC2_BATTERY,
    CartridgeType.MBC3_RAM_BATTERY,
];
