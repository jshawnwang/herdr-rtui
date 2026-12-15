// Vendored from roblouie/gameboy-emulator@3089bf8
// emulator/src/cartridge/cartridge-loader.ts (ISC; see ../../UPSTREAM.md).
// TypeScript types stripped, imports rewritten to relative
// .js; local patches in ../../patches/. Do not edit by hand:
// re-vendor per UPSTREAM.md sync steps.
import { CartridgeType } from "./cartridge-type.enum.js";
import { Mbc1Cartridge } from "./mbc1-cartridge.js";
import { Cartridge } from "./cartridge.js";
import { Mbc3Cartridge } from "./mbc3-cartridge.js";
export class CartridgeLoader {
    static FromArrayBuffer(gameData) {
        const gameDataView = new DataView(gameData);
        const type = gameDataView.getUint8(CartridgeLoader.TypeOffset);
        switch (type) {
            case CartridgeType.ROM:
                return new Cartridge(gameDataView);
            case CartridgeType.MBC1:
            case CartridgeType.MBC1_RAM:
            case CartridgeType.MBC1_RAM_BATTERY:
                return new Mbc1Cartridge(gameDataView);
            case CartridgeType.MBC3:
            case CartridgeType.MBC3_RAM:
            case CartridgeType.MBC3_RAM_BATTERY:
            case CartridgeType.MBC3_TIMER_BATTERY:
            case CartridgeType.MBC3_TIMER_RAM_BATTERY:
                return new Mbc3Cartridge(gameDataView);
            default:
                throw new Error('unsupported cartridge type 0x' + type.toString(16));
        }
    }
}
CartridgeLoader.TypeOffset = 0x147;
