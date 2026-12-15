// Vendored from roblouie/gameboy-emulator@3089bf8
// emulator/src/cpu/operations/create-logical-operations.ts (ISC; see ../../UPSTREAM.md).
// TypeScript types stripped, imports rewritten to relative
// .js; local patches in ../../patches/. Do not edit by hand:
// re-vendor per UPSTREAM.md sync steps.
export function createLogicalOperations() {
    const { registers, memory } = this;
    function andAndSetFlags(accumulatorVal, toAnd) {
        const newValue = (accumulatorVal & toAnd) & 0xff;
        registers.F.isCarry = false;
        registers.F.isHalfCarry = true;
        registers.F.isSubtraction = false;
        registers.F.isResultZero = newValue === 0;
        return newValue;
    }
    // ****************
    // * And s
    // ****************
    function getAndARByteDefinition(rCode) {
        return 160 + rCode;
    }
    this.registers.baseRegisters.forEach(register => {
        this.addOperation({
            byteDefinition: getAndARByteDefinition(register.code),
            cycleTime: 4,
            byteLength: 1,
            instruction: `AND ${register.name}`,
            execute() {
                registers.A.value = andAndSetFlags(registers.A.value, register.value);
            }
        });
    });
    this.addOperation({
        byteDefinition: 230,
        cycleTime: 8,
        byteLength: 2,
        get instruction() {
            return `AND 0x${memory.readByte(registers.programCounter.value).toString(16)}`;
        },
        execute() {
            const value = memory.readByte(registers.programCounter.value);
            registers.programCounter.value++;
            registers.A.value = andAndSetFlags(registers.A.value, value);
        }
    });
    this.addOperation({
        byteDefinition: 166,
        cycleTime: 8,
        byteLength: 1,
        get instruction() {
            return `AND 0x${memory.readByte(registers.HL.value).toString(16)}`;
        },
        execute() {
            const value = memory.readByte(registers.HL.value);
            registers.A.value = andAndSetFlags(registers.A.value, value);
        }
    });
    function compareAndSetFlags(accumulatorVal, toSubtract) {
        const newValue = (accumulatorVal - toSubtract) & 0xff;
        registers.F.isResultZero = newValue === 0;
        registers.F.isHalfCarry = (accumulatorVal & 0x0f) < (toSubtract & 0x0f);
        registers.F.isSubtraction = true;
        registers.F.isCarry = accumulatorVal < toSubtract;
    }
    // ****************
    // * Compare s
    // ****************
    function getCpARByteDefinition(rCode) {
        return 184 + rCode;
    }
    this.registers.baseRegisters.forEach(register => {
        this.addOperation({
            instruction: `CP ${register.name}`,
            byteDefinition: getCpARByteDefinition(register.code),
            cycleTime: 4,
            byteLength: 1,
            execute() {
                compareAndSetFlags(registers.A.value, register.value);
            }
        });
    });
    this.addOperation({
        get instruction() {
            return `CP 0x${memory.readByte(registers.programCounter.value).toString(16)}`;
        },
        byteDefinition: 254,
        cycleTime: 8,
        byteLength: 2,
        execute() {
            const value = memory.readByte(registers.programCounter.value);
            registers.programCounter.value++;
            compareAndSetFlags(registers.A.value, value);
        }
    });
    this.addOperation({
        instruction: 'CP (HL)',
        byteDefinition: 190,
        cycleTime: 8,
        byteLength: 1,
        execute() {
            const value = memory.readByte(registers.HL.value);
            compareAndSetFlags(registers.A.value, value);
        }
    });
    function orAndSetFlags(accumulatorVal, toOr) {
        const newValue = (accumulatorVal | toOr) & 0xff;
        registers.F.isCarry = false;
        registers.F.isHalfCarry = false;
        registers.F.isSubtraction = false;
        registers.F.isResultZero = newValue === 0;
        return newValue;
    }
    // ****************
    // * Or s
    // ****************
    function getOrARByteDefinition(rCode) {
        return 176 + rCode;
    }
    this.registers.baseRegisters.forEach(register => {
        this.addOperation({
            byteDefinition: getOrARByteDefinition(register.code),
            cycleTime: 4,
            byteLength: 1,
            instruction: `OR ${register.name}`,
            execute() {
                registers.A.value = orAndSetFlags(registers.A.value, register.value);
            }
        });
    });
    this.addOperation({
        byteDefinition: 246,
        cycleTime: 8,
        byteLength: 2,
        get instruction() {
            return `OR 0x${memory.readByte(registers.programCounter.value).toString(16)}`;
        },
        execute() {
            const value = memory.readByte(registers.programCounter.value);
            registers.programCounter.value++;
            registers.A.value = orAndSetFlags(registers.A.value, value);
        }
    });
    this.addOperation({
        byteDefinition: 182,
        cycleTime: 8,
        byteLength: 1,
        instruction: 'OR (HL)',
        execute() {
            const value = memory.readByte(registers.HL.value);
            registers.A.value = orAndSetFlags(registers.A.value, value);
        }
    });
    function xorAndSetFlags(accumulatorVal, toXor) {
        const newValue = (accumulatorVal ^ toXor) & 0xff;
        registers.F.isCarry = false;
        registers.F.isHalfCarry = false;
        registers.F.isSubtraction = false;
        registers.F.isResultZero = newValue === 0;
        return newValue;
    }
    // ****************
    // * Xor s
    // ****************
    function getXorARByteDefinition(rCode) {
        return 168 + rCode;
    }
    this.registers.baseRegisters.forEach(register => {
        this.addOperation({
            instruction: `XOR ${register.name}`,
            byteDefinition: getXorARByteDefinition(register.code),
            cycleTime: 4,
            byteLength: 1,
            execute() {
                registers.A.value = xorAndSetFlags(registers.A.value, register.value);
            }
        });
    });
    this.addOperation({
        get instruction() {
            return `XOR 0x${memory.readByte(registers.programCounter.value).toString(16)}`;
        },
        byteDefinition: 238,
        cycleTime: 8,
        byteLength: 2,
        execute() {
            const value = memory.readByte(registers.programCounter.value);
            registers.programCounter.value++;
            registers.A.value = xorAndSetFlags(registers.A.value, value);
        }
    });
    this.addOperation({
        instruction: 'XOR (HL)',
        byteDefinition: 174,
        cycleTime: 8,
        byteLength: 1,
        execute() {
            const value = memory.readByte(registers.HL.value);
            registers.A.value = xorAndSetFlags(registers.A.value, value);
        }
    });
}
