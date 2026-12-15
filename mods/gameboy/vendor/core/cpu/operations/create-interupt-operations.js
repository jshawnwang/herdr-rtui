// Vendored from roblouie/gameboy-emulator@3089bf8
// emulator/src/cpu/operations/create-interupt-operations.ts (ISC; see ../../UPSTREAM.md).
// TypeScript types stripped, imports rewritten to relative
// .js; local patches in ../../patches/. Do not edit by hand:
// re-vendor per UPSTREAM.md sync steps.
// TODO: Interrupt disable / enable doesn't change the master interrupt flag until
// after the instruction following EI/DI executes. Currently they just change the flag
// immediately.
export function createInterruptOperations() {
    const cpu = this;
    this.addOperation({
        instruction: 'EI',
        byteDefinition: 251,
        byteLength: 1,
        cycleTime: 4,
        execute() {
            cpu.isInterruptMasterEnable = true;
        }
    });
    this.addOperation({
        instruction: 'DI',
        byteDefinition: 0xf3,
        byteLength: 1,
        cycleTime: 4,
        execute() {
            cpu.isInterruptMasterEnable = false;
        }
    });
}
