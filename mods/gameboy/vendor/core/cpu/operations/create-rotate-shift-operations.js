// Vendored from roblouie/gameboy-emulator@3089bf8
// emulator/src/cpu/operations/create-rotate-shift-operations.ts (ISC; see ../../UPSTREAM.md).
// TypeScript types stripped, imports rewritten to relative
// .js; local patches in ../../patches/. Do not edit by hand:
// re-vendor per UPSTREAM.md sync steps.
export function createRotateShiftOperations() {
    const { registers } = this;
    this.addOperation({
        instruction: 'RLCA',
        byteDefinition: 7,
        cycleTime: 4,
        byteLength: 1,
        execute() {
            const bit7 = registers.A.value >> 7;
            registers.F.CY = bit7;
            registers.F.H = 0;
            registers.F.Z = 0;
            registers.F.N = 0;
            registers.A.value = (registers.A.value << 1) + bit7;
        }
    });
    this.addOperation({
        instruction: 'RLA',
        byteDefinition: 23,
        cycleTime: 4,
        byteLength: 1,
        execute() {
            const bit7 = registers.A.value >> 7;
            const result = (registers.A.value << 1) + registers.F.CY;
            registers.F.CY = bit7;
            registers.F.H = 0;
            registers.F.N = 0;
            registers.F.Z = 0;
            registers.A.value = result;
        }
    });
    this.addOperation({
        instruction: 'RRCA',
        byteDefinition: 15,
        cycleTime: 4,
        byteLength: 1,
        execute() {
            const bit0 = registers.A.value & 0b1;
            registers.F.CY = bit0;
            registers.F.H = 0;
            registers.F.Z = 0;
            registers.F.N = 0;
            registers.A.value = (registers.A.value >> 1) + (bit0 << 7);
        }
    });
    this.addOperation({
        instruction: 'RRA',
        byteDefinition: 31,
        cycleTime: 4,
        byteLength: 1,
        execute() {
            const bit0 = registers.A.value & 0b1;
            const result = (registers.A.value >> 1) + (registers.F.CY << 7);
            registers.F.CY = bit0;
            registers.F.H = 0;
            registers.F.N = 0;
            registers.F.Z = 0;
            registers.A.value = result;
        }
    });
}
