// Vendored from roblouie/gameboy-emulator@3089bf8
// emulator/src/cpu/operations/cb-operations/cb-operation.ts (ISC; see ../../UPSTREAM.md).
// TypeScript types stripped, imports rewritten to relative
// .js; local patches in ../../patches/. Do not edit by hand:
// re-vendor per UPSTREAM.md sync steps.
import { getRotateShiftSubOperations } from "./rotate-shift-operations.js";
import { getBitSubOperations } from "./bit-operations.js";
import { getSetSubOperations } from "./set-operations.js";
import { getResSubOperations } from "./res-operations.js";
export function createCbSubOperations() {
    const cpu = this;
    this.addOperation({
        instruction: '',
        byteDefinition: 0xcb,
        cycleTime: 0,
        byteLength: 0,
        execute() {
            const cbOperationIndex = cpu.memory.readByte(cpu.registers.programCounter.value);
            cpu.registers.programCounter.value++;
            const subOperation = cpu.cbSubOperationMap[cbOperationIndex];
            subOperation.execute();
        }
    });
    getRotateShiftSubOperations(cpu);
    getBitSubOperations(cpu);
    getSetSubOperations(cpu);
    getResSubOperations(cpu);
}
