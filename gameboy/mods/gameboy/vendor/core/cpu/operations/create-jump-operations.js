// Vendored from roblouie/gameboy-emulator@3089bf8
// emulator/src/cpu/operations/create-jump-operations.ts (ISC; see ../../UPSTREAM.md).
// TypeScript types stripped, imports rewritten to relative
// .js; local patches in ../../patches/. Do not edit by hand:
// re-vendor per UPSTREAM.md sync steps.
export function createJumpOperations() {
    const { registers, memory } = this;
    this.addOperation({
        get instruction() {
            return `JP 0x${memory.readWord(registers.programCounter.value).toString(16)}`;
        },
        byteDefinition: 195,
        cycleTime: 16,
        byteLength: 3,
        execute() {
            registers.programCounter.value = memory.readWord(registers.programCounter.value);
        }
    });
    this.addOperation({
        get instruction() {
            return `JP NZ, 0x${memory.readWord(registers.programCounter.value).toString(16)}`;
        },
        byteDefinition: 194,
        get cycleTime() {
            return !registers.F.isResultZero ? 16 : 12;
        },
        byteLength: 3,
        execute() {
            if (!registers.F.isResultZero) {
                registers.programCounter.value = memory.readWord(registers.programCounter.value);
            }
            else {
                registers.programCounter.value += 2;
            }
        }
    });
    this.addOperation({
        get instruction() {
            return `JP Z, 0x${memory.readWord(registers.programCounter.value).toString(16)}`;
        },
        byteDefinition: 202,
        get cycleTime() {
            return registers.F.isResultZero ? 16 : 12;
        },
        byteLength: 3,
        execute() {
            if (registers.F.isResultZero) {
                registers.programCounter.value = memory.readWord(registers.programCounter.value);
            }
            else {
                registers.programCounter.value += 2;
            }
        }
    });
    this.addOperation({
        get instruction() {
            return `JP NC, 0x${memory.readWord(registers.programCounter.value).toString(16)}`;
        },
        byteDefinition: 210,
        get cycleTime() {
            return !registers.F.isCarry ? 16 : 12;
        },
        byteLength: 3,
        execute() {
            if (!registers.F.isCarry) {
                registers.programCounter.value = memory.readWord(registers.programCounter.value);
            }
            else {
                registers.programCounter.value += 2;
            }
        }
    });
    this.addOperation({
        get instruction() {
            return `JP C, 0x${memory.readWord(registers.programCounter.value).toString(16)}`;
        },
        byteDefinition: 218,
        get cycleTime() {
            return registers.F.isCarry ? 16 : 12;
        },
        byteLength: 3,
        execute() {
            if (registers.F.isCarry) {
                registers.programCounter.value = memory.readWord(registers.programCounter.value);
            }
            else {
                registers.programCounter.value += 2;
            }
        }
    });
    this.addOperation({
        get instruction() {
            const value = memory.readSignedByte(registers.programCounter.value);
            if (value >= 0) {
                return `JR 0x${value.toString(16)}`;
            }
            else {
                return `JR -0x${(value * -1).toString(16)}`;
            }
        },
        byteDefinition: 24,
        cycleTime: 12,
        byteLength: 2,
        execute() {
            const jumpDistance = memory.readSignedByte(registers.programCounter.value);
            registers.programCounter.value++;
            registers.programCounter.value = registers.programCounter.value + jumpDistance;
        }
    });
    this.addOperation({
        get instruction() {
            const value = memory.readSignedByte(registers.programCounter.value);
            if (value >= 0) {
                return `JR NZ 0x${value.toString(16)}`;
            }
            else {
                return `JR NZ -0x${(value * -1).toString(16)}`;
            }
        },
        byteDefinition: 32,
        get cycleTime() { return !registers.F.isResultZero ? 12 : 8; },
        byteLength: 2,
        execute() {
            if (!registers.F.isResultZero) {
                const jumpDistance = memory.readSignedByte(registers.programCounter.value);
                registers.programCounter.value++;
                registers.programCounter.value = registers.programCounter.value + jumpDistance;
            }
            else {
                registers.programCounter.value++;
            }
        }
    });
    this.addOperation({
        get instruction() {
            const value = memory.readSignedByte(registers.programCounter.value);
            if (value >= 0) {
                return `JR Z 0x${value.toString(16)}`;
            }
            else {
                return `JR Z -0x${(value * -1).toString(16)}`;
            }
        },
        byteDefinition: 40,
        get cycleTime() { return registers.F.isResultZero ? 12 : 8; },
        byteLength: 2,
        execute() {
            if (registers.F.isResultZero) {
                const jumpDistance = memory.readSignedByte(registers.programCounter.value);
                registers.programCounter.value++;
                registers.programCounter.value = registers.programCounter.value + jumpDistance;
            }
            else {
                registers.programCounter.value++;
            }
        }
    });
    this.addOperation({
        get instruction() {
            const value = memory.readSignedByte(registers.programCounter.value);
            if (value >= 0) {
                return `JR NC 0x${value.toString(16)}`;
            }
            else {
                return `JR NC -0x${(value * -1).toString(16)}`;
            }
        },
        byteDefinition: 48,
        get cycleTime() { return !registers.F.isCarry ? 12 : 8; },
        byteLength: 2,
        execute() {
            if (!registers.F.isCarry) {
                const jumpDistance = memory.readSignedByte(registers.programCounter.value);
                registers.programCounter.value++;
                registers.programCounter.value = registers.programCounter.value + jumpDistance;
            }
            else {
                registers.programCounter.value++;
            }
        }
    });
    this.addOperation({
        get instruction() {
            const value = memory.readSignedByte(registers.programCounter.value);
            if (value >= 0) {
                return `JR C 0x${value.toString(16)}`;
            }
            else {
                return `JR C -0x${(value * -1).toString(16)}`;
            }
        },
        byteDefinition: 56,
        get cycleTime() { return registers.F.isCarry ? 12 : 8; },
        byteLength: 2,
        execute() {
            if (registers.F.isCarry) {
                const jumpDistance = memory.readSignedByte(registers.programCounter.value);
                registers.programCounter.value++;
                registers.programCounter.value = registers.programCounter.value + jumpDistance;
            }
            else {
                registers.programCounter.value++;
            }
        }
    });
    this.addOperation({
        instruction: ' JP (HL)',
        byteDefinition: 233,
        cycleTime: 4,
        byteLength: 1,
        execute() {
            registers.programCounter.value = registers.HL.value;
        }
    });
}
