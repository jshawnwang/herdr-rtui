// Vendored from roblouie/gameboy-emulator@3089bf8
// emulator/src/gpu/lcd-status-mode.enum.ts (ISC; see ../../UPSTREAM.md).
// TypeScript types stripped, imports rewritten to relative
// .js; local patches in ../../patches/. Do not edit by hand:
// re-vendor per UPSTREAM.md sync steps.
export var LcdStatusMode;
(function (LcdStatusMode) {
    LcdStatusMode[LcdStatusMode["InHBlank"] = 0] = "InHBlank";
    LcdStatusMode[LcdStatusMode["InVBlank"] = 1] = "InVBlank";
    LcdStatusMode[LcdStatusMode["SearchingOAM"] = 2] = "SearchingOAM";
    LcdStatusMode[LcdStatusMode["TransferringDataToLCD"] = 3] = "TransferringDataToLCD";
})(LcdStatusMode || (LcdStatusMode = {}));
